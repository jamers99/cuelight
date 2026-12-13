//! Turn a look into the 512 DMX values, and turn DMX values back into what
//! the simulator draws.

use serde::Serialize;

use crate::fixture::{Library, Role};
use crate::playback::Look;
use crate::show::{LightLevel, Show};

pub const UNIVERSE_SIZE: usize = 512;
pub type Universe = [u8; UNIVERSE_SIZE];

fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn scale(c: u8, by: f32) -> u8 {
    (c as f32 * by.clamp(0.0, 1.0)).round() as u8
}

/// Work out every channel.
///
/// `master` (0 to 1) scales every light's intensity; `blackout` zeroes it.
/// Lights with a dimmer channel put intensity there; lights without one get
/// their colors scaled instead. Channels the app doesn't drive sit at their
/// safe default.
pub fn render(show: &Show, lib: &Library, look: &Look, master: f32, blackout: bool) -> Universe {
    let mut out = [0u8; UNIVERSE_SIZE];
    let factor = if blackout {
        0.0
    } else {
        master.clamp(0.0, 1.0)
    };
    for light in &show.lights {
        let Some(channels) = lib.channels_for(&light.fixture) else {
            continue;
        };
        let level = look.get(&light.id).copied().unwrap_or(LightLevel::OFF);
        let intensity = level.intensity * factor;
        let has_dimmer = channels.iter().any(|c| c.role() == Role::Dimmer);
        let color_scale = if has_dimmer { 1.0 } else { intensity };
        for (offset, ch) in channels.iter().enumerate() {
            let addr = light.address as usize - 1 + offset;
            if addr >= UNIVERSE_SIZE {
                break;
            }
            out[addr] = match ch.role() {
                Role::Dimmer => to_u8(intensity),
                Role::Red => scale(level.color.r, color_scale),
                Role::Green => scale(level.color.g, color_scale),
                Role::Blue => scale(level.color.b, color_scale),
                _ => ch.safe_default(),
            };
        }
    }
    out
}

/// What the simulator draws for one light.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SimLight {
    pub id: String,
    /// The color it puts out at full, 0 to 255 each.
    pub r: u8,
    pub g: u8,
    pub b: u8,
    /// How bright, 0 to 1.
    pub intensity: f32,
    pub strobe: bool,
}

/// Warm white for lights with no color channels (the fresnels).
const WARM_WHITE: (f32, f32, f32) = (255.0, 214.0, 170.0);
/// What the amber LED adds.
const AMBER: (f32, f32, f32) = (255.0, 160.0, 0.0);

