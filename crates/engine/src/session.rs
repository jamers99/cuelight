//! Everything that happens while the app runs: the show being edited, the cue
//! list's playhead, live changes, master and blackout, and undo.
//!
//! The screens send [`Command`]s; the engine loop asks for the [`Session::look`]
//! and [`Session::universe`] about 40 times a second.

use serde::{Deserialize, Serialize};

use crate::fixture::{FixtureRef, Library, LightInfo};
use crate::linecheck::{Ended, LineCheck, LineCheckState};
use crate::patch;
use crate::playback::{FadeStatus, Look, Playback, cue_look};
use crate::render::{SimLight, Universe, can_light, render, render_solo, simulate};
use crate::show::{Cue, CueId, Light, LightLevel, Rgb, Scene, Show, Spot};

/// A second GO within this many seconds is ignored.
pub const GO_DEBOUNCE: f64 = 0.25;
const UNDO_LIMIT: usize = 100;
const DARK: f32 = 0.002;

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    Go,
    Back,
    GotoCue {
        index: usize,
        /// Seconds; the cue's own fade time when left out.
        #[serde(default)]
        fade: Option<f32>,
    },
    SetMaster {
        value: f32,
    },
    SetBlackout {
        on: bool,
    },
    /// Make every fade (GO, Back, going to a cue, Blackout on and off) take
    /// this many seconds, 0 for a snap; `None` turns it off. A fade that's
    /// running finishes in the new time. Never saved.
    SetFadeOverride {
        #[serde(default)]
        seconds: Option<f32>,
    },
    /// Change lights live, on top of the cue. Cleared by the next GO unless
    /// recorded.
    SetLive {
        lights: Vec<String>,
        #[serde(default)]
        intensity: Option<f32>,
        #[serde(default)]
        color: Option<Rgb>,
    },
    /// Drop live changes (all of them, or just these lights).
    ClearLive {
        #[serde(default)]
        lights: Option<Vec<String>>,
    },
    /// Save what's on stage as a new scene and cue, right after the live cue.
    RecordCue {
        #[serde(default)]
        name: Option<String>,
    },
    /// Save what's on stage into an existing cue's scene.
    UpdateCue {
        index: usize,
    },
    /// Put a copy of a cue right below it, with its own copy of the look.
    CopyCue {
        index: usize,
    },
    RenameCue {
        index: usize,
        name: String,
    },
    SetCueFade {
        index: usize,
        fade: f32,
    },
    DeleteCue {
        index: usize,
    },
    MoveCue {
        from: usize,
        to: usize,
    },
    SetShowName {
        name: String,
    },
    SetBackFade {
        seconds: f32,
    },
    /// Patch new lights. With `count` above 1, adds that many in a row on the
    /// next free addresses, numbered after `name`.
    AddLight {
        manufacturer: String,
        model: String,
        mode: String,
        #[serde(default)]
        name: Option<String>,
        /// First DMX channel. Left out: the first free spot that fits.
        #[serde(default)]
        address: Option<u16>,
        #[serde(default)]
        count: Option<u16>,
        #[serde(default)]
        group: Option<String>,
        #[serde(default)]
        x: Option<f32>,
        #[serde(default)]
        y: Option<f32>,
    },
    /// Change a patched light. Only the fields given change; an empty group
    /// clears it.
    UpdateLight {
        id: String,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        address: Option<u16>,
        #[serde(default)]
        mode: Option<String>,
        #[serde(default)]
        group: Option<String>,
        #[serde(default)]
        x: Option<f32>,
        #[serde(default)]
        y: Option<f32>,
        /// Where the beam lands on the stage drawing.
        #[serde(default)]
        beam: Option<Spot>,
        /// Put the beam back where it's drawn by default.
        #[serde(default)]
        reset_beam: bool,
    },
    /// Unpatch a light and take it out of every scene.
    RemoveLight {
        id: String,
    },
    /// Set the order the DMX cable reaches the lights: every light's id once,
    /// or none to go by address.
    SetCableOrder {
        lights: Vec<String>,
    },
    /// Bring the lights up one at a time in cable order (`linecheck.rs`).
    StartLineCheck,
    /// Stay on this light, or carry on.
    HoldLineCheck {
        on: bool,
    },
    /// Go on to the next light, or back one. `from` is the light the screen
    /// was showing.
    StepLineCheck {
        from: String,
        #[serde(default)]
        back: bool,
    },
    /// Note that a light didn't come on, or that it did after all.
    MarkLineCheck {
        light: String,
        dark: bool,
    },
    /// End the check and put the stage back.
    StopLineCheck,
    /// Put away the results of a check that's over.
    CloseLineCheck,
    Undo,
    Redo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Outcome {
    /// The show itself changed, so it needs saving.
    pub show_changed: bool,
    /// Something was ignored on purpose, like a GO bounce.
    pub ignored: bool,
}

/// What the screens need to draw the cue list and controls.
#[derive(Debug, Clone, Serialize)]
pub struct State {
    pub show: Show,
    pub current: Option<usize>,
    pub next: Option<usize>,
    pub master: f32,
    pub blackout: bool,
    /// Seconds every fade takes instead of its own, 0 for a snap; `None` when
    /// it's off.
    pub fade_override: Option<f32>,
    pub live: Vec<String>,
    pub can_undo: bool,
    pub can_redo: bool,
    /// What each light can do (color or not, how many channels), by id.
    pub info: std::collections::BTreeMap<String, LightInfo>,
    /// Every light's id in cable order, whether it was set or goes by address.
    pub cable_order: Vec<String>,
    /// Patch mistakes, like two lights sharing channels.
    pub patch_problems: Vec<String>,
    /// The line check that's running, or its results until they're put away.
    pub line_check: Option<LineCheckState>,
}

/// What changes every frame.
#[derive(Debug, Clone, Serialize)]
pub struct Frame {
    pub lights: Vec<SimLight>,
    /// Each light's level before master and blackout, for the sliders.
    pub levels: Look,
    pub fade: Option<FadeStatus>,
}

/// Blackout's mask on the output: 1 lets the lights through, 0 is dark. It
/// cuts unless the fade override is on, and fades run underneath it.
#[derive(Debug, Clone, Copy)]
struct Mask {
    from: f32,
    start: f64,
    duration: f64,
}

impl Mask {
    const OPEN: Mask = Mask {
        from: 1.0,
        start: 0.0,
        duration: 0.0,
    };

    fn level(&self, blackout: bool, now: f64) -> f32 {
        let to = if blackout { 0.0 } else { 1.0 };
        if self.duration <= 0.0 {
            return to;
        }
        let t = ((now - self.start) / self.duration).clamp(0.0, 1.0) as f32;
        self.from + (to - self.from) * t
    }

    /// Start again from wherever it is now, taking `seconds` to finish.
    /// Read before `blackout` changes, so the fade starts where it is.
    fn restart(&self, blackout: bool, seconds: f32, now: f64) -> Mask {
        Mask {
            from: self.level(blackout, now),
            start: now,
            duration: seconds as f64,
        }
    }
}

pub struct Session {
    pub show: Show,
    pub lib: Library,
    playback: Playback,
    live: Look,
    master: f32,
    blackout: bool,
    mask: Mask,
    fade_override: Option<f32>,
    undo: Vec<Show>,
    redo: Vec<Show>,
    last_go: Option<f64>,
    line_check: Option<LineCheck>,
}

fn bad(msg: impl Into<String>) -> Result<Outcome, String> {
    Err(msg.into())
}

impl Session {
    pub fn new(show: Show, lib: Library) -> Self {
        Session {
            show,
            lib,
            playback: Playback::default(),
            live: Look::new(),
            master: 1.0,
            blackout: false,
            mask: Mask::OPEN,
            fade_override: None,
            undo: Vec::new(),
            redo: Vec::new(),
            last_go: None,
            line_check: None,
        }
    }

    pub fn current(&self) -> Option<usize> {
        self.playback.current()
    }

    pub fn current_cue_id(&self) -> Option<CueId> {
        self.current()
            .and_then(|i| self.show.cues.get(i))
            .map(|c| c.id)
    }

    /// A cue is fading in right now.
    pub fn fading(&self, now: f64) -> bool {
        self.playback.fade_status(now).is_some()
    }

    /// The cue a GO would fade to.
    pub fn next(&self) -> Option<usize> {
        self.playback.next(&self.show)
    }

    /// Any lights changed live, on top of the cue.
    pub fn has_live(&self) -> bool {
        !self.live.is_empty()
    }

    pub fn master(&self) -> f32 {
        self.master
    }

    pub fn blackout(&self) -> bool {
        self.blackout
    }

    pub fn fade_override(&self) -> Option<f32> {
        self.fade_override
    }

    /// Master times the blackout mask: what every light's brightness is
    /// multiplied by on the way out.
    fn output_scale(&self, now: f64) -> f32 {
        self.master * self.mask.level(self.blackout, now)
    }

    /// Put the stage back at a cue straight away, with no fade. Used to resume
    /// after a crash so the lights never drop to dark.
    pub fn resume_at(&mut self, cue: Option<CueId>, master: f32) {
        let index = cue.and_then(|id| self.show.cues.iter().position(|c| c.id == id));
        self.playback.jump(index);
        self.master = master.clamp(0.0, 1.0);
    }

    /// Fade everything out and go back to before cue 1.
    pub fn reset_to_top(&mut self, now: f64) {
        self.end_line_check(Ended::Stopped);
        let fade = self.show.settings.back_fade;
        self.fade_to(None, fade, now);
    }

    /// Swap in a different show (open or new), starting dark.
    pub fn replace_show(&mut self, show: Show) {
        self.show = show;
        self.playback = Playback::default();
        self.live.clear();
        self.undo.clear();
        self.redo.clear();
        self.line_check = None;
    }

    /// The lights a line check goes through, in cable order.
    fn check_order(&self) -> Vec<String> {
        self.show
            .cable_order()
            .into_iter()
            .filter(|l| can_light(l, &self.lib))
            .map(|l| l.id.clone())
            .collect()
    }

    /// A line check has the stage right now.
    pub fn line_check_running(&self) -> bool {
        self.line_check.as_ref().is_some_and(|c| c.running())
    }

    /// End a running check, which puts the stage back. The results stay up
    /// to read if there's anything in them.
    fn end_line_check(&mut self, how: Ended) {
        if let Some(check) = &mut self.line_check
            && check.running()
        {
            check.end(how);
            if !check.has_dark() {
                self.line_check = None;
            }
        }
    }

