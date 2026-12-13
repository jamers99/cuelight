//! Fixture definitions: which channels a light has and what each one does.
//!
//! Reads QLC+ `.qxf` files (the format is documented by QLC+, Apache 2.0).
//! Only the parts this app uses are kept: channels, their presets and
//! capability ranges, and modes.

use std::collections::BTreeMap;

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Capability {
    pub min: u8,
    pub max: u8,
    pub preset: Option<String>,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChannelDef {
    pub name: String,
    pub preset: Option<String>,
    pub group: Option<String>,
    pub capabilities: Vec<Capability>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModeDef {
    pub name: String,
    /// Channel names in DMX order.
    pub channels: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FixtureDef {
    pub manufacturer: String,
    pub model: String,
    pub kind: String,
    pub channels: Vec<ChannelDef>,
    pub modes: Vec<ModeDef>,
}

/// What a channel does, as far as this app cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Dimmer,
    Red,
    Green,
    Blue,
    Amber,
    White,
    Strobe,
    Other,
}

impl ChannelDef {
    pub fn role(&self) -> Role {
        match self.preset.as_deref() {
            Some("IntensityMasterDimmer") | Some("IntensityDimmer") => return Role::Dimmer,
            Some("IntensityRed") => return Role::Red,
            Some("IntensityGreen") => return Role::Green,
            Some("IntensityBlue") => return Role::Blue,
            Some("IntensityAmber") => return Role::Amber,
            Some("IntensityWhite") => return Role::White,
            _ => {}
        }
        if self.group.as_deref() == Some("Shutter")
            || self.capabilities.iter().any(|c| {
                c.preset
                    .as_deref()
                    .is_some_and(|p| p.starts_with("Strobe") || p == "ShutterOpen")
            })
        {
            return Role::Strobe;
        }
        if self.group.as_deref() == Some("Intensity") && self.name.eq_ignore_ascii_case("dimmer") {
            return Role::Dimmer;
        }
        Role::Other
    }

    /// The value this channel sits at when the app isn't using it.
    ///
    /// Strobe goes to its "open" range, speed channels go to their "off" mode
    /// (so the light's own smoothing doesn't fight our fades), and anything
    /// else goes to the start of its "no function" range, or 0.
    pub fn safe_default(&self) -> u8 {
        let find = |pred: &dyn Fn(&Capability) -> bool| self.capabilities.iter().find(|c| pred(c));
        if let Some(c) = find(&|c| c.preset.as_deref() == Some("ShutterOpen")) {
            return c.min;
        }
        let lower = self.name.to_ascii_lowercase();
        if lower.contains("speed") {
            if let Some(c) = find(&|c| {
                let l = c.label.to_ascii_lowercase();
                l.contains("mode off") || l.ends_with(" off")
            }) {
                return c.min;
            }
        }
        if let Some(c) = find(&|c| c.label.to_ascii_lowercase().contains("no function")) {
            return c.min;
        }
        0
    }

    /// True when `value` would make the light strobe.
    pub fn is_strobing(&self, value: u8) -> bool {
        if self.role() != Role::Strobe {
            return false;
        }
        let open: Vec<&Capability> = self
            .capabilities
            .iter()
            .filter(|c| c.preset.as_deref() == Some("ShutterOpen"))
            .collect();
        if open.is_empty() {
            value > 0
        } else {
            !open.iter().any(|c| (c.min..=c.max).contains(&value))
        }
    }
}

impl FixtureDef {
    pub fn mode(&self, name: &str) -> Option<&ModeDef> {
        self.modes.iter().find(|m| m.name == name)
    }

    pub fn channel(&self, name: &str) -> Option<&ChannelDef> {
        self.channels.iter().find(|c| c.name == name)
    }

    /// The channels of a mode, in DMX order.
    pub fn mode_channels(&self, mode: &str) -> Option<Vec<&ChannelDef>> {
        let m = self.mode(mode)?;
        m.channels.iter().map(|n| self.channel(n)).collect()
    }
}

#[derive(Debug)]
pub struct ParseError(pub String);

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "couldn't read the fixture file: {}", self.0)
    }
}

impl std::error::Error for ParseError {}

fn attr(e: &BytesStart, name: &str) -> Result<Option<String>, ParseError> {
    match e.try_get_attribute(name) {
        Ok(Some(a)) => a
            .unescape_value()
            .map(|v| Some(v.into_owned()))
            .map_err(|e| ParseError(e.to_string())),
        Ok(None) => Ok(None),
        Err(e) => Err(ParseError(e.to_string())),
    }
}

fn attr_u8(e: &BytesStart, name: &str) -> Result<u8, ParseError> {
    let v = attr(e, name)?.ok_or_else(|| ParseError(format!("missing {name}")))?;
    v.trim()
        .parse()
        .map_err(|_| ParseError(format!("{name}=\"{v}\" isn't 0-255")))
}