/// Read the DMX values back through each light's channels, so the simulator
/// shows exactly what the real lights would.
pub fn simulate(show: &Show, lib: &Library, universe: &Universe) -> Vec<SimLight> {
    show.lights
        .iter()
        .map(|light| {
            let mut sim = SimLight {
                id: light.id.clone(),
                r: 0,
                g: 0,
                b: 0,
                intensity: 0.0,
                strobe: false,
            };
            let Some(channels) = lib.channels_for(&light.fixture) else {
                return sim;
            };
            let mut dimmer: Option<f32> = None;
            let (mut r, mut g, mut b) = (0.0f32, 0.0f32, 0.0f32);
            let mut has_color = false;
            for (offset, ch) in channels.iter().enumerate() {
                let addr = light.address as usize - 1 + offset;
                let Some(&v) = universe.get(addr) else { break };
                let f = v as f32;
                match ch.role() {
                    Role::Dimmer => dimmer = Some(f / 255.0),
                    Role::Red => {
                        has_color = true;
                        r += f;
                    }
                    Role::Green => {
                        has_color = true;
                        g += f;
                    }
                    Role::Blue => {
                        has_color = true;
                        b += f;
                    }
                    Role::Amber => {
                        has_color = true;
                        let a = f / 255.0;
                        r += AMBER.0 * a;
                        g += AMBER.1 * a;
                        b += AMBER.2 * a;
                    }
                    Role::White => {
                        has_color = true;
                        r += f;
                        g += f;
                        b += f;
                    }
                    Role::Strobe => sim.strobe = ch.is_strobing(v),
                    Role::Other => {}
                }
            }
            if !has_color {
                (r, g, b) = WARM_WHITE;
            }
            // Normalize the color to full, and fold its level into intensity.
            let peak = r.max(g).max(b);
            let color_level = if has_color {
                (peak / 255.0).min(1.0)
            } else {
                1.0
            };
            if peak > 0.0 {
                sim.r = (r / peak * 255.0).round() as u8;
                sim.g = (g / peak * 255.0).round() as u8;
                sim.b = (b / peak * 255.0).round() as u8;
            }
            sim.intensity = dimmer.unwrap_or(1.0) * color_level;
            sim
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::show::Rgb;

    fn look(id: &str, intensity: f32, color: Rgb) -> Look {
        let show = Show::church_rig("t");
        let mut l = crate::playback::dark(&show);
        l.insert(id.into(), LightLevel::new(intensity, color));
        l
    }

    #[test]
    fn dark_look_still_sets_safe_defaults() {
        let show = Show::church_rig("t");
        let lib = Library::builtin();
        let u = render(&show, &lib, &crate::playback::dark(&show), 1.0, false);
        // Q12 at 11: Dimmer Speed (ch 19) at "mode off".
        assert_eq!(u[18], 52);
        // Fresnel at 1: Dimmer Speed (ch 3) at "mode off".
        assert_eq!(u[2], 52);
        assert!(u[..2].iter().all(|&v| v == 0));
    }

    #[test]
    fn q12_gets_color_and_dimmer() {
        let show = Show::church_rig("t");
        let lib = Library::builtin();
        let u = render(
            &show,
            &lib,
            &look("q12-ll", 0.5, Rgb::new(255, 128, 0)),
            1.0,
            false,
        );
        // Q12 at 11: R G B A Macros Strobe Program Dimmer Speed
        assert_eq!(&u[10..19], &[255, 128, 0, 0, 0, 0, 0, 128, 52]);
    }

    #[test]
    fn master_and_blackout_scale_intensity() {
        let show = Show::church_rig("t");
        let lib = Library::builtin();
        let l = look("fresnel-r", 1.0, Rgb::WHITE);
        assert_eq!(render(&show, &lib, &l, 1.0, false)[50], 255);
        assert_eq!(render(&show, &lib, &l, 0.5, false)[50], 128);
        assert_eq!(render(&show, &lib, &l, 1.0, true)[50], 0);
    }

    #[test]
    fn lights_without_a_dimmer_scale_their_color() {
        let mut show = Show::church_rig("t");
        show.lights[1].fixture.mode = "4 Channel".into();
        let lib = Library::builtin();
        let u = render(
            &show,
            &lib,
            &look("q12-ll", 0.5, Rgb::new(255, 0, 100)),
            1.0,
            false,
        );
        assert_eq!(&u[10..14], &[128, 0, 50, 0]);
    }

    #[test]
    fn simulator_reads_back_what_was_sent() {
        let show = Show::church_rig("t");
        let lib = Library::builtin();
        let mut l = look("q12-rr", 0.5, Rgb::new(255, 0, 0));
        l.insert("fresnel-l".into(), LightLevel::new(1.0, Rgb::WHITE));
        let u = render(&show, &lib, &l, 1.0, false);
        let sim = simulate(&show, &lib, &u);
        let q = sim.iter().find(|s| s.id == "q12-rr").unwrap();
        assert_eq!((q.r, q.g, q.b), (255, 0, 0));
        assert!((q.intensity - 128.0 / 255.0).abs() < 1e-6);
        let f = sim.iter().find(|s| s.id == "fresnel-l").unwrap();
        assert_eq!((f.r, f.g, f.b), (255, 214, 170));
        assert_eq!(f.intensity, 1.0);
        let off = sim.iter().find(|s| s.id == "q12-ll").unwrap();
        assert_eq!(off.intensity, 0.0);
        assert!(!off.strobe);
    }

    #[test]
    fn simulator_sees_strobe() {
        let show = Show::church_rig("t");
        let lib = Library::builtin();
        let mut u = [0u8; UNIVERSE_SIZE];
        u[15] = 200; // Q12 at 11, channel 6 = Strobe
        let sim = simulate(&show, &lib, &u);
        assert!(sim[1].strobe);
    }
}
