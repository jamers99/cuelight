//! Runs a controller from its profile: presses become show commands, and
//! the show lights the pads.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use engine::session::{Command, Session};

use crate::profile::{parse_color, Action, Profile};

/// How close a fader has to come to the level it controls before it takes
/// over, so touching one never makes a light jump.
const PICKUP_NEAR: f32 = 0.03;
/// When something else moves the level this far, the fader lets go.
const PICKUP_LOST: f32 = 0.02;

/// What a controller needs to know about the show.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    /// Every light in order, with how bright it is now.
    pub lights: Vec<(String, f32)>,
    pub cues: usize,
    pub current: Option<usize>,
    pub next: Option<usize>,
    pub master: f32,
    pub blackout: bool,
    /// Live changes on top of the cue.
    pub live: bool,
}

impl View {
    pub fn read(session: &Session, now: f64) -> View {
        let look = session.look(now);
        View {
            lights: session
                .show
                .lights
                .iter()
                .map(|l| {
                    let level = look.get(&l.id).map(|l| l.intensity).unwrap_or(0.0);
                    (l.id.clone(), level)
                })
                .collect(),
            cues: session.show.cues.len(),
            current: session.current(),
            next: session.next(),
            master: session.master(),
            blackout: session.blackout(),
            live: session.has_live(),
        }
    }
}

/// A fader that only takes over once it reaches the level it controls.
#[derive(Debug, Clone, Copy, Default)]
struct Pickup {
    last: Option<f32>,
    sent: Option<f32>,
    active: bool,
}

impl Pickup {
    fn feed(&mut self, pos: f32, current: f32) -> Option<f32> {
        if let Some(sent) = self.sent {
            if (sent - current).abs() > PICKUP_LOST {
                self.active = false;
                self.sent = None;
            }
        }
        if !self.active {
            let near = (pos - current).abs() <= PICKUP_NEAR;
            let crossed = self
                .last
                .is_some_and(|p| (p - current) * (pos - current) <= 0.0);
            self.active = near || crossed;
        }
        self.last = Some(pos);
        if self.active {
            self.sent = Some(pos);
            Some(pos)
        } else {
            None
        }
    }
}

/// The pad lights: note to (MIDI channel, velocity).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Leds(pub BTreeMap<u8, (u8, u8)>);

impl Leds {
    /// The MIDI messages that light the pads, leaving out any that are
    /// already lit that way.
    pub fn messages(&self, before: Option<&Leds>) -> Vec<[u8; 3]> {
        self.0
            .iter()
            .filter(|(note, led)| before.and_then(|b| b.0.get(note)) != Some(led))
            .map(|(note, (ch, vel))| [0x90 | (ch & 0x0F), *note, vel & 0x7F])
            .collect()
    }

    /// The same pads, all dark.
    pub fn off(&self) -> Leds {
        Leds(self.0.keys().map(|n| (*n, (0, 0))).collect())
    }
}

/// One plugged-in controller.
#[derive(Debug)]
pub struct Surface {
    profile: Profile,
    notes: HashMap<u8, Action>,
    faders: HashMap<u8, Action>,
    pickups: HashMap<u8, Pickup>,
    selected: BTreeSet<String>,
    page: usize,
    shift: bool,
}

impl Surface {
    pub fn new(profile: Profile) -> Surface {
        let mut notes = HashMap::new();
        let mut faders = HashMap::new();
        for c in &profile.controls {
            let Some(action) = c.action.clone() else {
                continue;
            };
            if let Some(n) = c.note {
                notes.insert(n, action);
            } else if let Some(cc) = c.cc {
                faders.insert(cc, action);
            }
        }
        Surface {
            profile,
            notes,
            faders,
            pickups: HashMap::new(),
            selected: BTreeSet::new(),
            page: 0,
            shift: false,
        }
    }

    pub fn profile(&self) -> &Profile {
        &self.profile
    }

    fn last_page(&self, view: &View) -> usize {
        match self.profile.cues_per_page() {
            0 => 0,
            per => view.cues.saturating_sub(1) / per,
        }
    }

