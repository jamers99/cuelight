//! `dmx-test`: turn one channel up through the ENTTEC to prove the hardware works.
//!
//! Examples:
//!   dmx-test                     # channel 1 to full for 5 seconds, then back to 0
//!   dmx-test --list              # show the ENTTEC boxes Linux can see
//!   dmx-test --channel 51 --level 128 --seconds 10
//!   dmx-test --port /dev/serial/by-id/usb-ENTTEC_DMX_USB_PRO_...-if00-port0

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use dmx_output::enttec::write_frame;
use dmx_output::port::BY_ID_DIR;
use dmx_output::{OpenError, UNIVERSE_SIZE, enttec_plugged_in, find_enttec, open_enttec};

const HELP: &str = "\
dmx-test: turn one DMX channel up through the ENTTEC DMX USB Pro.

Usage: dmx-test [options]

Options:
  --list             Show the ENTTEC boxes Linux can see, then exit
  --port PATH        Use this port (default: first ENTTEC in /dev/serial/by-id)
  --channel N        DMX channel to turn up, 1 to 512 (default 1)
  --level V          Level, 0 to 255 (default 255)
  --seconds S        How long to hold it (default 5)
  --keep             Leave the channel up when done (the box holds the last values)
  -h, --help         Show this help

Close QLC+ first: it holds the box and unhooks Linux's driver while it's open.";

#[derive(Debug)]
struct Args {
    list: bool,
    port: Option<PathBuf>,
    channel: usize,
    level: u8,
    seconds: f64,
    keep: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        list: false,
        port: None,
        channel: 1,
        level: 255,
        seconds: 5.0,
        keep: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().ok_or(format!("{name} needs a value"));
        match a.as_str() {
            "--list" => args.list = true,
            "--keep" => args.keep = true,
            "--port" => args.port = Some(PathBuf::from(value("--port")?)),
            "--channel" => {
                let v = value("--channel")?;
                args.channel = v
                    .parse()
                    .ok()
                    .filter(|c| (1..=UNIVERSE_SIZE).contains(c))
                    .ok_or(format!("--channel must be 1 to 512, got {v}"))?;
            }
            "--level" => {
                let v = value("--level")?;
                args.level = v
                    .parse()
                    .map_err(|_| format!("--level must be 0 to 255, got {v}"))?;
            }
            "--seconds" => {
                let v = value("--seconds")?;
                args.seconds = v
                    .parse()
                    .ok()
                    .filter(|s: &f64| *s > 0.0 && s.is_finite())
                    .ok_or(format!("--seconds must be a positive number, got {v}"))?;
            }
            "-h" | "--help" => {
                println!("{HELP}");
                std::process::exit(0);
            }
            other => return Err(format!("Unknown option {other}. Try --help.")),
        }
    }
    Ok(args)
}

fn exit_code(e: &OpenError) -> u8 {
    match e {
        OpenError::Missing { .. } => 2,
        OpenError::Busy { .. } | OpenError::Taken => 3,
        OpenError::Permission { .. } => 4,
        OpenError::Other { .. } => 1,
    }
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(64);
        }
    };

    if args.list {
        let found = find_enttec();
        if found.is_empty() {
            if enttec_plugged_in() {
                println!("{}", OpenError::Taken);
                return ExitCode::from(3);
            }
            println!("No ENTTEC found in {BY_ID_DIR}.");
            return ExitCode::from(2);
        }
        for p in found {
            println!("{}", p.display());
        }
        return ExitCode::SUCCESS;
    }

    let (path, mut port) = match open_enttec(args.port.as_deref()) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("✗ {e}");
            return ExitCode::from(exit_code(&e));
        }
    };
    println!("✓ Opened {}", path.display());

    let mut universe = [0u8; UNIVERSE_SIZE];
    universe[args.channel - 1] = args.level;
    println!(
        "  Channel {} at {} ({}%) for {} s. Watch the light on that address.",
        args.channel,
        args.level,
        (args.level as u32 * 100 + 127) / 255,
        args.seconds
    );

    let period = Duration::from_millis(25); // 40 frames a second
    let end = Instant::now() + Duration::from_secs_f64(args.seconds);
    let mut frames = 0u64;
    let mut next = Instant::now();
    while Instant::now() < end {
        if let Err(e) = write_frame(&mut port, &universe) {
            eprintln!("✗ Lost the box after {frames} frames: {e}. Was it unplugged?");
            return ExitCode::from(5);
        }
        frames += 1;
        next += period;
        if let Some(wait) = next.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
    }

    if !args.keep {
        universe = [0; UNIVERSE_SIZE];
        for _ in 0..3 {
            let _ = write_frame(&mut port, &universe);
            std::thread::sleep(period);
        }
        println!("✓ Sent {frames} frames, then set everything back to 0.");
    } else {
        println!("✓ Sent {frames} frames. Left the channel up (--keep).");
    }
    println!("  If the light changed, the hardware works and the rest is ordinary app work.");
    ExitCode::SUCCESS
}
