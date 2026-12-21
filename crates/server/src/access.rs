//! Who besides the laptop's own window may control the lights: agents (over
//! MCP, on the laptop only) and phones or tablets on the same Wi-Fi.
//!
//! Lock order: take `App::lock` (the show) before `App::access`, never the
//! other way round.

use std::collections::{BTreeSet, VecDeque};
use std::net::SocketAddr;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tokio::sync::oneshot;

/// How many agent actions the app keeps to show.
const ACTIVITY_KEPT: usize = 30;
/// An agent counts as busy for this long after its last call.
const BUSY_FOR_SECS: u64 = 30;
/// Wrong join codes allowed before the remote needs turning off and on.
pub const JOIN_TRIES: u32 = 20;
/// Paired phones and tablets remembered.
const DEVICES_KEPT: usize = 20;

pub fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).expect("the system can make random numbers");
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

/// Six digits, easy to type on a phone.
pub fn random_code() -> String {
    let mut buf = [0u8; 4];
    getrandom::fill(&mut buf).expect("the system can make random numbers");
    format!("{:06}", u32::from_le_bytes(buf) % 1_000_000)
}

/// Same answer for equal strings, without stopping at the first difference.
pub fn same_secret(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Serialize)]
pub struct Activity {
    /// Milliseconds since 1970, for the screens to show as a time.
    pub at: u64,
    pub text: String,
}

pub struct LanListener {
    pub addr: SocketAddr,
    pub stop: Option<oneshot::Sender<()>>,
}

#[derive(Default)]
pub struct Access {
    pub agents_on: bool,
    pub agent_token: String,
    pub activity: VecDeque<Activity>,
    pub last_agent_call: Option<Instant>,

    pub remote_on: bool,
    pub join_code: String,
    pub join_failures: u32,
    pub devices: BTreeSet<String>,
    pub listeners: Vec<LanListener>,
    pub remote_problem: Option<String>,
    /// A request came in on a network listener since the remote was turned on.
    /// If it stays false, a firewall is the usual reason.
    pub reached: bool,

    /// Named colors saved on this computer, for every show.
    pub colors: Vec<crate::colors::SavedColor>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AgentsMeta {
    pub on: bool,
    /// Only for the laptop's own screens.
    pub url: Option<String>,
    pub token: Option<String>,
    /// The command that connects Claude Code, ready to paste.
    pub connect_command: Option<String>,
    /// An agent made a call in the last half minute.
    pub busy: bool,
    pub activity: Vec<Activity>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RemoteMeta {
    pub on: bool,
    /// Addresses to open on a phone, best first.
    pub urls: Vec<String>,
    /// Only for the laptop's own screens.
    pub join_code: Option<String>,
    pub devices: usize,
    pub problem: Option<String>,
    pub locked_out: bool,
    /// Anything has reached the network listeners since the remote was turned on.
    pub reached: bool,
    /// How to let phones through this computer's firewall. Laptop only.
    pub firewall: Option<crate::remote::FirewallHelp>,
}

impl Access {
    /// Read the saved settings. A token is made the first time.
    pub fn load(settings: &serde_json::Map<String, serde_json::Value>) -> Access {
        let flag = |k: &str| settings.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
        let token = settings
            .get("agent_token")
            .and_then(|v| v.as_str())
            .filter(|t| t.len() >= 32)
            .map(str::to_string)
            .unwrap_or_else(|| random_hex(24));
        let devices = settings
            .get("remote_devices")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str())
                    .filter(|t| t.len() >= 32)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        Access {
            agents_on: flag("agents_on"),
            agent_token: token,
            remote_on: flag("remote_on"),
            join_code: random_code(),
            devices,
            colors: crate::colors::load(settings),
            ..Access::default()
        }
    }

    pub fn note(&mut self, text: impl Into<String>) {
        self.activity.push_back(Activity {
            at: unix_ms(),
            text: text.into(),
        });
        while self.activity.len() > ACTIVITY_KEPT {
            self.activity.pop_front();
        }
    }

    pub fn agents_meta(&self, port: u16, local: bool) -> AgentsMeta {
        let url = format!("http://127.0.0.1:{port}/mcp");
        let command = format!(
            "claude mcp add --transport http cuelight {url} --header \"Authorization: Bearer {}\"",
            self.agent_token
        );
        AgentsMeta {
            on: self.agents_on,
            url: local.then(|| url.clone()),
            token: local.then(|| self.agent_token.clone()),
            connect_command: local.then_some(command),
            busy: self
                .last_agent_call
                .is_some_and(|t| t.elapsed().as_secs() < BUSY_FOR_SECS),
            activity: self.activity.iter().rev().cloned().collect(),
        }
    }

    pub fn remote_meta(&self, local: bool, port: u16) -> RemoteMeta {
        RemoteMeta {
            on: self.remote_on,
            urls: self
                .listeners
                .iter()
                .map(|l| format!("http://{}/", l.addr))
                .collect(),
            join_code: (local && self.remote_on).then(|| self.join_code.clone()),
            devices: self.devices.len(),
            problem: self.remote_problem.clone(),
            locked_out: self.join_failures >= JOIN_TRIES,
            reached: self.reached,
            firewall: local.then(|| crate::remote::firewall_help(port)),
        }
    }

    /// A phone or tablet typed or scanned the right code.
    pub fn pair_device(&mut self) -> String {
        let token = random_hex(24);
        self.devices.insert(token.clone());
        while self.devices.len() > DEVICES_KEPT {
            let first = self.devices.iter().next().cloned();
            if let Some(f) = first {
                self.devices.remove(&f);
            }
        }
        token
    }

    pub fn devices_json(&self) -> serde_json::Value {
        serde_json::json!(self.devices.iter().collect::<Vec<_>>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_and_tokens_look_right() {
        let c = random_code();
        assert_eq!(c.len(), 6);
        assert!(c.chars().all(|ch| ch.is_ascii_digit()));
        assert_eq!(random_hex(24).len(), 48);
        assert_ne!(random_hex(24), random_hex(24));
    }

    #[test]
    fn secrets_compare() {
        assert!(same_secret("abc", "abc"));
        assert!(!same_secret("abc", "abd"));
        assert!(!same_secret("abc", "abcd"));
    }

    #[test]
    fn load_keeps_a_saved_token_and_makes_one_otherwise() {
        let fresh = Access::load(&Default::default());
        assert!(!fresh.agents_on && !fresh.remote_on);
        assert_eq!(fresh.agent_token.len(), 48);
        let mut saved = serde_json::Map::new();
        saved.insert("agents_on".into(), true.into());
        saved.insert("agent_token".into(), fresh.agent_token.clone().into());
        let again = Access::load(&saved);
        assert!(again.agents_on);
        assert_eq!(again.agent_token, fresh.agent_token);
    }

    #[test]
    fn remote_meta_hides_the_code_from_remotes() {
        let mut a = Access::load(&Default::default());
        a.remote_on = true;
        assert!(a.remote_meta(true, 7700).join_code.is_some());
        assert!(a.remote_meta(false, 7700).join_code.is_none());
        assert!(a.remote_meta(true, 7700).firewall.is_some());
        assert!(a.remote_meta(false, 7700).firewall.is_none());
        assert!(a.agents_meta(7700, false).token.is_none());
        assert!(
            a.agents_meta(7700, true)
                .connect_command
                .unwrap()
                .contains("http://127.0.0.1:7700/mcp")
        );
    }
}
