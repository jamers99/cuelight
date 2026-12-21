//! Finds a controller among this computer's MIDI ports, connects it, and
//! keeps its pad lights in step with the show.
//!
//! Runs on its own thread. It looks every couple of seconds, so a
//! controller can be plugged in or out at any time.

use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use engine::session::Command;
use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};

use crate::profile::{Ports, Profile};
use crate::surface::{Leds, Surface, View};

const CLIENT: &str = "Cuelight";
/// How often to look for a controller while none is plugged in.
const LOOK_EVERY: Duration = Duration::from_secs(2);
/// When this computer has no MIDI at all, look less often.
const NO_MIDI_LOOK_EVERY: Duration = Duration::from_secs(15);
/// How often to check it's still plugged in.
const CHECK_EVERY: Duration = Duration::from_secs(1);
/// Longest wait between pad light updates.
const LED_TICK: Duration = Duration::from_millis(30);

/// The app the controller drives.
pub trait Host: Send + Sync + 'static {
    /// The show as the controller sees it.
    fn view(&self) -> View;
    /// Run one command. One that doesn't apply (like a cue that was just
    /// deleted) is simply ignored.
    fn run(&self, cmd: Command);
    /// A controller was plugged in (Some) or unplugged (None).
    fn connected(&self, profile: Option<&Profile>);
    /// The app is closing.
    fn closed(&self) -> bool;
}

/// Starts looking for any of `profiles`, and stops when the host is gone
/// or closed.
pub fn spawn<H: Host>(host: &Arc<H>, profiles: Vec<Profile>) {
    let host = Arc::downgrade(host);
    let _ = std::thread::Builder::new()
        .name("controller".into())
        .spawn(move || watch(host, profiles));
}

fn alive<H: Host>(host: &Weak<H>) -> Option<Arc<H>> {
    host.upgrade().filter(|h| !h.closed())
}

fn watch<H: Host>(host: Weak<H>, profiles: Vec<Profile>) {
    let mut next_look = Instant::now();
    loop {
        if alive(&host).is_none() {
            return;
        }
        if Instant::now() >= next_look {
            match connect(&profiles) {
                Ok(Some(device)) => {
                    drive(&host, device);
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
    profile: Profile,
    port: String,
    _input: MidiInputConnection<()>,
    messages: Receiver<Vec<u8>>,
    output: MidiOutputConnection,
}

/// Picks a controller's main port out of the port names. Some controllers
/// have more than one (the APC mini mk2 has a control port and a notes
/// port), so the profile says which to prefer and which to avoid.
pub fn pick(ports: &Ports, names: &[String]) -> Option<usize> {
    let lower = |s: &str| s.to_lowercase();
    let matches = lower(&ports.matches);
    let found: Vec<(usize, String)> = names
        .iter()
        .enumerate()
        .map(|(i, n)| (i, lower(n)))
        .filter(|(_, n)| n.contains(&matches))
        .collect();
    let preferred = ports
        .prefer
        .as_deref()
        .map(lower)
        .and_then(|p| found.iter().find(|(_, n)| n.contains(&p)));
    preferred
        .or_else(|| {
            found
                .iter()
                .find(|(_, n)| !ports.avoid.iter().any(|a| n.contains(&lower(a))))
        })
        .or(found.first())
        .map(|(i, _)| *i)
}

fn input_names(input: &MidiInput) -> Vec<String> {
    input
        .ports()
        .iter()
        .map(|p| input.port_name(p).unwrap_or_default())
        .collect()
}

/// Ok(None) when no known controller is plugged in; Err when this
/// computer has no MIDI.
fn connect(profiles: &[Profile]) -> Result<Option<Device>, String> {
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
    let Some((profile, i, o)) = profiles
        .iter()
        .find_map(|p| Some((p, pick(&p.ports, &in_names)?, pick(&p.ports, &out_names)?)))
    else {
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
        profile: profile.clone(),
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

fn drive<H: Host>(weak: &Weak<H>, mut device: Device) {
    let Some(host) = alive(weak) else { return };
    eprintln!(
        "Controller connected: {} ({})",
        device.profile.name, device.port
    );
    host.connected(Some(&device.profile));
    drop(host);

    let mut surface = Surface::new(device.profile.clone());
    let mut shown: Option<Leds> = None;
    let mut checked = Instant::now();
    let unplugged = loop {
        let Some(host) = alive(weak) else { break false };

        // Pads, buttons and faders.
        let mut msgs = Vec::new();
        match device.messages.recv_timeout(LED_TICK) {
            Ok(m) => msgs.push(m),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break true,
        }
        msgs.extend(device.messages.try_iter());
        for msg in msgs {
            for cmd in surface.handle(&msg, &host.view()) {
                host.run(cmd);
            }
        }

        // Pad lights.
        let leds = surface.leds(&host.view());
        if leds
            .messages(shown.as_ref())
            .iter()
            .any(|m| device.output.send(m).is_err())
        {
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
        if let Some(shown) = &shown {
            for m in shown.off().messages(Some(shown)) {
                let _ = device.output.send(&m);
            }
        }
    } else {
        eprintln!("Controller unplugged: {}", device.profile.name);
    }
    if let Some(host) = weak.upgrade() {
        host.connected(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn picks_the_control_port() {
        let apc = Profile::bundled().remove(0).ports;
        // Linux (ALSA) names.
        let linux = names(&[
            "Midi Through:Midi Through Port-0 14:0",
            "APC mini mk2:APC mini mk2 APC mini mk2 Notes 24:1",
            "APC mini mk2:APC mini mk2 APC mini mk2 Contr 24:0",
        ]);
        assert_eq!(pick(&apc, &linux), Some(2));
        // Windows names.
        let windows = names(&["MIDIIN2 (APC mini mk2)", "APC mini mk2"]);
        assert_eq!(pick(&apc, &windows), Some(1));
        // The on-screen controller.
        let sim = names(&["Midi Through", "APC mini mk2 (on screen):Pads 129:0"]);
        assert_eq!(pick(&apc, &sim), Some(1));
        // The older APC mini uses different notes, so it's left alone.
        assert_eq!(pick(&apc, &names(&["Keyboard", "APC MINI"])), None);
        assert_eq!(pick(&apc, &names(&["Keyboard", "APC MINI mk2"])), Some(1));
        assert_eq!(pick(&apc, &names(&["Keyboard"])), None);
        assert_eq!(pick(&apc, &[]), None);
    }
}