    fn light(view: &View, n: usize) -> Option<&(String, f32)> {
        view.lights.get(n.checked_sub(1)?)
    }

    /// The show commands for one MIDI message from the controller.
    pub fn handle(&mut self, msg: &[u8], view: &View) -> Vec<Command> {
        self.selected
            .retain(|id| view.lights.iter().any(|(l, _)| l == id));
        self.page = self.page.min(self.last_page(view));
        let Some((&status, rest)) = msg.split_first() else {
            return vec![];
        };
        match (status & 0xF0, rest) {
            (0x90, [note, velocity]) if *velocity > 0 => self.press(*note, view),
            (0x90, [note, _]) | (0x80, [note, _]) => {
                if self.notes.get(note) == Some(&Action::Shift) {
                    self.shift = false;
                }
                vec![]
            }
            (0xB0, [cc, value]) => self.fader(*cc, *value as f32 / 127.0, view),
            _ => vec![],
        }
    }

    fn press(&mut self, note: u8, view: &View) -> Vec<Command> {
        let Some(action) = self.notes.get(&note).cloned() else {
            return vec![];
        };
        match action {
            Action::Go => vec![Command::Go],
            Action::Back => vec![Command::Back],
            Action::ClearLive => vec![Command::ClearLive { lights: None }],
            Action::Blackout => vec![Command::SetBlackout { on: !view.blackout }],
            Action::Shift => {
                self.shift = true;
                vec![]
            }
            Action::PreviousPage => {
                self.page = self.page.saturating_sub(1);
                vec![]
            }
            Action::NextPage => {
                self.page = (self.page + 1).min(self.last_page(view));
                vec![]
            }
            Action::Cue(n) => {
                let index = self.page * self.profile.cues_per_page() + n - 1;
                if index < view.cues {
                    vec![Command::GotoCue { index, fade: None }]
                } else {
                    vec![]
                }
            }
            // Like clicking lights on the stage: a press picks only this
            // light (or unpicks it if it's the only one), and Shift adds or
            // removes it.
            Action::PickLight(n) => {
                if let Some((id, _)) = Self::light(view, n) {
                    if self.shift {
                        if !self.selected.remove(id) {
                            self.selected.insert(id.clone());
                        }
                    } else if self.selected.len() == 1 && self.selected.contains(id) {
                        self.selected.clear();
                    } else {
                        self.selected.clear();
                        self.selected.insert(id.clone());
                    }
                }
                vec![]
            }
            Action::Color(text) => self.color(&text, view),
            Action::Master | Action::LightLevel(_) => vec![],
        }
    }

    fn fader(&mut self, cc: u8, pos: f32, view: &View) -> Vec<Command> {
        let Some(action) = self.faders.get(&cc).cloned() else {
            return vec![];
        };
        let pickup = self.pickups.entry(cc).or_default();
        match action {
            Action::Master => pickup
                .feed(pos, view.master)
                .map(|v| vec![Command::SetMaster { value: v }])
                .unwrap_or_default(),
            Action::LightLevel(n) => {
                let Some((id, level)) = Self::light(view, n) else {
                    return vec![];
                };
                pickup
                    .feed(pos, *level)
                    .map(|v| {
                        vec![Command::SetLive {
                            lights: vec![id.clone()],
                            intensity: Some(v),
                            color: None,
                        }]
                    })
                    .unwrap_or_default()
            }
            _ => vec![],
        }
    }

    fn color(&self, text: &str, view: &View) -> Vec<Command> {
        let Some(color) = parse_color(text) else {
            return vec![];
        };
        if self.selected.is_empty() {
            return vec![];
        }
        let mut cmds = vec![Command::SetLive {
            lights: self.selected.iter().cloned().collect(),
            intensity: None,
            color: Some(color),
        }];
        // A dark light can't show its new color, so bring it up.
        let dark: Vec<String> = view
            .lights
            .iter()
            .filter(|(id, level)| self.selected.contains(id) && *level < 0.01)
            .map(|(id, _)| id.clone())
            .collect();
        if !dark.is_empty() {
            cmds.push(Command::SetLive {
                lights: dark,
                intensity: Some(1.0),
                color: None,
            });
        }
        cmds
    }

