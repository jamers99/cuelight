//! The lighting app in its own window.
//!
//! This runs the same server as `cuelight` inside the app and points a
//! window at it, so the screens behave exactly as they do in a browser.
//! Closing the window saves the show and leaves the lights as they are.
//!
//! `--serve` runs the server with no window instead, like the `cuelight`
//! program, so one package covers both. The Linux packages add a
//! `cuelight` command that does this.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod screen_on;

use std::path::PathBuf;
use std::sync::Mutex;

use screen_on::ScreenOn;
use server::{Config, Running};
use tauri::{Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};

/// The server, kept so it can be shut down cleanly on exit.
struct Server(Mutex<Option<Running>>);

/// The built screens: bundled next to the app, or ui/dist when run from the repo.
fn ui_dir(app: &tauri::App) -> Option<PathBuf> {
    let bundled = app.path().resource_dir().ok()?.join("ui");
    if bundled.join("index.html").exists() {
        return Some(bundled);
    }
    Config::default_ui_dir()
}

/// The screens bundled with the app, found without starting a window.
fn bundled_ui_dir(info: &tauri::PackageInfo) -> Option<PathBuf> {
    let dir = tauri::utils::platform::resource_dir(info, &tauri::Env::default())
        .ok()?
        .join("ui");
    dir.join("index.html").exists().then_some(dir)
}

fn main() -> std::process::ExitCode {
    let context = tauri::generate_context!();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--serve") {
        let ui = bundled_ui_dir(context.package_info());
        let runtime = tokio::runtime::Runtime::new().expect("couldn't start");
        return runtime.block_on(server::cli::run(&args[1..], ui));
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // A second launch just brings the first window forward.
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .on_window_event(|window, event| {
            // Keep the screen on while the window is in front.
            if let WindowEvent::Focused(focused) = event {
                if let Some(screen_on) = window.try_state::<ScreenOn>() {
                    screen_on.focused(*focused);
                }
            }
        })
        .setup(|app| {
            app.manage(ScreenOn::start());
            let config = Config {
                ui_dir: ui_dir(app),
                ..Config::default()
            };
            let port = config.port;
            let builder = match tauri::async_runtime::block_on(server::start(config)) {
                Ok(running) => {
                    let url = running.url().parse().expect("server url");
                    app.manage(Server(Mutex::new(Some(running))));
                    WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url))
                }
                Err(e) => {
                    let why = if e.kind() == std::io::ErrorKind::AddrInUse {
                        format!(
                            "Something else is using port {port}. \
                             If the lights are already running in a terminal, close that first."
                        )
                    } else {
                        format!("The lights couldn't start: {e}")
                    };
                    eprintln!("{why}");
                    app.manage(Server(Mutex::new(None)));
                    let js = format!("document.body.textContent = {};", serde_json_string(&why));
                    WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                        .initialization_script(format!(
                            "addEventListener('DOMContentLoaded', () => {{ {js} }});"
                        ))
                }
            };
            let window = builder
                .title("Cuelight")
                .inner_size(1400.0, 900.0)
                .min_inner_size(900.0, 600.0)
                .build()?;
            if window.is_focused().unwrap_or(false) {
                app.state::<ScreenOn>().focused(true);
            }
            Ok(())
        })
        .build(context)
        .expect("couldn't start the app")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                if let Some(screen_on) = app.try_state::<ScreenOn>() {
                    screen_on.stop();
                }
                let running = app
                    .try_state::<Server>()
                    .and_then(|s| s.0.lock().ok()?.take());
                if let Some(running) = running {
                    tauri::async_runtime::block_on(running.shutdown());
                }
            }
        });
    std::process::ExitCode::SUCCESS
}

/// Quote a string for JavaScript.
fn serde_json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '<' => out.push_str("\\u003c"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
