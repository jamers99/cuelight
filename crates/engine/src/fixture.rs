//! Fixture definitions: which channels a light has and what each one does.
//!
//! Reads QLC+ `.qxf` files (the format is documented by QLC+, Apache 2.0).
//! Only the parts this app uses are kept: channels, their presets and
//! capability ranges, and modes.

use std::collections::BTreeMap;

use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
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
        if lower.contains("speed")
            && let Some(c) = find(&|c| {
                let l = c.label.to_ascii_lowercase();
                l.contains("mode off") || l.ends_with(" off")
            })
        {
            return c.min;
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
            .normalized_value(XmlVersion::Implicit1_0)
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
    // Text comes in pieces (entities like &amp; arrive on their own), so it
    // is gathered here and taken when the element it's in ends.
    let mut reader = Reader::from_str(xml);
    let mut text = String::new();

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
                let name = e.local_name().as_ref().to_string();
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
            Event::Text(t) => text.push_str(&t.xml10_content()),
            Event::CData(t) => text.push_str(&t.xml10_content()),
            Event::GeneralRef(r) => match r
                .resolve_char_ref()
                .map_err(|e| ParseError(e.to_string()))?
            {
                Some(c) => text.push(c),
                None => text.push_str(
                    quick_xml::escape::resolve_predefined_entity(&r)
                        .ok_or_else(|| ParseError(format!("unknown entity &{};", &*r)))?,
                ),
            },
            Event::End(_) => {
                // The reader checks end tags match, so the name is the one pushed.
                let name = stack.pop().unwrap_or_default();
                let parent = stack.last().map(String::as_str);
                let t = text.trim();
                match (parent, name.as_str()) {
                    (Some("FixtureDefinition"), "Manufacturer") => def.manufacturer = t.into(),
                    (Some("FixtureDefinition"), "Model") => def.model = t.into(),
                    (Some("FixtureDefinition"), "Type") => def.kind = t.into(),
                    (Some("Channel"), "Group") if !t.is_empty() => {
                        if let Some(ch) = channel.as_mut() {
                            ch.group = Some(t.into());
                        }
                    }
                    (Some("Mode"), "Channel") if !t.is_empty() => {
                        if let Some(m) = mode.as_mut() {
                            m.channels.push(t.into());
                        }
                    }
                    (Some("Channel"), "Capability") => {
                        if let (Some(ch), Some(mut c)) = (channel.as_mut(), capability.take()) {
                            c.label = t.into();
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
                text.clear();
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

/// The fixture definitions the app knows about: the few written or checked
/// for this app, then QLC+'s whole library, which is only read the first time
/// something asks for a fixture that isn't built in.
#[derive(Debug, Clone, Default)]
pub struct Library {
    defs: BTreeMap<(String, String), FixtureDef>,
    with_bundled: bool,
}

/// QLC+'s Chauvet SlimPAR Q12 ILS file, unchanged (Apache 2.0, see
/// `fixtures/LICENSE-QLCPLUS-APACHE-2.0.txt`).
pub const Q12_ILS_QXF: &str = include_str!("../fixtures/Chauvet-SlimPAR-Q12ILS.qxf");
/// Written for this app from the EVE F-50Z manual; ranges unverified.
pub const EVE_F50Z_QXF: &str = include_str!("../fixtures/Chauvet-EVE-F-50Z.qxf");
/// QLC+'s generic RGB file, unchanged (Apache 2.0).
pub const GENERIC_RGB_QXF: &str = include_str!("../fixtures/Generic-Generic-RGB.qxf");
/// Every `.qxf` file in QLC+'s `resources/fixtures`, as a gzipped tar. Made by
/// `scripts/update-fixtures.sh`; the QLC+ commit is in
/// `fixtures/qlcplus-library.commit`. Apache 2.0.
const QLCPLUS_LIBRARY: &[u8] = include_bytes!("../fixtures/qlcplus-library.tar.gz");

/// QLC+'s library, read once per run.
struct Bundled {
    defs: Vec<FixtureDef>,
    index: BTreeMap<(String, String), usize>,
    skipped: usize,
}

fn bundled() -> &'static Bundled {
    static BUNDLED: std::sync::OnceLock<Bundled> = std::sync::OnceLock::new();
    BUNDLED.get_or_init(|| {
        let mut out = Bundled {
            defs: Vec::new(),
            index: BTreeMap::new(),
            skipped: 0,
        };
        let gz = flate2::read::GzDecoder::new(QLCPLUS_LIBRARY);
        let mut archive = tar::Archive::new(gz);
        let Ok(entries) = archive.entries() else {
            return out;
        };
        for entry in entries {
            let Ok(mut entry) = entry else {
                out.skipped += 1;
                continue;
            };
            let mut xml = String::new();
            if std::io::Read::read_to_string(&mut entry, &mut xml).is_err() {
                out.skipped += 1;
                continue;
            }
            match parse_qxf(&xml) {
                Ok(def) if !def.modes.is_empty() => {
                    let key = (def.manufacturer.clone(), def.model.clone());
                    out.index.entry(key).or_insert(out.defs.len());
                    out.defs.push(def);
                }
                _ => out.skipped += 1,
            }
        }
        out
    })
}

/// One mode of a fixture, for picking it in the setup screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModeSummary {
    pub name: String,
    /// How many DMX channels the light uses in this mode.
    pub channels: usize,
    pub has_dimmer: bool,
    pub has_color: bool,
}

/// A fixture as the setup screen and agents see it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FixtureSummary {
    pub manufacturer: String,
    pub model: String,
    pub kind: String,
    /// True for the files written or checked for this app.
    pub built_in: bool,
    pub modes: Vec<ModeSummary>,
}

/// What a patched light can do, worked out from its fixture file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct LightInfo {
    /// How many DMX channels it takes.
    pub channels: u16,
    pub has_dimmer: bool,
    pub has_color: bool,
    /// False when the fixture or mode isn't in the library.
    pub known: bool,
}

impl FixtureDef {
    pub fn summary(&self, built_in: bool) -> FixtureSummary {
        FixtureSummary {
            manufacturer: self.manufacturer.clone(),
            model: self.model.clone(),
            kind: self.kind.clone(),
            built_in,
            modes: self
                .modes
                .iter()
                .map(|m| {
                    let roles: Vec<Role> = self
                        .mode_channels(&m.name)
                        .unwrap_or_default()
                        .iter()
                        .map(|c| c.role())
                        .collect();
                    ModeSummary {
                        name: m.name.clone(),
                        channels: m.channels.len(),
                        has_dimmer: roles.contains(&Role::Dimmer),
                        has_color: has_color(&roles),
                    }
                })
                .collect(),
        }
    }
}

fn has_color(roles: &[Role]) -> bool {
    [Role::Red, Role::Green, Role::Blue]
        .iter()
        .filter(|r| roles.contains(r))
        .count()
        >= 2
}

impl Library {
    /// Only the fixtures written or checked for this app. Used by tests.
    pub fn builtin() -> Self {
        let mut lib = Library::default();
        for xml in [Q12_ILS_QXF, EVE_F50Z_QXF, GENERIC_RGB_QXF] {
            lib.add(parse_qxf(xml).expect("built-in fixture files parse"));
        }
        lib
    }

    /// The built-in fixtures plus QLC+'s whole library. Built-in files win
    /// where both have the same fixture.
    pub fn full() -> Self {
        Library {
            with_bundled: true,
            ..Library::builtin()
        }
    }

    /// How many fixtures QLC+'s library has, and how many files were skipped
    /// because they couldn't be read. Reads the library if it hasn't been.
    pub fn bundled_counts() -> (usize, usize) {
        let b = bundled();
        (b.index.len(), b.skipped)
    }

    pub fn add(&mut self, def: FixtureDef) {
        self.defs
            .insert((def.manufacturer.clone(), def.model.clone()), def);
    }

    pub fn get(&self, manufacturer: &str, model: &str) -> Option<&FixtureDef> {
        let key = (manufacturer.to_string(), model.to_string());
        if let Some(d) = self.defs.get(&key) {
            return Some(d);
        }
        if !self.with_bundled {
            return None;
        }
        let b = bundled();
        b.index.get(&key).map(|&i| &b.defs[i])
    }

    /// The channels a patched light uses, in DMX order.
    pub fn channels_for(&self, f: &FixtureRef) -> Option<Vec<&ChannelDef>> {
        self.get(&f.manufacturer, &f.model)?.mode_channels(&f.mode)
    }

    /// What a patched light can do.
    pub fn info(&self, f: &FixtureRef) -> LightInfo {
        match self.channels_for(f) {
            Some(chs) => {
                let roles: Vec<Role> = chs.iter().map(|c| c.role()).collect();
                LightInfo {
                    channels: chs.len() as u16,
                    has_dimmer: roles.contains(&Role::Dimmer),
                    has_color: has_color(&roles),
                    known: true,
                }
            }
            None => LightInfo::default(),
        }
    }

    /// The built-in fixtures only.
    pub fn iter(&self) -> impl Iterator<Item = &FixtureDef> {
        self.defs.values()
    }

    /// Fixtures whose maker, model or type contain every word of `query`
    /// (any case). Built-in fixtures come first, then closer matches. An empty
    /// query lists the built-in fixtures.
    pub fn search(&self, query: &str, limit: usize) -> Vec<FixtureSummary> {
        let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
        let matches = |d: &FixtureDef| {
            let hay = format!("{} {} {}", d.manufacturer, d.model, d.kind).to_lowercase();
            words.iter().all(|w| hay.contains(w.as_str()))
        };
        let mut out: Vec<FixtureSummary> = self
            .defs
            .values()
            .filter(|d| matches(d))
            .map(|d| d.summary(true))
            .collect();
        if words.is_empty() || !self.with_bundled {
            out.truncate(limit);
            return out;
        }
        let b = bundled();
        // Closer matches first: the model starting with the query, then
        // whole-word hits, then the rest, each alphabetical.
        let q = words.join(" ");
        let mut found: Vec<(u8, &FixtureDef)> = b
            .index
            .iter()
            .filter(|(key, _)| !self.defs.contains_key(*key))
            .map(|(_, &i)| &b.defs[i])
            .filter(|d| matches(d))
            .map(|d| {
                let model = d.model.to_lowercase();
                let name = format!("{} {}", d.manufacturer, d.model).to_lowercase();
                let rank = if model.starts_with(&q) || name.starts_with(&q) {
                    0
                } else if words.iter().all(|w| {
                    name.split(|c: char| !c.is_alphanumeric())
                        .any(|part| part == w)
                }) {
                    1
                } else {
                    2
                };
                (rank, d)
            })
            .collect();
        found.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.manufacturer.cmp(&b.1.manufacturer))
                .then_with(|| a.1.model.cmp(&b.1.model))
        });
        out.extend(found.into_iter().map(|(_, d)| d.summary(false)));
        out.truncate(limit);
        out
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
    fn reads_entities_in_text() {
        let def = parse_qxf(
            r#"<FixtureDefinition><Manufacturer>A &amp; B</Manufacturer><Model> X&#13;</Model>
               <Channel Name="Dim"><Capability Min="0" Max="255">Open &lt;full&gt;</Capability></Channel>
               </FixtureDefinition>"#,
        )
        .unwrap();
        assert_eq!(def.manufacturer, "A & B");
        assert_eq!(def.model, "X");
        assert_eq!(
            def.channel("Dim").unwrap().capabilities[0].label,
            "Open <full>"
        );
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

    #[test]
    fn reads_qlcplus_library() {
        let start = std::time::Instant::now();
        let (count, skipped) = Library::bundled_counts();
        eprintln!(
            "read {count} fixtures, skipped {skipped}, in {:?}",
            start.elapsed()
        );
        assert!(count > 1500, "only {count} fixtures");
        assert!(skipped < 50, "{skipped} files skipped");
    }

    #[test]
    fn full_library_finds_fixtures_by_words() {
        let lib = Library::full();
        let hits = lib.search("chauvet slimpar", 50);
        assert!(!hits.is_empty());
        assert!(hits.iter().all(|h| h.manufacturer == "Chauvet"));
        assert!(hits[0].built_in, "the built-in Q12 comes first");
        assert!(hits.iter().any(|h| !h.built_in));
        // Built-in files win over QLC+'s copy of the same fixture.
        let q12: Vec<_> = hits
            .iter()
            .filter(|h| h.model == "SlimPAR Q12ILS")
            .collect();
        assert_eq!(q12.len(), 1);
        assert!(q12[0].built_in);
    }

    #[test]
    fn search_with_no_words_lists_built_in() {
        let lib = Library::full();
        let hits = lib.search("  ", 50);
        assert_eq!(hits.len(), 3);
        assert!(hits.iter().all(|h| h.built_in));
    }

    #[test]
    fn builtin_only_library_doesnt_read_qlcplus() {
        let lib = Library::builtin();
        assert!(lib.search("chauvet", 50).iter().all(|h| h.built_in));
    }

    #[test]
    fn light_info_from_fixture() {
        let lib = Library::builtin();
        let q12 = FixtureRef {
            manufacturer: "Chauvet".into(),
            model: "SlimPAR Q12ILS".into(),
            mode: "9 Channel".into(),
        };
        let info = lib.info(&q12);
        assert_eq!(
            info,
            LightInfo {
                channels: 9,
                has_dimmer: true,
                has_color: true,
                known: true
            }
        );
        let fresnel = FixtureRef {
            manufacturer: "Chauvet".into(),
            model: "EVE F-50Z".into(),
            mode: "3 Channel".into(),
        };
        let info = lib.info(&fresnel);
        assert!(info.has_dimmer && !info.has_color);
        let missing = FixtureRef {
            mode: "99 Channel".into(),
            ..q12
        };
        assert!(!lib.info(&missing).known);
    }

    #[test]
    fn summary_lists_modes_with_channel_counts() {
        let def = parse_qxf(Q12_ILS_QXF).unwrap();
        let s = def.summary(true);
        let nine = s.modes.iter().find(|m| m.name == "9 Channel").unwrap();
        assert_eq!(nine.channels, 9);
        assert!(nine.has_color && nine.has_dimmer);
    }
}
