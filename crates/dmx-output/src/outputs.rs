//! The places the show's DMX can go. Each one is a small plug-in behind the
//! [`Output`] trait, like QLC+'s output plugins: the app opens one by kind
//! and doesn't know the details.
//!
//! - [`Simulator`]: nowhere but the on-screen stage.
//! - [`EnttecOutput`]: an ENTTEC DMX USB Pro (the on-screen stage still
//!   shows it).
//!
//! Unlike controllers, outputs aren't profile files: each kind of DMX box
//! speaks its own protocol, so a new one is a new plug-in here, added to
//! [`OUTPUTS`] and [`open`].

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::sender::{Config, Sender, Status};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputKind {
    /// Only the on-screen stage.
    Sim,
    /// The ENTTEC DMX USB Pro.
    Enttec,
}

/// A short line for the top bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutputStatus {
    pub ok: bool,
    pub text: String,
    pub detail: Option<String>,
}

pub trait Output: Send {
    fn kind(&self) -> OutputKind;
    /// The latest universe. Called about 40 times a second.
    fn send(&self, universe: &[u8; 512]);
    fn status(&self) -> OutputStatus;
}

/// What each output is, for lists and help.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct OutputInfo {
    pub kind: OutputKind,
    pub name: &'static str,
    pub about: &'static str,
}

/// Every output the app can use. The first is the default.
pub const OUTPUTS: &[OutputInfo] = &[
    OutputInfo {
        kind: OutputKind::Sim,
        name: "Simulator",
        about: "Only the on-screen stage. For working without the lights.",
    },
    OutputInfo {
        kind: OutputKind::Enttec,
        name: "ENTTEC DMX USB Pro",
        about: "The real lights, through the ENTTEC box on USB.",
    },
];

/// Opens an output. `port` is where the box is plugged in, when the
/// output needs one and you don't want it found by itself.
pub fn open(kind: OutputKind, port: Option<PathBuf>) -> Box<dyn Output> {
    match kind {
        OutputKind::Sim => Box::new(Simulator),
        OutputKind::Enttec => Box::new(EnttecOutput(Sender::enttec(port, Config::default()))),
    }
}

/// The on-screen stage only: the DMX goes nowhere.
pub struct Simulator;

impl Output for Simulator {
    fn kind(&self) -> OutputKind {
        OutputKind::Sim
    }

    fn send(&self, _universe: &[u8; 512]) {}

    fn status(&self) -> OutputStatus {
        OutputStatus {
            ok: true,
            text: "Simulator".into(),
            detail: None,
        }
    }
}

/// An ENTTEC DMX USB Pro, kept connected by a [`Sender`].
pub struct EnttecOutput(pub Sender);

impl Output for EnttecOutput {
    fn kind(&self) -> OutputKind {
        OutputKind::Enttec
    }

    fn send(&self, universe: &[u8; 512]) {
        self.0.set_universe(universe);
    }

    fn status(&self) -> OutputStatus {
        match self.0.status() {
            Status::Starting => OutputStatus {
                ok: false,
                text: "ENTTEC: connecting".into(),
                detail: None,
            },
            Status::Connected(path) => OutputStatus {
                ok: true,
                text: "ENTTEC".into(),
                detail: Some(path),
            },
            Status::Disconnected(why) => OutputStatus {
                ok: false,
                text: "ENTTEC: not connected".into(),
                detail: Some(why),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_output_opens_as_its_kind() {
        for info in OUTPUTS {
            if info.kind == OutputKind::Enttec {
                // Opening it starts looking for the box; that's covered by
                // the sender's own tests.
                continue;
            }
            let out = open(info.kind, None);
            assert_eq!(out.kind(), info.kind);
            out.send(&[0; 512]);
            assert!(out.status().ok);
        }
        assert_eq!(OUTPUTS[0].kind, OutputKind::Sim);
    }

    #[test]
    fn kinds_read_and_write_as_words() {
        assert_eq!(
            serde_json::to_string(&OutputKind::Enttec).unwrap(),
            "\"enttec\""
        );
        let k: OutputKind = serde_json::from_str("\"sim\"").unwrap();
        assert_eq!(k, OutputKind::Sim);
    }
}
