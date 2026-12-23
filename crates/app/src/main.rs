//! The lighting app in its own window.
//!
//! This runs the same server as `cuelight` inside the app and points a
//! window at it, so the screens behave exactly as they do in a browser.
//! Closing the window saves the show and leaves the lights as they are.
//!
//! `--serve` runs the server with no window instead, so one program covers
//! both. On Linux, `install` and `uninstall` set it up after `mise use`
//! (see `server::install`).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod screen_on;

use std::sync::Mutex;

use screen_on::ScreenOn;
use server::{Config, Running};
use tauri::{Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};

/// The server, kept so it can be shut down cleanly on exit.
struct Server(Mutex<Option<Running>>);

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--serve") => {
            let runtime = tokio::runtime::Runtime::new().expect("couldn't start");
            return runtime.block_on(server::cli::run(&args[1..]));
        }
        #[cfg(target_os = "linux")]
        Some(step @ ("install" | "uninstall")) => return server::install::run(step),
        Some("-h" | "--help") => {
            println!("Usage: cuelight             open the window");
            println!(
                "       cuelight install      add to the app menu, set up the ENTTEC and firewall (Linux)"
            );
            println!("       cuelight uninstall    undo that\n");
            print!("{}", server::cli::HELP);
            return std::process::ExitCode::SUCCESS;
        }
        _ => {}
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
            if let WindowEvent::Focused(focused) = event
                && let Some(screen_on) = window.try_state::<ScreenOn>()
            {
                screen_on.focused(*focused);
            }
        })
        .setup(|app| {
            let config = Config::default();
            let port = config.port;
            let builder = match tauri::async_runtime::block_on(server::start(config)) {
                Ok(running) => {
                    let url = running.url().parse().expect("server url");
                    app.manage(ScreenOn::start(Some(running.awake_reporter())));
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
                    app.manage(ScreenOn::start(None));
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
        .build(tauri::generate_context!())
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
