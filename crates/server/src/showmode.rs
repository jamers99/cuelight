//! Keeping the screen from locking, so GO never lands on the lock screen in
//! the middle of a sermon.
//!
//! Show mode holds this lock for as long as it's on, and the window app holds
//! one while its window is in front. Both are the same: a systemd idle lock,
//! taken by running `systemd-inhibit --what=idle ... cat`. Omarchy's hypridle
//! respects these locks, and since its sleep timer only runs once the laptop
//! is idle, it covers that too.
//!
//! `cat` reads a pipe from us, so if the app goes away, even in a crash, the
//! pipe closes, `cat` ends and the lock goes with it.

use std::process::{Child, Command, Stdio};

pub struct Inhibitor {
    child: Option<Child>,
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

    fn start_for(why: &str) -> std::io::Result<Inhibitor> {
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
                err.to_string()
            }));
        }
        Ok(Inhibitor { child: Some(child) })
    }

    /// Show mode without the lock, when it couldn't be taken.
    pub fn none() -> Inhibitor {
        Inhibitor { child: None }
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