    /// Drop the line check and its results, for show mode.
    pub fn clear_line_check(&mut self) {
        self.line_check = None;
    }

    /// Move a line check along by the clock. Call it before each frame; true
    /// when the screens need the new state.
    pub fn tick(&mut self, now: f64) -> bool {
        if !self.line_check.as_ref().is_some_and(|c| c.due(now)) {
            return false;
        }
        let order = self.check_order();
        if let Some(check) = &mut self.line_check {
            check.advance(&order, now);
        }
        true
    }

    /// The cue list's look with live changes on top, before master/blackout.
    /// A line check doesn't show here: it only covers the output.
    pub fn look(&self, now: f64) -> Look {
        let mut look = self.playback.look(&self.show, now);
        for (id, level) in &self.live {
            if let Some(l) = look.get_mut(id) {
                *l = *level;
            }
        }
        look
    }

    pub fn universe(&self, now: f64) -> Universe {
        self.output(&self.look(now), now)
    }

    /// What goes out for this look: the look through master and blackout, or
    /// just the light a line check is on.
    fn output(&self, look: &Look, now: f64) -> Universe {
        match self.line_check.as_ref().and_then(|c| c.lit()) {
            Some(id) => render_solo(&self.show, &self.lib, id),
            None => render(&self.show, &self.lib, look, self.output_scale(now)),
        }
    }

    pub fn frame(&self, now: f64) -> (Universe, Frame) {
        let levels = self.look(now);
        let universe = self.output(&levels, now);
        let lights = simulate(&self.show, &self.lib, &universe);
        let frame = Frame {
            lights,
            levels,
            fade: self.playback.fade_status(now),
        };
        (universe, frame)
    }

    pub fn state(&self) -> State {
        let cable_order: Vec<String> = self
            .show
            .cable_order()
            .iter()
            .map(|l| l.id.clone())
            .collect();
        State {
            line_check: self
                .line_check
                .as_ref()
                .map(|c| c.state(&self.check_order(), &cable_order)),
            show: self.show.clone(),
            current: self.current(),
            next: self.playback.next(&self.show),
            master: self.master,
            blackout: self.blackout,
            fade_override: self.fade_override,
            live: self.live.keys().cloned().collect(),
            can_undo: !self.undo.is_empty(),
            can_redo: !self.redo.is_empty(),
            info: self
                .show
                .lights
                .iter()
                .map(|l| (l.id.clone(), self.lib.info(&l.fixture)))
                .collect(),
            cable_order,
            patch_problems: patch::problems(&self.show, &self.lib),
        }
    }

