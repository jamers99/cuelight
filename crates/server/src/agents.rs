//! Agent control: an MCP server at `/mcp` on the laptop's own address.
//!
//! It speaks MCP's Streamable HTTP transport in its simplest form: each POST
//! carries one JSON-RPC message and gets a JSON answer. It's off until
//! someone turns it on in the app, needs the token the app shows, and only
//! reads while show mode is on. Agents are for setting shows up: patching
//! lights and building cues.

use std::sync::Arc;
use std::time::Instant;

use axum::Extension;
use axum::body::Bytes;
use axum::extract::State as AxState;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use engine::fixture::Role;
use engine::{Command, Library, LightLevel, Rgb};
use serde_json::{Value, json};

use crate::access::same_secret;
use crate::remote::{self, Via};
use crate::{App, AppState};

/// Versions of MCP this server answers in, newest first.
const PROTOCOLS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "\
This is the Cuelight app, which runs a small theatre lighting rig. Use it to set shows up: \
patch lights (search_fixtures, add_lights, update_light) and build cue lists (set_lights, \
record_cue). Start with get_show to see the rig and the cues.

How it works: a cue stores the whole look, every light's brightness and color. \
set_lights changes lights on stage right now, on top of the current cue; record_cue then \
saves the stage as a new cue after the current one and makes it current. Lights you don't \
set keep what the current cue had, so pass clear_others to start from dark. Besides the \
groups in get_show, the groups \"Color lights\" and \"White lights\" always pick the lights \
that can or can't change color. Brightness is 0 to 100. Colors are #rrggbb or a name like red, amber, warm white or lavender. Cue \
numbers start at 1.

Changes are saved by themselves a moment later, and the person can undo them in the app. \
When show mode is on, you can only read.";

pub(crate) async fn not_allowed() -> Response {
    (
        StatusCode::METHOD_NOT_ALLOWED,
        [(header::ALLOW, "POST")],
        "POST JSON-RPC messages here.",
    )
        .into_response()
}

fn plain_error(status: StatusCode, message: &str) -> Response {
    (
        status,
        [(header::CONTENT_TYPE, "application/json")],
        json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32001, "message": message}})
            .to_string(),
    )
        .into_response()
}

pub(crate) async fn handle(
    AxState(app): AppState,
    Extension(via): Extension<Via>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    // Pages in a browser never get here: they'd need the token, and the
    // origin and host checks stop other sites.
    if via != Via::Local || !remote::allowed(&app, via, &headers) {
        return plain_error(StatusCode::FORBIDDEN, "Not allowed from here.");
    }
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
        .unwrap_or("")
        .trim()
        .to_string();
    {
        let access = app.access();
        if !access.agents_on {
            return plain_error(
                StatusCode::FORBIDDEN,
                "Agents are turned off in the Cuelight app. Turn them on under Agents.",
            );
        }
        if !same_secret(&token, &access.agent_token) {
            return plain_error(
                StatusCode::FORBIDDEN,
                "Wrong token. Copy the connect command from Agents in the Cuelight app again.",
            );
        }
    }
    let message: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => {
            return json_response(json!({
                "jsonrpc": "2.0", "id": null,
                "error": {"code": -32700, "message": format!("couldn't read the JSON: {e}")}
            }));
        }
    };
    let app2 = app.clone();
    let answer = tokio::task::spawn_blocking(move || dispatch(&app2, message))
        .await
        .unwrap_or_else(|_| {
            Some(json!({
                "jsonrpc": "2.0", "id": null,
                "error": {"code": -32603, "message": "the app hit a problem"}
            }))
        });
    match answer {
        Some(v) => json_response(v),
        None => StatusCode::ACCEPTED.into_response(),
    }
}

fn json_response(v: Value) -> Response {
    ([(header::CONTENT_TYPE, "application/json")], v.to_string()).into_response()
}

/// Answer one JSON-RPC message, or a batch. `None` for notifications.
fn dispatch(app: &Arc<App>, message: Value) -> Option<Value> {
    if let Value::Array(items) = message {
        let answers: Vec<Value> = items.into_iter().filter_map(|m| dispatch(app, m)).collect();
        return (!answers.is_empty()).then_some(Value::Array(answers));
    }
    let id = message.get("id").cloned();
    let method = message.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let params = message.get("params").cloned().unwrap_or(json!({}));
    let id = id?; // Notifications get no answer.
    let result = match method {
        "initialize" => Ok(initialize(&params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools() })),
        "tools/call" => Ok(call(app, &params)),
        "resources/list" => Ok(json!({ "resources": [] })),
        "prompts/list" => Ok(json!({ "prompts": [] })),
        other => Err((-32601, format!("there's no method \"{other}\""))),
    };
    Some(match result {
        Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
        Err((code, msg)) => {
            json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": msg}})
        }
    })
}

