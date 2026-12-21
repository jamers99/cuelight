//! A background thread that keeps sending the current universe.
//!
//! The ENTTEC Pro always outputs the newest values it was given, so a plain
//! thread that resends the whole universe about 40 times a second is enough.
//! If the box is unplugged, the sender reports it and tries again every second,
//! then resends the current values as soon as it's back.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::enttec::{UNIVERSE_SIZE, Universe, write_frame};
use crate::port::open_enttec;

/// Whether DMX is reaching the box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Hasn't tried to connect yet.
    Starting,
    /// Sending to this port.
    Connected(String),
    /// Not sending; the reason in plain words. It keeps retrying.
    Disconnected(String),
}

/// Something that opens an output: returns a name for it and a writer.
pub type Opener = Box<dyn FnMut() -> Result<(String, Box<dyn Write + Send>), String> + Send>;

/// Timing settings for the sender.
#[derive(Debug, Clone, Copy)]
pub struct Config {
    /// Frames per second. About 40 is plenty for the Pro.
    pub fps: u32,
    /// How long to wait between reconnect attempts.
    pub retry: Duration,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            fps: 40,
            retry: Duration::from_secs(1),
        }
    }
}

struct Shared {
    universe: Mutex<Universe>,
    status: Mutex<Status>,
    stop: AtomicBool,
    frames: AtomicU64,
}

/// Sends the current universe on its own thread until dropped.
pub struct Sender {
    shared: Arc<Shared>,
    handle: Option<JoinHandle<()>>,
}

impl Sender {
    /// Starts sending to the ENTTEC at `path`, or the first one found.
    pub fn enttec(path: Option<PathBuf>, config: Config) -> Sender {
        let opener: Opener = Box::new(move || {
            open_enttec(path.as_deref())
                .map(|(p, port)| {
                    let w: Box<dyn Write + Send> = Box::new(port);
                    (p.display().to_string(), w)
                })
                .map_err(|e| e.to_string())
        });
        Sender::start(opener, config)
    }

    /// Starts sending through any opener. Tests use this with a fake port.
    pub fn start(mut opener: Opener, config: Config) -> Sender {
        let shared = Arc::new(Shared {
            universe: Mutex::new([0; UNIVERSE_SIZE]),
            status: Mutex::new(Status::Starting),
            stop: AtomicBool::new(false),
            frames: AtomicU64::new(0),
        });
        let s = shared.clone();
        let period = Duration::from_secs_f64(1.0 / config.fps.max(1) as f64);

        let handle = std::thread::Builder::new()
            .name("dmx-sender".into())
            .spawn(move || {
                let mut port: Option<Box<dyn Write + Send>> = None;
                let mut next_try = Instant::now();
                let mut next_frame = Instant::now();

                while !s.stop.load(Ordering::Relaxed) {
                    let now = Instant::now();
                    if port.is_none() && now >= next_try {
                        match opener() {
                            Ok((name, w)) => {
                                port = Some(w);
                                *s.status.lock().unwrap() = Status::Connected(name);
                            }
                            Err(e) => {
                                *s.status.lock().unwrap() = Status::Disconnected(e);
                                next_try = now + config.retry;
                            }
                        }
                    }

                    if let Some(w) = port.as_mut() {
                        let universe = *s.universe.lock().unwrap();
                        match write_frame(w, &universe) {
                            Ok(()) => {
                                s.frames.fetch_add(1, Ordering::Relaxed);
                            }
                            Err(e) => {
                                port = None;
                                *s.status.lock().unwrap() =
                                    Status::Disconnected(format!("Lost the DMX box: {e}"));
                                next_try = Instant::now() + config.retry;
                            }
                        }
                    }

                    next_frame += period;
                    let now = Instant::now();
                    if next_frame > now {
                        std::thread::sleep(next_frame - now);
                    } else {
                        // Fell behind (machine was busy); don't try to catch up in a burst.
                        next_frame = now;
                    }
                }
            })
            .expect("failed to start the DMX sender thread");

        Sender {
            shared,
            handle: Some(handle),
        }
    }

    /// Replaces the whole universe.
    pub fn set_universe(&self, universe: &Universe) {
        *self.shared.universe.lock().unwrap() = *universe;
    }

