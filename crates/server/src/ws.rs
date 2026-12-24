//! The WebSocket the screens talk over.
//!
//! The server sends `state` (the show, cue list position, master, top bar
//! info) when it changes and `frame` (what every light is doing) about 30
//! times a second. The screens send commands as `{"type": "go"}` and so on.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use engine::showfile;
use engine::{Command, Rgb, Show};
use serde::Deserialize;

use axum::Extension;

use crate::output::{OutputKind, Simulator, open as open_output};
use crate::remote::{self, Via};
use crate::showmode::Inhibitor;
use crate::{App, AppState};

/// Frames to the screens at most this often.
const FRAME_EVERY: Duration = Duration::from_millis(33);

pub(crate) async fn handler(
    ws: WebSocketUpgrade,
    headers: HeaderMap,
    Extension(via): Extension<Via>,
    axum::extract::State(app): AppState,
) -> Response {
    if !remote::allowed(&app, via, &headers) {
        return (
            StatusCode::FORBIDDEN,
            "This page isn't allowed to control the lights.",
        )
            .into_response();
    }
    ws.on_upgrade(move |socket| session(socket, app, via, headers))
}

/// Commands handled by the server rather than the engine.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ServerCommand {
    Save,
    SaveAs {
        name: String,
    },
    Open {
        name: String,
    },
    NewShow {
        name: String,
        /// Copy the lights from the open show (the usual case: one rig,
        /// many shows). False starts with an empty stage.
        #[serde(default = "yes")]
        keep_lights: bool,
    },
    /// Rename the show and its file (and backups) to match.
    RenameShow {
        name: String,
    },
    /// Set a show's file aside as `name.json.bak`; if it's the open show,
    /// open another (laptop only).
    DeleteShow {
        name: String,
    },
    /// Show the shows folder in the file manager (laptop only).
    OpenShowsFolder,
    SetOutput {
        output: OutputKind,
    },
    SetShowMode {
        on: bool,
    },
    /// Dismiss the "picked up after a restart" note.
    DismissResumed,
    /// After a restart, go back to the top (dark) instead.
    StartFromTop,
    /// Dismiss the "couldn't open the last show" note.
    DismissOpenProblem,
    /// Let agents connect over MCP (laptop only).
    SetAgents {
        on: bool,
    },
    /// Make a new agent token; agents set up with the old one stop working.
    NewAgentToken,
    /// Let phones and tablets on the Wi-Fi join.
    SetRemote {
        on: bool,
    },
    /// Paired phones and tablets need the code again.
    ForgetDevices,
    /// Save a named color for every show (or change the one with that name).
    SaveColor {
        name: String,
        color: Rgb,
    },
    DeleteColor {
        name: String,
    },
}

fn yes() -> bool {
    true
}

const SERVER_COMMANDS: &[&str] = &[
    "save",
    "save_as",
    "open",
    "new_show",
    "rename_show",
    "delete_show",
    "open_shows_folder",
    "set_output",
    "set_show_mode",
    "dismiss_resumed",
    "start_from_top",
    "dismiss_open_problem",
    "set_agents",
    "new_agent_token",
    "set_remote",
    "forget_devices",
    "save_color",
    "delete_color",
];

/// Server commands a phone or tablet may not send.
const LAPTOP_ONLY: &[&str] = &[
    "delete_show",
    "open_shows_folder",
    "set_output",
    "set_agents",
    "new_agent_token",
    "set_remote",
    "forget_devices",
];

fn state_json(app: &App, local: bool) -> String {
    let inner = app.lock();
    serde_json::json!({
        "type": "state",
        "state": inner.session.state(),
        "meta": app.meta(&inner, local),
    })
    .to_string()
}

fn error_json(message: &str) -> String {
    serde_json::json!({ "type": "error", "message": message }).to_string()
}

async fn session(mut socket: WebSocket, app: Arc<App>, via: Via, headers: HeaderMap) {
    let local = via == Via::Local;
    let mut revision = app.revision.subscribe();
    let mut frames = app.frame.subscribe();
    let mut gate = app.remote_gate.subscribe();
    if socket
        .send(Message::Text(state_json(&app, local).into()))
        .await
        .is_err()
    {
        return;
    }
    let mut frame_tick = tokio::time::interval(FRAME_EVERY);
    frame_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            msg = socket.recv() => {
                let Some(Ok(msg)) = msg else { return };
                let text = match msg {
                    Message::Text(t) => t.to_string(),
                    Message::Close(_) => return,
                    _ => continue,
                };
                if let Err(e) = handle(&app, &text, local)
                    && socket.send(Message::Text(error_json(&e).into())).await.is_err() {
                        return;
                    }
            }
            changed = revision.changed() => {
                if changed.is_err() { return; }
                revision.borrow_and_update();
                if socket.send(Message::Text(state_json(&app, local).into())).await.is_err() {
                    return;
                }
            }
            changed = gate.changed() => {
                if changed.is_err() { return; }
                gate.borrow_and_update();
                if !local && !remote::device_ok(&app, &headers) {
                    let _ = socket.send(Message::Text(
                        error_json("The laptop turned the remote off.").into(),
                    )).await;
                    return;
                }
            }
            _ = frame_tick.tick() => {
                if frames.has_changed().unwrap_or(false) {
                    let json = frames.borrow_and_update().clone();
                    if socket.send(Message::Text(json.to_string().into())).await.is_err() {
                        return;
                    }
                }
            }
        }
    }
}

