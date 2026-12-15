//! The Akai APC mini mk2: what each pad, button and fader does, and what its
//! lights show. No MIDI ports here, only messages in and out, so it can all
//! be tested without the controller.
//!
//! Layout (rows counted from the top of the 8 by 8 grid):
//!
//! - Rows 1 to 6: cues 1 to 48. Press one to fade to it. The live cue is
//!   green, the next cue is bright white, other cues are dim white.
//! - Row 7: colors for the selected lights.
//! - Row 8: Back, Back, Clear live, -, Blackout, GO, GO, GO.
//! - Buttons under the faders: pick lights 1 to 8 for the color pads.
//!   Shift and any of them clears the pick.
//! - Faders 1 to 8: brightness of lights 1 to 8. Fader 9: master.
//! - Right-hand buttons 1 and 2: the previous and next 48 cues.
//!
//! Faders only take over once they reach the value they control ("pickup"),
//! so touching one never makes a light jump.
//!
//! Message numbers come from Akai's APC mini mk2 protocol notes.

use std::collections::BTreeSet;

use engine::session::{Command, Session};
use engine::show::Rgb;

pub const PAD_COUNT: u8 = 64;
pub const TRACK_FIRST: u8 = 0x64;
pub const SCENE_FIRST: u8 = 0x70;
pub const SHIFT: u8 = 0x7A;
pub const FADER_FIRST: u8 = 0x30;
pub const MASTER_FADER: u8 = 0x38;

pub const CUE_ROWS: usize = 6;
pub const CUES_PER_PAGE: usize = CUE_ROWS * 8;
const COLOR_ROW: usize = 6;
const CONTROL_ROW: usize = 7;

/// How close a fader must come to a value before it takes over.
const PICKUP_NEAR: f32 = 0.03;
/// When the value moves this far from what the fader set, someone else
/// changed it and the fader must pick it up again.
const PICKUP_LOST: f32 = 0.02;

/// Pad colors, as numbers in the controller's own palette.
mod palette {
    pub const OFF: u8 = 0;
    pub const WHITE: u8 = 3;
    pub const RED: u8 = 5;
    pub const ORANGE: u8 = 9;
    pub const YELLOW: u8 = 13;
    pub const GREEN: u8 = 21;
    pub const CYAN: u8 = 33;
    pub const BLUE: u8 = 45;
    pub const MAGENTA: u8 = 53;
}

/// Pad brightness and blinking, sent as the MIDI channel.
mod look {
    pub const DIM: u8 = 1;
    pub const HALF: u8 = 2;
    pub const FULL: u8 = 6;
    pub const PULSE: u8 = 9;
    pub const BLINK: u8 = 14;
}

