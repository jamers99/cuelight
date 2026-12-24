//! The show: the patched lights, the scenes and the cue list.
//!
//! This is what gets saved to the show file.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::fixture::FixtureRef;

pub const SHOW_FILE_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const WHITE: Rgb = Rgb {
        r: 255,
        g: 255,
        b: 255,
    };

    pub fn new(r: u8, g: u8, b: u8) -> Self {
        Rgb { r, g, b }
    }
}

impl Default for Rgb {
    fn default() -> Self {
        Rgb::WHITE
    }
}

/// How one light looks: how bright (0 to 1) and what color.
///
/// Lights with no color (the fresnels) ignore `color`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LightLevel {
    pub intensity: f32,
    #[serde(default)]
    pub color: Rgb,
}

impl LightLevel {
    pub const OFF: LightLevel = LightLevel {
        intensity: 0.0,
        color: Rgb::WHITE,
    };

    pub fn new(intensity: f32, color: Rgb) -> Self {
        LightLevel {
            intensity: intensity.clamp(0.0, 1.0),
            color,
        }
    }
}

impl Default for LightLevel {
    fn default() -> Self {
        LightLevel::OFF
    }
}

/// A light in the rig: its name, what kind it is, where it's patched and
/// where it sits on the stage drawing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Light {
    pub id: String,
    pub name: String,
    pub fixture: FixtureRef,
    /// First DMX channel, 1 to 512.
    pub address: u16,
    /// Spot on the stage drawing, 0 to 1 across (audience left to right).
    pub x: f32,
    /// Spot on the stage drawing, 0 (back) to 1 (front edge).
    pub y: f32,
    /// A name for picking lights together, like "Left stand".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Where the beam lands on the stage drawing, in the same 0 to 1 units as
    /// `x` and `y`. None draws it a little upstage of the light.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beam: Option<Spot>,
}

impl Light {
    /// Where the beam lands: the saved spot, or by default a little upstage
    /// of the light and pulled toward center. The screens draw the same
    /// default (`ui/src/lib/lights.ts`).
    pub fn beam_spot(&self) -> Spot {
        self.beam.unwrap_or(Spot {
            x: self.x + (0.5 - self.x) * 0.12,
            y: (self.y - 0.378).max(0.297),
        })
    }
}

/// A point on the stage drawing, 0 to 1 across and 0 (back) to 1 (front).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
}

pub type SceneId = u32;
pub type CueId = u32;

/// A saved look: color and brightness per light. Lights not listed are off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub id: SceneId,
    pub name: String,
    pub levels: BTreeMap<String, LightLevel>,
}

/// A step in the cue list: plays a scene with a fade time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cue {
    pub id: CueId,
    pub name: String,
    pub scene: SceneId,
    /// Seconds.
    pub fade: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Fade time for Back, in seconds.
    pub back_fade: f32,
    /// Fade time given to newly recorded cues, in seconds.
    pub default_fade: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            back_fade: 1.0,
            default_fade: 3.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Show {
    pub version: u32,
    pub name: String,
    pub lights: Vec<Light>,
    /// The lights' ids in the order the DMX cable reaches them, from the
    /// ENTTEC box. Empty (as in older files) means by address. Read it with
    /// [`Show::cable_order`], which copes with ids that are missing or gone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cable_order: Vec<String>,
    pub scenes: Vec<Scene>,
    pub cues: Vec<Cue>,
    #[serde(default)]
    pub settings: Settings,
    pub next_id: u32,
}

impl Show {
    pub fn empty(name: &str) -> Self {
        Show {
            version: SHOW_FILE_VERSION,
            name: name.to_string(),
            lights: Vec::new(),
            cable_order: Vec::new(),
            scenes: Vec::new(),
            cues: Vec::new(),
            settings: Settings::default(),
            next_id: 1,
        }
    }

    /// James's church rig: two fresnels on the outer ends of the stands and
    /// four Q12 ILS between them, addressed audience left to right. Sample
    /// data for tests only: a first run starts with an empty stage. The
    /// browser tests load the same rig from `ui/tests/church-rig.json`.
    pub fn church_rig(name: &str) -> Self {
        let q12 = |mode: &str| FixtureRef {
            manufacturer: "Chauvet".into(),
            model: "SlimPAR Q12ILS".into(),
            mode: mode.into(),
        };
        let fresnel = FixtureRef {
            manufacturer: "Chauvet".into(),
            model: "EVE F-50Z".into(),
            mode: "3 Channel".into(),
        };
        let light = |id: &str, name: &str, fixture: FixtureRef, address: u16, x: f32| Light {
            id: id.into(),
            name: name.into(),
            fixture,
            address,
            x,
            y: 0.9,
            group: Some(if x < 0.5 { "Left stand" } else { "Right stand" }.into()),
            beam: None,
        };
        let mut show = Show::empty(name);
        show.lights = vec![
            light("fresnel-l", "Fresnel L", fresnel.clone(), 1, 0.07),
            light("q12-ll", "Left stand, left", q12("9 Channel"), 11, 0.17),
            light("q12-lr", "Left stand, right", q12("9 Channel"), 21, 0.27),
            light("q12-rl", "Right stand, left", q12("9 Channel"), 31, 0.73),
            light("q12-rr", "Right stand, right", q12("9 Channel"), 41, 0.83),
            light("fresnel-r", "Fresnel R", fresnel, 51, 0.93),
        ];
        show
    }