fn initialize(params: &Value) -> Value {
    let asked = params
        .get("protocolVersion")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let version = PROTOCOLS
        .iter()
        .find(|v| **v == asked)
        .copied()
        .unwrap_or(PROTOCOLS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "cuelight", "title": "Cuelight", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

// ---- Tools -----------------------------------------------------------------

fn obj(props: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": required, "additionalProperties": false })
}

fn tool(name: &str, description: &str, schema: Value, read_only: bool) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": schema,
        "annotations": { "readOnlyHint": read_only, "openWorldHint": false },
    })
}

fn tools() -> Vec<Value> {
    let number = |d: &str| json!({ "type": "integer", "minimum": 1, "description": d });
    let fade = json!({ "type": "number", "minimum": 0, "maximum": 600, "description": "Fade time in seconds." });
    let pos = |d: &str| json!({ "type": "number", "minimum": 0, "maximum": 1, "description": d });
    vec![
        tool(
            "get_show",
            "The rig and the cue list: every light (id, fixture, DMX address, group, stage spot, whether it does color), every cue with its levels, the current cue and patch problems. Call this first.",
            obj(json!({}), &[]),
            true,
        ),
        tool(
            "get_stage",
            "What's on stage right now: each light's brightness (0-100) and color, the current and next cue, master, blackout, whether a fade is running and the fade override (seconds every fade takes, 0 for a snap, null when off). While line_check is true, someone is running the preshow check of the lights and DMX cables: the stage shows one light at a time instead, and the lights can't be changed.",
            obj(json!({}), &[]),
            true,
        ),
        tool(
            "search_fixtures",
            "Search the fixture library (QLC+'s, about 1,800 lights) by maker, model or type words, like \"chauvet slimpar\" or \"generic dimmer\". Gives each match's modes and channel counts.",
            obj(
                json!({
                    "query": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100, "description": "Default 20." }
                }),
                &["query"],
            ),
            true,
        ),
        tool(
            "get_fixture",
            "One fixture's modes with what each channel does, in DMX order.",
            obj(
                json!({ "manufacturer": { "type": "string" }, "model": { "type": "string" } }),
                &["manufacturer", "model"],
            ),
            true,
        ),
        tool(
            "add_lights",
            "Patch new lights. With count, adds several of the same fixture on back-to-back addresses, numbered after name. Without an address, each goes on the first free channels.",
            obj(
                json!({
                    "manufacturer": { "type": "string" },
                    "model": { "type": "string" },
                    "mode": { "type": "string", "description": "Mode name from search_fixtures." },
                    "count": { "type": "integer", "minimum": 1, "maximum": 64 },
                    "name": { "type": "string", "description": "Defaults to the model." },
                    "address": { "type": "integer", "minimum": 1, "maximum": 512, "description": "First DMX channel." },
                    "group": { "type": "string", "description": "Like \"Front wash\" or \"Left stand\"." },
                    "x": pos("Across the stage drawing: 0 audience left, 1 audience right."),
                    "y": pos("Depth on the stage drawing: 0 back, 1 front edge."),
                }),
                &["manufacturer", "model", "mode"],
            ),
            false,
        ),
        tool(
            "update_light",
            "Change a patched light: name, DMX address, mode, group (empty string clears it), spot on the stage drawing, or where its beam lands on the stage drawing.",
            obj(
                json!({
                    "id": { "type": "string" },
                    "name": { "type": "string" },
                    "address": { "type": "integer", "minimum": 1, "maximum": 512 },
                    "mode": { "type": "string" },
                    "group": { "type": "string" },
                    "x": pos("0 audience left to 1 audience right."),
                    "y": pos("0 back to 1 front edge."),
                    "beam_x": pos("Where the beam lands, 0 audience left to 1 audience right."),
                    "beam_y": pos("Where the beam lands, 0 back to 1 front edge."),
                    "reset_beam": { "type": "boolean", "description": "Put the beam back to its default spot just upstage of the light." },
                }),
                &["id"],
            ),
            false,
        ),
        tool(
            "remove_light",
            "Unpatch a light and take it out of every cue.",
            obj(json!({ "id": { "type": "string" } }), &["id"]),
            false,
        ),
        tool(
            "set_lights",
            "Change lights on stage now, on top of the current cue. Pick lights by id, by group, or all. Nothing is saved until record_cue or update_cue.",
            obj(
                json!({
                    "lights": { "type": "array", "items": { "type": "string" }, "description": "Light ids." },
                    "groups": { "type": "array", "items": { "type": "string" }, "description": "Group names from get_show. \"Color lights\" and \"White lights\" also work: the lights that can or can't change color." },
                    "all": { "type": "boolean" },
                    "intensity": { "type": "number", "minimum": 0, "maximum": 100, "description": "Brightness, 0 to 100." },
                    "color": { "type": "string", "description": "#rrggbb, the name of a color saved in the app (get_show lists them), or a name: red, orange, amber, yellow, green, cyan, blue, deep blue, purple, lavender, magenta, pink, white, warm white, cool white." },
                    "clear_others": { "type": "boolean", "description": "Turn every light not picked here off." },
                }),
                &[],
            ),
            false,
        ),
        tool(
            "clear_lights",
            "Drop changes made with set_lights, so the stage shows the current cue again.",
            obj(json!({}), &[]),
            false,
        ),
        tool(
            "record_cue",
            "Save what's on stage as a new cue right after the current one, and make it the current cue. During a fade it saves the look the fade is heading to.",
            obj(
                json!({ "name": { "type": "string" }, "fade": fade.clone() }),
                &[],
            ),
            false,
        ),
        tool(
            "update_cue",
            "Save what's on stage into an existing cue, replacing its levels. During a fade it saves the look the fade is heading to.",
            obj(json!({ "number": number("Cue number.") }), &["number"]),
            false,
        ),
        tool(
            "edit_cue",
            "Rename a cue or change its fade time.",
            obj(
                json!({ "number": number("Cue number."), "name": { "type": "string" }, "fade": fade.clone() }),
                &["number"],
            ),
            false,
        ),
        tool(
            "move_cue",
            "Move a cue to another place in the list.",
            obj(
                json!({ "from": number("Cue to move."), "to": number("Where it ends up.") }),
                &["from", "to"],
            ),
            false,
        ),
        tool(
            "copy_cue",
            "Copy a cue. The copy goes right below it, with the same look and fade, named \"<name> copy\". The stage doesn't change.",
            obj(json!({ "number": number("Cue number.") }), &["number"]),
            false,
        ),
        tool(
            "delete_cue",
            "Delete a cue.",
            obj(json!({ "number": number("Cue number.") }), &["number"]),
            false,
        ),
        tool(
            "go_to_cue",
            "Show a cue on stage. Snaps straight to it unless fade is given, so it's ready to look at or edit. Use 0 to go dark, before cue 1. While the operator has the fade override on (see get_stage), it takes the override's time instead.",
            obj(
                json!({ "number": { "type": "integer", "minimum": 0 }, "fade": fade }),
                &["number"],
            ),
            false,
        ),
        tool(
            "undo",
            "Undo the last change to the show (patch or cue list).",
            obj(json!({}), &[]),
            false,
        ),
        tool(
            "redo",
            "Redo what undo took back.",
            obj(json!({}), &[]),
            false,
        ),
        tool(
            "list_shows",
            "The saved shows, and which one is open.",
            obj(json!({}), &[]),
            true,
        ),
        tool(
            "new_show",
            "Start a new, empty cue list saved under this name, with the same lights unless keep_lights is false (then the stage starts empty). The current show is saved first.",
            obj(
                json!({
                    "name": { "type": "string" },
                    "keep_lights": { "type": "boolean", "description": "Copy the lights from the open show. Default true." },
                }),
                &["name"],
            ),
            false,
        ),
        tool(
            "open_show",
            "Open a saved show. The current one is saved first.",
            obj(json!({ "name": { "type": "string" } }), &["name"]),
            false,
        ),
    ]
}

