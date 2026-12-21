//! An on-screen MIDI controller, drawn from a controller profile.
//!
//! It opens MIDI ports named after the profile, like
//! "APC mini mk2 (on screen)", so the lighting app finds it the same way it
//! finds the real controller. Presses on the page go to the app as MIDI,
//! and the pad lights the app sends come back to the page. Nothing here is
//! part of the app itself.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use controllers::{Kind, Profile};
use serde::Deserialize;
use tokio::sync::watch;

const PAGE: &str = include_str!("page.html");

/// A press or fader move on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FromPage {
    Press { note: u8 },
    Release { note: u8 },
    Fader { cc: u8, value: u8 },
}

type SendMidi = Box<dyn Fn([u8; 3]) + Send + Sync>;

pub struct Sim {
    profile: Profile,
    leds: Mutex<BTreeMap<u8, (u8, u8)>>,
    changed: watch::Sender<u64>,
    send: SendMidi,
}

impl Sim {
    /// `send` passes MIDI on to the app.
    pub fn new(profile: Profile, send: impl Fn([u8; 3]) + Send + Sync + 'static) -> Arc<Sim> {
        Arc::new(Sim {
            profile,
            leds: Mutex::new(BTreeMap::new()),
            changed: watch::channel(0).0,
            send: Box::new(send),
        })
    }

    pub fn profile(&self) -> &Profile {
        &self.profile
    }

    /// Sends a press or fader move to the app. Notes and faders the profile
    /// doesn't have are ignored.
    pub fn from_page(&self, msg: FromPage) {
        let has = |f: &dyn Fn(&controllers::Control) -> bool| self.profile.controls.iter().any(f);
        let midi = match msg {
            FromPage::Press { note } if has(&|c| c.note == Some(note)) => [0x90, note, 127],
            FromPage::Release { note } if has(&|c| c.note == Some(note)) => [0x80, note, 0],
            FromPage::Fader { cc, value }
                if has(&|c| c.kind == Kind::Fader && c.cc == Some(cc)) =>
            {
                [0xB0, cc, value.min(127)]
            }
            _ => return,
        };
        (self.send)(midi);
    }

    /// A pad light message from the app.
    pub fn from_app(&self, msg: &[u8]) {
        let (ch, note, vel) = match msg {
            [s, note, vel] if s & 0xF0 == 0x90 => (s & 0x0F, *note, *vel),
            [s, note, _] if s & 0xF0 == 0x80 => (0, *note, 0),
            _ => return,
        };
        let mut leds = self.leds.lock().unwrap_or_else(|e| e.into_inner());
        if leds.insert(note, (ch, vel)) != Some((ch, vel)) {
            self.changed.send_modify(|n| *n += 1);
        }
    }

    pub fn leds(&self) -> BTreeMap<u8, (u8, u8)> {
        self.leds.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn state(&self) -> String {
        serde_json::json!({ "leds": self.leds() }).to_string()
    }
}

/// The page, the profile it draws, and the WebSocket it talks over.
pub fn router(sim: Arc<Sim>) -> Router {
    Router::new()
        .route("/", get(|| async { Html(PAGE) }))
        .route(
            "/profile",
            get(|State(sim): State<Arc<Sim>>| async move { Json(sim.profile.clone()) }),
        )
        .route("/ws", get(ws))
        .with_state(sim)
}

/// Only the page itself may connect, not some other website open in the
/// same browser.
fn same_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else {
        return true;
    };
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    origin
        .to_str()
        .ok()
        .and_then(|o| o.split_once("://"))
        .is_some_and(|(_, rest)| rest == host)
}

async fn ws(
    State(sim): State<Arc<Sim>>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    if !same_origin(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    upgrade.on_upgrade(move |socket| talk(sim, socket))
}

async fn talk(sim: Arc<Sim>, socket: WebSocket) {
    let mut held = BTreeSet::new();
    serve(&sim, socket, &mut held).await;
    // A page that goes away mid-press (reloaded, closed, cut off) lets go of
    // what it was holding, so nothing like Shift stays down in the app.
    for note in held {
        sim.from_page(FromPage::Release { note });
    }
}

async fn serve(sim: &Sim, mut socket: WebSocket, held: &mut BTreeSet<u8>) {
    let mut changed = sim.changed.subscribe();
    if socket.send(Message::text(sim.state())).await.is_err() {
        return;
    }
    loop {
        tokio::select! {
            r = changed.changed() => {
                if r.is_err() || socket.send(Message::text(sim.state())).await.is_err() {
                    return;
                }
            }
            msg = socket.recv() => match msg {
                Some(Ok(Message::Text(text))) => {
                    if let Ok(m) = serde_json::from_str::<FromPage>(&text) {
                        match m {
                            FromPage::Press { note } => {
                                held.insert(note);
                            }
                            FromPage::Release { note } => {
                                held.remove(&note);
                            }
                            FromPage::Fader { .. } => {}
                        }
                        sim.from_page(m);
                    }
                }
                Some(Ok(_)) => {}
                _ => return,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn sim() -> (Arc<Sim>, mpsc::Receiver<[u8; 3]>) {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let sim = Sim::new(Profile::bundled().remove(0), move |m| {
            tx.lock().unwrap().send(m).unwrap();
        });
        (sim, rx)
    }

    #[test]
    fn presses_and_faders_become_midi() {
        let (sim, rx) = sim();
        sim.from_page(FromPage::Press { note: 6 });
        sim.from_page(FromPage::Release { note: 6 });
        sim.from_page(FromPage::Fader { cc: 56, value: 200 });
        // Not on the APC mini mk2: ignored.
        sim.from_page(FromPage::Press { note: 90 });
        sim.from_page(FromPage::Fader { cc: 10, value: 3 });
        let sent: Vec<_> = rx.try_iter().collect();
        assert_eq!(sent, vec![[0x90, 6, 127], [0x80, 6, 0], [0xB0, 56, 127]]);
    }

    #[test]
    fn pad_lights_from_the_app_are_kept() {
        let (sim, _rx) = sim();
        let mut changed = sim.changed.subscribe();
        sim.from_app(&[0x96, 0, 21]);
        sim.from_app(&[0x90, 100, 1]);
        sim.from_app(&[0xF0, 1, 2]);
        assert_eq!(sim.leds(), BTreeMap::from([(0, (6, 21)), (100, (0, 1))]));
        assert!(changed.has_changed().unwrap());
        changed.mark_unchanged();
        // The same light again isn't a change.
        sim.from_app(&[0x96, 0, 21]);
        assert!(!changed.has_changed().unwrap());
        sim.from_app(&[0x80, 0, 0]);
        assert_eq!(sim.leds()[&0], (0, 0));
    }

    #[test]
    fn only_the_page_itself_may_connect() {
        let mut h = HeaderMap::new();
        h.insert(header::HOST, "127.0.0.1:7710".parse().unwrap());
        assert!(same_origin(&h));
        h.insert(header::ORIGIN, "http://127.0.0.1:7710".parse().unwrap());
        assert!(same_origin(&h));
        h.insert(header::ORIGIN, "https://example.com".parse().unwrap());
        assert!(!same_origin(&h));
    }
}