    fn checkpoint(&mut self) {
        self.undo.push(self.show.clone());
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// After the cue list changes, keep the playhead on the same cue.
    fn follow(&mut self, cue: Option<CueId>) {
        let index = cue.and_then(|id| self.show.cues.iter().position(|c| c.id == id));
        self.playback.set_current_index(index);
    }

    fn check_cue(&self, index: usize) -> Result<(), String> {
        if index < self.show.cues.len() {
            Ok(())
        } else {
            Err(format!("there's no cue {}", index + 1))
        }
    }

    /// Fade the cue list to a cue (or dark) in `fade` seconds, or in the
    /// fade override's time when that's on.
    fn fade_to(&mut self, index: Option<usize>, fade: f32, now: f64) {
        let from = self.look(now);
        self.live.clear();
        let fade = self.fade_override.unwrap_or(fade);
        self.playback.goto(index, from, fade, now);
    }

    /// What's on stage, as scene levels to record (lights that are off are
    /// left out). During a fade that's the look the fade is heading to, not
    /// the in-between one, with live changes on top.
    fn stage_levels(&self) -> std::collections::BTreeMap<String, LightLevel> {
        let mut look = self.playback.target(&self.show);
        for (id, level) in &self.live {
            if let Some(l) = look.get_mut(id) {
                *l = *level;
            }
        }
        look.into_iter()
            .filter(|(_, l)| l.intensity > DARK)
            .collect()
    }

    /// Make cue `index` live after saving into it, dropping live changes
    /// (they're in the cue now) without a visible jump: a running fade
    /// carries on to the cue's new look in the time it had left. The fade
    /// override doesn't apply: nobody started a new fade.
    fn settle_on(&mut self, index: usize, now: f64) {
        let remaining = self.playback.fade_status(now).map_or(0.0, |f| f.remaining);
        let from = self.look(now);
        self.live.clear();
        self.playback.goto(Some(index), from, remaining, now);
    }

    pub fn apply(&mut self, cmd: Command, now: f64) -> Result<Outcome, String> {
        let outcome = self.run(cmd, now)?;
        if outcome.show_changed && self.line_check.is_some() {
            // The lights or the cable order may be different now.
            let order = self.check_order();
            if !self
                .line_check
                .as_mut()
                .is_some_and(|c| c.follow(&order, now))
            {
                self.line_check = None;
            }
        }
        Ok(outcome)
    }

    fn run(&mut self, cmd: Command, now: f64) -> Result<Outcome, String> {
        let done = Outcome::default();
        let changed = Outcome {
            show_changed: true,
            ignored: false,
        };
        // The stage isn't showing these while a line check has it, so nobody
        // could see what they were changing or saving.
        if self.line_check_running()
            && matches!(
                cmd,
                Command::SetLive { .. }
                    | Command::ClearLive { .. }
                    | Command::RecordCue { .. }
                    | Command::UpdateCue { .. }
            )
        {
            return bad("a line check is running; stop it first");
        }
        match cmd {
            // GO, Back, going to a cue and Blackout are for the show, so they
            // end a line check and then do what they always do.
            Command::Go => {
                self.end_line_check(Ended::Stopped);
                if self
                    .last_go
                    .is_some_and(|t| now - t < GO_DEBOUNCE && now >= t)
                {
                    return Ok(Outcome {
                        ignored: true,
                        ..done
                    });
                }
                self.last_go = Some(now);
                match self.playback.next(&self.show) {
                    Some(n) => {
                        let fade = self.show.cues[n].fade;
                        self.fade_to(Some(n), fade, now);
                        Ok(done)
                    }
                    None => Ok(Outcome {
                        ignored: true,
                        ..done
                    }),
                }
            }
            Command::Back => {
                self.end_line_check(Ended::Stopped);
                let Some(i) = self.current() else {
                    return Ok(Outcome {
                        ignored: true,
                        ..done
                    });
                };
                let target = i.checked_sub(1);
                let fade = self.show.settings.back_fade;
                self.fade_to(target, fade, now);
                Ok(done)
            }
            Command::GotoCue { index, fade } => {
                self.check_cue(index)?;
                if fade.is_some_and(|f| !f.is_finite() || !(0.0..=600.0).contains(&f)) {
                    return bad("fade time must be between 0 and 600 seconds");
                }
                self.end_line_check(Ended::Stopped);
                let fade = fade.unwrap_or(self.show.cues[index].fade);
                self.fade_to(Some(index), fade, now);
                Ok(done)
            }
            Command::SetMaster { value } => {
                if !value.is_finite() {
                    return bad("master must be a number");
                }
                self.master = value.clamp(0.0, 1.0);
                Ok(done)
            }
            Command::SetBlackout { on } => {
                self.end_line_check(Ended::Stopped);
                if on != self.blackout {
                    let seconds = self.fade_override.unwrap_or(0.0);
                    self.mask = self.mask.restart(self.blackout, seconds, now);
                    self.blackout = on;
                }
                Ok(done)
            }
            Command::SetFadeOverride { seconds } => {
                if seconds.is_some_and(|f| !f.is_finite() || !(0.0..=600.0).contains(&f)) {
                    return bad("fade time must be between 0 and 600 seconds");
                }
                if seconds == self.fade_override {
                    // Tapping the time that's already lit (or a second screen
                    // sending the same) mustn't stretch a running fade.
                    return Ok(done);
                }
                self.fade_override = seconds;
                // Off lets running fades carry on as they were.
                if let Some(seconds) = seconds {
                    self.playback.retime(seconds, now);
                    self.mask = self.mask.restart(self.blackout, seconds, now);
                }
                Ok(done)
            }
            Command::SetLive {
                lights,
                intensity,
                color,
            } => {
                if let Some(missing) = lights.iter().find(|id| self.show.light(id).is_none()) {
                    return bad(format!("there's no light \"{missing}\""));
                }
                if intensity.is_some_and(|i| !i.is_finite()) {
                    return bad("brightness must be a number");
                }
                let stage = self.look(now);
                for id in lights {
                    let mut level = self
                        .live
                        .get(&id)
                        .or_else(|| stage.get(&id))
                        .copied()
                        .unwrap_or(LightLevel::OFF);
                    if let Some(i) = intensity {
                        level.intensity = i.clamp(0.0, 1.0);
                    }
                    if let Some(c) = color {
                        level.color = c;
                    }
                    self.live.insert(id, level);
                }
                Ok(done)
            }
            Command::ClearLive { lights } => {
                match lights {
                    None => self.live.clear(),
                    Some(ids) => {
                        for id in ids {
                            self.live.remove(&id);
                        }
                    }
                }
                Ok(done)
            }
            Command::RecordCue { name } => {
                let levels = self.stage_levels();
                self.checkpoint();
                let at = match self.current() {
                    Some(i) => i + 1,
                    None => self.show.cues.len(),
                };
                let name = name
                    .map(|n| n.trim().to_string())
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| format!("Cue {}", self.show.cues.len() + 1));
                let scene_id = self.show.take_id();
                self.show.scenes.push(Scene {
                    id: scene_id,
                    name: name.clone(),
                    levels,
                });
                let cue_id = self.show.take_id();
                let fade = self.show.settings.default_fade;
                self.show.cues.insert(
                    at,
                    Cue {
                        id: cue_id,
                        name,
                        scene: scene_id,
                        fade,
                    },
                );
                self.settle_on(at, now);
                Ok(changed)
            }
            Command::UpdateCue { index } => {
                self.check_cue(index)?;
                let levels = self.stage_levels();
                self.checkpoint();
                let scene_id = self.show.cues[index].scene;
                if let Some(scene) = self.show.scene_mut(scene_id) {
                    scene.levels = levels;
                }
                if self.current() == Some(index) {
                    self.settle_on(index, now);
                }
                Ok(changed)
            }
            Command::CopyCue { index } => {
                self.check_cue(index)?;
                self.checkpoint();
                let keep = self.current_cue_id();
                let original = self.show.cues[index].clone();
                let name = match original.name.trim() {
                    "" => format!("Cue {} copy", index + 1),
                    n => format!("{n} copy"),
                };
                let levels = self
                    .show
                    .scene(original.scene)
                    .map(|s| s.levels.clone())
                    .unwrap_or_default();
                let scene_id = self.show.take_id();
                self.show.scenes.push(Scene {
                    id: scene_id,
                    name: name.clone(),
                    levels,
                });
                let cue_id = self.show.take_id();
                self.show.cues.insert(
                    index + 1,
                    Cue {
                        id: cue_id,
                        name,
                        scene: scene_id,
                        fade: original.fade,
                    },
                );
                self.follow(keep);
                Ok(changed)
            }
            Command::RenameCue { index, name } => {
                self.check_cue(index)?;
                let name = name.trim().to_string();
                if name.is_empty() {
                    return bad("a cue needs a name");
                }
                self.checkpoint();
                let scene_id = self.show.cues[index].scene;
                self.show.cues[index].name = name.clone();
                if let Some(s) = self.show.scene_mut(scene_id) {
                    s.name = name;
                }
                Ok(changed)
            }
            Command::SetCueFade { index, fade } => {
                self.check_cue(index)?;
                if !fade.is_finite() || !(0.0..=600.0).contains(&fade) {
                    return bad("fade time must be between 0 and 600 seconds");
                }
                self.checkpoint();
                self.show.cues[index].fade = fade;
                Ok(changed)
            }
            Command::DeleteCue { index } => {
                self.check_cue(index)?;
                self.checkpoint();
                let current = self.current();
                let keep = self.current_cue_id();
                self.show.cues.remove(index);
                self.show.prune_scenes();
                if current == Some(index) {
                    // The live cue went away: settle on the one before it.
                    let target = index.checked_sub(1);
                    let fade = self.show.settings.back_fade;
                    self.fade_to(target, fade, now);
                } else {
                    self.follow(keep);
                }
                Ok(changed)
            }
            Command::MoveCue { from, to } => {
                self.check_cue(from)?;
                self.check_cue(to)?;
                if from == to {
                    return Ok(done);
                }
                self.checkpoint();
                let keep = self.current_cue_id();
                let cue = self.show.cues.remove(from);
                self.show.cues.insert(to, cue);
                self.follow(keep);
                Ok(changed)
            }
            Command::SetShowName { name } => {
                let name = name.trim().to_string();
                if name.is_empty() {
                    return bad("the show needs a name");
                }
                // Not undoable: the name goes with the show's file.
                self.show.name = name;
                Ok(changed)
            }
            Command::SetBackFade { seconds } => {
                if !seconds.is_finite() || !(0.0..=60.0).contains(&seconds) {
                    return bad("Back fade must be between 0 and 60 seconds");
                }
                self.checkpoint();
                self.show.settings.back_fade = seconds;
                Ok(changed)
            }
            Command::AddLight {
                manufacturer,
                model,
                mode,
                name,
                address,
                count,
                group,
                x,
                y,
            } => {
                let fixture = FixtureRef {
                    manufacturer,
                    model,
                    mode,
                };
                let info = self.lib.info(&fixture);
                if !info.known {
                    return bad(match self.lib.get(&fixture.manufacturer, &fixture.model) {
                        Some(def) => format!(
                            "{} {} has no mode \"{}\"; its modes are {}",
                            fixture.manufacturer,
                            fixture.model,
                            fixture.mode,
                            def.modes
                                .iter()
                                .map(|m| format!("\"{}\"", m.name))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                        None => format!(
                            "there's no fixture \"{} {}\" in the library",
                            fixture.manufacturer, fixture.model
                        ),
                    });
                }
                let count = count.unwrap_or(1);
                if !(1..=64).contains(&count) {
                    return bad("add between 1 and 64 lights at a time");
                }
                for v in [x, y].into_iter().flatten() {
                    if !v.is_finite() {
                        return bad("stage position must be a number");
                    }
                }
                let base = name
                    .map(|n| n.trim().to_string())
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| fixture.model.clone());
                let group = group
                    .map(|g| g.trim().to_string())
                    .filter(|g| !g.is_empty());
                let before = self.show.clone();
                let mut show = self.show.clone();
                let mut next_address = address;
                for k in 0..count {
                    let at = match next_address {
                        Some(a) => {
                            patch::check_spot(&show, &self.lib, &fixture, a, None)?;
                            a
                        }
                        None => patch::free_address(&show, &self.lib, info.channels, None)
                            .ok_or("there's no room left in the 512 channels")?,
                    };
                    next_address = address.map(|_| at + info.channels);
                    let number = show.take_id();
                    let name = if count == 1 {
                        base.clone()
                    } else {
                        format!("{base} {}", k + 1)
                    };
                    // Spread several lights across the stage, front to back
                    // in the middle when there's one.
                    let spread = if count == 1 {
                        0.5
                    } else {
                        0.1 + 0.8 * k as f32 / (count - 1) as f32
                    };
                    let id = format!("light-{number}");
                    // New lights go on the end of the cable. Without an order
                    // set they fall in by address.
                    if !show.cable_order.is_empty() {
                        show.cable_order.push(id.clone());
                    }
                    show.lights.push(Light {
                        id,
                        name,
                        fixture: fixture.clone(),
                        address: at,
                        x: x.map(|v| v.clamp(0.0, 1.0)).unwrap_or(spread),
                        y: y.map(|v| v.clamp(0.0, 1.0)).unwrap_or(0.5),
                        group: group.clone(),
                        beam: None,
                    });
                }
                self.undo.push(before);
                if self.undo.len() > UNDO_LIMIT {
                    self.undo.remove(0);
                }
                self.redo.clear();
                self.show = show;
                Ok(changed)
            }
            Command::UpdateLight {
                id,
                name,
                address,
                mode,
                group,
                x,
                y,
                beam,
                reset_beam,
            } => {
                let Some(i) = self.show.lights.iter().position(|l| l.id == id) else {
                    return bad(format!("there's no light \"{id}\""));
                };
                let mut light = self.show.lights[i].clone();
                if let Some(n) = name {
                    let n = n.trim().to_string();
                    if n.is_empty() {
                        return bad("a light needs a name");
                    }
                    light.name = n;
                }
                if let Some(m) = mode {
                    light.fixture.mode = m;
                }
                if let Some(a) = address {
                    light.address = a;
                }
                if let Some(g) = group {
                    let g = g.trim().to_string();
                    light.group = (!g.is_empty()).then_some(g);
                }
                for (field, v) in [(&mut light.x, x), (&mut light.y, y)] {
                    if let Some(v) = v {
                        if !v.is_finite() {
                            return bad("stage position must be a number");
                        }
                        *field = v.clamp(0.0, 1.0);
                    }
                }
                if reset_beam {
                    light.beam = None;
                }
                if let Some(b) = beam {
                    if !b.x.is_finite() || !b.y.is_finite() {
                        return bad("beam spot must be a number");
                    }
                    light.beam = Some(Spot {
                        x: b.x.clamp(0.0, 1.0),
                        y: b.y.clamp(0.0, 1.0),
                    });
                }
                let old = &self.show.lights[i];
                if light.address != old.address || light.fixture != old.fixture {
                    patch::check_spot(
                        &self.show,
                        &self.lib,
                        &light.fixture,
                        light.address,
                        Some(&light.id),
                    )?;
                }
                if light == self.show.lights[i] {
                    return Ok(done);
                }
                self.checkpoint();
                self.show.lights[i] = light;
                Ok(changed)
            }
            Command::RemoveLight { id } => {
                let Some(i) = self.show.lights.iter().position(|l| l.id == id) else {
                    return bad(format!("there's no light \"{id}\""));
                };
                self.checkpoint();
                self.show.lights.remove(i);
                self.show.cable_order.retain(|l| *l != id);
                for scene in &mut self.show.scenes {
                    scene.levels.remove(&id);
                }
                self.live.remove(&id);
                Ok(changed)
            }
            Command::SetCableOrder { lights } => {
                if !lights.is_empty() {
                    let mut given: Vec<&String> = lights.iter().collect();
                    let mut have: Vec<&String> = self.show.lights.iter().map(|l| &l.id).collect();
                    given.sort();
                    have.sort();
                    if given != have {
                        return bad(
                            "the cable order needs every light once; the lights may have just changed",
                        );
                    }
                }
                if lights == self.show.cable_order {
                    return Ok(done);
                }
                self.checkpoint();
                self.show.cable_order = lights;
                Ok(changed)
            }
            Command::StartLineCheck => {
                if self.line_check_running() {
                    // Another screen got there first.
                    return Ok(Outcome {
                        ignored: true,
                        ..done
                    });
                }
                let Some(check) = LineCheck::start(&self.check_order(), now) else {
                    return bad(if self.show.lights.is_empty() {
                        "there are no lights to check yet"
                    } else {
                        "the app can't bring up any of these lights, so there's nothing to check"
                    });
                };
                self.line_check = Some(check);
                Ok(done)
            }
            Command::HoldLineCheck { on } => {
                if let Some(check) = &mut self.line_check {
                    check.hold(on, now);
                }
                Ok(done)
            }
            Command::StepLineCheck { from, back } => {
                let order = self.check_order();
                if let Some(check) = &mut self.line_check {
                    check.step(&order, &from, back, now);
                }
                Ok(done)
            }
            Command::MarkLineCheck { light, dark } => {
                let order = self.check_order();
                if let Some(check) = &mut self.line_check {
                    check.mark(&order, &light, dark, now);
                }
                Ok(done)
            }
            Command::StopLineCheck => {
                self.end_line_check(Ended::Stopped);
                Ok(done)
            }
            Command::CloseLineCheck => {
                if !self.line_check_running() {
                    self.line_check = None;
                }
                Ok(done)
            }
            Command::Undo => self.swap_history(true, now),
            Command::Redo => self.swap_history(false, now),
        }
    }