/// Tool result: text for the agent, marked as an error or not.
fn result(text: impl Into<String>, is_error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": text.into() }], "isError": is_error })
}

fn read_only(name: &str) -> bool {
    matches!(
        name,
        "get_show" | "get_stage" | "search_fixtures" | "get_fixture" | "list_shows"
    )
}

fn call(app: &Arc<App>, params: &Value) -> Value {
    let name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
    let args = params.get("arguments").cloned().unwrap_or(json!({}));
    let was_busy = {
        let mut access = app.access();
        let busy = access
            .last_agent_call
            .is_some_and(|t| t.elapsed().as_secs() < 30);
        access.last_agent_call = Some(Instant::now());
        busy
    };
    if !read_only(name) && app.lock().inhibitor.is_some() {
        return result(
            "Show mode is on, so agents can only look. Ask the person to turn show mode off in the app first.",
            true,
        );
    }
    let outcome = run_tool(app, name, &args);
    if !read_only(name) {
        if let Ok(text) = &outcome {
            let line = text.lines().next().unwrap_or("").to_string();
            app.access().note(line);
        }
        app.bump();
    } else if !was_busy {
        app.bump();
    }
    match outcome {
        Ok(text) => result(text, false),
        Err(e) => result(e, true),
    }
}

fn s<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(|v| v.as_str())
}