pub(crate) fn handle(app: &Arc<App>, text: &str, local: bool) -> Result<(), String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("bad message: {e}"))?;
    let kind = value.get("type").and_then(|t| t.as_str()).unwrap_or("");
    if !local && LAPTOP_ONLY.contains(&kind) {
        return Err("only the laptop can change that".into());
    }
    if SERVER_COMMANDS.contains(&kind) {
        let cmd: ServerCommand =
            serde_json::from_value(value).map_err(|e| format!("bad message: {e}"))?;
        let result = server_command(app, cmd);
        {
            let mut inner = app.lock();
            app.write_resume(&mut inner);
        }
        app.bump();
        result
    } else {
        let cmd: Command =
            serde_json::from_value(value).map_err(|e| format!("bad message: {e}"))?;
        app.apply(cmd)
    }
}

fn server_command(app: &Arc<App>, cmd: ServerCommand) -> Result<(), String> {
    match cmd {
        ServerCommand::SetAgents { on } => {
            let mut access = app.access();
            if access.agents_on != on {
                access.agents_on = on;
                access.note(if on {
                    "Agents turned on"
                } else {
                    "Agents turned off"
                });
            }
            drop(access);
            app.remember("agents_on", on.into());
            return Ok(());
        }
        ServerCommand::NewAgentToken => {
            let token = crate::access::random_hex(24);
            {
                let mut access = app.access();
                access.agent_token = token.clone();
                access.note("Made a new agent token");
            }
            app.remember("agent_token", token.into());
            return Ok(());
        }
        ServerCommand::SetRemote { on } => return remote::set_remote(app, on),
        ServerCommand::ForgetDevices => {
            remote::forget_devices(app);
            return Ok(());
        }
        ServerCommand::SaveColor { name, color } => {
            return app.edit_colors(|list| crate::colors::save(list, &name, color));
        }
        ServerCommand::DeleteColor { name } => {
            return app.edit_colors(|list| {
                crate::colors::delete(list, &name);
                Ok(())
            });
        }
        ServerCommand::OpenShowsFolder => return app.open_shows_folder(),
        ServerCommand::SetShowMode { on } => {
            // Taking or letting go of the lock waits on systemd and D-Bus,
            // so it's done without the engine lock, or playback would stall.
            let old = if on {
                if app.lock().inhibitor.is_some() {
                    return Ok(());
                }
                let new = Inhibitor::start().unwrap_or_else(|e| {
                    // Show mode still works without it; the laptop may lock.
                    eprintln!("Couldn't keep the screen on in show mode: {e}");
                    Inhibitor::none()
                });
                let mut inner = app.lock();
                if inner.inhibitor.is_some() {
                    // Turned on twice at once: keep the first.
                    Some(new)
                } else {
                    inner.inhibitor = Some(new);
                    // The stage goes back to the cue, ready for the show.
                    inner.session.clear_line_check();
                    None
                }
            } else {
                app.lock().inhibitor.take()
            };
            drop(old);
            return Ok(());
        }
        _ => {}
    }
    let mut inner = app.lock();
    match cmd {
        ServerCommand::SetAgents { .. }
        | ServerCommand::NewAgentToken
        | ServerCommand::SetRemote { .. }
        | ServerCommand::ForgetDevices
        | ServerCommand::SaveColor { .. }
        | ServerCommand::DeleteColor { .. }
        | ServerCommand::OpenShowsFolder
        | ServerCommand::SetShowMode { .. } => Ok(()),
        ServerCommand::Save => app.save(&mut inner, true),
        ServerCommand::SaveAs { name } => {
            let path = app.show_path_for(&name)?;
            if path.exists() && path != inner.show_path {
                return Err(format!("there's already a show called \"{}\"", name.trim()));
            }
            inner.show_path = path;
            inner.session.show.name = name.trim().to_string();
            inner.saved_once = false;
            inner.resume_written = None;
            app.save(&mut inner, true)
        }
        ServerCommand::Open { name } => {
            let path = app.show_path_for(&name)?;
            let show =
                showfile::load(&path).map_err(|e| format!("Couldn't open \"{name}\": {e}"))?;
            if inner.dirty {
                app.save(&mut inner, false)?;
            }
            inner.session.replace_show(show);
            inner.show_path = path;
            inner.dirty = false;
            inner.saved_once = false;
            inner.resumed = None;
            inner.resume_written = None;
            // So a clean restart comes back to this show.
            app.remember_last_show(&inner.show_path);
            Ok(())
        }
        ServerCommand::NewShow { name, keep_lights } => {
            let path = app.show_path_for(&name)?;
            if path.exists() {
                return Err(format!("there's already a show called \"{}\"", name.trim()));
            }
            if inner.dirty {
                app.save(&mut inner, false)?;
            }
            // Empty cue list, and the same lights unless asked not to.
            let mut show = Show::empty(name.trim());
            if keep_lights {
                show.lights = inner.session.show.lights.clone();
                show.cable_order = inner.session.show.cable_order.clone();
            }
            inner.session.replace_show(show);
            inner.show_path = path;
            inner.saved_once = false;
            inner.resumed = None;
            inner.resume_written = None;
            app.save(&mut inner, true)
        }
        ServerCommand::RenameShow { name } => app.rename_show(&mut inner, &name),
        ServerCommand::DeleteShow { name } => app.delete_show(&mut inner, &name),
        ServerCommand::SetOutput { output } => {
            if inner.output.kind() != output {
                // Drop the old one first so the ENTTEC port is free.
                inner.output = Box::new(Simulator);
                let port = inner.enttec_port.clone();
                inner.output = open_output(output, port);
            }
            app.remember_output(output);
            Ok(())
        }
        ServerCommand::DismissResumed => {
            inner.resumed = None;
            Ok(())
        }
        ServerCommand::DismissOpenProblem => {
            inner.open_problem = None;
            Ok(())
        }
        ServerCommand::StartFromTop => {
            inner.resumed = None;
            let now = app.now();
            inner.session.reset_to_top(now);
            Ok(())
        }
    }
}
