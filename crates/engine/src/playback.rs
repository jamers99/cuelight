//! Looks, fades and the cue list's playhead.
//!
//! Time is passed in as seconds (`now`), so nothing here reads a clock and
//! every fade can be tested exactly.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::show::{LightLevel, Rgb, Show};

/// Every light's level, by light id.
pub type Look = BTreeMap<String, LightLevel>;

/// Below this a light counts as dark.
const DARK: f32 = 0.002;

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    lerp(a as f32, b as f32, t).round().clamp(0.0, 255.0) as u8
}

/// Blend one light between two levels, `t` from 0 to 1.
///
/// A light fading up from dark takes its new color straight away, and a light
/// fading out keeps its old color, so nobody sees it sweep through colors.
pub fn blend(from: LightLevel, to: LightLevel, t: f32) -> LightLevel {
    let t = t.clamp(0.0, 1.0);
    let intensity = lerp(from.intensity, to.intensity, t);
    let color = if from.intensity <= DARK {
        to.color
    } else if to.intensity <= DARK {
        from.color
    } else {
        Rgb {
            r: lerp_u8(from.color.r, to.color.r, t),
            g: lerp_u8(from.color.g, to.color.g, t),
            b: lerp_u8(from.color.b, to.color.b, t),
        }
    };
    LightLevel { intensity, color }
}

/// A look with every light off.
pub fn dark(show: &Show) -> Look {
    show.lights
        .iter()
        .map(|l| (l.id.clone(), LightLevel::OFF))
        .collect()
}

/// The full look a cue plays: every light, off unless its scene sets it.
pub fn cue_look(show: &Show, index: usize) -> Look {
    let scene = show.cues.get(index).and_then(|c| show.scene(c.scene));
    show.lights
        .iter()
        .map(|l| {
            let level = scene
                .and_then(|s| s.levels.get(&l.id).copied())
                .unwrap_or(LightLevel::OFF);
            (l.id.clone(), level)
        })
        .collect()
}

#[derive(Debug, Clone)]
struct Fade {
    from: Look,
    start: f64,
    duration: f64,
}

/// Where the cue list is and what fade is running.
#[derive(Debug, Clone, Default)]
pub struct Playback {
    /// Index of the live cue, or `None` before the first GO.
    current: Option<usize>,
    fade: Option<Fade>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct FadeStatus {
    /// 0 to 1.
    pub progress: f32,
    /// Seconds left.
    pub remaining: f32,
}

impl Playback {
    pub fn current(&self) -> Option<usize> {
        self.current
    }

    /// The cue GO would play next.
    pub fn next(&self, show: &Show) -> Option<usize> {
        let n = match self.current {
            None => 0,
            Some(i) => i + 1,
        };
        (n < show.cues.len()).then_some(n)
    }

    /// The look the cue list is heading to: the live cue's look (or dark),
    /// as it will be once any running fade finishes.
    pub fn target(&self, show: &Show) -> Look {
        match self.current {
            Some(i) if i < show.cues.len() => cue_look(show, i),
            _ => dark(show),
        }
    }

    /// The look the cue list is putting out right now.
    pub fn look(&self, show: &Show, now: f64) -> Look {
        let target = self.target(show);
        let Some(fade) = &self.fade else {
            return target;
        };
        let t = if fade.duration <= 0.0 {
            1.0
        } else {
            ((now - fade.start) / fade.duration) as f32
        };
        if t >= 1.0 {
            return target;
        }
        target
            .into_iter()
            .map(|(id, to)| {
                let from = fade.from.get(&id).copied().unwrap_or(LightLevel::OFF);
                let level = blend(from, to, t);
                (id, level)
            })
            .collect()
    }

    pub fn fade_status(&self, now: f64) -> Option<FadeStatus> {
        let fade = self.fade.as_ref()?;
        if fade.duration <= 0.0 {
            return None;
        }
        let elapsed = now - fade.start;
        if elapsed >= fade.duration {
            return None;
        }
        Some(FadeStatus {
            progress: (elapsed / fade.duration).clamp(0.0, 1.0) as f32,
            remaining: (fade.duration - elapsed).max(0.0) as f32,
        })
    }

    /// Fade from `from` (what's on stage now) to cue `index` (or to dark).
    pub fn goto(&mut self, index: Option<usize>, from: Look, fade_seconds: f32, now: f64) {
        self.current = index;
        self.fade = Some(Fade {
            from,
            start: now,
            duration: fade_seconds.max(0.0) as f64,
        });
    }

    /// Jump straight to a cue with no fade, e.g. when resuming after a crash.
    pub fn jump(&mut self, index: Option<usize>) {
        self.current = index;
        self.fade = None;
    }