    pub fn take_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn scene(&self, id: SceneId) -> Option<&Scene> {
        self.scenes.iter().find(|s| s.id == id)
    }

    pub fn scene_mut(&mut self, id: SceneId) -> Option<&mut Scene> {
        self.scenes.iter_mut().find(|s| s.id == id)
    }

    pub fn light(&self, id: &str) -> Option<&Light> {
        self.lights.iter().find(|l| l.id == id)
    }

    /// Every light once, in the order the DMX cable reaches them: the saved
    /// order, then any light it leaves out, by address.
    pub fn cable_order(&self) -> Vec<&Light> {
        let mut order: Vec<&Light> = Vec::with_capacity(self.lights.len());
        for light in self.cable_order.iter().filter_map(|id| self.light(id)) {
            if !order.iter().any(|l| l.id == light.id) {
                order.push(light);
            }
        }
        let mut rest: Vec<&Light> = self
            .lights
            .iter()
            .filter(|l| !order.iter().any(|o| o.id == l.id))
            .collect();
        rest.sort_by_key(|l| l.address);
        order.extend(rest);
        order
    }

    /// Drop scenes no cue uses.
    pub fn prune_scenes(&mut self) {
        let used: Vec<SceneId> = self.cues.iter().map(|c| c.scene).collect();
        self.scenes.retain(|s| used.contains(&s.id));
    }

    /// Basic checks after loading a file.
    pub fn validate(&self) -> Result<(), String> {
        if self.version > SHOW_FILE_VERSION {
            return Err(format!(
                "this show file was made by a newer version of the app (file version {}, this app reads up to {})",
                self.version, SHOW_FILE_VERSION
            ));
        }
        let mut ids = std::collections::BTreeSet::new();
        for l in &self.lights {
            if !ids.insert(&l.id) {
                return Err(format!("two lights share the id \"{}\"", l.id));
            }
            if !(1..=512).contains(&l.address) {
                return Err(format!(
                    "{} has address {}, outside 1 to 512",
                    l.name, l.address
                ));
            }
        }
        for c in &self.cues {
            if self.scene(c.scene).is_none() {
                return Err(format!("cue \"{}\" points at a missing scene", c.name));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn church_rig_is_patched_like_the_real_one() {
        let show = Show::church_rig("Test");
        let addrs: Vec<_> = show.lights.iter().map(|l| l.address).collect();
        assert_eq!(addrs, [1, 11, 21, 31, 41, 51]);
        assert!(show.validate().is_ok());
    }

    #[test]
    fn browser_tests_start_from_the_same_rig() {
        let file: Show =
            serde_json::from_str(include_str!("../../../ui/tests/church-rig.json")).unwrap();
        assert_eq!(file, Show::church_rig("My show"));
    }

    #[test]
    fn round_trips_through_json() {
        let mut show = Show::church_rig("Nehemiah");
        let id = show.take_id();
        show.scenes.push(Scene {
            id,
            name: "Warm".into(),
            levels: [("fresnel-l".to_string(), LightLevel::new(0.5, Rgb::WHITE))].into(),
        });
        let json = serde_json::to_string_pretty(&show).unwrap();
        let back: Show = serde_json::from_str(&json).unwrap();
        assert_eq!(back, show);
    }

    fn cable_ids(show: &Show) -> Vec<&str> {
        show.cable_order().iter().map(|l| l.id.as_str()).collect()
    }

    #[test]
    fn cable_order_defaults_to_the_addresses() {
        // A show file from before there was a cable order.
        let old = include_str!("../../../ui/tests/church-rig.json");
        assert!(!old.contains("cable_order"));
        let mut show: Show = serde_json::from_str(old).unwrap();
        assert!(show.validate().is_ok());
        show.lights.reverse();
        assert_eq!(
            cable_ids(&show),
            [
                "fresnel-l",
                "q12-ll",
                "q12-lr",
                "q12-rl",
                "q12-rr",
                "fresnel-r"
            ]
        );
        // It follows the addresses until someone sets an order, and an unset
        // order isn't written.
        show.lights
            .iter_mut()
            .find(|l| l.id == "q12-ll")
            .unwrap()
            .address = 100;
        assert_eq!(cable_ids(&show).last(), Some(&"q12-ll"));
        assert!(
            !serde_json::to_string(&show)
                .unwrap()
                .contains("cable_order")
        );
    }

    #[test]
    fn cable_order_copes_with_missing_and_extra_ids() {
        let mut show = Show::church_rig("x");
        show.cable_order = ["fresnel-r", "gone", "q12-rl", "fresnel-r"]
            .map(String::from)
            .to_vec();
        assert_eq!(
            cable_ids(&show),
            [
                "fresnel-r",
                "q12-rl",
                "fresnel-l",
                "q12-ll",
                "q12-lr",
                "q12-rr"
            ]
        );
        let json = serde_json::to_string(&show).unwrap();
        let back: Show = serde_json::from_str(&json).unwrap();
        assert_eq!(back, show);
    }

    #[test]
    fn rejects_newer_files() {
        let mut show = Show::empty("x");
        show.version = SHOW_FILE_VERSION + 1;
        assert!(show.validate().unwrap_err().contains("newer version"));
    }

    #[test]
    fn rejects_bad_addresses() {
        let mut show = Show::church_rig("x");
        show.lights[0].address = 600;
        assert!(show.validate().is_err());
    }
}
