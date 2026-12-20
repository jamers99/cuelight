//! Show mode keeps the laptop from locking or sleeping, so GO never lands on
//! the lock screen in the middle of a sermon.
//!
//! It holds a systemd inhibitor lock for as long as show mode is on, by
//! running `systemd-inhibit ... sleep infinity`. Omarchy's hypridle respects
//! these locks.

use std::process::{Child, Command, Stdio};

pub struct Inhibitor {
    child: Option<Child>,
}

impl Inhibitor {
    pub fn start() -> std::io::Result<Inhibitor> {
        let mut child = Command::new("systemd-inhibit")
            .args([
                "--what=idle:sleep",
                "--who=Cuelight",
                "--why=Show mode is on",
                "--mode=block",
                "sleep",
                "infinity",
            ])
            .stdin(Stdio::null())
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