fn need_str(args: &Value, key: &str) -> Result<String, String> {
    s(args, key)
        .map(str::to_string)
        .ok_or_else(|| format!("{key} is needed"))
}

fn f(args: &Value, key: &str) -> Option<f32> {
    args.get(key).and_then(|v| v.as_f64()).map(|v| v as f32)
}

fn u(args: &Value, key: &str) -> Result<Option<u64>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .or_else(|| {
                v.as_f64()
                    .filter(|x| x.fract() == 0.0 && *x >= 0.0)
                    .map(|x| x as u64)
            })
            .map(Some)
            .ok_or_else(|| format!("{key} must be a whole number")),
    }
}

/// A 1-based cue number to an index, checked against the list.
fn cue_index(app: &App, args: &Value, key: &str) -> Result<usize, String> {
    let n = u(args, key)?.ok_or_else(|| format!("{key} is needed"))?;
    let count = app.lock().session.show.cues.len();
    if n == 0 || n as usize > count {
        return Err(format!(
            "there's no cue {n}; the cue list has {count} cue{}",
            if count == 1 { "" } else { "s" }
        ));
    }
    Ok(n as usize - 1)
}

fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

fn pct(v: f32) -> f32 {
    (v * 1000.0).round() / 10.0
}

/// Built-in group names, matching the app's quick-pick buttons.
const COLOR_LIGHTS: &str = "Color lights";
const WHITE_LIGHTS: &str = "White lights";