/// The colors on row 7, left to right: (pad color, light color).
pub const COLORS: [(u8, Rgb); 8] = [
    (palette::RED, Rgb { r: 255, g: 0, b: 0 }),
    (
        palette::ORANGE,
        Rgb {
            r: 255,
            g: 96,
            b: 0,
        },
    ),
    (
        palette::YELLOW,
        Rgb {
            r: 255,
            g: 200,
            b: 0,
        },
    ),
    (palette::GREEN, Rgb { r: 0, g: 255, b: 0 }),
    (
        palette::CYAN,
        Rgb {
            r: 0,
            g: 220,
            b: 255,
        },
    ),
    (
        palette::BLUE,
        Rgb {
            r: 0,
            g: 40,
            b: 255,
        },
    ),
    (
        palette::MAGENTA,
        Rgb {
            r: 200,
            g: 0,
            b: 255,
        },
    ),
    (palette::WHITE, Rgb::WHITE),
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Input {
    /// A pad pressed, by row (0 at the top) and column.
    Pad {
        row: usize,
        col: usize,
    },
    /// One of the 8 buttons under the faders.
    Track(usize),
    /// One of the 8 buttons on the right.
    Scene(usize),
    Shift(bool),
    /// Fader 0 to 8 (8 is master), from 0 to 1.
    Fader {
        index: usize,
        value: f32,
    },
}

/// Read one MIDI message from the controller. Button releases are dropped,
/// apart from Shift.
pub fn parse(msg: &[u8]) -> Option<Input> {
    let (&status, rest) = msg.split_first()?;
    let kind = status & 0xF0;
    match (kind, rest) {
        (0x90, [note, velocity]) if *velocity > 0 => press(*note),
        (0x90, [note, _]) | (0x80, [note, _]) => (*note == SHIFT).then_some(Input::Shift(false)),
        (0xB0, [cc, value]) if (FADER_FIRST..=MASTER_FADER).contains(cc) => Some(Input::Fader {
            index: (cc - FADER_FIRST) as usize,
            value: *value as f32 / 127.0,
        }),
        _ => None,
    }
}

fn press(note: u8) -> Option<Input> {
    match note {
        n if n < PAD_COUNT => {
            let n = n as usize;
            // Pad 0 is bottom left.
            Some(Input::Pad {
                row: 7 - n / 8,
                col: n % 8,
            })
        }
        n if (TRACK_FIRST..TRACK_FIRST + 8).contains(&n) => {
            Some(Input::Track((n - TRACK_FIRST) as usize))
        }
        n if (SCENE_FIRST..SCENE_FIRST + 8).contains(&n) => {
            Some(Input::Scene((n - SCENE_FIRST) as usize))
        }
        SHIFT => Some(Input::Shift(true)),
        _ => None,
    }
}

fn pad_note(row: usize, col: usize) -> u8 {
    ((7 - row) * 8 + col) as u8
}

/// What the controller needs to know about the show.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    /// The first 8 lights, with their level before master.
    pub lights: Vec<(String, f32)>,
    pub cues: usize,
    pub current: Option<usize>,
    pub next: Option<usize>,
    pub master: f32,
    pub blackout: bool,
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
                .take(8)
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

/// A fader that only takes over once it reaches the value it controls.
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

/// One pad's light: (brightness channel, palette color).
pub type PadLed = (u8, u8);

#[derive(Debug, Clone, PartialEq)]
pub struct Leds {
    /// By row from the top, then column.
    pub pads: [[PadLed; 8]; 8],
    /// 0 off, 1 on, 2 blinking.
    pub track: [u8; 8],
    pub scene: [u8; 8],
}

impl Leds {
    /// MIDI messages that turn `before` into `self` (everything when `before`
    /// is None).
    pub fn messages(&self, before: Option<&Leds>) -> Vec<[u8; 3]> {
        let mut out = Vec::new();
        for row in 0..8 {
            for col in 0..8 {
                let (ch, color) = self.pads[row][col];
                if before.is_some_and(|b| b.pads[row][col] == (ch, color)) {
                    continue;
                }
                out.push([0x90 | (ch & 0x0F), pad_note(row, col), color & 0x7F]);
            }
        }
        for i in 0..8 {
            if before.is_none_or(|b| b.track[i] != self.track[i]) {
                out.push([0x90, TRACK_FIRST + i as u8, self.track[i]]);
            }
            if before.is_none_or(|b| b.scene[i] != self.scene[i]) {
                out.push([0x90, SCENE_FIRST + i as u8, self.scene[i]]);
            }
        }
        out
    }

    /// Everything dark, for when the app lets go of the controller.
    pub fn off() -> Leds {
        Leds {
            pads: [[(0, palette::OFF); 8]; 8],
            track: [0; 8],
            scene: [0; 8],
        }
    }
}

/// The controller's own state: which lights are picked, which page of cues
/// shows, and where each fader is.
#[derive(Debug, Default)]
pub struct Apc {
    selected: BTreeSet<String>,
    page: usize,
    shift: bool,
    faders: [Pickup; 9],
}

impl Apc {
    pub fn new() -> Apc {
        Apc::default()
    }

    pub fn handle(&mut self, input: Input, view: &View) -> Vec<Command> {
        // Lights that were removed can't stay picked.
        self.selected
            .retain(|id| view.lights.iter().any(|(l, _)| l == id));
        self.page = self.page.min(Self::last_page(view));
        match input {
            Input::Shift(down) => {
                self.shift = down;
                vec![]
            }
            Input::Track(i) => {
                if self.shift {
                    self.selected.clear();
                } else if let Some((id, _)) = view.lights.get(i) {
                    if !self.selected.remove(id) {
                        self.selected.insert(id.clone());
                    }
                }
                vec![]
            }
            Input::Scene(0) => {
                self.page = self.page.saturating_sub(1);
                vec![]
            }
            Input::Scene(1) => {
                self.page = (self.page + 1).min(Self::last_page(view));
                vec![]
            }
            Input::Scene(_) => vec![],
            Input::Fader { index: 8, value } => self.faders[8]
                .feed(value, view.master)
                .map(|v| vec![Command::SetMaster { value: v }])
                .unwrap_or_default(),
            Input::Fader { index, value } => {
                let Some((id, level)) = view.lights.get(index) else {
                    return vec![];
                };
                self.faders[index]
                    .feed(value, *level)
                    .map(|v| {
                        vec![Command::SetLive {
                            lights: vec![id.clone()],
                            intensity: Some(v),
                            color: None,
                        }]
                    })
                    .unwrap_or_default()
            }
            Input::Pad { row, col } if row < CUE_ROWS => {
                let index = self.page * CUES_PER_PAGE + row * 8 + col;
                if index < view.cues {
                    vec![Command::GotoCue { index, fade: None }]
                } else {
                    vec![]
                }
            }
            Input::Pad {
                row: COLOR_ROW,
                col,
            } => self.color(col, view),
            Input::Pad {
                row: CONTROL_ROW,
                col,
            } => match col {
                0 | 1 => vec![Command::Back],
                2 => vec![Command::ClearLive { lights: None }],
                4 => vec![Command::SetBlackout { on: !view.blackout }],
                5..=7 => vec![Command::Go],
                _ => vec![],
            },
            Input::Pad { .. } => vec![],
        }
    }

    fn color(&self, col: usize, view: &View) -> Vec<Command> {
        if self.selected.is_empty() {
            return vec![];
        }
        let (_, color) = COLORS[col];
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

    fn last_page(view: &View) -> usize {
        view.cues.saturating_sub(1) / CUES_PER_PAGE
    }

    pub fn leds(&self, view: &View) -> Leds {
        let mut leds = Leds::off();
        let page = self.page.min(Self::last_page(view));
        for (row, pads) in leds.pads.iter_mut().take(CUE_ROWS).enumerate() {
            for (col, pad) in pads.iter_mut().enumerate() {
                let index = page * CUES_PER_PAGE + row * 8 + col;
                *pad = if index >= view.cues {
                    (0, palette::OFF)
                } else if view.current == Some(index) {
                    (look::FULL, palette::GREEN)
                } else if view.next == Some(index) {
                    (look::FULL, palette::WHITE)
                } else {
                    (look::DIM, palette::WHITE)
                };
            }
        }
        let picked = !self.selected.is_empty();
        for (col, (pad, _)) in COLORS.iter().enumerate() {
            leds.pads[COLOR_ROW][col] = (if picked { look::FULL } else { look::DIM }, *pad);
        }
        let controls = &mut leds.pads[CONTROL_ROW];
        controls[0] = (look::FULL, palette::ORANGE);
        controls[1] = (look::FULL, palette::ORANGE);
        controls[2] = if view.live {
            (look::PULSE, palette::WHITE)
        } else {
            (look::DIM, palette::WHITE)
        };
        controls[4] = if view.blackout {
            (look::BLINK, palette::RED)
        } else {
            (look::HALF, palette::RED)
        };
        for c in &mut controls[5..8] {
            *c = (look::FULL, palette::GREEN);
        }
        for (i, (id, _)) in view.lights.iter().enumerate() {
            leds.track[i] = u8::from(self.selected.contains(id));
        }
        leds.scene[0] = u8::from(page > 0);
        leds.scene[1] = u8::from(page < Self::last_page(view));
        leds
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::fixture::Library;
    use engine::show::Show;

    fn session() -> Session {
        let mut s = Session::new(Show::church_rig("Test"), Library::full());
        // Two cues so there's something to press.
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

    fn run(apc: &mut Apc, s: &mut Session, input: Input, now: f64) {
        let view = View::read(s, now);
        for cmd in apc.handle(input, &view) {
            s.apply(cmd, now).unwrap();
        }
    }

    fn note(n: u8) -> Vec<u8> {
        vec![0x90, n, 127]
    }

    #[test]
    fn parses_pads_buttons_and_faders() {
        assert_eq!(parse(&note(0)), Some(Input::Pad { row: 7, col: 0 }));
        assert_eq!(parse(&note(63)), Some(Input::Pad { row: 0, col: 7 }));
        assert_eq!(parse(&note(0x65)), Some(Input::Track(1)));
        assert_eq!(parse(&note(0x71)), Some(Input::Scene(1)));
        assert_eq!(parse(&note(SHIFT)), Some(Input::Shift(true)));
        assert_eq!(parse(&[0x80, SHIFT, 0]), Some(Input::Shift(false)));
        assert_eq!(parse(&[0x90, SHIFT, 0]), Some(Input::Shift(false)));
        assert_eq!(parse(&[0x80, 5, 0]), None);
        assert_eq!(
            parse(&[0xB0, MASTER_FADER, 127]),
            Some(Input::Fader {
                index: 8,
                value: 1.0
            })
        );
        assert_eq!(parse(&[0xB0, 0x10, 64]), None);
        assert_eq!(parse(&[0xF0]), None);
        assert_eq!(parse(&[]), None);
    }

    #[test]
    fn go_back_and_cue_pads() {
        let mut s = session();
        let mut apc = Apc::new();
        // GO from the top goes to cue 1.
        s.apply(
            Command::GotoCue {
                index: 1,
                fade: Some(0.0),
            },
            0.0,
        )
        .unwrap();
        s.reset_to_top(0.0);
        run(&mut apc, &mut s, Input::Pad { row: 7, col: 6 }, 1.0);
        assert_eq!(s.current(), Some(0));
        // The second cue pad jumps to cue 2.
        run(&mut apc, &mut s, Input::Pad { row: 0, col: 1 }, 2.0);
        assert_eq!(s.current(), Some(1));
        // A pad with no cue does nothing.
        run(&mut apc, &mut s, Input::Pad { row: 3, col: 3 }, 3.0);
        assert_eq!(s.current(), Some(1));
        run(&mut apc, &mut s, Input::Pad { row: 7, col: 0 }, 4.0);
        assert_eq!(s.current(), Some(0));
    }

    #[test]
    fn blackout_toggles() {
        let mut s = session();
        let mut apc = Apc::new();
        run(&mut apc, &mut s, Input::Pad { row: 7, col: 4 }, 0.0);
        assert!(s.blackout());
        let leds = apc.leds(&View::read(&s, 0.0));
        assert_eq!(leds.pads[7][4], (look::BLINK, palette::RED));
        run(&mut apc, &mut s, Input::Pad { row: 7, col: 4 }, 0.1);
        assert!(!s.blackout());
    }

    #[test]
    fn faders_pick_up_before_they_move_anything() {
        let mut s = session();
        let mut apc = Apc::new();
        s.apply(Command::SetMaster { value: 0.8 }, 0.0).unwrap();
        // The master fader is at the bottom: nudging it does nothing.
        run(
            &mut apc,
            &mut s,
            Input::Fader {
                index: 8,
                value: 0.1,
            },
            0.0,
        );
        assert_eq!(s.master(), 0.8);
        run(
            &mut apc,
            &mut s,
            Input::Fader {
                index: 8,
                value: 0.5,
            },
            0.0,
        );
        assert_eq!(s.master(), 0.8);
        // Passing 0.8 picks it up.
        run(
            &mut apc,
            &mut s,
            Input::Fader {
                index: 8,
                value: 0.9,
            },
            0.0,
        );
        assert_eq!(s.master(), 0.9);
        run(
            &mut apc,
            &mut s,
            Input::Fader {
                index: 8,
                value: 0.6,
            },
            0.0,
        );
        assert_eq!(s.master(), 0.6);
        // The screen moves master: the fader has to pick it up again.
        s.apply(Command::SetMaster { value: 1.0 }, 0.0).unwrap();
        run(
            &mut apc,
            &mut s,
            Input::Fader {
                index: 8,
                value: 0.55,
            },
            0.0,
        );
        assert_eq!(s.master(), 1.0);
    }

    #[test]
    fn light_faders_set_live_levels() {
        let mut s = session();
        let mut apc = Apc::new();
        let id = s.show.lights[2].id.clone();
        // Light 3 is dark, and the fader starts at the bottom: picked up.
        run(
            &mut apc,
            &mut s,
            Input::Fader {
                index: 2,
                value: 0.0,
            },
            0.0,
        );
        run(
            &mut apc,
            &mut s,
            Input::Fader {
                index: 2,
                value: 0.75,
            },
            0.0,
        );
        let level = s.look(0.0)[&id].intensity;
        assert!((level - 0.75).abs() < 1e-6);
        assert!(s.has_live());
        // A fader past the last light does nothing.
        run(
            &mut apc,
            &mut s,
            Input::Fader {
                index: 7,
                value: 0.0,
            },
            0.0,
        );
    }

    #[test]
    fn color_pads_color_the_picked_lights() {
        let mut s = session();
        let mut apc = Apc::new();
        let a = s.show.lights[1].id.clone();
        let b = s.show.lights[3].id.clone();
        // Nothing picked: no change.
        run(&mut apc, &mut s, Input::Pad { row: 6, col: 0 }, 0.0);
        assert!(!s.has_live());
        run(&mut apc, &mut s, Input::Track(1), 0.0);
        run(&mut apc, &mut s, Input::Track(3), 0.0);
        let leds = apc.leds(&View::read(&s, 0.0));
        assert_eq!(leds.track[..4], [0, 1, 0, 1]);
        run(&mut apc, &mut s, Input::Pad { row: 6, col: 5 }, 0.0);
        let look = s.look(0.0);
        assert_eq!(look[&a].color, COLORS[5].1);
        assert_eq!(look[&b].color, COLORS[5].1);
        // They were dark, so they came up.
        assert_eq!(look[&a].intensity, 1.0);
        // Pressing a picked light again drops it; shift clears them all.
        run(&mut apc, &mut s, Input::Track(1), 0.0);
        assert_eq!(apc.leds(&View::read(&s, 0.0)).track[1], 0);
        run(&mut apc, &mut s, Input::Shift(true), 0.0);
        run(&mut apc, &mut s, Input::Track(0), 0.0);
        run(&mut apc, &mut s, Input::Shift(false), 0.0);
        assert_eq!(apc.leds(&View::read(&s, 0.0)).track, [0; 8]);
        // Clear live drops the colors.
        run(&mut apc, &mut s, Input::Pad { row: 7, col: 2 }, 0.0);
        assert!(!s.has_live());
    }

    #[test]
    fn cue_pads_light_up_and_page() {
        let mut s = session();
        let mut apc = Apc::new();
        s.apply(
            Command::GotoCue {
                index: 0,
                fade: Some(0.0),
            },
            0.0,
        )
        .unwrap();
        let leds = apc.leds(&View::read(&s, 0.0));
        assert_eq!(leds.pads[0][0], (look::FULL, palette::GREEN));
        assert_eq!(leds.pads[0][1], (look::FULL, palette::WHITE));
        assert_eq!(leds.pads[0][2], (0, palette::OFF));
        assert_eq!(leds.scene[..2], [0, 0]);

        // 50 cues: a second page.
        let view = View {
            cues: 50,
            ..View::read(&s, 0.0)
        };
        let leds = apc.leds(&view);
        assert_eq!(leds.scene[..2], [0, 1]);
        apc.handle(Input::Scene(1), &view);
        assert_eq!(
            apc.handle(Input::Pad { row: 0, col: 1 }, &view),
            vec![Command::GotoCue {
                index: 49,
                fade: None
            }]
        );
        assert!(apc.handle(Input::Pad { row: 0, col: 2 }, &view).is_empty());
        let leds = apc.leds(&view);
        assert_eq!(leds.scene[..2], [1, 0]);
        assert_eq!(leds.pads[0][2], (0, palette::OFF));
    }

    #[test]
    fn only_changed_lights_are_sent() {
        let s = session();
        let apc = Apc::new();
        let view = View::read(&s, 0.0);
        let first = apc.leds(&view);
        // Everything the first time: 64 pads and 16 buttons.
        assert_eq!(first.messages(None).len(), 80);
        assert!(first.messages(Some(&first)).is_empty());
        let mut changed = first.clone();
        changed.pads[7][4] = (look::BLINK, palette::RED);
        assert_eq!(
            changed.messages(Some(&first)),
            vec![[0x90 | look::BLINK, 4, palette::RED]]
        );
        // Turning off sends velocity 0 everywhere.
        assert!(Leds::off().messages(None).iter().all(|m| m[2] == 0));
    }
}
