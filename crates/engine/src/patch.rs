//! Patching: which DMX channels each light takes, and checks that two lights
//! never share one.

use crate::fixture::{FixtureRef, Library};
use crate::show::{Light, Show};

/// The DMX channels a light takes, first to last (1 to 512).
pub fn footprint(light: &Light, lib: &Library) -> (u16, u16) {
    let n = lib.info(&light.fixture).channels.max(1);
    (light.address, light.address + n - 1)
}

fn overlaps(a: (u16, u16), b: (u16, u16)) -> bool {
    a.0 <= b.1 && b.0 <= a.1
}

/// The first address where a light of `channels` channels fits, skipping
/// `ignore` (a light being moved). None when the universe is full.
pub fn free_address(
    show: &Show,
    lib: &Library,
    channels: u16,
    ignore: Option<&str>,
) -> Option<u16> {
    let channels = channels.max(1);
    let mut taken: Vec<(u16, u16)> = show
        .lights
        .iter()
        .filter(|l| Some(l.id.as_str()) != ignore)
        .map(|l| footprint(l, lib))
        .collect();
    taken.sort();
    let mut start = 1u16;
    for t in taken {
        if start + channels - 1 < t.0 {
            break;
        }
        if t.1 >= start {
            start = t.1 + 1;
        }
    }
    (start + channels - 1 <= 512).then_some(start)
}

/// Check that a light of this fixture fits at `address` without running past
/// 512 or landing on another light's channels.
pub fn check_spot(
    show: &Show,
    lib: &Library,
    fixture: &FixtureRef,
    address: u16,
    ignore: Option<&str>,
) -> Result<(), String> {
    let info = lib.info(fixture);
    if !info.known {
        return Err(format!(
            "there's no fixture \"{} {}\" with a mode \"{}\"",
            fixture.manufacturer, fixture.model, fixture.mode
        ));
    }
    let last = address as u32 + info.channels as u32 - 1;
    if address == 0 || last > 512 {
        return Err(format!(
            "address {address} doesn't fit: this light takes {} channels and the last one is 512",
            info.channels
        ));
    }
    let span = (address, last as u16);
    for other in show.lights.iter().filter(|l| Some(l.id.as_str()) != ignore) {
        let theirs = footprint(other, lib);
        if overlaps(span, theirs) {
            return Err(format!(
                "channels {}-{} would overlap {} ({}-{})",
                span.0, span.1, other.name, theirs.0, theirs.1
            ));
        }
    }
    Ok(())
}

/// Lights whose channels overlap another light's, or run past 512. Shows
/// made by hand or from older versions can have these.
pub fn problems(show: &Show, lib: &Library) -> Vec<String> {
    let mut out = Vec::new();
    for (i, a) in show.lights.iter().enumerate() {
        let fa = footprint(a, lib);
        if !lib.info(&a.fixture).known {
            out.push(format!(
                "{}: no fixture file for {} {} ({})",
                a.name, a.fixture.manufacturer, a.fixture.model, a.fixture.mode
            ));
        }
        if fa.1 > 512 {
            out.push(format!("{} runs past channel 512", a.name));
        }
        for b in &show.lights[i + 1..] {
            if overlaps(fa, footprint(b, lib)) {
                out.push(format!("{} and {} share channels", a.name, b.name));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib() -> Library {
        Library::builtin()
    }

    #[test]
    fn church_rig_has_no_problems() {
        assert!(problems(&Show::church_rig("x"), &lib()).is_empty());
    }

    #[test]
    fn finds_gaps_between_lights() {
        let show = Show::church_rig("x");
        // Fresnel at 1-3, Q12s at 11-19, 21-29 ...; a 3-channel light fits at 4.
        assert_eq!(free_address(&show, &lib(), 3, None), Some(4));
        // 9 channels don't fit in 4-10 (7 free), so after the last light (51-53).
        assert_eq!(free_address(&show, &lib(), 9, None), Some(54));
        assert_eq!(free_address(&Show::empty("x"), &lib(), 9, None), Some(1));
    }

    #[test]
    fn full_universe_has_no_spot() {
        let mut show = Show::empty("x");
        let f = FixtureRef {
            manufacturer: "Chauvet".into(),
            model: "SlimPAR Q12ILS".into(),
            mode: "9 Channel".into(),
        };
        for i in 0..56 {
            show.lights.push(Light {
                id: format!("l{i}"),
                name: format!("L{i}"),
                fixture: f.clone(),
                address: 1 + i * 9,
                x: 0.5,
                y: 0.5,
                group: None,
                beam: None,
            });
        }
        // 56 * 9 = 504, so 8 channels left.
        assert_eq!(free_address(&show, &lib(), 8, None), Some(505));
        assert_eq!(free_address(&show, &lib(), 9, None), None);
    }

    #[test]
    fn check_spot_catches_overlaps_and_the_end() {
        let show = Show::church_rig("x");
        let q12 = show.lights[1].fixture.clone();
        let err = check_spot(&show, &lib(), &q12, 15, None).unwrap_err();
        assert!(err.contains("Left stand, left"), "{err}");
        assert!(check_spot(&show, &lib(), &q12, 504, None).is_ok());
        assert!(check_spot(&show, &lib(), &q12, 505, None).is_err());
        // Moving a light onto its own channels is fine.
        assert!(check_spot(&show, &lib(), &q12, 12, Some("q12-ll")).is_ok());
        let bad = FixtureRef {
            mode: "nope".into(),
            ..q12
        };
        assert!(
            check_spot(&show, &lib(), &bad, 100, None)
                .unwrap_err()
                .contains("no fixture")
        );
    }
}
