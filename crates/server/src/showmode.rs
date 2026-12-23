//! Keeping the screen from locking, so GO never lands on the lock screen in
//! the middle of a sermon.
//!
//! Show mode holds this lock for as long as it's on, and the window app holds
//! one while its window is in front. Both are the same, and take two locks,
//! since desktops listen to one or the other:
//!
//! - a systemd idle lock, taken by running
//!   `systemd-inhibit --what=idle ... cat`. `cat` reads a pipe from us, so if
//!   the app goes away, even in a crash, the pipe closes, `cat` ends and the
//!   lock goes with it.
//! - an `org.freedesktop.ScreenSaver` Inhibit on the session D-Bus, which is
//!   the one Omarchy's idle service listens to (tested Dec 21, 2026; it
//!   ignores the systemd one). It belongs to our own D-Bus connection, so it
//!   also ends when the app does, even in a crash. Linux only.
//!
//! Either one working is enough. Only when neither does do the screens say
//! the laptop may lock.

use std::process::{Child, Command, Stdio};

pub struct Inhibitor {
    child: Option<Child>,
    #[cfg(target_os = "linux")]
    screensaver: Option<screensaver::Lock>,
}

impl Inhibitor {
    /// Show mode's lock.
    pub fn start() -> std::io::Result<Inhibitor> {
        Inhibitor::start_for("Show mode is on")
    }

    /// The window's lock while it's in front.
    pub fn start_screen_on() -> std::io::Result<Inhibitor> {
        Inhibitor::start_for("Cuelight is in front")
    }

    /// Takes whichever locks it can. Fails only if it got none.
    fn start_for(why: &str) -> std::io::Result<Inhibitor> {
        #[cfg(target_os = "linux")]
        {
            let (child, screensaver) = either(systemd_lock(why), screensaver::Lock::take(why))?;
            Ok(Inhibitor { child, screensaver })
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(Inhibitor {
                child: Some(systemd_lock(why)?),
            })
        }
    }

    /// Show mode without the lock, when it couldn't be taken.
    pub fn none() -> Inhibitor {
        Inhibitor {
            child: None,
            #[cfg(target_os = "linux")]
            screensaver: None,
        }
    }

    /// Whether this is keeping the screen on.
    pub fn holds(&self) -> bool {
        #[cfg(target_os = "linux")]
        if self.screensaver.is_some() {
            return true;
        }
        self.child.is_some()
    }
}

impl Drop for Inhibitor {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn systemd_lock(why: &str) -> std::io::Result<Child> {
    let mut child = Command::new("systemd-inhibit")
        .arg("--what=idle")
        .arg("--who=Cuelight")
        .arg(format!("--why={why}"))
        .arg("--mode=block")
        .arg("cat")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    // If it fails (no systemd, not allowed), it exits straight away.
    std::thread::sleep(std::time::Duration::from_millis(150));
    if let Some(status) = child.try_wait()? {
        let mut err = String::new();
        if let Some(mut e) = child.stderr.take() {
            use std::io::Read;
            let _ = e.read_to_string(&mut err);
        }
        let err = err.trim();
        return Err(std::io::Error::other(if err.is_empty() {
            format!("systemd-inhibit exited ({status})")
        } else {
            format!("systemd-inhibit: {err}")
        }));
    }
    Ok(child)
}

/// Keeps whichever of two locks worked, and fails only if both did.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn either<A, B>(
    a: std::io::Result<A>,
    b: std::io::Result<B>,
) -> std::io::Result<(Option<A>, Option<B>)> {
    match (a, b) {
        (Err(a), Err(b)) => Err(std::io::Error::other(format!("{a}; {b}"))),
        (a, b) => Ok((a.ok(), b.ok())),
    }
}

/// What the screens say when the laptop may lock, or `None` when it won't.
/// Each lock is `None` when it isn't wanted right now (show mode off, the
/// window not in front), or else whether it's held. One held lock is enough.
pub fn awake_problem(show_mode: Option<bool>, window: Option<bool>) -> Option<String> {
    let wanted: Vec<bool> = [show_mode, window].into_iter().flatten().collect();
    if wanted.is_empty() || wanted.contains(&true) {
        return None;
    }
    Some(if cfg!(target_os = "linux") {
        "This laptop may lock during the show. Turn on Stay Awake (Super+Ctrl+I).".into()
    } else {
        "This laptop may lock during the show. Turn off its screen lock.".into()
    })
}

#[cfg(target_os = "linux")]
mod screensaver {
    use std::time::Duration;

    use zbus::blocking::Connection;

    const SERVICE: &str = "org.freedesktop.ScreenSaver";
    const PATH: &str = "/org/freedesktop/ScreenSaver";

    /// An Inhibit held on our own session bus connection. Letting go sends
    /// UnInhibit; the connection closing (a crash) ends it too.
    pub struct Lock {
        conn: Connection,
        cookie: u32,
    }

    impl Lock {
        pub fn take(why: &str) -> std::io::Result<Lock> {
            let inhibit = || -> zbus::Result<Lock> {
                // Never hold the app up for long if the bus is stuck.
                let conn = zbus::blocking::connection::Builder::session()?
                    .method_timeout(Duration::from_secs(1))
                    .build()?;
                let reply = conn.call_method(
                    Some(SERVICE),
                    PATH,
                    Some(SERVICE),
                    "Inhibit",
                    &("Cuelight", why),
                )?;
                let cookie: u32 = reply.body().deserialize()?;
                Ok(Lock { conn, cookie })
            };
            inhibit().map_err(|e| std::io::Error::other(format!("screensaver lock: {e}")))
        }
    }

    impl Drop for Lock {
        fn drop(&mut self) {
            let _ = self.conn.call_method(
                Some(SERVICE),
                PATH,
                Some(SERVICE),
                "UnInhibit",
                &(self.cookie,),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failed(why: &str) -> std::io::Result<()> {
        Err(std::io::Error::other(why.to_string()))
    }

    #[test]
    fn one_lock_working_is_enough() {
        assert!(matches!(
            either(Ok(1), failed("no bus")),
            Ok((Some(1), None))
        ));
        assert!(matches!(
            either(failed("no systemd"), Ok(2)),
            Ok((None, Some(2)))
        ));
        assert!(matches!(either(Ok(1), Ok(2)), Ok((Some(1), Some(2)))));
    }

    #[test]
    fn both_locks_failing_says_why() {
        let err = either(failed("no systemd"), failed("no bus")).unwrap_err();
        assert_eq!(err.to_string(), "no systemd; no bus");
    }

    #[test]
    fn warns_only_when_no_wanted_lock_is_held() {
        // Nothing wanted: program mode with the window in the back.
        assert_eq!(awake_problem(None, None), None);
        assert_eq!(awake_problem(Some(true), None), None);
        assert_eq!(awake_problem(None, Some(true)), None);
        assert!(awake_problem(Some(false), None).is_some());
        assert!(awake_problem(None, Some(false)).is_some());
        assert!(awake_problem(Some(false), Some(false)).is_some());
        // Either lock held keeps the laptop awake.
        assert_eq!(awake_problem(Some(true), Some(false)), None);
        assert_eq!(awake_problem(Some(false), Some(true)), None);
    }

    #[test]
    fn a_lock_never_taken_holds_nothing() {
        assert!(!Inhibitor::none().holds());
    }

    #[test]
    fn taking_the_lock_comes_back_without_a_desktop() {
        // In CI and the cloud there's usually no session bus or logind.
        // Either way this must come back, not hang or panic.
        if let Ok(lock) = Inhibitor::start() {
            assert!(lock.holds());
        }
    }
}