/// Read a QLC+ `.qxf` fixture definition.
pub fn parse_qxf(xml: &str) -> Result<FixtureDef, ParseError> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut def = FixtureDef {
        manufacturer: String::new(),
        model: String::new(),
        kind: String::new(),
        channels: Vec::new(),
        modes: Vec::new(),
    };

    // Where we are in the tree.
    let mut stack: Vec<String> = Vec::new();
    let mut channel: Option<ChannelDef> = None;
    let mut capability: Option<Capability> = None;
    let mut mode: Option<ModeDef> = None;

    loop {
        let event = reader
            .read_event()
            .map_err(|e| ParseError(format!("at byte {}: {e}", reader.buffer_position())))?;
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let empty = matches!(event, Event::Empty(_));
                let name = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                let parent = stack.last().map(String::as_str);
                match (parent, name.as_str()) {
                    (Some("FixtureDefinition"), "Channel") => {
                        let ch = ChannelDef {
                            name: attr(e, "Name")?
                                .ok_or_else(|| ParseError("channel without a name".into()))?,
                            preset: attr(e, "Preset")?,
                            group: None,
                            capabilities: Vec::new(),
                        };
                        if empty {
                            def.channels.push(ch);
                        } else {
                            channel = Some(ch);
                        }
                    }
                    (Some("Channel"), "Capability") if channel.is_some() => {
                        let cap = Capability {
                            min: attr_u8(e, "Min")?,
                            max: attr_u8(e, "Max")?,
                            preset: attr(e, "Preset")?,
                            label: String::new(),
                        };
                        if empty {
                            if let Some(ch) = channel.as_mut() {
                                ch.capabilities.push(cap);
                            }
                        } else {
                            capability = Some(cap);
                        }
                    }
                    (Some("FixtureDefinition"), "Mode") => {
                        let m = ModeDef {
                            name: attr(e, "Name")?
                                .ok_or_else(|| ParseError("mode without a name".into()))?,
                            channels: Vec::new(),
                        };
                        if empty {
                            def.modes.push(m);
                        } else {
                            mode = Some(m);
                        }
                    }
                    _ => {}
                }
                if !empty {
                    stack.push(name);
                }
            }
            Event::Text(t) => {
                let text = t
                    .unescape()
                    .map_err(|e| ParseError(e.to_string()))?
                    .into_owned();
                let here = stack.last().map(String::as_str);
                let parent = stack.len().checked_sub(2).map(|i| stack[i].as_str());
                match (parent, here) {
                    (Some("FixtureDefinition"), Some("Manufacturer")) => def.manufacturer = text,
                    (Some("FixtureDefinition"), Some("Model")) => def.model = text,
                    (Some("FixtureDefinition"), Some("Type")) => def.kind = text,
                    (Some("Channel"), Some("Group")) => {
                        if let Some(ch) = channel.as_mut() {
                            ch.group = Some(text);
                        }
                    }
                    (Some("Channel"), Some("Capability")) => {
                        if let Some(c) = capability.as_mut() {
                            c.label = text;
                        }
                    }
                    (Some("Mode"), Some("Channel")) => {
                        if let Some(m) = mode.as_mut() {
                            m.channels.push(text);
                        }
                    }
                    _ => {}
                }
            }
            Event::End(e) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                stack.pop();
                let parent = stack.last().map(String::as_str);
                match (parent, name.as_str()) {
                    (Some("Channel"), "Capability") => {
                        if let (Some(ch), Some(c)) = (channel.as_mut(), capability.take()) {
                            ch.capabilities.push(c);
                        }
                    }
                    (Some("FixtureDefinition"), "Channel") => {
                        if let Some(ch) = channel.take() {
                            def.channels.push(ch);
                        }
                    }
                    (Some("FixtureDefinition"), "Mode") => {
                        if let Some(m) = mode.take() {
                            def.modes.push(m);
                        }
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }

    if def.model.is_empty() {
        return Err(ParseError("no <Model>".into()));
    }
    for m in &def.modes {
        for c in &m.channels {
            if def.channel(c).is_none() {
                return Err(ParseError(format!(
                    "mode \"{}\" uses channel \"{c}\", which isn't defined",
                    m.name
                )));
            }
        }
    }
    Ok(def)
}

/// Which fixture a light is, by maker, model and mode.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct FixtureRef {
    pub manufacturer: String,
    pub model: String,
    pub mode: String,
}

/// The fixture definitions the app knows about.
#[derive(Debug, Clone, Default)]
pub struct Library {
    defs: BTreeMap<(String, String), FixtureDef>,
}

