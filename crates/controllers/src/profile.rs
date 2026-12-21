//! Controller profile files.

use std::collections::BTreeMap;
use std::path::Path;

use engine::show::Rgb;
use serde::{Deserialize, Serialize};

/// The profiles that ship with the app: (file name, contents).
pub const BUNDLED: &[(&str, &str)] = &[(
    "apc-mini-mk2.json",
    include_str!("../profiles/apc-mini-mk2.json"),
)];

/// A pad light: (MIDI channel, velocity). The channel usually sets how it
/// lights (dim, full, pulsing) and the velocity its color. A missing
/// velocity means "the control's own `pad_color`".
pub type Led = (u8, Option<u8>);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    /// Shown in the app, like "APC mini mk2".
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manufacturer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    pub ports: Ports,
    /// What the controls do, shown under the on-screen controller.
    #[serde(default)]
    pub help: Vec<Help>,
    /// How to light each kind of control: action name, then state, then the
    /// light. A state that isn't listed means "off".
    #[serde(default)]
    pub feedback: BTreeMap<String, BTreeMap<String, Led>>,
    /// Velocity to color, for drawing the controller on screen.
    #[serde(default)]
    pub palette: BTreeMap<String, String>,
    /// What each MIDI channel does to a pad light ("25%", "pulse 4",
    /// "blink 8"), for drawing the controller on screen.
    #[serde(default)]
    pub channel_looks: Vec<String>,
    pub controls: Vec<Control>,
}

/// How to find the controller among the MIDI ports.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ports {
    /// A port whose name contains this (any case) is this controller.
    #[serde(rename = "match")]
    pub matches: String,
    /// When it has several ports, take the one whose name contains this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefer: Option<String>,
    /// And never one whose name contains any of these.
    #[serde(default)]
    pub avoid: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Help {
    pub label: String,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A pad with a colored light.
    Pad,
    /// A button with a one-color light (or none).
    Button,
    /// A fader or knob.
    Fader,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Control {
    pub name: String,
    pub kind: Kind,
    /// Pads and buttons send a note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<u8>,
    /// Faders send a control change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cc: Option<u8>,
    /// Where it sits when drawn on screen: column, row.
    pub at: [u8; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<Action>,
    /// The velocity that lights this pad in its own color (color pads).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pad_color: Option<u8>,
    /// A one-color button's light color, for drawing it on screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub led: Option<String>,
}

/// What a control does in the show. Numbers count from 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Go,
    Back,
    ClearLive,
    /// Turns blackout on or off.
    Blackout,
    /// Held with a pick-light button, adds that light to the pick or takes
    /// it out.
    Shift,
    PreviousPage,
    NextPage,
    /// A fader for the master level.
    Master,
    /// Jumps to cue n on the current page of cues.
    Cue(usize),
    /// Colors the picked lights ("#ff0000").
    Color(String),
    /// Picks light n for the color pads (only it, unless Shift is held).
    PickLight(usize),
    /// A fader for light n.
    LightLevel(usize),
}

impl Action {
    /// The name used in `feedback`.
    pub fn key(&self) -> &'static str {
        match self {
            Action::Go => "go",
            Action::Back => "back",
            Action::ClearLive => "clear_live",
            Action::Blackout => "blackout",
            Action::Shift => "shift",
            Action::PreviousPage => "previous_page",
            Action::NextPage => "next_page",
            Action::Master => "master",
            Action::Cue(_) => "cue",
            Action::Color(_) => "color",
            Action::PickLight(_) => "pick_light",
            Action::LightLevel(_) => "light_level",
        }
    }

    fn is_fader(&self) -> bool {
        matches!(self, Action::Master | Action::LightLevel(_))
    }
}

/// "#ff8000" (or "ff8000") to a color.
pub fn parse_color(text: &str) -> Option<Rgb> {
    let hex = text.strip_prefix('#').unwrap_or(text);
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some(Rgb::new(byte(0)?, byte(2)?, byte(4)?))
}

impl Profile {
    /// Reads a profile and checks it makes sense.
    pub fn parse(text: &str) -> Result<Profile, String> {
        let profile: Profile = serde_json::from_str(text).map_err(|e| e.to_string())?;
        profile.check()?;
        Ok(profile)
    }

    /// The profiles that ship with the app.
    pub fn bundled() -> Vec<Profile> {
        BUNDLED
            .iter()
            .map(|(file, text)| {
                Profile::parse(text).unwrap_or_else(|e| panic!("bundled {file}: {e}"))
            })
            .collect()
    }

    /// The bundled profiles plus every `*.json` in `dir`. A file with the
    /// same name as a bundled profile replaces it. Files that can't be read
    /// are left out and explained in the second list.
    pub fn load(dir: &Path) -> (Vec<Profile>, Vec<String>) {
        let mut profiles = Profile::bundled();
        let mut problems = Vec::new();
        let Ok(entries) = std::fs::read_dir(dir) else {
            return (profiles, problems);
        };
        let mut files: Vec<_> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        files.sort();
        for file in files {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            match std::fs::read_to_string(&file)
                .map_err(|e| e.to_string())
                .and_then(|t| Profile::parse(&t))
            {
                Ok(p) => {
                    profiles.retain(|q| q.name != p.name);
                    profiles.push(p);
                }
                Err(e) => problems.push(format!("{name}: {e}")),
            }
        }
        (profiles, problems)
    }

    /// How many cues one page of cue pads holds.
    pub fn cues_per_page(&self) -> usize {
        self.controls
            .iter()
            .filter_map(|c| match c.action {
                Some(Action::Cue(n)) => Some(n),
                _ => None,
            })
            .max()
            .unwrap_or(0)
    }

