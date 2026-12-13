//! Where the DMX goes: the simulator only, or the ENTTEC as well.

use std::path::PathBuf;

use dmx_output::{Config as SenderConfig, Sender, Status};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputKind {
    /// Only the on-screen stage.
    Sim,
    /// The ENTTEC DMX USB Pro (the on-screen stage still shows it).
    Enttec,
}

pub enum Output {
    Sim,
    Enttec(Sender),
}

impl Output {
    pub fn open(kind: OutputKind, port: Option<PathBuf>) -> Output {
        match kind {
            OutputKind::Sim => Output::Sim,
            OutputKind::Enttec => Output::Enttec(Sender::enttec(port, SenderConfig::default())),
        }
    }

    pub fn kind(&self) -> OutputKind {
        match self {
            Output::Sim => OutputKind::Sim,
            Output::Enttec(_) => OutputKind::Enttec,
        }
    }

    pub fn send(&self, universe: &[u8; 512]) {
        if let Output::Enttec(sender) = self {
            sender.set_universe(universe);
        }
    }

    /// A short line for the top bar.
    pub fn status(&self) -> OutputStatus {
        match self {
            Output::Sim => OutputStatus {
                ok: true,
                text: "Simulator".into(),
                detail: None,
            },
            Output::Enttec(sender) => match sender.status() {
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
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutputStatus {
    pub ok: bool,
    pub text: String,
    pub detail: Option<String>,
}