/// The groups an agent can pick by, for error messages.
fn group_list(show: &engine::Show) -> String {
    let mut names: Vec<String> = show.lights.iter().filter_map(|l| l.group.clone()).collect();
    names.sort();
    names.dedup();
    names.push(COLOR_LIGHTS.into());
    names.push(WHITE_LIGHTS.into());
    names
        .iter()
        .map(|n| format!("\"{n}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A note for a cue with every light off, which is easy to record by mistake.
fn dark_note(app: &App, index: usize) -> &'static str {
    let inner = app.lock();
    let show = &inner.session.show;
    let dark = show
        .cues
        .get(index)
        .and_then(|c| show.scene(c.scene))
        .is_none_or(|sc| sc.levels.values().all(|l| l.intensity <= 0.0));
    if dark {
        ". Every light is off in this cue; if that's not meant, set_lights then update_cue"
    } else {
        ""
    }
}

/// A color saved on this computer with this name (any case).
fn saved_color(app: &App, text: &str) -> Option<Rgb> {
    crate::colors::find(&app.access().colors, text).map(|c| c.color)
}

/// Read a color: `#rrggbb`, `#rgb` or a common lighting name.
pub fn parse_color(text: &str) -> Result<Rgb, String> {
    let t = text.trim().to_lowercase();
    if let Some(h) = t.strip_prefix('#') {
        let full = match h.len() {
            3 => h.chars().flat_map(|c| [c, c]).collect::<String>(),
            6 => h.to_string(),
            _ => String::new(),
        };
        if let Ok(v) = u32::from_str_radix(&full, 16)
            && full.len() == 6
        {
            return Ok(Rgb::new((v >> 16) as u8, (v >> 8) as u8, v as u8));
        }
        return Err(format!("\"{text}\" isn't a #rrggbb color"));
    }
    let named = match t.replace(['-', '_'], " ").as_str() {
        "white" => (255, 255, 255),
        "warm white" | "warm" => (255, 200, 130),
        "cool white" | "cool" => (210, 230, 255),
        "red" => (255, 0, 0),
        "orange" => (255, 110, 0),
        "amber" => (255, 160, 20),
        "yellow" => (255, 220, 0),
        "green" => (0, 255, 0),
        "cyan" | "teal" => (0, 230, 230),
        "blue" => (0, 80, 255),
        "deep blue" | "navy" => (0, 0, 255),
        "purple" | "violet" => (130, 0, 255),
        "lavender" => (180, 140, 255),
        "magenta" => (255, 0, 200),
        "pink" => (255, 100, 160),
        "off" | "black" => (0, 0, 0),
        _ => {
            return Err(format!(
                "don't know the color \"{text}\"; use #rrggbb or a name like amber or lavender"
            ));
        }
    };
    Ok(Rgb::new(named.0, named.1, named.2))
}

fn run_tool(app: &Arc<App>, name: &str, args: &Value) -> Result<String, String> {
    match name {
        "get_show" => Ok(get_show(app)),
        "get_stage" => Ok(get_stage(app)),
        "search_fixtures" => {
            let q = need_str(args, "query")?;
            let limit = u(args, "limit")?.unwrap_or(20).clamp(1, 100) as usize;
            let found = Library::full().search(&q, limit);
            if found.is_empty() {
                return Ok(format!(
                    "Nothing matches \"{q}\". Try fewer words, or the maker alone."
                ));
            }
            Ok(serde_json::to_string_pretty(&found).unwrap_or_default())
        }
        "get_fixture" => {
            let maker = need_str(args, "manufacturer")?;
            let model = need_str(args, "model")?;
            let lib = Library::full();
            let def = lib.get(&maker, &model).ok_or_else(|| {
                format!("there's no fixture \"{maker} {model}\"; try search_fixtures")
            })?;
            let modes: Vec<Value> = def
                .modes
                .iter()
                .map(|m| {
                    let chans: Vec<Value> = def
                        .mode_channels(&m.name)
                        .unwrap_or_default()
                        .iter()
                        .enumerate()
                        .map(|(i, c)| json!({ "offset": i + 1, "name": c.name, "role": role_name(c.role()) }))
                        .collect();
                    json!({ "name": m.name, "channels": chans })
                })
                .collect();
            Ok(serde_json::to_string_pretty(&json!({
                "manufacturer": def.manufacturer, "model": def.model, "type": def.kind, "modes": modes
            }))
            .unwrap_or_default())
        }
        "add_lights" => {
            let before: Vec<String> = {
                let inner = app.lock();
                inner
                    .session
                    .show
                    .lights
                    .iter()
                    .map(|l| l.id.clone())
                    .collect()
            };
            let address = u(args, "address")?.map(|a| a.min(u16::MAX as u64) as u16);
            let count = u(args, "count")?.map(|c| c.min(u16::MAX as u64) as u16);
            app.apply(Command::AddLight {
                manufacturer: need_str(args, "manufacturer")?,
                model: need_str(args, "model")?,
                mode: need_str(args, "mode")?,
                name: s(args, "name").map(str::to_string),
                address,
                count,
                group: s(args, "group").map(str::to_string),
                x: f(args, "x"),
                y: f(args, "y"),
            })?;
            let inner = app.lock();
            let added: Vec<Value> = inner
                .session
                .show
                .lights
                .iter()
                .filter(|l| !before.contains(&l.id))
                .map(|l| {
                    let (a, b) = engine::patch::footprint(l, &inner.session.lib);
                    json!({ "id": l.id, "name": l.name, "channels": format!("{a}-{b}") })
                })
                .collect();
            Ok(format!(
                "Added {} light{}\n{}",
                added.len(),
                if added.len() == 1 { "" } else { "s" },
                serde_json::to_string_pretty(&added).unwrap_or_default()
            ))
        }
        "update_light" => {
            let id = need_str(args, "id")?;
            let address = u(args, "address")?.map(|a| a.min(u16::MAX as u64) as u16);
            app.apply(Command::UpdateLight {
                id: id.clone(),
                name: s(args, "name").map(str::to_string),
                address,
                mode: s(args, "mode").map(str::to_string),
                group: s(args, "group").map(str::to_string),
                x: f(args, "x"),
                y: f(args, "y"),
                beam: match (f(args, "beam_x"), f(args, "beam_y")) {
                    (None, None) => None,
                    (bx, by) => {
                        let inner = app.lock();
                        let l = inner
                            .session
                            .show
                            .light(&id)
                            .ok_or_else(|| format!("there's no light \"{id}\""))?;
                        let now = l.beam_spot();
                        Some(engine::Spot {
                            x: bx.unwrap_or(now.x),
                            y: by.unwrap_or(now.y),
                        })
                    }
                },
                reset_beam: args
                    .get("reset_beam")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
            })?;
            let inner = app.lock();
            let name = inner
                .session
                .show
                .light(&id)
                .map(|l| l.name.clone())
                .unwrap_or(id);
            Ok(format!("Updated {name}"))
        }
        "remove_light" => {
            let id = need_str(args, "id")?;
            let name = app.lock().session.show.light(&id).map(|l| l.name.clone());
            app.apply(Command::RemoveLight { id: id.clone() })?;
            Ok(format!("Removed {}", name.unwrap_or(id)))
        }
        "set_lights" => set_lights(app, args),
        "clear_lights" => {
            app.apply(Command::ClearLive { lights: None })?;
            Ok("Cleared changes; the stage shows the current cue".into())
        }
        "record_cue" => {
            let fade = f(args, "fade");
            app.apply(Command::RecordCue {
                name: s(args, "name").map(str::to_string),
            })?;
            let (index, cue_name) = {
                let inner = app.lock();
                let i = inner.session.current().unwrap_or(0);
                (i, inner.session.show.cues[i].name.clone())
            };
            if let Some(fade) = fade {
                app.apply(Command::SetCueFade { index, fade })?;
            }
            Ok(format!(
                "Recorded cue {} \"{cue_name}\"{}",
                index + 1,
                dark_note(app, index)
            ))
        }
        "update_cue" => {
            let index = cue_index(app, args, "number")?;
            app.apply(Command::UpdateCue { index })?;
            Ok(format!(
                "Updated cue {} with what's on stage{}",
                index + 1,
                dark_note(app, index)
            ))
        }
        "edit_cue" => {
            let index = cue_index(app, args, "number")?;
            if let Some(name) = s(args, "name") {
                app.apply(Command::RenameCue {
                    index,
                    name: name.to_string(),
                })?;
            }
            if let Some(fade) = f(args, "fade") {
                app.apply(Command::SetCueFade { index, fade })?;
            }
            Ok(format!("Edited cue {}", index + 1))
        }
        "move_cue" => {
            let from = cue_index(app, args, "from")?;
            let to = cue_index(app, args, "to")?;
            app.apply(Command::MoveCue { from, to })?;
            Ok(format!("Moved cue {} to {}", from + 1, to + 1))
        }
        "copy_cue" => {
            let index = cue_index(app, args, "number")?;
            app.apply(Command::CopyCue { index })?;
            let name = app
                .lock()
                .session
                .show
                .cues
                .get(index + 1)
                .map(|c| c.name.clone())
                .unwrap_or_default();
            Ok(format!(
                "Copied cue {} to cue {} \"{name}\"",
                index + 1,
                index + 2
            ))
        }
        "delete_cue" => {
            let index = cue_index(app, args, "number")?;
            let name = app.lock().session.show.cues[index].name.clone();
            app.apply(Command::DeleteCue { index })?;
            Ok(format!("Deleted cue {} \"{name}\"", index + 1))
        }
        "go_to_cue" => {
            let fade = f(args, "fade").unwrap_or(0.0);
            let n = u(args, "number")?.ok_or("number is needed")?;
            if n == 0 {
                let now = app.now();
                app.lock().session.reset_to_top(now);
                app.bump();
                return Ok("Went dark, before cue 1".into());
            }
            let index = cue_index(app, args, "number")?;
            app.apply(Command::GotoCue {
                index,
                fade: Some(fade),
            })?;
            Ok(format!("Showing cue {}", index + 1))
        }
        "undo" => {
            let could = app.lock().session.state().can_undo;
            app.apply(Command::Undo)?;
            Ok(if could {
                "Undid the last change"
            } else {
                "There was nothing to undo"
            }
            .into())
        }
        "redo" => {
            let could = app.lock().session.state().can_redo;
            app.apply(Command::Redo)?;
            Ok(if could {
                "Redid the change"
            } else {
                "There was nothing to redo"
            }
            .into())
        }
        "list_shows" => {
            let inner = app.lock();
            let open = inner
                .show_path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            drop(inner);
            Ok(
                serde_json::to_string_pretty(&json!({ "open": open, "shows": app.list_shows() }))
                    .unwrap_or_default(),
            )
        }
        "new_show" | "open_show" => {
            let show_name = need_str(args, "name")?;
            let keep_lights = args
                .get("keep_lights")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let cmd = if name == "new_show" {
                json!({ "type": "new_show", "name": show_name, "keep_lights": keep_lights })
            } else {
                json!({ "type": "open", "name": show_name })
            };
            crate::ws::handle(app, &cmd.to_string(), true)?;
            Ok(if name == "new_show" {
                format!(
                    "Started a new show \"{}\" {}",
                    show_name.trim(),
                    if keep_lights {
                        "with the same lights"
                    } else {
                        "with an empty stage"
                    }
                )
            } else {
                format!("Opened \"{}\"", show_name.trim())
            })
        }
        other => Err(format!("there's no tool \"{other}\"")),
    }
}

fn role_name(r: Role) -> &'static str {
    match r {
        Role::Dimmer => "dimmer",
        Role::Red => "red",
        Role::Green => "green",
        Role::Blue => "blue",
        Role::Amber => "amber",
        Role::White => "white",
        Role::Strobe => "strobe or shutter (kept open)",
        Role::Other => "other (kept at a safe value)",
    }
}

fn level_json(l: &LightLevel, has_color: bool) -> Value {
    if has_color {
        json!({ "intensity": pct(l.intensity), "color": hex(l.color) })
    } else {
        json!({ "intensity": pct(l.intensity) })
    }
}

fn get_show(app: &App) -> String {
    let inner = app.lock();
    let session = &inner.session;
    let show = &session.show;
    let state = session.state();
    let lights: Vec<Value> = show
        .lights
        .iter()
        .map(|l| {
            let info = state.info.get(&l.id).copied().unwrap_or_default();
            let (a, b) = engine::patch::footprint(l, &session.lib);
            json!({
                "id": l.id,
                "name": l.name,
                "manufacturer": l.fixture.manufacturer,
                "model": l.fixture.model,
                "mode": l.fixture.mode,
                "channels": format!("{a}-{b}"),
                "group": l.group,
                "x": l.x,
                "y": l.y,
                "color": info.has_color,
            })
        })
        .collect();
    let mut groups: Vec<String> = show.lights.iter().filter_map(|l| l.group.clone()).collect();
    groups.sort();
    groups.dedup();
    for g in [COLOR_LIGHTS, WHITE_LIGHTS] {
        if !groups.iter().any(|have| have.eq_ignore_ascii_case(g)) {
            groups.push(g.to_string());
        }
    }
    let has_color = |id: &str| state.info.get(id).is_some_and(|i| i.has_color);
    let cues: Vec<Value> = show
        .cues
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let levels: serde_json::Map<String, Value> = show
                .scene(c.scene)
                .map(|sc| {
                    sc.levels
                        .iter()
                        .map(|(id, l)| (id.clone(), level_json(l, has_color(id))))
                        .collect()
                })
                .unwrap_or_default();
            json!({ "number": i + 1, "name": c.name, "fade": c.fade, "lights_on": levels })
        })
        .collect();
    let out = json!({
        "show": show.name,
        "file": inner.show_path.file_stem().map(|s| s.to_string_lossy().into_owned()),
        "output": inner.output.kind(),
        "show_mode": inner.inhibitor.is_some(),
        "lights": lights,
        "groups": groups,
        "saved_colors": app.access().colors.iter().map(|c| json!({ "name": c.name, "color": hex(c.color) })).collect::<Vec<_>>(),
        "cues": cues,
        "current_cue": state.current.map(|i| i + 1),
        "default_fade": show.settings.default_fade,
        "back_fade": show.settings.back_fade,
        "patch_problems": state.patch_problems,
    });
    serde_json::to_string_pretty(&out).unwrap_or_default()
}