    /// The state of a control, to look up in the profile's `feedback`.
    fn state(&self, action: &Action, view: &View, page: usize) -> Option<&'static str> {
        match action {
            Action::Go | Action::Back => Some("on"),
            Action::ClearLive => Some(if view.live { "active" } else { "idle" }),
            Action::Blackout => Some(if view.blackout { "active" } else { "idle" }),
            Action::Shift => self.shift.then_some("on"),
            Action::PreviousPage => (page > 0).then_some("on"),
            Action::NextPage => (page < self.last_page(view)).then_some("on"),
            Action::Cue(n) => {
                let index = page * self.profile.cues_per_page() + n - 1;
                Some(if index >= view.cues {
                    "empty"
                } else if view.current == Some(index) {
                    "live"
                } else if view.next == Some(index) {
                    "next"
                } else {
                    "cue"
                })
            }
            Action::Color(_) => Some(if self.selected.is_empty() {
                "idle"
            } else {
                "ready"
            }),
            Action::PickLight(n) => Self::light(view, *n)
                .filter(|(id, _)| self.selected.contains(id))
                .map(|_| "on"),
            Action::Master | Action::LightLevel(_) => None,
        }
    }

    /// How every pad and button should be lit for this view of the show.
    pub fn leds(&self, view: &View) -> Leds {
        let page = self.page.min(self.last_page(view));
        let mut leds = Leds::default();
        for c in &self.profile.controls {
            let Some(note) = c.note else { continue };
            let led = c
                .action
                .as_ref()
                .and_then(|a| {
                    let state = self.state(a, view, page)?;
                    self.profile.feedback.get(a.key())?.get(state)
                })
                .map(|(ch, vel)| (*ch, vel.or(c.pad_color).unwrap_or(0)))
                .unwrap_or((0, 0));
            leds.0.insert(note, led);
        }
        leds
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::fixture::Library;
    use engine::show::{Rgb, Show};

    // APC mini mk2 notes, from its profile.
    const GO: u8 = 6; // bottom row, 7th pad
    const BACK: u8 = 0;
    const CLEAR_LIVE: u8 = 2;
    const BLACKOUT: u8 = 4;
    const TRACK: u8 = 0x64;
    const NEXT_PAGE: u8 = 0x71;
    const SHIFT: u8 = 0x7A;
    const MASTER: u8 = 0x38;

    /// The note of the pad at column, row (row 0 at the top).
    fn pad(col: u8, row: u8) -> u8 {
        (7 - row) * 8 + col
    }

    fn apc() -> Surface {
        Surface::new(Profile::bundled().remove(0))
    }

    fn session() -> Session {
        let mut s = Session::new(Show::church_rig("Test"), Library::full());
        for name in ["One", "Two"] {
            s.apply(
                Command::SetLive {
                    lights: vec![s.show.lights[0].id.clone()],
                    intensity: Some(0.5),
                    color: None,
                },
                0.0,
            )
            .unwrap();
            s.apply(
                Command::RecordCue {
                    name: Some(name.into()),
                },
                0.0,
            )
            .unwrap();
        }
        s
    }

    fn send(apc: &mut Surface, s: &mut Session, msg: &[u8], now: f64) {
        let view = View::read(s, now);
        for cmd in apc.handle(msg, &view) {
            s.apply(cmd, now).unwrap();
        }
    }

    fn press(apc: &mut Surface, s: &mut Session, note: u8, now: f64) {
        send(apc, s, &[0x90, note, 127], now);
    }

    fn fader(apc: &mut Surface, s: &mut Session, cc: u8, value: f32) {
        send(apc, s, &[0xB0, cc, (value * 127.0).round() as u8], 0.0);
    }

    #[test]
    fn go_back_and_cue_pads() {
        let mut s = session();
        let mut apc = apc();
        s.reset_to_top(0.0);
        press(&mut apc, &mut s, GO, 1.0);
        assert_eq!(s.current(), Some(0));
        press(&mut apc, &mut s, pad(1, 0), 2.0);
        assert_eq!(s.current(), Some(1));
        // A pad with no cue does nothing.
        press(&mut apc, &mut s, pad(3, 3), 3.0);
        assert_eq!(s.current(), Some(1));
        press(&mut apc, &mut s, BACK, 4.0);
        assert_eq!(s.current(), Some(0));
        // Note off, unknown notes and junk do nothing.
        assert!(apc.handle(&[0x80, GO, 0], &View::read(&s, 5.0)).is_empty());
        assert!(apc
            .handle(&[0x90, 99, 127], &View::read(&s, 5.0))
            .is_empty());
        assert!(apc.handle(&[0xF0], &View::read(&s, 5.0)).is_empty());
        assert!(apc.handle(&[], &View::read(&s, 5.0)).is_empty());
    }

    #[test]
    fn blackout_toggles_and_blinks() {
        let mut s = session();
        let mut apc = apc();
        press(&mut apc, &mut s, BLACKOUT, 0.0);
        assert!(s.blackout());
        assert_eq!(apc.leds(&View::read(&s, 0.0)).0[&BLACKOUT], (14, 5));
        press(&mut apc, &mut s, BLACKOUT, 0.1);
        assert!(!s.blackout());
        assert_eq!(apc.leds(&View::read(&s, 0.1)).0[&BLACKOUT], (2, 5));
    }

    #[test]
    fn faders_pick_up_before_they_move_anything() {
        let mut s = session();
        let mut apc = apc();
        s.apply(Command::SetMaster { value: 0.8 }, 0.0).unwrap();
        fader(&mut apc, &mut s, MASTER, 0.1);
        assert_eq!(s.master(), 0.8);
        fader(&mut apc, &mut s, MASTER, 0.5);
        assert_eq!(s.master(), 0.8);
        // Passing 0.8 picks it up.
        fader(&mut apc, &mut s, MASTER, 0.9);
        assert!((s.master() - 0.9).abs() < 0.01);
        fader(&mut apc, &mut s, MASTER, 0.6);
        assert!((s.master() - 0.6).abs() < 0.01);
        // The screen moves master: the fader has to pick it up again.
        s.apply(Command::SetMaster { value: 1.0 }, 0.0).unwrap();
        fader(&mut apc, &mut s, MASTER, 0.55);
        assert_eq!(s.master(), 1.0);
    }

    #[test]
    fn light_faders_set_live_levels() {
        let mut s = session();
        let mut apc = apc();
        let id = s.show.lights[2].id.clone();
        fader(&mut apc, &mut s, 0x32, 0.0);
        fader(&mut apc, &mut s, 0x32, 0.75);
        assert!((s.look(0.0)[&id].intensity - 0.75).abs() < 0.01);
        assert!(s.has_live());
        // A fader past the last light does nothing.
        let view = View {
            lights: vec![],
            ..View::read(&s, 0.0)
        };
        assert!(apc.handle(&[0xB0, 0x37, 0], &view).is_empty());
    }

    #[test]
    fn color_pads_color_the_picked_lights() {
        let mut s = session();
        let mut apc = apc();
        let a = s.show.lights[1].id.clone();
        let b = s.show.lights[3].id.clone();
        // Nothing picked: no change.
        press(&mut apc, &mut s, pad(0, 6), 0.0);
        assert!(!s.has_live());
        // A press picks only that light, like a click on the stage.
        press(&mut apc, &mut s, TRACK, 0.0);
        press(&mut apc, &mut s, TRACK + 1, 0.0);
        let leds = apc.leds(&View::read(&s, 0.0));
        let track: Vec<u8> = (0..4).map(|i| leds.0[&(TRACK + i)].1).collect();
        assert_eq!(track, [0, 1, 0, 0]);
        // Shift adds one, like Shift-click.
        press(&mut apc, &mut s, SHIFT, 0.0);
        press(&mut apc, &mut s, TRACK + 3, 0.0);
        send(&mut apc, &mut s, &[0x80, SHIFT, 0], 0.0);
        let leds = apc.leds(&View::read(&s, 0.0));
        let track: Vec<u8> = (0..4).map(|i| leds.0[&(TRACK + i)].1).collect();
        assert_eq!(track, [0, 1, 0, 1]);
        // The color pads light up full once something is picked.
        assert_eq!(leds.0[&pad(5, 6)], (6, 45));
        press(&mut apc, &mut s, pad(5, 6), 0.0);
        let look = s.look(0.0);
        assert_eq!(look[&a].color, Rgb::new(0, 40, 255));
        assert_eq!(look[&b].color, Rgb::new(0, 40, 255));
        // They were dark, so they came up.
        assert_eq!(look[&a].intensity, 1.0);
        // Shift and a picked light drops just that one.
        press(&mut apc, &mut s, SHIFT, 0.0);
        press(&mut apc, &mut s, TRACK + 1, 0.0);
        send(&mut apc, &mut s, &[0x80, SHIFT, 0], 0.0);
        let leds = apc.leds(&View::read(&s, 0.0));
        assert_eq!(leds.0[&(TRACK + 1)], (0, 0));
        assert_eq!(leds.0[&(TRACK + 3)], (0, 1));
        // Pressing the only picked light again unpicks it.
        press(&mut apc, &mut s, TRACK + 3, 0.0);
        let leds = apc.leds(&View::read(&s, 0.0));
        assert!((0..8).all(|i| leds.0[&(TRACK + i)] == (0, 0)));
        assert_eq!(leds.0[&pad(5, 6)], (1, 45));
        // Clear live drops the colors.
        press(&mut apc, &mut s, CLEAR_LIVE, 0.0);
        assert!(!s.has_live());
    }

    #[test]
    fn cue_pads_light_up_and_page() {
        let mut s = session();
        let mut apc = apc();
        s.apply(
            Command::GotoCue {
                index: 0,
                fade: Some(0.0),
            },
            0.0,
        )
        .unwrap();
        let leds = apc.leds(&View::read(&s, 0.0));
        assert_eq!(leds.0[&pad(0, 0)], (6, 21));
        assert_eq!(leds.0[&pad(1, 0)], (6, 3));
        assert_eq!(leds.0[&pad(2, 0)], (0, 0));
        assert_eq!(leds.0[&NEXT_PAGE], (0, 0));

        // 50 cues: a second page.
        let view = View {
            cues: 50,
            ..View::read(&s, 0.0)
        };
        assert_eq!(apc.leds(&view).0[&NEXT_PAGE], (0, 1));
        apc.handle(&[0x90, NEXT_PAGE, 127], &view);
        assert_eq!(
            apc.handle(&[0x90, pad(1, 0), 127], &view),
            vec![Command::GotoCue {
                index: 49,
                fade: None
            }]
        );
        assert!(apc.handle(&[0x90, pad(2, 0), 127], &view).is_empty());
        let leds = apc.leds(&view);
        assert_eq!(leds.0[&(NEXT_PAGE - 1)], (0, 1));
        assert_eq!(leds.0[&NEXT_PAGE], (0, 0));
        assert_eq!(leds.0[&pad(2, 0)], (0, 0));
    }

    #[test]
    fn only_changed_lights_are_sent() {
        let s = session();
        let apc = apc();
        let first = apc.leds(&View::read(&s, 0.0));
        // Everything the first time: 64 pads, 16 buttons and shift.
        assert_eq!(first.messages(None).len(), 81);
        assert!(first.messages(Some(&first)).is_empty());
        let mut changed = first.clone();
        changed.0.insert(BLACKOUT, (14, 5));
        assert_eq!(
            changed.messages(Some(&first)),
            vec![[0x90 | 14, BLACKOUT, 5]]
        );
        // Turning off sends velocity 0 everywhere.
        assert!(first.off().messages(None).iter().all(|m| m[2] == 0));
        assert_eq!(first.off().0.len(), 81);
    }
}