    fn swap_history(&mut self, undo: bool, now: f64) -> Result<Outcome, String> {
        let on_stage = self.playback.look(&self.show, now);
        let keep = self.current_cue_id();
        let (from, to) = if undo {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        let Some(prev) = from.pop() else {
            return Ok(Outcome {
                ignored: true,
                ..Outcome::default()
            });
        };
        // The name goes with the show's file, so undo leaves it alone.
        let name = self.show.name.clone();
        to.push(std::mem::replace(&mut self.show, prev));
        self.show.name = name;
        self.follow(keep);
        if keep.is_some() && self.current().is_none() {
            // The live cue doesn't exist in this version: fade it out.
            let fade = self.fade_override.unwrap_or(self.show.settings.back_fade);
            self.playback.goto(None, on_stage, fade, now);
        }
        Ok(Outcome {
            show_changed: true,
            ignored: false,
        })
    }

    /// The look a cue would show, for previews.
    pub fn cue_look(&self, index: usize) -> Look {
        cue_look(&self.show, index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        Session::new(Show::church_rig("t"), Library::builtin())
    }

    fn red() -> Rgb {
        Rgb::new(255, 0, 0)
    }

    /// Build two cues: Q12 left-left red, then fresnels up.
    fn two_cues(s: &mut Session) {
        s.apply(
            Command::SetLive {
                lights: vec!["q12-ll".into()],
                intensity: Some(1.0),
                color: Some(red()),
            },
            0.0,
        )
        .unwrap();
        s.apply(
            Command::RecordCue {
                name: Some("Red".into()),
            },
            0.0,
        )
        .unwrap();
        s.apply(
            Command::SetLive {
                lights: vec!["q12-ll".into()],
                intensity: Some(0.0),
                color: None,
            },
            0.0,
        )
        .unwrap();
        s.apply(
            Command::SetLive {
                lights: vec!["fresnel-l".into(), "fresnel-r".into()],
                intensity: Some(0.8),
                color: None,
            },
            0.0,
        )
        .unwrap();
        s.apply(Command::RecordCue { name: None }, 0.0).unwrap();
    }

    #[test]
    fn record_builds_a_cue_list() {
        let mut s = session();
        two_cues(&mut s);
        let names: Vec<_> = s.show.cues.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Red", "Cue 2"]);
        assert_eq!(s.current(), Some(1));
        assert_eq!(s.show.scenes.len(), 2);
        // Second scene only lists the lights that are on.
        let sc = s.show.scene(s.show.cues[1].scene).unwrap();
        assert_eq!(
            sc.levels.keys().collect::<Vec<_>>(),
            ["fresnel-l", "fresnel-r"]
        );
        assert!(s.state().live.is_empty());
    }

    #[test]
    fn go_and_back_walk_the_list() {
        let mut s = session();
        two_cues(&mut s);
        s.apply(
            Command::GotoCue {
                index: 0,
                fade: None,
            },
            10.0,
        )
        .unwrap();
        assert_eq!(s.current(), Some(0));
        s.apply(Command::Go, 20.0).unwrap();
        assert_eq!(s.current(), Some(1));
        // Default fade is 3 s.
        let mid = s.look(21.5);
        assert!((mid["fresnel-l"].intensity - 0.4).abs() < 1e-5);
        s.apply(Command::Back, 30.0).unwrap();
        assert_eq!(s.current(), Some(0));
        s.apply(Command::Back, 40.0).unwrap();
        assert_eq!(s.current(), None);
        // Back from the top does nothing.
        assert!(s.apply(Command::Back, 50.0).unwrap().ignored);
    }

    #[test]
    fn go_ignores_a_bounce() {
        let mut s = session();
        two_cues(&mut s);
        s.apply(
            Command::GotoCue {
                index: 0,
                fade: None,
            },
            0.0,
        )
        .unwrap();
        // GotoCue isn't a GO, so the first GO always counts.
        assert!(!s.apply(Command::Go, 1.0).unwrap().ignored);
        s.apply(Command::Back, 1.05).unwrap();
        assert!(s.apply(Command::Go, 1.1).unwrap().ignored);
        assert_eq!(s.current(), Some(0));
        assert!(!s.apply(Command::Go, 1.3).unwrap().ignored);
        assert_eq!(s.current(), Some(1));
    }

    #[test]
    fn go_at_the_end_does_nothing() {
        let mut s = session();
        two_cues(&mut s);
        assert!(s.apply(Command::Go, 5.0).unwrap().ignored);
        assert_eq!(s.current(), Some(1));
    }

    #[test]
    fn live_changes_clear_on_go() {
        let mut s = session();
        two_cues(&mut s);
        s.apply(
            Command::GotoCue {
                index: 0,
                fade: None,
            },
            0.0,
        )
        .unwrap();
        s.apply(
            Command::SetLive {
                lights: vec!["q12-rr".into()],
                intensity: Some(1.0),
                color: Some(Rgb::new(0, 0, 255)),
            },
            5.0,
        )
        .unwrap();
        assert_eq!(s.look(5.0)["q12-rr"].intensity, 1.0);
        s.apply(Command::Go, 10.0).unwrap();
        assert!(s.state().live.is_empty());
        // It fades out from where it was rather than snapping off.
        assert!(s.look(10.0)["q12-rr"].intensity > 0.99);
        assert_eq!(s.look(13.0)["q12-rr"].intensity, 0.0);
    }

    #[test]
    fn set_live_keeps_what_you_didnt_change() {
        let mut s = session();
        two_cues(&mut s);
        s.apply(
            Command::GotoCue {
                index: 0,
                fade: None,
            },
            0.0,
        )
        .unwrap();
        s.apply(
            Command::SetLive {
                lights: vec!["q12-ll".into()],
                intensity: Some(0.3),
                color: None,
            },
            10.0,
        )
        .unwrap();
        let l = s.look(10.0)["q12-ll"];
        assert_eq!(l.color, red());
        assert!((l.intensity - 0.3).abs() < 1e-6);
    }

    #[test]
    fn update_cue_saves_live_changes() {
        let mut s = session();
        two_cues(&mut s);
        s.apply(
            Command::SetLive {
                lights: vec!["q12-lr".into()],
                intensity: Some(0.6),
                color: Some(Rgb::new(0, 255, 0)),
            },
            0.0,
        )
        .unwrap();
        s.apply(Command::UpdateCue { index: 1 }, 0.0).unwrap();
        assert!(s.state().live.is_empty());
        assert_eq!(s.cue_look(1)["q12-lr"].color, Rgb::new(0, 255, 0));
    }

    /// Two cues, cue 1 live, then GO at 20 s: a 3 s fade to cue 2
    /// (fresnels to 0.8, Q12 left-left red down to off), with a light changed
    /// by hand halfway through.
    fn halfway_through_a_fade(s: &mut Session) {
        two_cues(s);
        s.resume_at(Some(s.show.cues[0].id), 1.0);
        s.apply(Command::Go, 20.0).unwrap();
        s.apply(
            Command::SetLive {
                lights: vec!["q12-rr".into()],
                intensity: Some(1.0),
                color: Some(Rgb::new(0, 0, 255)),
            },
            21.5,
        )
        .unwrap();
        assert!((s.look(21.5)["fresnel-l"].intensity - 0.4).abs() < 1e-5);
    }

    /// Cue 2's finished look plus the light changed by hand.
    fn assert_finished_look(s: &Session, index: usize) {
        let look = s.cue_look(index);
        assert!((look["fresnel-l"].intensity - 0.8).abs() < 1e-6);
        assert!((look["fresnel-r"].intensity - 0.8).abs() < 1e-6);
        assert_eq!(look["q12-rr"], LightLevel::new(1.0, Rgb::new(0, 0, 255)));
        // Halfway down on stage, but off once the fade is done.
        assert_eq!(look["q12-ll"].intensity, 0.0);
    }

    #[test]
    fn record_during_a_fade_saves_the_finished_look() {
        let mut s = session();
        halfway_through_a_fade(&mut s);
        s.apply(
            Command::RecordCue {
                name: Some("Mid".into()),
            },
            21.5,
        )
        .unwrap();
        assert_eq!(s.current(), Some(2));
        assert_finished_look(&s, 2);
        let scene = s.show.scene(s.show.cues[2].scene).unwrap();
        assert!(!scene.levels.contains_key("q12-ll"));
        // The fade carries on from where it was, no jump.
        assert!((s.look(21.5)["fresnel-l"].intensity - 0.4).abs() < 1e-5);
        assert!(s.look(21.5)["q12-ll"].intensity > 0.4);
        assert_eq!(s.look(21.5)["q12-rr"].intensity, 1.0);
        assert!((s.look(23.0)["fresnel-l"].intensity - 0.8).abs() < 1e-5);
        assert_eq!(s.look(23.0)["q12-ll"].intensity, 0.0);
    }

    #[test]
    fn update_during_a_fade_saves_the_finished_look() {
        let mut s = session();
        halfway_through_a_fade(&mut s);
        // Into another cue: the stage keeps fading and keeps the change.
        s.apply(Command::UpdateCue { index: 0 }, 21.5).unwrap();
        assert_finished_look(&s, 0);
        assert_eq!(s.state().live, ["q12-rr"]);
        assert!((s.look(21.5)["fresnel-l"].intensity - 0.4).abs() < 1e-5);
        // Into the live cue: the change is saved, and the fade carries on.
        s.apply(Command::UpdateCue { index: 1 }, 21.5).unwrap();
        assert_finished_look(&s, 1);
        assert!(s.state().live.is_empty());
        assert!(s.fading(22.0));
        assert!((s.look(21.5)["fresnel-l"].intensity - 0.4).abs() < 1e-5);
        assert_eq!(s.look(21.5)["q12-rr"].intensity, 1.0);
        assert!((s.look(23.0)["fresnel-l"].intensity - 0.8).abs() < 1e-5);
    }

    #[test]
    fn saving_into_the_live_cue_ignores_the_fade_override() {
        let mut s = session();
        halfway_through_a_fade(&mut s);
        // 10s picked mid-fade: the rest of the fade takes 10 s, so 6 s are
        // left at 25.5 s.
        s.apply(
            Command::SetFadeOverride {
                seconds: Some(10.0),
            },
            21.5,
        )
        .unwrap();
        let left = s.playback.fade_status(25.5).unwrap().remaining;
        assert!((left - 6.0).abs() < 1e-3);
        // Saving into the live cue carries on in the time left, not 10 s more.
        s.apply(Command::UpdateCue { index: 1 }, 25.5).unwrap();
        assert!((s.playback.fade_status(25.5).unwrap().remaining - left).abs() < 1e-3);
        // With nothing fading, saving starts no fade.
        assert!(!s.fading(32.0));
        s.apply(Command::UpdateCue { index: 1 }, 32.0).unwrap();
        assert!(!s.fading(32.0));
    }

    #[test]
    fn copy_cue_goes_right_below_with_its_own_look() {
        let mut s = session();
        two_cues(&mut s);
        s.apply(
            Command::SetCueFade {
                index: 0,
                fade: 7.0,
            },
            0.0,
        )
        .unwrap();
        // Cue 2 is live; copy cue 1.
        let before = s.look(0.0);
        let live_id = s.current_cue_id();
        s.apply(Command::CopyCue { index: 0 }, 0.0).unwrap();
        let names: Vec<_> = s.show.cues.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Red", "Red copy", "Cue 2"]);
        assert_eq!(s.show.cues[1].fade, 7.0);
        assert_eq!(s.cue_look(1), s.cue_look(0));
        assert_ne!(s.show.cues[1].scene, s.show.cues[0].scene);
        assert_ne!(s.show.cues[1].id, s.show.cues[0].id);
        // The stage and the live cue don't change.
        assert_eq!(s.current_cue_id(), live_id);
        assert_eq!(s.current(), Some(2));
        assert_eq!(s.look(0.0), before);
        // Changing the copy leaves the original alone.
        s.apply(
            Command::RenameCue {
                index: 1,
                name: "Dimmer red".into(),
            },
            0.0,
        )
        .unwrap();
        s.apply(Command::UpdateCue { index: 1 }, 0.0).unwrap();
        assert_eq!(s.show.cues[0].name, "Red");
        assert_eq!(s.cue_look(0)["q12-ll"].intensity, 1.0);
        assert_eq!(s.cue_look(1)["q12-ll"].intensity, 0.0);
        // One undo per edit; the copy itself undoes too.
        for _ in 0..3 {
            s.apply(Command::Undo, 0.0).unwrap();
        }
        assert_eq!(s.show.cues.len(), 2);
        assert_eq!(s.show.scenes.len(), 2);
        assert_eq!(s.current(), Some(1));
    }

    #[test]
    fn copying_the_live_cue_makes_the_copy_next() {
        let mut s = session();
        two_cues(&mut s);
        s.resume_at(Some(s.show.cues[0].id), 1.0);
        s.show.cues[0].name = " ".into();
        s.apply(Command::CopyCue { index: 0 }, 0.0).unwrap();
        assert_eq!(s.show.cues[1].name, "Cue 1 copy");
        assert_eq!(s.current(), Some(0));
        assert_eq!(s.next(), Some(1));
        assert!(s.apply(Command::CopyCue { index: 5 }, 0.0).is_err());
    }

    #[test]
    fn master_and_blackout_reach_the_output() {
        let mut s = session();
        two_cues(&mut s);
        // Cue 2 is live: fresnels at 0.8.
        assert_eq!(s.universe(0.0)[0], 204);
        s.apply(Command::SetMaster { value: 0.5 }, 0.0).unwrap();
        assert_eq!(s.universe(0.0)[0], 102);
        s.apply(Command::SetBlackout { on: true }, 0.0).unwrap();
        assert_eq!(s.universe(0.0)[0], 0);
        s.apply(Command::SetBlackout { on: false }, 0.0).unwrap();
        assert_eq!(s.universe(0.0)[0], 102);
    }

    #[test]
    fn blackout_lets_fades_run_underneath() {
        let mut s = session();
        two_cues(&mut s);
        s.apply(
            Command::GotoCue {
                index: 0,
                fade: None,
            },
            0.0,
        )
        .unwrap();
        s.apply(Command::SetBlackout { on: true }, 1.0).unwrap();
        s.apply(Command::Go, 2.0).unwrap();
        s.apply(Command::SetBlackout { on: false }, 10.0).unwrap();
        assert_eq!(s.universe(10.0)[0], 204);
    }

    fn set_override(s: &mut Session, seconds: Option<f32>, now: f64) {
        s.apply(Command::SetFadeOverride { seconds }, now).unwrap();
    }

    fn goto(s: &mut Session, index: usize, now: f64) {
        s.apply(Command::GotoCue { index, fade: None }, now)
            .unwrap();
    }

    fn fresnel(s: &Session, now: f64) -> f32 {
        s.look(now)["fresnel-l"].intensity
    }

    #[test]
    fn fade_override_times_go_back_and_cue_taps() {
        let mut s = session();
        two_cues(&mut s);
        assert_eq!(s.state().fade_override, None);
        set_override(&mut s, Some(10.0), 0.0);
        assert_eq!(s.state().fade_override, Some(10.0));
        // Tapping cue 1 (saved 3 s) takes 10 s.
        goto(&mut s, 0, 0.0);
        assert!((fresnel(&s, 5.0) - 0.4).abs() < 1e-5);
        assert!(s.fading(9.9));
        // GO (saved 3 s) takes 10 s.
        s.apply(Command::Go, 20.0).unwrap();
        assert!((fresnel(&s, 25.0) - 0.4).abs() < 1e-5);
        assert!((s.frame(25.0).1.fade.unwrap().remaining - 5.0).abs() < 1e-5);
        // Back (1 s) takes 10 s too.
        s.apply(Command::Back, 40.0).unwrap();
        assert!((fresnel(&s, 45.0) - 0.4).abs() < 1e-5);
        assert_eq!(fresnel(&s, 50.0), 0.0);
        // The saved times never change.
        assert!(s.show.cues.iter().all(|c| c.fade == 3.0));
        assert_eq!(s.show.settings.back_fade, 1.0);
    }

    #[test]
    fn fade_override_wins_over_a_set_time() {
        let mut s = session();
        two_cues(&mut s);
        set_override(&mut s, Some(2.0), 0.0);
        s.apply(
            Command::GotoCue {
                index: 0,
                fade: Some(0.0),
            },
            0.0,
        )
        .unwrap();
        assert!((fresnel(&s, 1.0) - 0.4).abs() < 1e-5);
    }

    #[test]
    fn fade_override_gives_a_snap_cue_its_time() {
        let mut s = session();
        two_cues(&mut s);
        s.apply(
            Command::SetCueFade {
                index: 1,
                fade: 0.0,
            },
            0.0,
        )
        .unwrap();
        goto(&mut s, 0, 0.0);
        set_override(&mut s, Some(2.0), 0.0);
        s.apply(Command::Go, 10.0).unwrap();
        assert!((fresnel(&s, 11.0) - 0.4).abs() < 1e-5);
    }

    #[test]
    fn snap_override_cuts_every_fade() {
        let mut s = session();
        two_cues(&mut s);
        goto(&mut s, 0, 0.0);
        set_override(&mut s, Some(0.0), 0.0);
        s.apply(Command::Go, 10.0).unwrap();
        assert_eq!(fresnel(&s, 10.0), 0.8);
        assert!(!s.fading(10.0));
    }

    #[test]
    fn picking_a_time_mid_fade_finishes_the_rest_in_it() {
        let mut s = session();
        two_cues(&mut s);
        goto(&mut s, 0, 0.0);
        // GO over the saved 3 s; a third of the way at 1 s.
        s.apply(Command::Go, 10.0).unwrap();
        let before = s.universe(11.0);
        let level = fresnel(&s, 11.0);
        assert!((level - 0.8 / 3.0).abs() < 1e-5);
        set_override(&mut s, Some(10.0), 11.0);
        // Nothing jumps.
        assert_eq!(s.universe(11.0), before);
        assert_eq!(fresnel(&s, 11.0), level);
        // The other two thirds take 10 s: halfway through them at 16 s.
        assert!((fresnel(&s, 16.0) - (level + 0.8) / 2.0).abs() < 1e-5);
        let fade = s.frame(16.0).1.fade.unwrap();
        assert!((fade.remaining - 5.0).abs() < 1e-5);
        assert!((fade.progress - 2.0 / 3.0).abs() < 1e-5);
        assert!(s.fading(20.9));
        assert_eq!(fresnel(&s, 21.0), 0.8);
    }

    #[test]
    fn picking_the_same_time_again_leaves_a_fade_alone() {
        let mut s = session();
        two_cues(&mut s);
        goto(&mut s, 0, 0.0);
        set_override(&mut s, Some(10.0), 0.0);
        s.apply(Command::Go, 10.0).unwrap();
        set_override(&mut s, Some(10.0), 15.0);
        // Still halfway at 15 s and done at 20 s, not stretched to 25 s.
        assert!((fresnel(&s, 15.0) - 0.4).abs() < 1e-5);
        assert_eq!(fresnel(&s, 20.0), 0.8);
        assert!(!s.fading(20.0));
    }

    #[test]
    fn snap_finishes_a_running_fade() {
        let mut s = session();
        two_cues(&mut s);
        goto(&mut s, 0, 0.0);
        s.apply(Command::Go, 10.0).unwrap();
        set_override(&mut s, Some(0.0), 11.0);
        assert!(!s.fading(11.0));
        assert_eq!(fresnel(&s, 11.0), 0.8);
    }

    #[test]
    fn turning_the_override_off_lets_a_fade_carry_on() {
        let mut s = session();
        two_cues(&mut s);
        goto(&mut s, 0, 0.0);
        set_override(&mut s, Some(10.0), 0.0);
        s.apply(Command::Go, 10.0).unwrap();
        set_override(&mut s, None, 15.0);
        assert_eq!(s.state().fade_override, None);
        // Still the 10 s pace, ending at 20 s.
        assert!((fresnel(&s, 15.0) - 0.4).abs() < 1e-5);
        assert!(s.fading(19.9));
        // The next GO is back to the saved time.
        s.apply(Command::Back, 30.0).unwrap();
        assert!(!s.fading(31.0));
    }

    #[test]
    fn blackout_fades_with_the_override() {
        let mut s = session();
        two_cues(&mut s);
        // Cue 2 is live: fresnels at 0.8, 204 on the output.
        set_override(&mut s, Some(10.0), 0.0);
        s.apply(Command::SetBlackout { on: true }, 0.0).unwrap();
        assert!(s.blackout());
        assert_eq!(s.universe(0.0)[0], 204);
        assert_eq!(s.universe(5.0)[0], 102);
        assert_eq!(s.universe(10.0)[0], 0);
        // The sliders still show the cue's level underneath.
        assert_eq!(s.frame(5.0).1.levels["fresnel-l"].intensity, 0.8);
        // And back on, over 10 s.
        s.apply(Command::SetBlackout { on: false }, 20.0).unwrap();
        assert_eq!(s.universe(25.0)[0], 102);
        assert_eq!(s.universe(30.0)[0], 204);
    }

    #[test]
    fn blackout_turned_off_mid_fade_comes_back_from_where_it_is() {
        let mut s = session();
        two_cues(&mut s);
        set_override(&mut s, Some(10.0), 0.0);
        s.apply(Command::SetBlackout { on: true }, 0.0).unwrap();
        // Halfway down, change your mind: back up from half, over 10 s.
        s.apply(Command::SetBlackout { on: false }, 5.0).unwrap();
        assert_eq!(s.universe(5.0)[0], 102);
        assert_eq!(s.universe(10.0)[0], 153);
        assert_eq!(s.universe(15.0)[0], 204);
        // Pressing it again with nothing changed doesn't restart anything.
        s.apply(Command::SetBlackout { on: false }, 12.0).unwrap();
        assert_eq!(s.universe(15.0)[0], 204);
    }

    #[test]
    fn snap_finishes_a_blackout_that_is_still_fading() {
        let mut s = session();
        two_cues(&mut s);
        set_override(&mut s, Some(10.0), 0.0);
        s.apply(Command::SetBlackout { on: true }, 0.0).unwrap();
        assert_eq!(s.universe(5.0)[0], 102);
        set_override(&mut s, Some(0.0), 5.0);
        assert_eq!(s.universe(5.0)[0], 0);
    }

    #[test]
    fn picking_a_time_mid_blackout_finishes_it_in_that_time() {
        let mut s = session();
        two_cues(&mut s);
        set_override(&mut s, Some(10.0), 0.0);
        s.apply(Command::SetBlackout { on: true }, 0.0).unwrap();
        set_override(&mut s, Some(2.0), 5.0);
        assert_eq!(s.universe(5.0)[0], 102);
        assert_eq!(s.universe(6.0)[0], 51);
        assert_eq!(s.universe(7.0)[0], 0);
    }

    #[test]
    fn with_the_override_off_blackout_cuts() {
        let mut s = session();
        two_cues(&mut s);
        set_override(&mut s, Some(10.0), 0.0);
        set_override(&mut s, None, 0.0);
        s.apply(Command::SetBlackout { on: true }, 1.0).unwrap();
        assert_eq!(s.universe(1.0)[0], 0);
        s.apply(Command::SetBlackout { on: false }, 2.0).unwrap();
        assert_eq!(s.universe(2.0)[0], 204);
    }

    #[test]
    fn fade_override_is_not_part_of_the_show_or_undo() {
        let mut s = session();
        two_cues(&mut s);
        set_override(&mut s, Some(5.0), 0.0);
        let json = serde_json::to_string(&s.show).unwrap();
        assert!(!json.contains("override"));
        s.apply(Command::Undo, 1.0).unwrap();
        assert_eq!(s.fade_override(), Some(5.0));
        assert!(s.state().can_redo);
        let fresh = Session::new(s.show.clone(), Library::builtin());
        assert_eq!(fresh.fade_override(), None);
    }

    #[test]
    fn fade_override_reads_from_json_and_checks_its_time() {
        let c: Command =
            serde_json::from_str(r#"{"type":"set_fade_override","seconds":2}"#).unwrap();
        assert_eq!(c, Command::SetFadeOverride { seconds: Some(2.0) });
        for off in [
            r#"{"type":"set_fade_override","seconds":null}"#,
            r#"{"type":"set_fade_override"}"#,
        ] {
            let c: Command = serde_json::from_str(off).unwrap();
            assert_eq!(c, Command::SetFadeOverride { seconds: None });
        }
        let mut s = session();
        for bad in [-1.0, 601.0, f32::NAN] {
            assert!(
                s.apply(Command::SetFadeOverride { seconds: Some(bad) }, 0.0)
                    .is_err()
            );
        }
        assert_eq!(s.fade_override(), None);
    }

    #[test]
    fn delete_and_move_keep_the_playhead_on_the_same_cue() {
        let mut s = session();
        two_cues(&mut s);
        s.apply(
            Command::RecordCue {
                name: Some("Third".into()),
            },
            0.0,
        )
        .unwrap();
        // List: Red, Cue 2, Third (live).
        s.apply(Command::MoveCue { from: 2, to: 0 }, 0.0).unwrap();
        assert_eq!(s.show.cues[0].name, "Third");
        assert_eq!(s.current(), Some(0));
        s.apply(Command::DeleteCue { index: 2 }, 0.0).unwrap();
        assert_eq!(s.current(), Some(0));
        assert_eq!(s.show.cues.len(), 2);
        assert_eq!(s.show.scenes.len(), 2);
    }

    #[test]
    fn deleting_the_live_cue_settles_on_the_one_before() {
        let mut s = session();
        two_cues(&mut s);
        s.apply(Command::DeleteCue { index: 1 }, 0.0).unwrap();
        assert_eq!(s.current(), Some(0));
    }

    #[test]
    fn undo_and_redo() {
        let mut s = session();
        two_cues(&mut s);
        s.apply(
            Command::RenameCue {
                index: 0,
                name: "Opening".into(),
            },
            0.0,
        )
        .unwrap();
        s.apply(Command::Undo, 0.0).unwrap();
        assert_eq!(s.show.cues[0].name, "Red");
        s.apply(Command::Redo, 0.0).unwrap();
        assert_eq!(s.show.cues[0].name, "Opening");
        // Undo the second record: the live cue goes away, so it fades out.
        s.apply(Command::Undo, 0.0).unwrap();
        s.apply(Command::Undo, 1.0).unwrap();
        assert_eq!(s.show.cues.len(), 1);
        assert_eq!(s.current(), None);
        assert!(s.look(1.0)["fresnel-l"].intensity > 0.7);
        assert_eq!(s.look(3.0)["fresnel-l"].intensity, 0.0);
    }

    #[test]
    fn undo_keeps_the_show_name() {
        let mut s = session();
        two_cues(&mut s);
        s.show.name = "Christmas".into();
        s.apply(Command::Undo, 0.0).unwrap();
        assert_eq!(s.show.name, "Christmas");
        s.apply(Command::Redo, 0.0).unwrap();
        assert_eq!(s.show.name, "Christmas");
        s.apply(
            Command::SetShowName {
                name: "Easter".into(),
            },
            0.0,
        )
        .unwrap();
        s.apply(Command::Undo, 0.0).unwrap();
        assert_eq!(s.show.name, "Easter");
        assert_eq!(s.show.cues.len(), 1);
    }

    #[test]
    fn resume_jumps_with_no_fade() {
        let mut s = session();
        two_cues(&mut s);
        let id = s.show.cues[1].id;
        let mut fresh = Session::new(s.show.clone(), Library::builtin());
        fresh.resume_at(Some(id), 0.7);
        assert_eq!(fresh.current(), Some(1));
        assert_eq!(fresh.look(0.0)["fresnel-l"].intensity, 0.8);
        assert_eq!(fresh.master(), 0.7);
    }

    #[test]
    fn rejects_bad_input() {
        let mut s = session();
        assert!(
            s.apply(
                Command::GotoCue {
                    index: 3,
                    fade: None
                },
                0.0
            )
            .is_err()
        );
        assert!(
            s.apply(
                Command::SetLive {
                    lights: vec!["nope".into()],
                    intensity: Some(1.0),
                    color: None
                },
                0.0
            )
            .is_err()
        );
        assert!(
            s.apply(Command::SetMaster { value: f32::NAN }, 0.0)
                .is_err()
        );
    }

    #[test]
    fn commands_read_from_json() {
        let c: Command = serde_json::from_str(r#"{"type":"go"}"#).unwrap();
        assert_eq!(c, Command::Go);
        let c: Command = serde_json::from_str(r#"{"type":"copy_cue","index":2}"#).unwrap();
        assert_eq!(c, Command::CopyCue { index: 2 });
        let c: Command = serde_json::from_str(
            r#"{"type":"set_live","lights":["q12-ll"],"color":{"r":1,"g":2,"b":3}}"#,
        )
        .unwrap();
        assert_eq!(
            c,
            Command::SetLive {
                lights: vec!["q12-ll".into()],
                intensity: None,
                color: Some(Rgb::new(1, 2, 3))
            }
        );
    }

    fn add(model: &str, mode: &str) -> Command {
        Command::AddLight {
            manufacturer: "Chauvet".into(),
            model: model.into(),
            mode: mode.into(),
            name: None,
            address: None,
            count: None,
            group: None,
            x: None,
            y: None,
        }
    }

    #[test]
    fn add_light_finds_a_free_address() {
        let mut s = session();
        s.apply(add("SlimPAR Q12ILS", "9 Channel"), 0.0).unwrap();
        let l = s.show.lights.last().unwrap();
        assert_eq!(l.address, 54);
        assert_eq!(l.name, "SlimPAR Q12ILS");
        assert!(s.state().info[&l.id].has_color);
        assert!(s.state().patch_problems.is_empty());
    }

    #[test]
    fn add_several_lights_in_a_row() {
        let mut s = Session::new(Show::empty("t"), Library::builtin());
        let cmd = match add("SlimPAR Q12ILS", "4 Channel") {
            Command::AddLight {
                manufacturer,
                model,
                mode,
                ..
            } => Command::AddLight {
                manufacturer,
                model,
                mode,
                name: Some("Back wash".into()),
                address: Some(101),
                count: Some(3),
                group: Some(" Back ".into()),
                x: None,
                y: Some(0.2),
            },
            _ => unreachable!(),
        };
        s.apply(cmd, 0.0).unwrap();
        let names: Vec<_> = s.show.lights.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["Back wash 1", "Back wash 2", "Back wash 3"]);
        let addrs: Vec<_> = s.show.lights.iter().map(|l| l.address).collect();
        assert_eq!(addrs, [101, 105, 109]);
        assert!(
            s.show
                .lights
                .iter()
                .all(|l| l.group.as_deref() == Some("Back"))
        );
        assert!(s.show.lights[0].x < s.show.lights[2].x);
        // One undo takes all three away.
        s.apply(Command::Undo, 0.0).unwrap();
        assert!(s.show.lights.is_empty());
    }

    #[test]
    fn add_light_refuses_overlaps_and_unknown_fixtures() {
        let mut s = session();
        let mut cmd = add("SlimPAR Q12ILS", "9 Channel");
        if let Command::AddLight { address, .. } = &mut cmd {
            *address = Some(2);
        }
        let err = s.apply(cmd, 0.0).unwrap_err();
        assert!(err.contains("overlap"), "{err}");
        let err = s
            .apply(add("SlimPAR Q12ILS", "7 Channel"), 0.0)
            .unwrap_err();
        assert!(err.contains("\"9 Channel\""), "lists the real modes: {err}");
        let err = s.apply(add("Nope 3000", "1"), 0.0).unwrap_err();
        assert!(err.contains("no fixture"), "{err}");
        assert_eq!(s.show.lights.len(), 6);
        assert!(!s.state().can_undo);
    }

    #[test]
    fn add_light_from_qlcplus_library() {
        let mut s = Session::new(Show::empty("t"), Library::full());
        let hit = s
            .lib
            .search("chauvet slimpar 56", 5)
            .into_iter()
            .next()
            .unwrap();
        let mode = hit.modes[0].name.clone();
        s.apply(
            Command::AddLight {
                manufacturer: hit.manufacturer,
                model: hit.model,
                mode,
                name: None,
                address: None,
                count: Some(2),
                group: None,
                x: None,
                y: None,
            },
            0.0,
        )
        .unwrap();
        assert_eq!(s.show.lights.len(), 2);
        assert!(s.state().patch_problems.is_empty());
    }

    #[test]
    fn update_light_moves_and_readdresses() {
        let mut s = session();
        s.apply(
            Command::UpdateLight {
                id: "fresnel-r".into(),
                name: Some("Fresnel right".into()),
                address: Some(100),
                mode: None,
                group: Some("".into()),
                x: Some(2.0),
                y: None,
                beam: None,
                reset_beam: false,
            },
            0.0,
        )
        .unwrap();
        let l = s.show.light("fresnel-r").unwrap();
        assert_eq!(l.address, 100);
        assert_eq!(l.name, "Fresnel right");
        assert_eq!(l.group, None);
        assert_eq!(l.x, 1.0);
        let err = s
            .apply(
                Command::UpdateLight {
                    id: "fresnel-r".into(),
                    name: None,
                    address: Some(12),
                    mode: None,
                    group: None,
                    x: None,
                    y: None,
                    beam: None,
                    reset_beam: false,
                },
                0.0,
            )
            .unwrap_err();
        assert!(err.contains("overlap"), "{err}");
    }

    #[test]
    fn beam_spot_is_set_clamped_undone_and_reset() {
        let mut s = session();
        let aim = |s: &mut Session, beam: Option<Spot>, reset_beam: bool| {
            s.apply(
                Command::UpdateLight {
                    id: "q12-ll".into(),
                    name: None,
                    address: None,
                    mode: None,
                    group: None,
                    x: None,
                    y: None,
                    beam,
                    reset_beam,
                },
                0.0,
            )
        };
        aim(&mut s, Some(Spot { x: 0.4, y: -1.0 }), false).unwrap();
        assert_eq!(
            s.show.light("q12-ll").unwrap().beam,
            Some(Spot { x: 0.4, y: 0.0 })
        );
        assert!(
            aim(
                &mut s,
                Some(Spot {
                    x: f32::NAN,
                    y: 0.5
                }),
                false
            )
            .is_err()
        );
        s.apply(Command::Undo, 0.0).unwrap();
        assert_eq!(s.show.light("q12-ll").unwrap().beam, None);
        s.apply(Command::Redo, 0.0).unwrap();
        aim(&mut s, None, true).unwrap();
        assert_eq!(s.show.light("q12-ll").unwrap().beam, None);
        // Old show files without a beam still load.
        let json = serde_json::to_string(&s.show).unwrap();
        assert!(!json.contains("beam"));
    }

    #[test]
    fn remove_light_takes_it_out_of_scenes() {
        let mut s = session();
        two_cues(&mut s);
        assert!(s.show.scenes[0].levels.contains_key("q12-ll"));
        s.apply(
            Command::RemoveLight {
                id: "q12-ll".into(),
            },
            0.0,
        )
        .unwrap();
        assert!(s.show.light("q12-ll").is_none());
        assert!(
            s.show
                .scenes
                .iter()
                .all(|sc| !sc.levels.contains_key("q12-ll"))
        );
        s.apply(Command::Undo, 0.0).unwrap();
        assert!(s.show.scenes[0].levels.contains_key("q12-ll"));
    }

    fn cable(s: &Session) -> String {
        s.state().cable_order.join(" ")
    }

    fn set_cable(s: &mut Session, order: &str) -> Result<Outcome, String> {
        let lights = order.split_whitespace().map(String::from).collect();
        s.apply(Command::SetCableOrder { lights }, 0.0)
    }

    const BY_ADDRESS: &str = "fresnel-l q12-ll q12-lr q12-rl q12-rr fresnel-r";
    const OTHER_WAY: &str = "fresnel-r q12-rr q12-rl q12-lr q12-ll fresnel-l";

    #[test]
    fn cable_order_is_a_show_edit_that_leaves_the_lights_alone() {
        let mut s = session();
        assert_eq!(cable(&s), BY_ADDRESS);
        let lights = s.show.lights.clone();
        assert!(set_cable(&mut s, OTHER_WAY).unwrap().show_changed);
        assert_eq!(cable(&s), OTHER_WAY);
        // Fader 1 is the first light in `lights`, so that order stays put.
        assert_eq!(s.show.lights, lights);
        assert!(!set_cable(&mut s, OTHER_WAY).unwrap().show_changed);

        s.apply(Command::Undo, 0.0).unwrap();
        assert_eq!(cable(&s), BY_ADDRESS);
        s.apply(Command::Redo, 0.0).unwrap();
        assert_eq!(cable(&s), OTHER_WAY);
        // None goes back to following the addresses.
        assert!(set_cable(&mut s, "").unwrap().show_changed);
        assert_eq!(cable(&s), BY_ADDRESS);
    }

    #[test]
    fn cable_order_needs_every_light_once() {
        let mut s = session();
        for bad in [
            "fresnel-l",
            "fresnel-l fresnel-l q12-lr q12-rl q12-rr fresnel-r",
            "nope q12-ll q12-lr q12-rl q12-rr fresnel-r",
        ] {
            assert!(set_cable(&mut s, bad).is_err(), "{bad}");
        }
        assert!(!s.state().can_undo);
    }

    #[test]
    fn cable_order_follows_added_and_removed_lights() {
        let mut s = session();
        set_cable(&mut s, OTHER_WAY).unwrap();
        // It takes channel 4, but goes on the end of the cable.
        s.apply(add("EVE F-50Z", "3 Channel"), 0.0).unwrap();
        let new = s.show.lights.last().unwrap().id.clone();
        assert_eq!(cable(&s), format!("{OTHER_WAY} {new}"));
        let gone = Command::RemoveLight {
            id: "q12-rl".into(),
        };
        s.apply(gone, 0.0).unwrap();
        assert_eq!(
            cable(&s),
            format!("fresnel-r q12-rr q12-lr q12-ll fresnel-l {new}")
        );
        assert_eq!(s.show.cable_order.len(), s.show.lights.len());
        s.apply(Command::Undo, 0.0).unwrap();
        s.apply(Command::Undo, 0.0).unwrap();
        assert_eq!(cable(&s), OTHER_WAY);
    }

    #[test]
    fn patch_commands_read_from_json() {
        let cmd: Command = serde_json::from_str(
            r#"{"type":"add_light","manufacturer":"Chauvet","model":"EVE F-50Z","mode":"3 Channel"}"#,
        )
        .unwrap();
        assert!(matches!(cmd, Command::AddLight { count: None, .. }));
        let cmd: Command = serde_json::from_str(r#"{"type":"remove_light","id":"x"}"#).unwrap();
        assert_eq!(cmd, Command::RemoveLight { id: "x".into() });
    }

    fn lit(s: &Session, now: f64) -> Vec<String> {
        s.frame(now)
            .1
            .lights
            .into_iter()
            .filter(|l| l.intensity > 0.0)
            .map(|l| l.id)
            .collect()
    }

    fn start_check(s: &mut Session, now: f64) {
        assert!(!s.apply(Command::StartLineCheck, now).unwrap().show_changed);
    }

    fn check(s: &Session) -> LineCheckState {
        s.state().line_check.expect("a line check")
    }

    /// Everything a line check has to leave alone.
    fn underneath(s: &Session, now: f64) -> String {
        let mut state = s.state();
        state.line_check = None;
        let undo = (&s.undo, &s.redo);
        format!("{state:?} {:?} {undo:?} {:?}", s.look(now), s.live)
    }

    fn mark(light: &str) -> Command {
        Command::MarkLineCheck {
            light: light.into(),
            dark: true,
        }
    }

    fn step(from: &str) -> Command {
        Command::StepLineCheck {
            from: from.into(),
            back: false,
        }
    }

    /// Cue 2 live with a live change, master down and blackout on.
    fn busy_stage() -> Session {
        let mut s = session();
        two_cues(&mut s);
        for cmd in [
            Command::SetLive {
                lights: vec!["q12-rr".into()],
                intensity: Some(0.7),
                color: Some(red()),
            },
            Command::SetMaster { value: 0.3 },
            Command::SetBlackout { on: true },
        ] {
            s.apply(cmd, 5.0).unwrap();
        }
        s
    }

    #[test]
    fn line_check_walks_the_lights_in_cable_order() {
        let mut s = session();
        set_cable(&mut s, OTHER_WAY).unwrap();
        start_check(&mut s, 100.0);
        for (i, id) in OTHER_WAY.split_whitespace().enumerate() {
            let t = 100.0 + i as f64 * 2.5;
            assert_eq!(lit(&s, t), [id]);
            let c = check(&s);
            assert_eq!((c.light.as_str(), c.position, c.count), (id, i + 1, 6));
            assert!(!s.tick(t + 2.4));
            assert!(s.tick(t + 2.5));
        }
        // Six lights take 15 seconds, then the stage is back.
        assert!(!s.line_check_running());
        assert_eq!(check(&s).ended, Some(Ended::Finished));
        assert!(lit(&s, 115.0).is_empty());
        s.apply(Command::CloseLineCheck, 120.0).unwrap();
        assert!(s.state().line_check.is_none());
    }

    #[test]
    fn line_check_shows_full_white_whatever_master_and_blackout_say() {
        let mut s = busy_stage();
        assert!(lit(&s, 9.0).is_empty());
        start_check(&mut s, 10.0);
        s.apply(step("fresnel-l"), 10.1).unwrap();
        let (universe, frame) = s.frame(10.2);
        assert_eq!(universe, s.universe(10.2));
        // Q12 at 11: R G B A Macros Strobe Program Dimmer Speed
        assert_eq!(&universe[10..19], &[255, 255, 255, 0, 0, 0, 0, 255, 52]);
        assert_eq!(lit(&s, 10.2), ["q12-ll"]);
        // The sliders keep showing the look underneath.
        assert!((frame.levels["fresnel-l"].intensity - 0.8).abs() < 1e-6);
        // Moving master mid-check is kept for after.
        s.apply(Command::SetMaster { value: 0.5 }, 10.5).unwrap();
        assert_eq!(s.universe(10.6)[17], 255);
        s.apply(Command::StopLineCheck, 11.0).unwrap();
        assert_eq!((s.master(), s.blackout()), (0.5, true));
    }

    #[test]
    fn line_check_puts_the_stage_back_exactly() {
        type End = fn(&mut Session);
        let ends: [(&str, End); 3] = [
            ("stopped", |s| {
                s.apply(Command::StopLineCheck, 60.0).unwrap();
            }),
            ("finished", |s| {
                s.apply(Command::HoldLineCheck { on: false }, 30.0).unwrap();
                // From light 2 of 6, where the mark put it.
                for i in 1..=5 {
                    assert!(s.tick(30.0 + 3.0 * i as f64));
                }
            }),
            ("left on hold", |s| {
                assert!(s.tick(700.0));
                assert_eq!(check(s).ended, Some(Ended::TimedOut));
            }),
        ];
        for (how, end) in ends {
            let mut s = busy_stage();
            let before = underneath(&s, 10.0);
            let universe = s.universe(10.0);
            start_check(&mut s, 10.0);
            s.apply(mark("q12-ll"), 11.0).unwrap();
            s.apply(Command::HoldLineCheck { on: true }, 12.0).unwrap();
            assert_ne!(s.universe(12.0), universe);
            assert_eq!(underneath(&s, 12.0), before, "{how}");
            end(&mut s);
            assert!(!s.line_check_running(), "{how}");
            assert_eq!(underneath(&s, 800.0), before, "{how}");
            assert_eq!(s.universe(800.0), universe, "{how}");
        }
    }

    #[test]
    fn a_fade_carries_on_under_a_line_check() {
        let mut s = session();
        two_cues(&mut s);
        s.resume_at(Some(s.show.cues[0].id), 1.0);
        s.apply(Command::Go, 20.0).unwrap();
        start_check(&mut s, 21.0);
        assert_eq!(lit(&s, 21.0), ["fresnel-l"]);
        s.apply(Command::StopLineCheck, 21.5).unwrap();
        // Halfway up its 3 seconds, as if nothing had happened.
        assert!((s.frame(21.5).1.lights[0].intensity - 0.4).abs() < 0.01);
    }

    #[test]
    fn show_controls_end_a_line_check_and_then_work() {
        let start = |blackout: bool| {
            let mut s = session();
            two_cues(&mut s);
            s.resume_at(Some(s.show.cues[0].id), 1.0);
            s.apply(Command::SetBlackout { on: blackout }, 1.0).unwrap();
            start_check(&mut s, 10.0);
            s
        };
        let goto = |index| Command::GotoCue { index, fade: None };
        for (cmd, current, blackout) in [
            (Command::Go, Some(1), false),
            (Command::Back, None, false),
            (goto(1), Some(1), false),
            (Command::SetBlackout { on: true }, Some(0), true),
        ] {
            let mut s = start(false);
            s.apply(cmd.clone(), 11.0).unwrap();
            assert!(s.state().line_check.is_none(), "{cmd:?}");
            assert_eq!((s.current(), s.blackout()), (current, blackout), "{cmd:?}");
        }
        let mut s = start(true);
        s.apply(Command::SetBlackout { on: false }, 11.0).unwrap();
        assert_eq!(lit(&s, 11.0), ["q12-ll"]);
        // A fade from where the cue was, not from the lit-up check.
        let mut s = start(false);
        s.apply(Command::Go, 11.0).unwrap();
        assert_eq!(lit(&s, 11.0), ["q12-ll"]);
        // At the end of the list GO still gives the stage back.
        let mut s = start(false);
        s.apply(Command::Go, 11.0).unwrap();
        start_check(&mut s, 20.0);
        assert!(s.apply(Command::Go, 21.0).unwrap().ignored);
        assert!(!s.line_check_running());
        assert_eq!(s.current(), Some(1));
        // Start from the top too.
        let mut s = start(false);
        s.reset_to_top(11.0);
        assert_eq!((s.line_check_running(), s.current()), (false, None));
        // One that can't be done changes nothing.
        let mut s = start(false);
        assert!(s.apply(goto(9), 11.0).is_err());
        assert!(s.line_check_running());
    }

    #[test]
    fn going_on_with_the_show_keeps_marked_lights_to_read() {
        let mut s = session();
        two_cues(&mut s);
        start_check(&mut s, 10.0);
        s.apply(mark("fresnel-l"), 11.0).unwrap();
        s.apply(Command::Back, 12.0).unwrap();
        let c = check(&s);
        assert_eq!((c.ended, c.dark.len()), (Some(Ended::Stopped), 1));
        // Stop does nothing now; closing it or a new check clears it.
        s.apply(Command::StopLineCheck, 13.0).unwrap();
        assert!(s.state().line_check.is_some());
        start_check(&mut s, 14.0);
        assert!(check(&s).dark.is_empty());
    }

    #[test]
    fn a_running_line_check_refuses_changes_nobody_can_see() {
        let mut s = busy_stage();
        start_check(&mut s, 10.0);
        let before = underneath(&s, 10.0);
        for cmd in [
            Command::SetLive {
                lights: vec!["q12-ll".into()],
                intensity: Some(1.0),
                color: None,
            },
            Command::ClearLive { lights: None },
            Command::RecordCue { name: None },
            Command::UpdateCue { index: 0 },
        ] {
            let err = s.apply(cmd, 11.0).unwrap_err();
            assert!(err.contains("line check"), "{err}");
        }
        assert_eq!(underneath(&s, 10.0), before);
        assert!(s.line_check_running());
        // A second Start, from another screen, doesn't begin again.
        s.apply(step("fresnel-l"), 11.0).unwrap();
        assert!(s.apply(Command::StartLineCheck, 11.5).unwrap().ignored);
        assert_eq!(check(&s).position, 2);
    }

    #[test]
    fn line_check_follows_the_lights_and_the_show() {
        let remove = |id: &str| Command::RemoveLight { id: id.into() };
        let mut s = session();
        start_check(&mut s, 0.0);
        s.apply(Command::HoldLineCheck { on: true }, 0.5).unwrap();
        s.apply(step("fresnel-l"), 1.0).unwrap();
        // The light it's on goes: it takes the one now in its place.
        s.apply(remove("q12-ll"), 2.0).unwrap();
        assert_eq!(lit(&s, 2.0), ["q12-lr"]);
        assert_eq!((check(&s).position, check(&s).count), (2, 5));
        // Fixing its address mid-check moves what's lit.
        s.apply(
            serde_json::from_str(r#"{"type":"update_light","id":"q12-lr","address":101}"#).unwrap(),
            3.0,
        )
        .unwrap();
        assert_eq!((s.universe(3.0)[107], s.universe(3.0)[27]), (255, 0));
        // By address it's last on the cable now.
        assert_eq!(check(&s).position, 5);
        s.apply(Command::Undo, 4.0).unwrap();
        s.apply(add("EVE F-50Z", "3 Channel"), 5.0).unwrap();
        assert_eq!((check(&s).position, check(&s).count), (3, 6));

        let ids: Vec<String> = s.state().cable_order;
        for id in &ids {
            s.apply(remove(id), 6.0).unwrap();
        }
        assert!(s.state().line_check.is_none());

        // Another show opening ends it, results and all.
        let mut s = session();
        start_check(&mut s, 0.0);
        s.apply(mark("fresnel-l"), 1.0).unwrap();
        s.replace_show(Show::church_rig("other"));
        assert!(s.state().line_check.is_none());
        assert!(!s.tick(100.0));
        assert!(lit(&s, 100.0).is_empty());
    }

    #[test]
    fn line_check_needs_a_light_it_can_bring_up() {
        let mut s = Session::new(Show::empty("t"), Library::builtin());
        let err = s.apply(Command::StartLineCheck, 0.0).unwrap_err();
        assert!(err.contains("no lights"), "{err}");

        let mut s = session();
        for l in &mut s.show.lights {
            if l.id != "q12-rl" {
                l.fixture.model = "Mystery".into();
            }
        }
        start_check(&mut s, 0.0);
        let c = check(&s);
        assert_eq!(
            (c.light.as_str(), c.count, c.skipped.len()),
            ("q12-rl", 1, 5)
        );
        assert_eq!(lit(&s, 0.0), ["q12-rl"]);

        let mut s = session();
        for l in &mut s.show.lights {
            l.fixture.model = "Mystery".into();
        }
        let err = s.apply(Command::StartLineCheck, 0.0).unwrap_err();
        assert!(err.contains("can't bring up"), "{err}");
    }

    #[test]
    fn line_check_is_plain_json() {
        for cmd in [
            r#"{"type":"start_line_check"}"#,
            r#"{"type":"hold_line_check","on":true}"#,
            r#"{"type":"step_line_check","from":"fresnel-l"}"#,
            r#"{"type":"step_line_check","from":"fresnel-l","back":true}"#,
            r#"{"type":"mark_line_check","light":"fresnel-l","dark":true}"#,
            r#"{"type":"stop_line_check"}"#,
            r#"{"type":"close_line_check"}"#,
            r#"{"type":"set_cable_order","lights":["fresnel-l"]}"#,
        ] {
            serde_json::from_str::<Command>(cmd).unwrap_or_else(|e| panic!("{cmd}: {e}"));
        }
        let mut s = session();
        start_check(&mut s, 0.0);
        s.apply(mark("q12-ll"), 1.0).unwrap();
        let json = serde_json::to_value(check(&s)).unwrap();
        assert_eq!(json["ended"], serde_json::Value::Null);
        assert_eq!(
            json["dark"],
            serde_json::json!([{ "light": "q12-ll", "look_at": "cable", "before": "fresnel-l" }])
        );
    }
}
