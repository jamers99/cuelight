//! The command line: run the engine and screens with no window, until Ctrl+C.
//!
//! Used by the `simple-lights` program and by the packaged app's `--serve`.

use std::path::PathBuf;
use std::process::ExitCode;

use crate::output::OutputKind;
use crate::Config;

pub const HELP: &str = "\
Run the lighting app's engine and screens.

Usage: simple-lights [options]

  --enttec            Send to the ENTTEC DMX USB Pro
  --sim               Simulator only, no box
                      (with neither, it uses whatever was picked last time)
  --enttec-port PATH  Use this port instead of finding the box
  --port N            Serve on 127.0.0.1:N (default 7700, 0 for any free port)
  --show PATH         Open this show file
  --data-dir DIR      Where shows and settings live (default ~/.local/share/simple-lights)
  --ui DIR            Built screens to serve (default: ui/dist)
  --no-controller     Don't look for an APC mini mk2
  --dev               Also accept the Vite dev server (npm run dev) on port 5173
  --lan IP            Address phones and tablets use (repeat for more;
                      default: this computer's Wi-Fi and wired addresses)
  -h, --help          Show this help
";

/// Read the command line into a config. An empty error means "show the help".
pub fn parse(args: &[String]) -> Result<Config, String> {
    let mut config = Config::default();
    let mut i = 0;
    let value = |i: &mut usize, name: &str| -> Result<String, String> {
        *i += 1;
        args.get(*i)
            .cloned()
            .ok_or_else(|| format!("{name} needs a value"))
    };
    while i < args.len() {
        match args[i].as_str() {
            "--enttec" => config.output = Some(OutputKind::Enttec),
            "--sim" => config.output = Some(OutputKind::Sim),
            "--enttec-port" => {
                config.output = Some(OutputKind::Enttec);
                config.enttec_port = Some(PathBuf::from(value(&mut i, "--enttec-port")?));
            }
            "--port" => {
                let v = value(&mut i, "--port")?;
                config.port = v
                    .parse()
                    .map_err(|_| format!("--port {v} isn't a port number"))?;
            }
            "--show" => config.show = Some(PathBuf::from(value(&mut i, "--show")?)),
            "--data-dir" => config.data_dir = PathBuf::from(value(&mut i, "--data-dir")?),
            "--ui" => config.ui_dir = Some(PathBuf::from(value(&mut i, "--ui")?)),
            "--dev" => config.dev = true,
            "--no-controller" => config.controller = false,
            "--lan" => {
                let v = value(&mut i, "--lan")?;
                let ip = v
                    .parse()
                    .map_err(|_| format!("--lan {v} isn't an IP address"))?;
                config.lan_addrs.get_or_insert_with(Vec::new).push(ip);
            }
            "-h" | "--help" => return Err(String::new()),
            other => return Err(format!("unknown option {other}")),
        }
        i += 1;
    }
    Ok(config)
}

/// Run until Ctrl+C. `ui_dir` is used when `--ui` isn't given and the
/// screens aren't found the usual way (the packaged app passes its own).
pub async fn run(args: &[String], ui_dir: Option<PathBuf>) -> ExitCode {
    let mut config = match parse(args) {
        Ok(c) => c,
        Err(e) if e.is_empty() => {
            print!("{HELP}");
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("{e}\n\n{HELP}");
            return ExitCode::from(64);
        }
    };
    if config.ui_dir.is_none() {
        config.ui_dir = ui_dir;
    }
    if config.ui_dir.is_none() {
        eprintln!("Note: the screens aren't built. Run `npm install && npm run build` in ui/.");
    }
    let running = match crate::start(config).await {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Couldn't start: {e}");
            if e.kind() == std::io::ErrorKind::AddrInUse {
                eprintln!("Another copy is probably running. Close it, or pick another --port.");
            }
            return ExitCode::from(1);
        }
    };
    println!("Lights is running. Open {}", running.url());
    stop_signal().await;
    println!("Stopping (saving the show)...");
    running.shutdown().await;
    ExitCode::SUCCESS
}

/// Ctrl+C, or a polite stop from the system (logging out, `kill`).
async fn stop_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = term.recv() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}
