//! Turn a look into the 512 DMX values, and turn DMX values back into what
//! the simulator draws.

use serde::Serialize;

use crate::fixture::{Library, Role};
use crate::playback::Look;
use crate::show::{Light, LightLevel, Rgb, Show};

pub const UNIVERSE_SIZE: usize = 512;
pub type Universe = [u8; UNIVERSE_SIZE];

fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn scale_u8(c: u8, by: f32) -> u8 {
    (c as f32 * by.clamp(0.0, 1.0)).round() as u8
}

/// Work out every channel.
///
/// `scale` (0 to 1) multiplies every light's intensity: the master times
/// the blackout mask, so 0 is dark. Lights with a dimmer channel put intensity there; lights without one get
/// their colors scaled instead. Channels the app doesn't drive sit at their
/// safe default.
pub fn render(show: &Show, lib: &Library, look: &Look, scale: f32) -> Universe {
    let mut out = [0u8; UNIVERSE_SIZE];
    let factor = scale.clamp(0.0, 1.0);
    for light in &show.lights {
        let mut level = look.get(&light.id).copied().unwrap_or(LightLevel::OFF);
        level.intensity *= factor;
        draw(light, lib, level, &mut out);
    }
    out
}

/// One light up at full, white if it does color, and every other light dark.
/// Master and blackout have no say: this is for seeing whether it works.
pub fn render_solo(show: &Show, lib: &Library, id: &str) -> Universe {
    let mut out = render(show, lib, &Look::new(), 0.0);
    // Last, so a light that shares its channels by mistake can't darken it.
    if let Some(light) = show.light(id) {
        draw(light, lib, LightLevel::new(1.0, Rgb::WHITE), &mut out);
    }
    out
}

/// The app can bring this light up: its fixture is in the library and has a
/// dimmer or color channels the app drives.
pub fn can_light(light: &Light, lib: &Library) -> bool {
    let mut alone = Show::empty("");
    alone.lights.push(light.clone());
    let universe = render_solo(&alone, lib, &light.id);
    lib.channels_for(&light.fixture).is_some()
        && simulate(&alone, lib, &universe)
            .iter()
            .any(|l| l.intensity > 0.0)
}

/// Write one light's channels at this level.
fn draw(light: &Light, lib: &Library, level: LightLevel, out: &mut Universe) {
    let Some(channels) = lib.channels_for(&light.fixture) else {
        return;
    };
    let has_dimmer = channels.iter().any(|c| c.role() == Role::Dimmer);
    let color_scale = if has_dimmer { 1.0 } else { level.intensity };
    for (offset, ch) in channels.iter().enumerate() {
        let addr = light.address as usize - 1 + offset;
        if addr >= UNIVERSE_SIZE {
            break;
        }
        out[addr] = match ch.role() {
            Role::Dimmer => to_u8(level.intensity),
            Role::Red => scale_u8(level.color.r, color_scale),
            Role::Green => scale_u8(level.color.g, color_scale),
            Role::Blue => scale_u8(level.color.b, color_scale),
            _ => ch.safe_default(),
        };
    }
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
        let u = render(&show, &lib, &crate::playback::dark(&show), 1.0);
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
        );
        // Q12 at 11: R G B A Macros Strobe Program Dimmer Speed
        assert_eq!(&u[10..19], &[255, 128, 0, 0, 0, 0, 0, 128, 52]);
    }

    #[test]
    fn scale_dims_every_light() {
        let show = Show::church_rig("t");
        let lib = Library::builtin();
        let l = look("fresnel-r", 1.0, Rgb::WHITE);
        assert_eq!(render(&show, &lib, &l, 1.0)[50], 255);
        assert_eq!(render(&show, &lib, &l, 0.5)[50], 128);
        assert_eq!(render(&show, &lib, &l, 0.0)[50], 0);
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
        );
        assert_eq!(&u[10..14], &[128, 0, 50, 0]);
    }

    #[test]
    fn solo_is_full_white_with_the_rest_dark() {
        let show = Show::church_rig("t");
        let lib = Library::builtin();
        let u = render_solo(&show, &lib, "q12-ll");
        // Q12 at 11: R G B A Macros Strobe Program Dimmer Speed
        assert_eq!(&u[10..19], &[255, 255, 255, 0, 0, 0, 0, 255, 52]);
        for l in simulate(&show, &lib, &u) {
            let up = if l.id == "q12-ll" { 1.0 } else { 0.0 };
            assert_eq!(l.intensity, up, "{}", l.id);
        }
        // The rest keep their safe defaults.
        assert_eq!(u[2], 52);
        // A white light, on its dimmer.
        assert_eq!(render_solo(&show, &lib, "fresnel-r")[50..53], [255, 0, 52]);
        assert_eq!(
            render_solo(&show, &lib, "nope"),
            render(&show, &lib, &Look::new(), 1.0)
        );
    }

    #[test]
    fn solo_wins_over_a_light_on_the_same_channels() {
        let mut show = Show::church_rig("t");
        show.lights[2].address = show.lights[1].address;
        let lib = Library::builtin();
        for id in ["q12-ll", "q12-lr"] {
            assert_eq!(render_solo(&show, &lib, id)[17], 255, "{id}");
        }
    }

    #[test]
    fn knows_which_lights_it_can_bring_up() {
        let lib = Library::builtin();
        let mut show = Show::church_rig("t");
        assert!(show.lights.iter().all(|l| can_light(l, &lib)));
        show.lights[1].fixture.mode = "4 Channel".into();
        assert!(can_light(&show.lights[1], &lib));
        show.lights[1].fixture.model = "Mystery".into();
        assert!(!can_light(&show.lights[1], &lib));
    }

    #[test]
    fn simulator_reads_back_what_was_sent() {
        let show = Show::church_rig("t");
        let lib = Library::builtin();
        let mut l = look("q12-rr", 0.5, Rgb::new(255, 0, 0));
        l.insert("fresnel-l".into(), LightLevel::new(1.0, Rgb::WHITE));
        let u = render(&show, &lib, &l, 1.0);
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