    /// Sets one channel. `channel` is 1-based, like on a lighting desk.
    ///
    /// # Panics
    /// If `channel` is 0 or above 512.
    pub fn set_channel(&self, channel: usize, value: u8) {
        assert!(
            (1..=UNIVERSE_SIZE).contains(&channel),
            "DMX channels run from 1 to 512, got {channel}"
        );
        self.shared.universe.lock().unwrap()[channel - 1] = value;
    }

    /// The values being sent now.
    pub fn universe(&self) -> Universe {
        *self.shared.universe.lock().unwrap()
    }

    /// Whether DMX is reaching the box.
    pub fn status(&self) -> Status {
        self.shared.status.lock().unwrap().clone()
    }

    /// How many frames have been sent so far.
    pub fn frames_sent(&self) -> u64 {
        self.shared.frames.load(Ordering::Relaxed)
    }
}

impl Drop for Sender {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enttec::FRAME_LEN;
    use std::io;

    /// A fake port that records what was written, and can be told to fail.
    #[derive(Clone, Default)]
    struct FakePort {
        bytes: Arc<Mutex<Vec<u8>>>,
        broken: Arc<AtomicBool>,
    }

    impl Write for FakePort {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if self.broken.load(Ordering::Relaxed) {
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, "unplugged"));
            }
            self.bytes.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn fast() -> Config {
        Config {
            fps: 200,
            retry: Duration::from_millis(20),
        }
    }

    fn wait_for(mut cond: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !cond() {
            assert!(Instant::now() < deadline, "timed out waiting");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn last_frame(port: &FakePort) -> Vec<u8> {
        let b = port.bytes.lock().unwrap();
        let n = b.len() / FRAME_LEN;
        b[(n - 1) * FRAME_LEN..n * FRAME_LEN].to_vec()
    }

    #[test]
    fn sends_whole_frames_with_the_current_values() {
        let port = FakePort::default();
        let p = port.clone();
        let sender = Sender::start(
            Box::new(move || Ok(("fake".into(), Box::new(p.clone()) as Box<dyn Write + Send>))),
            fast(),
        );
        sender.set_channel(1, 255);
        sender.set_channel(51, 100);
        wait_for(|| sender.frames_sent() >= 3);
        assert_eq!(sender.status(), Status::Connected("fake".into()));

        let start = sender.frames_sent();
        wait_for(|| sender.frames_sent() >= start + 2);
        let f = last_frame(&port);
        assert_eq!(port.bytes.lock().unwrap().len() % FRAME_LEN, 0);
        assert_eq!(f[5], 255); // channel 1
        assert_eq!(f[55], 100); // channel 51
    }

    #[test]
    fn reports_a_missing_box_and_keeps_trying() {
        let attempts = Arc::new(AtomicU64::new(0));
        let a = attempts.clone();
        let sender = Sender::start(
            Box::new(move || {
                a.fetch_add(1, Ordering::Relaxed);
                Err("No ENTTEC found".into())
            }),
            fast(),
        );
        wait_for(|| attempts.load(Ordering::Relaxed) >= 3);
        assert_eq!(
            sender.status(),
            Status::Disconnected("No ENTTEC found".into())
        );
        assert_eq!(sender.frames_sent(), 0);
    }

    #[test]
    fn reconnects_after_unplug_and_resends_current_values() {
        let port = FakePort::default();
        let p = port.clone();
        let sender = Sender::start(
            Box::new(move || {
                if p.broken.load(Ordering::Relaxed) {
                    Err("No ENTTEC found".into())
                } else {
                    Ok(("fake".into(), Box::new(p.clone()) as Box<dyn Write + Send>))
                }
            }),
            fast(),
        );
        wait_for(|| sender.frames_sent() >= 2);

        port.broken.store(true, Ordering::Relaxed);
        wait_for(|| matches!(sender.status(), Status::Disconnected(_)));

        sender.set_channel(11, 42);
        port.broken.store(false, Ordering::Relaxed);
        wait_for(|| sender.status() == Status::Connected("fake".into()));
        let start = sender.frames_sent();
        wait_for(|| sender.frames_sent() >= start + 2);
        assert_eq!(last_frame(&port)[15], 42); // channel 11
    }

    #[test]
    #[should_panic(expected = "DMX channels run from 1 to 512")]
    fn channel_zero_is_rejected() {
        let sender = Sender::start(Box::new(|| Err("none".into())), fast());
        sender.set_channel(0, 1);
    }
}
