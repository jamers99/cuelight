//! `cuelight install` and `cuelight uninstall`: setting the app up on Linux
//! after `mise use -g github:jamers99/cuelight`.
//!
//! Install adds Cuelight to the app menu for this user, then runs
//! `packaging/linux/cuelight-setup.sh` once through `sudo` for the two things
//! that need root: the ENTTEC's udev rule and the firewall port for phones.
//! Uninstall undoes both. Shows are left alone.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use engine::showfile::write_atomic;

const SETUP: &str = include_str!("../../../packaging/linux/cuelight-setup.sh");
const ICON: &[u8] = include_bytes!("../../app/icons/128x128.png");
const DESKTOP_PATH: &str = "applications/cuelight.desktop";
const ICON_PATH: &str = "icons/hicolor/128x128/apps/cuelight.png";

/// `install` or `uninstall`.
pub fn run(step: &str) -> ExitCode {
    let done = if step == "install" {
        install()
    } else {
        uninstall()
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn install() -> Result<(), String> {
    let exe = std::env::current_exe().and_then(|p| p.canonicalize());
    let exe = stable_path(exe.map_err(|e| format!("Couldn't find this program: {e}"))?);
    let share = crate::data_home().ok_or("HOME isn't set")?;
    for (path, bytes) in [
        (ICON_PATH, ICON),
        (DESKTOP_PATH, desktop_entry(&exe).as_bytes()),
    ] {
        let path = share.join(path);
        write_atomic(&path, bytes)
            .map_err(|e| format!("Couldn't write {}: {e}", path.display()))?;
    }
    println!("Added Cuelight to the app menu.");
    println!(
        "Next, sudo sets up the ENTTEC (so you don't need the uucp group) and opens \
         TCP {} so phones can join.",
        crate::DEFAULT_PORT
    );
    let firewall = crate::remote::linux_firewall().unwrap_or("none");
    sudo_setup(&["install", firewall])?;
    println!(
        "Done. Open Cuelight from the app menu, or run `cuelight` (`cuelight --serve` for no window)."
    );
    Ok(())
}

fn uninstall() -> Result<(), String> {
    if let Some(share) = crate::data_home() {
        for p in [DESKTOP_PATH, ICON_PATH] {
            let _ = std::fs::remove_file(share.join(p));
        }
    }
    sudo_setup(&["uninstall"])?;
    println!(
        "Removed from the app menu, the ENTTEC rule and the firewall. Your shows are still \
         in {}. To remove the program: mise uninstall github:jamers99/cuelight",
        crate::Config::default_data_dir().display()
    );
    Ok(())
}

fn desktop_entry(exe: &Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Cuelight\nComment=Simple stage lighting\n\
         Exec=\"{}\"\nIcon=cuelight\nStartupWMClass=cuelight\nCategories=Utility;\nTerminal=false\n",
        exe.display()
    )
}

/// mise installs by version (`.../installs/github-jamers99-cuelight/1.2.0/cuelight`)
/// with a `latest` link beside the version folder. Going through `latest` means
/// `mise up` needs no reinstall. Anywhere else (a build folder), the path is kept.
fn stable_path(exe: PathBuf) -> PathBuf {
    let (Some(dir), Some(name)) = (exe.parent(), exe.file_name()) else {
        return exe;
    };
    let latest = dir.with_file_name("latest");
    if latest.canonicalize().is_ok_and(|l| l == dir) {
        latest.join(name)
    } else {
        exe
    }
}

/// Run the setup script as root, piped in so there's no file to leave behind.
fn sudo_setup(args: &[&str]) -> Result<(), String> {
    let mut child = Command::new("sudo")
        .args(["sh", "-s", "--"])
        .args(args)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Couldn't run sudo: {e}"))?;
    child
        .stdin
        .take()
        .expect("piped")
        .write_all(SETUP.as_bytes())
        .map_err(|e| format!("Couldn't run the setup: {e}"))?;
    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("The setup with sudo didn't finish. Run this again to retry.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versioned_installs_go_through_latest() {
        let root = std::env::temp_dir().join(format!("cuelight-install-{}", std::process::id()));
        let version = root.join("1.2.0");
        std::fs::create_dir_all(&version).unwrap();
        let root = root.canonicalize().unwrap();
        let exe = root.join("1.2.0/cuelight");
        // No `latest` beside it (a build folder): the path is kept.
        assert_eq!(stable_path(exe.clone()), exe);
        std::os::unix::fs::symlink("./1.2.0", root.join("latest")).unwrap();
        assert_eq!(stable_path(exe.clone()), root.join("latest/cuelight"));
        // `latest` pointing at another version: the path is kept.
        std::fs::remove_file(root.join("latest")).unwrap();
        std::fs::create_dir_all(root.join("1.3.0")).unwrap();
        std::os::unix::fs::symlink("./1.3.0", root.join("latest")).unwrap();
        assert_eq!(stable_path(exe.clone()), exe);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn desktop_entry_runs_the_program() {
        let entry = desktop_entry(Path::new("/home/me/mise/latest/cuelight"));
        assert!(entry.contains("Exec=\"/home/me/mise/latest/cuelight\"\n"));
        assert!(entry.starts_with("[Desktop Entry]\n"));
    }

    /// The script and the Connect panel's hint agree on the port and the note.
    #[test]
    fn setup_script_matches_the_app() {
        assert!(SETUP.contains(&format!("\nport={}/tcp\n", crate::DEFAULT_PORT)));
        assert!(SETUP.contains(&format!("\nnote={}\n", crate::remote::OPENED_NOTE)));
    }
}