    fn check(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("the profile needs a name".into());
        }
        if self.ports.matches.trim().is_empty() {
            return Err("ports.match can't be empty".into());
        }
        let mut notes = std::collections::BTreeSet::new();
        let mut ccs = std::collections::BTreeSet::new();
        for c in &self.controls {
            let what = &c.name;
            match (c.kind, c.note, c.cc) {
                (Kind::Fader, None, Some(cc)) if cc < 128 => {
                    if !ccs.insert(cc) {
                        return Err(format!("{what}: fader number {cc} is used twice"));
                    }
                }
                (Kind::Fader, _, _) => {
                    return Err(format!(
                        "{what}: a fader needs a cc from 0 to 127 and no note"
                    ));
                }
                (_, Some(note), None) if note < 128 => {
                    if !notes.insert(note) {
                        return Err(format!("{what}: note {note} is used twice"));
                    }
                }
                _ => {
                    return Err(format!(
                        "{what}: a pad or button needs a note from 0 to 127 and no cc"
                    ));
                }
            }
            if let Some(a) = &c.action {
                if a.is_fader() != (c.kind == Kind::Fader) {
                    return Err(format!(
                        "{what}: \"{}\" goes on a {}",
                        a.key(),
                        if a.is_fader() {
                            "fader"
                        } else {
                            "pad or button"
                        }
                    ));
                }
                match a {
                    Action::Cue(0) | Action::PickLight(0) | Action::LightLevel(0) => {
                        return Err(format!("{what}: numbers count from 1"));
                    }
                    Action::Color(text) if parse_color(text).is_none() => {
                        return Err(format!("{what}: \"{text}\" isn't a color like #ff0000"));
                    }
                    _ => {}
                }
            }
            if c.pad_color.is_some_and(|v| v > 127) {
                return Err(format!("{what}: pad_color goes up to 127"));
            }
        }
        for (action, states) in &self.feedback {
            for (state, (ch, vel)) in states {
                if *ch > 15 || vel.is_some_and(|v| v > 127) {
                    return Err(format!(
                        "feedback {action}.{state}: channel goes up to 15 and velocity to 127"
                    ));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_apc_mini_mk2_profile_reads() {
        let p = &Profile::bundled()[0];
        assert_eq!(p.name, "APC mini mk2");
        assert_eq!(p.controls.len(), 64 + 8 + 8 + 1 + 9);
        assert_eq!(p.cues_per_page(), 48);
        // Bottom-left pad is note 0, top-right note 63.
        let pad = |x: u8, y: u8| p.controls.iter().find(|c| c.at == [x, y]).unwrap();
        assert_eq!(pad(0, 7).note, Some(0));
        assert_eq!(pad(7, 0).note, Some(63));
        assert_eq!(pad(0, 0).action, Some(Action::Cue(1)));
        assert_eq!(pad(5, 7).action, Some(Action::Go));
        assert_eq!(pad(8, 9).cc, Some(56));
    }

    #[test]
    fn profiles_round_trip() {
        let p = &Profile::bundled()[0];
        let text = serde_json::to_string(p).unwrap();
        assert_eq!(&Profile::parse(&text).unwrap(), p);
    }

    #[test]
    fn bad_profiles_are_explained() {
        let base = r##"{"name":"X","ports":{"match":"x"},"controls":[CONTROLS]}"##;
        let bad = |c: &str| Profile::parse(&base.replace("CONTROLS", c)).unwrap_err();
        assert!(bad(r#"{"name":"A","kind":"pad","cc":1,"at":[0,0]}"#).contains("needs a note"));
        assert!(bad(
            r#"{"name":"A","kind":"pad","note":1,"at":[0,0]},{"name":"B","kind":"pad","note":1,"at":[1,0]}"#
        )
        .contains("used twice"));
        assert!(
            bad(r#"{"name":"A","kind":"fader","cc":1,"at":[0,0],"action":"go"}"#)
                .contains("pad or button")
        );
        assert!(
            bad(r#"{"name":"A","kind":"pad","note":1,"at":[0,0],"action":{"cue":0}}"#)
                .contains("count from 1")
        );
        assert!(
            bad(r#"{"name":"A","kind":"pad","note":1,"at":[0,0],"action":{"color":"red"}}"#)
                .contains("isn't a color")
        );
        assert!(Profile::parse("{").is_err());
    }

    #[test]
    fn a_profile_file_replaces_the_bundled_one() {
        let dir = std::env::temp_dir().join(format!("controllers-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut mine = Profile::bundled()[0].clone();
        mine.help.clear();
        std::fs::write(dir.join("mine.json"), serde_json::to_string(&mine).unwrap()).unwrap();
        std::fs::write(dir.join("broken.json"), "{").unwrap();
        std::fs::write(dir.join("notes.txt"), "not a profile").unwrap();
        let (profiles, problems) = Profile::load(&dir);
        assert_eq!(profiles, vec![mine]);
        assert_eq!(problems.len(), 1);
        assert!(problems[0].starts_with("broken.json"));
        std::fs::remove_dir_all(&dir).unwrap();
        // A missing folder is fine.
        assert_eq!(Profile::load(&dir).0, Profile::bundled());
    }

    #[test]
    fn colors_parse() {
        assert_eq!(parse_color("#ff8000"), Some(Rgb::new(255, 128, 0)));
        assert_eq!(parse_color("00ff00"), Some(Rgb::new(0, 255, 0)));
        assert_eq!(parse_color("#fff"), None);
        assert_eq!(parse_color("#ééé"), None);
    }
}