/// QLC+'s Chauvet SlimPAR Q12 ILS file, unchanged (Apache 2.0, see
/// `fixtures/LICENSE-QLCPLUS-APACHE-2.0.txt`).
pub const Q12_ILS_QXF: &str = include_str!("../fixtures/Chauvet-SlimPAR-Q12ILS.qxf");
/// Written for this app from the EVE F-50Z manual; ranges unverified.
pub const EVE_F50Z_QXF: &str = include_str!("../fixtures/Chauvet-EVE-F-50Z.qxf");
/// QLC+'s generic RGB file, unchanged (Apache 2.0).
pub const GENERIC_RGB_QXF: &str = include_str!("../fixtures/Generic-Generic-RGB.qxf");

impl Library {
    /// The fixtures that ship with the app.
    pub fn builtin() -> Self {
        let mut lib = Library::default();
        for xml in [Q12_ILS_QXF, EVE_F50Z_QXF, GENERIC_RGB_QXF] {
            lib.add(parse_qxf(xml).expect("built-in fixture files parse"));
        }
        lib
    }

    pub fn add(&mut self, def: FixtureDef) {
        self.defs
            .insert((def.manufacturer.clone(), def.model.clone()), def);
    }

    pub fn get(&self, manufacturer: &str, model: &str) -> Option<&FixtureDef> {
        self.defs
            .get(&(manufacturer.to_string(), model.to_string()))
    }

    /// The channels a patched light uses, in DMX order.
    pub fn channels_for(&self, f: &FixtureRef) -> Option<Vec<&ChannelDef>> {
        self.get(&f.manufacturer, &f.model)?.mode_channels(&f.mode)
    }

    pub fn iter(&self) -> impl Iterator<Item = &FixtureDef> {
        self.defs.values()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_q12_ils_file() {
        let def = parse_qxf(Q12_ILS_QXF).unwrap();
        assert_eq!(def.manufacturer, "Chauvet");
        assert_eq!(def.model, "SlimPAR Q12ILS");
        let nine = def.mode_channels("9 Channel").unwrap();
        let names: Vec<_> = nine.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Red",
                "Green",
                "Blue",
                "Amber",
                "Color Macros",
                "Strobe",
                "Program",
                "Dimmer",
                "Dimmer Speed"
            ]
        );
        let roles: Vec<_> = nine.iter().map(|c| c.role()).collect();
        assert_eq!(
            roles,
            [
                Role::Red,
                Role::Green,
                Role::Blue,
                Role::Amber,
                Role::Other,
                Role::Strobe,
                Role::Other,
                Role::Dimmer,
                Role::Other
            ]
        );
        assert_eq!(def.mode_channels("4 Channel").unwrap().len(), 4);
    }

    #[test]
    fn q12_safe_defaults() {
        let def = parse_qxf(Q12_ILS_QXF).unwrap();
        let d = |n: &str| def.channel(n).unwrap().safe_default();
        assert_eq!(d("Color Macros"), 0);
        assert_eq!(d("Program"), 0); // "No function" 0-31
        assert_eq!(d("Strobe"), 0); // open 0-15
        assert_eq!(d("Dimmer Speed"), 52); // "mode off"
    }

    #[test]
    fn strobe_detection() {
        let def = parse_qxf(Q12_ILS_QXF).unwrap();
        let s = def.channel("Strobe").unwrap();
        assert!(!s.is_strobing(0));
        assert!(!s.is_strobing(15));
        assert!(s.is_strobing(16));
        assert!(!def.channel("Red").unwrap().is_strobing(255));
    }

    #[test]
    fn reads_the_fresnel_file() {
        let def = parse_qxf(EVE_F50Z_QXF).unwrap();
        let three = def.mode_channels("3 Channel").unwrap();
        let roles: Vec<_> = three.iter().map(|c| c.role()).collect();
        assert_eq!(roles, [Role::Dimmer, Role::Strobe, Role::Other]);
        assert_eq!(def.channel("Dimmer Speed").unwrap().safe_default(), 52);
    }

    #[test]
    fn builtin_library_has_the_rig() {
        let lib = Library::builtin();
        assert!(lib.get("Chauvet", "SlimPAR Q12ILS").is_some());
        assert!(lib.get("Chauvet", "EVE F-50Z").is_some());
        assert!(lib.get("Generic", "Generic RGB").is_some());
    }

    #[test]
    fn rejects_a_mode_with_an_unknown_channel() {
        let xml = r#"<FixtureDefinition><Manufacturer>A</Manufacturer><Model>B</Model>
            <Channel Name="Dimmer" Preset="IntensityDimmer"/>
            <Mode Name="M"><Channel Number="0">Nope</Channel></Mode></FixtureDefinition>"#;
        let err = parse_qxf(xml).unwrap_err();
        assert!(err.to_string().contains("Nope"), "{err}");
    }

    #[test]
    fn rejects_broken_xml() {
        assert!(parse_qxf("<FixtureDefinition><Model>x</Mo").is_err());
    }
}
