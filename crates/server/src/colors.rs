//! Named colors saved on this computer, for every show. They live in
//! `settings.json` under `colors`, not in the show file.

use engine::Rgb;
use serde::{Deserialize, Serialize};

/// Longest name kept, in characters.
const NAME_MAX: usize = 40;
/// Most colors kept.
pub const MAX_COLORS: usize = 60;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedColor {
    pub name: String,
    pub color: Rgb,
}

/// The colors in the settings, skipping anything unreadable.
pub fn load(settings: &serde_json::Map<String, serde_json::Value>) -> Vec<SavedColor> {
    settings
        .get("colors")
        .and_then(|v| v.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|v| serde_json::from_value::<SavedColor>(v.clone()).ok())
                .collect()
        })
        .unwrap_or_default()
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// The color with this name (any case), if there is one.
pub fn find<'a>(colors: &'a [SavedColor], name: &str) -> Option<&'a SavedColor> {
    colors.iter().find(|c| same_name(&c.name, name))
}

/// Add a color, or change the one with the same name (any case).
pub fn save(colors: &mut Vec<SavedColor>, name: &str, color: Rgb) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("give the color a name".into());
    }
    if name.chars().count() > NAME_MAX {
        return Err(format!("color names can be up to {NAME_MAX} letters"));
    }
    if let Some(c) = colors.iter_mut().find(|c| same_name(&c.name, name)) {
        c.name = name.to_string();
        c.color = color;
        return Ok(());
    }
    if colors.len() >= MAX_COLORS {
        return Err(format!(
            "there are already {MAX_COLORS} saved colors; delete one first"
        ));
    }
    colors.push(SavedColor {
        name: name.to_string(),
        color,
    });
    Ok(())
}

/// Drop the color with this name, if there is one.
pub fn delete(colors: &mut Vec<SavedColor>, name: &str) {
    colors.retain(|c| !same_name(&c.name, name));
}

#[cfg(test)]
mod tests {
    use super::*;

    const AMBER: Rgb = Rgb {
        r: 255,
        g: 128,
        b: 0,
    };

    #[test]
    fn save_adds_then_replaces_by_name() {
        let mut list = Vec::new();
        save(&mut list, " Candle ", AMBER).unwrap();
        assert_eq!(list[0].name, "Candle");
        save(&mut list, "candle", Rgb::WHITE).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].color, Rgb::WHITE);
        assert_eq!(list[0].name, "candle");
    }

    #[test]
    fn save_checks_names_and_count() {
        let mut list = Vec::new();
        assert!(save(&mut list, "  ", AMBER).is_err());
        assert!(save(&mut list, &"x".repeat(41), AMBER).is_err());
        for i in 0..MAX_COLORS {
            save(&mut list, &format!("c{i}"), AMBER).unwrap();
        }
        assert!(save(&mut list, "one more", AMBER).is_err());
        // Changing one that's there still works when full.
        save(&mut list, "c0", Rgb::WHITE).unwrap();
    }

    #[test]
    fn delete_by_name() {
        let mut list = Vec::new();
        save(&mut list, "Candle", AMBER).unwrap();
        save(&mut list, "Sky", Rgb::WHITE).unwrap();
        delete(&mut list, "CANDLE");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Sky");
    }

    #[test]
    fn load_skips_junk() {
        let settings = serde_json::json!({
            "colors": [
                {"name": "Candle", "color": {"r": 255, "g": 128, "b": 0}},
                {"name": "broken"},
                7
            ]
        });
        let list = load(settings.as_object().unwrap());
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Candle");
        assert!(load(&serde_json::Map::new()).is_empty());
    }
}
