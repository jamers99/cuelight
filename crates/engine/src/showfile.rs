//! Saving and opening show files safely.
//!
//! A save writes a temporary file next to the show, flushes it to disk and
//! then swaps it in, so a crash mid-save never leaves a half-written show.
//! Backups keep the last few versions as `name.json.bak1` (newest) to
//! `name.json.bak5`.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::show::{CueId, Show};

pub const BACKUPS: usize = 5;

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

pub fn backup_path(path: &Path, n: usize) -> PathBuf {
    with_suffix(path, &format!(".bak{n}"))
}

/// Write `bytes` to `path` all at once: temp file, flush, rename.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            fs::create_dir_all(dir)?;
        }
    }
    let tmp = with_suffix(path, ".tmp");
    {
        let mut f = File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    // Make the rename itself survive a power cut.
    if let Some(dir) = path.parent() {
        if let Ok(d) = File::open(if dir.as_os_str().is_empty() {
            Path::new(".")
        } else {
            dir
        }) {
            let _ = d.sync_all();
        }
    }
    Ok(())
}

/// Move `path` into the backups, shifting older ones down.
pub fn rotate_backups(path: &Path) -> std::io::Result<()> {
    if !path.exists() {
        return Ok(());
    }
    for n in (1..BACKUPS).rev() {
        let from = backup_path(path, n);
        if from.exists() {
            fs::rename(&from, backup_path(path, n + 1))?;
        }
    }
    fs::copy(path, backup_path(path, 1))?;
    Ok(())
}

#[derive(Debug)]
pub enum ShowFileError {
    Io(std::io::Error),
    NotAShow(String),
    Invalid(String),
}

impl std::fmt::Display for ShowFileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ShowFileError::Io(e) => write!(f, "{e}"),
            ShowFileError::NotAShow(e) => write!(f, "this doesn't look like a show file ({e})"),
            ShowFileError::Invalid(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ShowFileError {}

impl From<std::io::Error> for ShowFileError {
    fn from(e: std::io::Error) -> Self {
        ShowFileError::Io(e)
    }
}

/// Save a show. With `backup`, the file being replaced goes into the backups.
pub fn save(path: &Path, show: &Show, backup: bool) -> Result<(), ShowFileError> {
    let json =
        serde_json::to_vec_pretty(show).map_err(|e| ShowFileError::Invalid(e.to_string()))?;
    if backup {
        rotate_backups(path)?;
    }
    write_atomic(path, &json)?;
    Ok(())
}

pub fn load(path: &Path) -> Result<Show, ShowFileError> {
    let bytes = fs::read(path)?;
    let show: Show =
        serde_json::from_slice(&bytes).map_err(|e| ShowFileError::NotAShow(e.to_string()))?;
    show.validate().map_err(ShowFileError::Invalid)?;
    Ok(show)
}

/// Written while the app runs, deleted on a clean exit. If it's still there
/// at startup, the app crashed and can offer to resume where it was.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResumeInfo {
    pub show_path: PathBuf,
    pub cue: Option<CueId>,
    pub cue_name: Option<String>,
    pub master: f32,
}

pub fn write_resume(path: &Path, info: &ResumeInfo) -> std::io::Result<()> {
    let json = serde_json::to_vec_pretty(info).expect("resume info serializes");
    write_atomic(path, &json)
}

pub fn read_resume(path: &Path) -> Option<ResumeInfo> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn clear_resume(path: &Path) {
    let _ = fs::remove_file(path);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("simple-lights-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn saves_and_opens() {
        let dir = temp_dir("save");
        let path = dir.join("show.json");
        let show = Show::church_rig("Nehemiah");
        save(&path, &show, true).unwrap();
        assert_eq!(load(&path).unwrap(), show);
        assert!(!with_suffix(&path, ".tmp").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn keeps_rolling_backups() {
        let dir = temp_dir("backups");
        let path = dir.join("show.json");
        for i in 0..8 {
            let show = Show::church_rig(&format!("v{i}"));
            save(&path, &show, true).unwrap();
        }
        assert_eq!(load(&path).unwrap().name, "v7");
        assert_eq!(load(&backup_path(&path, 1)).unwrap().name, "v6");
        assert_eq!(load(&backup_path(&path, 5)).unwrap().name, "v2");
        assert!(!backup_path(&path, 6).exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn autosave_without_backup_leaves_backups_alone() {
        let dir = temp_dir("autosave");
        let path = dir.join("show.json");
        save(&path, &Show::church_rig("a"), true).unwrap();
        save(&path, &Show::church_rig("b"), false).unwrap();
        assert!(!backup_path(&path, 1).exists());
        assert_eq!(load(&path).unwrap().name, "b");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn says_plainly_when_a_file_isnt_a_show() {
        let dir = temp_dir("bad");
        let path = dir.join("notes.json");
        fs::write(&path, b"{\"hello\": 1}").unwrap();
        let err = load(&path).unwrap_err().to_string();
        assert!(err.contains("doesn't look like a show file"), "{err}");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn resume_file_round_trip() {
        let dir = temp_dir("resume");
        let path = dir.join("resume.json");
        assert!(read_resume(&path).is_none());
        let info = ResumeInfo {
            show_path: dir.join("show.json"),
            cue: Some(4),
            cue_name: Some("Act 2".into()),
            master: 0.8,
        };
        write_resume(&path, &info).unwrap();
        assert_eq!(read_resume(&path), Some(info));
        clear_resume(&path);
        assert!(read_resume(&path).is_none());
        fs::remove_dir_all(dir).unwrap();
    }
}
