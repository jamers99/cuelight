//! Finds an APC mini mk2 plugged into this computer, connects it, and keeps
//! its pad lights in step with the show. What each control does is in
//! [`crate::apc`].
//!
//! Runs on its own thread. It looks for the controller every couple of
//! seconds, so it can be plugged in or out at any time.

use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};

use crate::apc::{parse, Apc, Leds, View};
use crate::App;

const CLIENT: &str = "Lights";
/// How often to look for the controller while it isn't plugged in.
const LOOK_EVERY: Duration = Duration::from_secs(2);
/// When this computer has no MIDI at all, look less often.
const NO_MIDI_LOOK_EVERY: Duration = Duration::from_secs(15);
/// How often to check it's still plugged in.
const CHECK_EVERY: Duration = Duration::from_secs(1);
/// Longest wait between pad light updates.
const LED_TICK: Duration = Duration::from_millis(30);

pub(crate) fn spawn(app: &Arc<App>) {
    let app = Arc::downgrade(app);
    let _ = std::thread::Builder::new()
        .name("controller".into())
        .spawn(move || watch(app));
}

fn alive(app: &Weak<App>) -> Option<Arc<App>> {
    app.upgrade().filter(|a| !a.closed.load(Ordering::Relaxed))
}

fn watch(app: Weak<App>) {
    let mut next_look = Instant::now();
    loop {
        if alive(&app).is_none() {
            return;
        }
        if Instant::now() >= next_look {
            match connect() {
                Ok(Some(device)) => {
                    drive(&app, device);
                    next_look = Instant::now() + LOOK_EVERY;
                }
                Ok(None) => next_look = Instant::now() + LOOK_EVERY,
                Err(_) => next_look = Instant::now() + NO_MIDI_LOOK_EVERY,
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

struct Device {
    name: String,
    port: String,
    _input: MidiInputConnection<()>,
    messages: Receiver<Vec<u8>>,
    output: MidiOutputConnection,
}

/// Pick the controller's main port out of the port names. The mk2 has two:
/// its control port (pads, faders, lights) and a notes port we don't use.
pub(crate) fn pick(names: &[String]) -> Option<usize> {
    let apc: Vec<(usize, String)> = names
        .iter()
        .enumerate()
        .map(|(i, n)| (i, n.to_lowercase()))
        .filter(|(_, n)| n.contains("apc mini mk2"))
        .collect();
    apc.iter()
        .find(|(_, n)| n.contains("contr"))
        .or_else(|| {
            apc.iter().find(|(_, n)| {
                !n.contains("notes") && !n.contains("midiin2") && !n.contains("midiout2")
            })
        })
        .or(apc.first())
        .map(|(i, _)| *i)
}

fn input_names(input: &MidiInput) -> Vec<String> {
    input
        .ports()
        .iter()
        .map(|p| input.port_name(p).unwrap_or_default())
        .collect()
}

/// Ok(None) when the controller isn't plugged in; Err when this computer
/// has no MIDI.
fn connect() -> Result<Option<Device>, String> {
    // Without the sequencer ALSA prints an error on every try.
    if cfg!(target_os = "linux") && !std::path::Path::new("/dev/snd/seq").exists() {
        return Err("no MIDI on this computer".into());
    }
    let mut input = MidiInput::new(CLIENT).map_err(|e| e.to_string())?;
    input.ignore(Ignore::All);
    let output = MidiOutput::new(CLIENT).map_err(|e| e.to_string())?;

    let in_ports = input.ports();
    let in_names = input_names(&input);
    let out_ports = output.ports();
    let out_names: Vec<String> = out_ports
        .iter()
        .map(|p| output.port_name(p).unwrap_or_default())
        .collect();
    let (Some(i), Some(o)) = (pick(&in_names), pick(&out_names)) else {
        return Ok(None);
    };
    let port = in_names[i].clone();
    let (tx, messages) = channel();
    let input = input
        .connect(
            &in_ports[i],
            "lights-in",
            move |_, msg, _| {
                let _ = tx.send(msg.to_vec());
            },
            (),
        )
        .map_err(|e| e.to_string())?;
    let output = output
        .connect(&out_ports[o], "lights-out")
        .map_err(|e| e.to_string())?;
    Ok(Some(Device {
        name: "APC mini mk2".into(),
        port,
        _input: input,
        messages,
        output,
    }))
}

fn still_plugged_in(port: &str) -> bool {
    match MidiInput::new(CLIENT) {
        Ok(input) => input_names(&input).iter().any(|n| n == port),
        // Can't tell; keep going.
        Err(_) => true,
    }
}

fn set_status(app: &App, name: Option<String>) {
    *app.controller.lock().unwrap_or_else(|e| e.into_inner()) = name;
    app.bump();
}

fn view(app: &App) -> View {
    let inner = app.lock();
    View::read(&inner.session, app.now())
}

fn drive(weak: &Weak<App>, mut device: Device) {
    let Some(app) = alive(weak) else { return };
    eprintln!("Controller connected: {} ({})", device.name, device.port);
    set_status(&app, Some(device.name.clone()));
    drop(app);

    let mut apc = Apc::new();
    let mut shown: Option<Leds> = None;
    let mut checked = Instant::now();
    let unplugged = loop {
        let Some(app) = alive(weak) else { break false };

        // Pads, buttons and faders.
        let mut msgs = Vec::new();
        match device.messages.recv_timeout(LED_TICK) {
            Ok(m) => msgs.push(m),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break true,
        }
        msgs.extend(device.messages.try_iter());
        for msg in msgs {
            if let Some(input) = parse(&msg) {
                let v = view(&app);
                for cmd in apc.handle(input, &v) {
                    // A press that doesn't apply (like a cue that was just
                    // deleted) is simply ignored.
                    let _ = app.apply(cmd);
                }
            }
        }

        // Pad lights.
        let leds = apc.leds(&view(&app));
        let mut failed = false;
        for m in leds.messages(shown.as_ref()) {
            if device.output.send(&m).is_err() {
                failed = true;
                break;
            }
        }
        if failed {
            break true;
        }
        shown = Some(leds);

        if checked.elapsed() >= CHECK_EVERY {
            checked = Instant::now();
            if !still_plugged_in(&device.port) {
                break true;
            }
        }
    };
    if !unplugged {
        // The app is closing: leave the pads dark.
        for m in Leds::off().messages(shown.as_ref()) {
            let _ = device.output.send(&m);
        }
    } else {
        eprintln!("Controller unplugged: {}", device.name);
    }
    if let Some(app) = weak.upgrade() {
        set_status(&app, None);
    }
}

#[cfg(test)]
mod tests {
    use super::pick;

    fn names(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn picks_the_control_port() {
        // Linux (ALSA) names.
        let linux = names(&[
            "Midi Through:Midi Through Port-0 14:0",
            "APC mini mk2:APC mini mk2 APC mini mk2 Notes 24:1",
            "APC mini mk2:APC mini mk2 APC mini mk2 Contr 24:0",
        ]);
        assert_eq!(pick(&linux), Some(2));
        // Windows names.
        let windows = names(&["MIDIIN2 (APC mini mk2)", "APC mini mk2"]);
        assert_eq!(pick(&windows), Some(1));
        // The older APC mini uses different notes, so it's left alone.
        assert_eq!(pick(&names(&["Keyboard", "APC MINI"])), None);
        assert_eq!(pick(&names(&["Keyboard", "APC MINI mk2"])), Some(1));
        assert_eq!(pick(&names(&["Keyboard"])), None);
        assert_eq!(pick(&[]), None);
    }
}