    /// Keep the playhead pointing at the same cue after the list changes.
    pub fn set_current_index(&mut self, index: Option<usize>) {
        self.current = index;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::show::{Cue, Scene};

    fn show_with_cues() -> Show {
        let mut show = Show::church_rig("t");
        let red = Rgb::new(255, 0, 0);
        let blue = Rgb::new(0, 0, 255);
        let s1 = Scene {
            id: 1,
            name: "Red".into(),
            levels: [("q12-ll".to_string(), LightLevel::new(1.0, red))].into(),
        };
        let s2 = Scene {
            id: 2,
            name: "Blue".into(),
            levels: [("q12-ll".to_string(), LightLevel::new(0.5, blue))].into(),
        };
        show.scenes = vec![s1, s2];
        show.cues = vec![
            Cue {
                id: 3,
                name: "One".into(),
                scene: 1,
                fade: 2.0,
            },
            Cue {
                id: 4,
                name: "Two".into(),
                scene: 2,
                fade: 4.0,
            },
        ];
        show.next_id = 5;
        show
    }

    #[test]
    fn starts_dark_with_cue_one_next() {
        let show = show_with_cues();
        let p = Playback::default();
        assert_eq!(p.current(), None);
        assert_eq!(p.next(&show), Some(0));
        assert!(p.look(&show, 0.0).values().all(|l| l.intensity == 0.0));
    }

    #[test]
    fn fades_by_the_clock() {
        let show = show_with_cues();
        let mut p = Playback::default();
        p.goto(Some(0), dark(&show), 2.0, 10.0);
        let half = p.look(&show, 11.0)["q12-ll"];
        assert!((half.intensity - 0.5).abs() < 1e-6);
        // Up from dark: already red at the halfway point.
        assert_eq!(half.color, Rgb::new(255, 0, 0));
        assert_eq!(p.look(&show, 12.5)["q12-ll"].intensity, 1.0);
        let s = p.fade_status(10.5).unwrap();
        assert!((s.progress - 0.25).abs() < 1e-6);
        assert!((s.remaining - 1.5).abs() < 1e-6);
        assert!(p.fade_status(12.0).is_none());
    }

    #[test]
    fn crossfades_color_between_lit_cues() {
        let show = show_with_cues();
        let mut p = Playback::default();
        p.jump(Some(0));
        let from = p.look(&show, 0.0);
        p.goto(Some(1), from, 4.0, 0.0);
        let mid = p.look(&show, 2.0)["q12-ll"];
        assert!((mid.intensity - 0.75).abs() < 1e-6);
        assert_eq!(mid.color, Rgb::new(128, 0, 128));
    }

    #[test]
    fn fading_out_keeps_the_old_color() {
        let show = show_with_cues();
        let mut p = Playback::default();
        p.jump(Some(0));
        let from = p.look(&show, 0.0);
        p.goto(None, from, 2.0, 0.0);
        let mid = p.look(&show, 1.0)["q12-ll"];
        assert_eq!(mid.color, Rgb::new(255, 0, 0));
        assert!((mid.intensity - 0.5).abs() < 1e-6);
    }

    #[test]
    fn go_during_a_fade_starts_from_where_the_lights_are() {
        let show = show_with_cues();
        let mut p = Playback::default();
        p.goto(Some(0), dark(&show), 2.0, 0.0);
        // Halfway up (0.5), GO to cue two (0.5 blue) over 4 s.
        let now_look = p.look(&show, 1.0);
        p.goto(Some(1), now_look, 4.0, 1.0);
        let start = p.look(&show, 1.0)["q12-ll"];
        assert!((start.intensity - 0.5).abs() < 1e-6);
        assert_eq!(start.color, Rgb::new(255, 0, 0));
        assert_eq!(p.look(&show, 5.0)["q12-ll"].color, Rgb::new(0, 0, 255));
    }

    #[test]
    fn zero_fade_snaps() {
        let show = show_with_cues();
        let mut p = Playback::default();
        p.goto(Some(0), dark(&show), 0.0, 0.0);
        assert_eq!(p.look(&show, 0.0)["q12-ll"].intensity, 1.0);
        assert!(p.fade_status(0.0).is_none());
    }

    #[test]
    fn no_next_after_the_last_cue() {
        let show = show_with_cues();
        let mut p = Playback::default();
        p.jump(Some(1));
        assert_eq!(p.next(&show), None);
    }

    #[test]
    fn unlisted_lights_are_off_in_a_cue() {
        let show = show_with_cues();
        let look = cue_look(&show, 0);
        assert_eq!(look.len(), 6);
        assert_eq!(look["fresnel-l"].intensity, 0.0);
    }
}
