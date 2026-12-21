//! controller-sim: draws a MIDI controller on screen so you can try the
//! lighting app's controller support without the hardware.
//!
//! Start the lighting app, then run `controller-sim` and open the address
//! it prints. The app finds it like a real controller plugged in.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use controller_sim::{Sim, router};
use controllers::Profile;

const HELP: &str = "\
controller-sim: an on-screen MIDI controller for the lighting app

Usage: controller-sim [options]

  --profile <name or file>  Which controller to draw (default: APC mini mk2).
                            A name from the bundled profiles, or a .json file.
  --port <number>           Serve the page on this port (default 7710).
  --lan                     Let phones and tablets on your network open it too.
  --no-midi                 Just show the page, without MIDI ports (for trying
                            the page itself).
  --help                    Show this.

Needs Linux or macOS, where programs can open their own MIDI ports.";

struct Args {
    profile: Option<String>,
    port: u16,
    lan: bool,
    midi: bool,
}

fn args() -> Result<Args, String> {
    let mut a = Args {
        profile: None,
        port: 7710,
        lan: false,
        midi: true,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--profile" => a.profile = Some(it.next().ok_or("--profile needs a name or file")?),
            "--port" => {
                a.port = it
                    .next()
                    .and_then(|p| p.parse().ok())
                    .ok_or("--port needs a number")?
            }
            "--lan" => a.lan = true,
            "--no-midi" => a.midi = false,
            "--help" | "-h" => {
                println!("{HELP}");
                std::process::exit(0);
            }
            other => return Err(format!("Unknown option {other}. Try --help.")),
        }
    }
    Ok(a)
}

fn profile(which: Option<&str>) -> Result<Profile, String> {
    let bundled = Profile::bundled();
    let Some(which) = which else {
        return Ok(bundled.into_iter().next().expect("a bundled profile"));
    };
    if which.ends_with(".json") {
        let path = PathBuf::from(which);
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{which}: {e}"))?;
        return Profile::parse(&text).map_err(|e| format!("{which}: {e}"));
    }
    let names: Vec<String> = bundled.iter().map(|p| p.name.clone()).collect();
    bundled
        .into_iter()
        .find(|p| p.name.eq_ignore_ascii_case(which))
        .ok_or_else(|| format!("No profile called {which}. Known: {}.", names.join(", ")))
}

/// The MIDI ports the app talks to. Dropping them closes them.
#[cfg(unix)]
struct Ports {
    _to_page: midir::MidiInputConnection<()>,
}

#[cfg(unix)]
fn open_midi(
    name: &str,
    sim_slot: Arc<Mutex<Option<Arc<Sim>>>>,
) -> Result<(Ports, midir::MidiOutputConnection), String> {
    use midir::os::unix::{VirtualInput, VirtualOutput};
    use midir::{Ignore, MidiInput, MidiOutput};

    let client = format!("{name} (on screen)");
    let to_app = MidiOutput::new(&client)
        .map_err(|e| e.to_string())?
        .create_virtual("Pads")
        .map_err(|e| e.to_string())?;
    let mut input = MidiInput::new(&client).map_err(|e| e.to_string())?;
    input.ignore(Ignore::All);
    let to_page = input
        .create_virtual(
            "Pads",
            move |_, msg, _| {
                if let Some(sim) = sim_slot.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                    sim.from_app(msg);
                }
            },
            (),
        )
        .map_err(|e| e.to_string())?;
    Ok((Ports { _to_page: to_page }, to_app))
}

#[tokio::main]
async fn main() {
    let args = args().unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2);
    });
    let profile = profile(args.profile.as_deref()).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2);
    });
    let name = profile.name.clone();

    let slot: Arc<Mutex<Option<Arc<Sim>>>> = Arc::default();
    #[cfg(unix)]
    let (_ports, sim) = if args.midi {
        let (ports, out) = open_midi(&name, slot.clone()).unwrap_or_else(|e| {
            eprintln!("Couldn't open MIDI ports: {e}");
            if cfg!(target_os = "linux") {
                eprintln!("On Linux this needs the ALSA sequencer (/dev/snd/seq).");
            }
            std::process::exit(1);
        });
        let out = Mutex::new(out);
        let sim = Sim::new(profile, move |m| {
            let _ = out.lock().unwrap_or_else(|e| e.into_inner()).send(&m);
        });
        (Some(ports), sim)
    } else {
        (None, Sim::new(profile, |_| {}))
    };
    #[cfg(not(unix))]
    let sim = if args.midi {
        eprintln!(
            "The on-screen controller needs Linux or macOS: Windows doesn't let programs open their own MIDI ports. Use --no-midi to just see the page."
        );
        std::process::exit(1);
    } else {
        Sim::new(profile, |_| {})
    };
    *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(sim.clone());

    let ip = if args.lan {
        [0, 0, 0, 0]
    } else {
        [127, 0, 0, 1]
    };
    let addr = SocketAddr::from((ip, args.port));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .unwrap_or_else(|e| {
            eprintln!("Couldn't use port {}: {e}", args.port);
            std::process::exit(1);
        });
    if args.midi {
        println!("{name} (on screen) is ready. The lighting app will find it like the real one.");
    } else {
        println!("{name} (on screen), without MIDI.");
    }
    println!("Open http://127.0.0.1:{}/", args.port);
    let _ = axum::serve(listener, router(sim)).await;
}