fn get_stage(app: &App) -> String {
    let now = app.now();
    let inner = app.lock();
    let session = &inner.session;
    let state = session.state();
    let look = session.look(now);
    let lights: Vec<Value> = session
        .show
        .lights
        .iter()
        .map(|l| {
            let level = look.get(&l.id).copied().unwrap_or(LightLevel::OFF);
            let color = state.info.get(&l.id).is_some_and(|i| i.has_color);
            let mut v = level_json(&level, color);
            v["id"] = json!(l.id);
            v["name"] = json!(l.name);
            if state.live.contains(&l.id) {
                v["changed_live"] = json!(true);
            }
            v
        })
        .collect();
    let cue = |i: Option<usize>| {
        i.and_then(|i| {
            session
                .show
                .cues
                .get(i)
                .map(|c| json!({ "number": i + 1, "name": c.name }))
        })
    };
    let out = json!({
        "current_cue": cue(state.current),
        "next_cue": cue(state.next),
        "fading": session.fading(now),
        "master": pct(session.master()),
        "blackout": session.blackout(),
        "fade_override": session.fade_override(),
        "line_check": session.line_check_running(),
        "lights": lights,
    });
    serde_json::to_string_pretty(&out).unwrap_or_default()
}

fn set_lights(app: &App, args: &Value) -> Result<String, String> {
    let intensity = f(args, "intensity");
    if intensity.is_some_and(|i| !(0.0..=100.0).contains(&i)) {
        return Err("intensity is 0 to 100".into());
    }
    let color = s(args, "color")
        .map(|text| saved_color(app, text).map_or_else(|| parse_color(text), Ok))
        .transpose()?;
    if intensity.is_none() && color.is_none() {
        return Err("give an intensity, a color, or both".into());
    }
    let all = args.get("all").and_then(|v| v.as_bool()).unwrap_or(false);
    let clear_others = args
        .get("clear_others")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let ids: Vec<String> = args
        .get("lights")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let groups: Vec<String> = args
        .get("groups")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let (picked, everyone) = {
        let inner = app.lock();
        let show = &inner.session.show;
        let state = inner.session.state();
        let has_color = |id: &str| state.info.get(id).is_some_and(|i| i.has_color);
        let mut in_groups: Vec<String> = Vec::new();
        for g in &groups {
            let real: Vec<&str> = show
                .lights
                .iter()
                .filter(|l| l.group.as_deref() == Some(g.as_str()))
                .map(|l| l.id.as_str())
                .collect();
            // A group someone made wins over the built-in names.
            let members: Vec<&str> = if !real.is_empty() {
                real
            } else if g.trim().eq_ignore_ascii_case(COLOR_LIGHTS) {
                show.lights
                    .iter()
                    .filter(|l| has_color(&l.id))
                    .map(|l| l.id.as_str())
                    .collect()
            } else if g.trim().eq_ignore_ascii_case(WHITE_LIGHTS) {
                show.lights
                    .iter()
                    .filter(|l| !has_color(&l.id))
                    .map(|l| l.id.as_str())
                    .collect()
            } else {
                return Err(format!(
                    "there's no group \"{g}\"; groups are {}",
                    group_list(show)
                ));
            };
            in_groups.extend(members.into_iter().map(str::to_string));
        }
        for id in &ids {
            if show.light(id).is_none() {
                return Err(format!("there's no light \"{id}\""));
            }
        }
        let picked: Vec<String> = show
            .lights
            .iter()
            .filter(|l| all || ids.contains(&l.id) || in_groups.contains(&l.id))
            .map(|l| l.id.clone())
            .collect();
        let everyone: Vec<String> = show.lights.iter().map(|l| l.id.clone()).collect();
        (picked, everyone)
    };
    if picked.is_empty() {
        return Err(if groups.is_empty() {
            "pick lights with lights, groups or all".into()
        } else {
            format!("no lights are in {}", groups.join(", "))
        });
    }
    if clear_others {
        let others: Vec<String> = everyone
            .into_iter()
            .filter(|id| !picked.contains(id))
            .collect();
        if !others.is_empty() {
            app.apply(Command::SetLive {
                lights: others,
                intensity: Some(0.0),
                color: None,
            })?;
        }
    }
    app.apply(Command::SetLive {
        lights: picked.clone(),
        intensity: intensity.map(|i| i / 100.0),
        color,
    })?;
    let mut what = Vec::new();
    if let Some(i) = intensity {
        what.push(format!("{i}%"));
    }
    if let Some(c) = color {
        // Say the color the way the agent did, so the app's activity list reads "amber".
        let given = s(args, "color").unwrap_or_default().trim();
        what.push(if given.starts_with('#') {
            hex(c)
        } else {
            given.to_lowercase()
        });
    }
    Ok(format!(
        "Set {} light{} to {}{}",
        picked.len(),
        if picked.len() == 1 { "" } else { "s" },
        what.join(" "),
        if clear_others { ", others off" } else { "" }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_colors() {
        assert_eq!(parse_color("#ff8000").unwrap(), Rgb::new(255, 128, 0));
        assert_eq!(parse_color("#f80").unwrap(), Rgb::new(255, 136, 0));
        assert_eq!(parse_color("Warm White").unwrap(), Rgb::new(255, 200, 130));
        assert_eq!(parse_color("deep-blue").unwrap(), Rgb::new(0, 0, 255));
        assert!(parse_color("#12345").is_err());
        assert!(parse_color("plaid").is_err());
    }

    #[test]
    fn every_tool_has_a_schema() {
        let list = tools();
        assert!(list.len() >= 15);
        for t in &list {
            assert_eq!(t["inputSchema"]["type"], "object", "{}", t["name"]);
            assert!(t["description"].as_str().unwrap().len() > 10);
        }
    }

    #[test]
    fn answers_in_the_clients_version() {
        let v = initialize(&json!({"protocolVersion": "2025-03-26"}));
        assert_eq!(v["protocolVersion"], "2025-03-26");
        let v = initialize(&json!({"protocolVersion": "1999-01-01"}));
        assert_eq!(v["protocolVersion"], PROTOCOLS[0]);
    }
}
