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

const SETUP: &str = include_str!("../../../packaging/linux/cuelight-setup.sh");
const ICON: &[u8] = include_bytes!("../../app/icons/128x128.png");

pub fn install() -> ExitCode {
    finish(run_install())
}

pub fn uninstall() -> ExitCode {
    finish(run_uninstall())
}

fn finish(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn linux_only() -> Result<(), String> {
    if cfg!(target_os = "linux") {
        Ok(())
    } else {
        Err("This is for Linux. On Windows, use the installer.".into())
    }
}

fn run_install() -> Result<(), String> {
    linux_only()?;
    if Path::new("/usr/lib/Cuelight").exists() {
        return Err("An older Cuelight package is installed. Remove it first \
             (sudo pacman -R cuelight-git), then run this again."
            .into());
    }
    let exe = std::env::current_exe().and_then(|p| p.canonicalize());
    let exe = stable_path(exe.map_err(|e| format!("Couldn't find this program: {e}"))?);
    let share = crate::data_home().ok_or("HOME isn't set")?;
    write(&share.join(ICON_PATH), ICON)?;
    write(&share.join(DESKTOP_PATH), desktop_entry(&exe).as_bytes())?;
    println!("Added Cuelight to the app menu.");
    println!(
        "Next, sudo sets up the ENTTEC (so you don't need the uucp group) and opens \
         TCP 7700 so phones can join."
    );
    sudo_setup("install")?;
    println!(
        "Done. Open Cuelight from the app menu, or run `cuelight` (`cuelight --serve` for no window)."
    );
    Ok(())
}

fn run_uninstall() -> Result<(), String> {
    linux_only()?;
    if let Some(share) = crate::data_home() {
        for p in [DESKTOP_PATH, ICON_PATH] {
            let _ = std::fs::remove_file(share.join(p));
        }
    }
    sudo_setup("uninstall")?;
    println!(
        "Removed from the app menu, the ENTTEC rule and the firewall. Your shows are still \
         in {}. To remove the program: mise uninstall github:jamers99/cuelight",
        crate::Config::default_data_dir().display()
    );
    Ok(())
}

const DESKTOP_PATH: &str = "applications/cuelight.desktop";
const ICON_PATH: &str = "icons/hicolor/128x128/apps/cuelight.png";

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("Couldn't write {}: {e}", path.display());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    std::fs::write(path, bytes).map_err(fail)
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
fn sudo_setup(step: &str) -> Result<(), String> {
    let mut child = Command::new("sudo")
        .args(["sh", "-s", "--", step])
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

#[cfg(all(test, unix))]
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
}
