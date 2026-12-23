//! Keep the screen on while the window is in front.
//!
//! The window tells this when it gains or loses focus. While it has focus a
//! systemd idle lock is held, so hypridle doesn't blank or lock the screen
//! while someone is setting up or running cues. Once the window has been out
//! of front for a few seconds the lock is let go and the screen sleeps as
//! usual. Show mode's own lock is separate and stays on regardless.
//!
//! On Linux it tells the server whether the lock is held while the window is
//! in front, so the screens can warn when the laptop may lock. Elsewhere it
//! stays quiet in program mode, as before.
//!
//! Taking the lock waits briefly to see that it worked, so it runs on its own
//! thread and focus changes never hold up the window.

use std::sync::Mutex;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use server::AwakeReporter;
use server::showmode::Inhibitor;

/// How long the window can be out of front before the screen may sleep.
/// Covers quick flips: a menu, a file picker, alt-tab and back.
const LET_GO_AFTER: Duration = Duration::from_secs(5);

pub struct ScreenOn(Mutex<Option<(Sender<bool>, JoinHandle<()>)>>);

impl ScreenOn {
    pub fn start(reporter: Option<AwakeReporter>) -> ScreenOn {
        let report = move |held: Option<bool>| {
            if cfg!(target_os = "linux")
                && let Some(r) = &reporter
            {
                r.window(held);
            }
        };
        let (tx, rx) = mpsc::channel::<bool>();
        let thread = std::thread::Builder::new()
            .name("screen-on".into())
            .spawn(move || {
                let mut lock: Option<Inhibitor> = None;
                let mut let_go_at: Option<Instant> = None;
                let mut warned = false;
                loop {
                    let focused = match let_go_at {
                        Some(at) => {
                            match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
                                Ok(f) => f,
                                Err(RecvTimeoutError::Timeout) => {
                                    lock = None;
                                    let_go_at = None;
                                    continue;
                                }
                                Err(RecvTimeoutError::Disconnected) => break,
                            }
                        }
                        None => match rx.recv() {
                            Ok(f) => f,
                            Err(_) => break,
                        },
                    };
                    if focused {
                        let_go_at = None;
                        if lock.is_none() {
                            match Inhibitor::start_screen_on() {
                                Ok(i) => lock = Some(i),
                                Err(e) if !warned => {
                                    warned = true;
                                    eprintln!("Couldn't keep the screen on: {e}");
                                }
                                Err(_) => {}
                            }
                        }
                        report(Some(lock.is_some()));
                    } else {
                        report(None);
                        if lock.is_some() && let_go_at.is_none() {
                            let_go_at = Some(Instant::now() + LET_GO_AFTER);
                        }
                    }
                }
                // Dropping the lock here lets the screen sleep again.
                drop(lock);
            })
            .expect("couldn't start the screen-on thread");
        ScreenOn(Mutex::new(Some((tx, thread))))
    }

    /// The window gained or lost focus.
    pub fn focused(&self, focused: bool) {
        if let Ok(guard) = self.0.lock()
            && let Some((tx, _)) = guard.as_ref()
        {
            let _ = tx.send(focused);
        }
    }

    /// Let go of the lock and wait for it to be gone, on exit.
    pub fn stop(&self) {
        let taken = self.0.lock().ok().and_then(|mut g| g.take());
        if let Some((tx, thread)) = taken {
            drop(tx);
            let _ = thread.join();
        }
    }
}
