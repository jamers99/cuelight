//! The app's server: runs the engine loop about 40 times a second, feeds the
//! ENTTEC or the simulator, serves the screens and talks to them over a
//! WebSocket on 127.0.0.1.
//!
//! Both the browser (during development) and the Tauri window load the same
//! pages from here.

mod access;
mod agents;
pub mod cli;
pub mod colors;
#[cfg(target_os = "linux")]
pub mod install;
pub mod output;
mod remote;
pub mod showmode;
mod ws;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use axum::extract::{Query, State as AxState};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{any, get, post};
use axum::{Extension, Json, Router};
use engine::showfile::{self, ResumeInfo};
use engine::{Command, Library, Session, Show};
use serde::Serialize;
use tokio::sync::{oneshot, watch};
use tower_http::services::{ServeDir, ServeFile};

use access::Access;
use output::{Output, OutputKind, OutputStatus, Simulator};
pub use remote::Via;
use showmode::Inhibitor;

/// Engine loop rate.
pub const ENGINE_HZ: u64 = 40;
/// Save this long after the last change.
const AUTOSAVE_AFTER: Duration = Duration::from_millis(1500);

/// The usual port. Firewall rules from the installers open this one, so keep
/// it fixed unless `--port` says otherwise.
pub const DEFAULT_PORT: u16 = 7700;

#[derive(Debug, Clone)]
pub struct Config {
    /// 0 picks a free port.
    pub port: u16,
    /// Show files, settings and the resume file live here.
    pub data_dir: PathBuf,
    /// Open this show at startup instead of the last one.
    pub show: Option<PathBuf>,
    /// The built screens (`ui/dist`).
    pub ui_dir: Option<PathBuf>,
    /// Where to send. `None` uses whatever was picked last time (simulator
    /// the very first time), so a restart at church keeps driving the box.
    pub output: Option<OutputKind>,
    pub enttec_port: Option<PathBuf>,
    /// Also accept the Vite dev server's pages.
    pub dev: bool,
    /// Addresses to offer phones and tablets on when the remote is on.
    /// `None` uses this computer's local network addresses.
    pub lan_addrs: Option<Vec<std::net::IpAddr>>,
    /// Look for an APC mini mk2 and use its pads and faders.
    pub controller: bool,
}

/// `$XDG_DATA_HOME`, or `~/.local/share`.
fn data_home() -> Option<PathBuf> {
    match std::env::var_os("XDG_DATA_HOME").filter(|d| !d.is_empty()) {
        Some(d) => Some(PathBuf::from(d)),
        None => std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")),
    }
}

impl Config {
    /// Where shows and settings live: `%APPDATA%\Cuelight` on Windows (the
    /// program's own folder there is read-only), else `cuelight` in
    /// [`data_home`].
    pub fn default_data_dir() -> PathBuf {
        let appdata = cfg!(windows).then(|| std::env::var_os("APPDATA")).flatten();
        match (appdata, data_home()) {
            (Some(a), _) => PathBuf::from(a).join("Cuelight"),
            (None, Some(d)) => d.join("cuelight"),
            (None, None) => PathBuf::from("cuelight-data"),
        }
    }

    /// Where the built screens probably are.
    pub fn default_ui_dir() -> Option<PathBuf> {
        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent()
        {
            let beside = dir.join("ui");
            if beside.join("index.html").exists() {
                return Some(beside);
            }
        }
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/dist");
        repo.join("index.html").exists().then_some(repo)
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            port: DEFAULT_PORT,
            data_dir: Config::default_data_dir(),
            show: None,
            ui_dir: Config::default_ui_dir(),
            output: None,
            enttec_port: None,
            dev: false,
            lan_addrs: None,
            controller: true,
        }
    }
}

/// What the top bar and banners need besides the show itself.
#[derive(Debug, Clone, Serialize)]
pub struct Meta {
    pub show_file: String,
    pub output: OutputKind,
    pub output_status: OutputStatus,
    pub show_mode: bool,
    pub unsaved: bool,
    pub last_save_error: Option<String>,
    /// Set when the app picked up where it was after a crash.
    pub resumed: Option<String>,
    /// Set when the last show couldn't be opened at startup, so the app
    /// started a new one beside it instead.
    pub open_problem: Option<String>,
    pub shows: Vec<String>,
    pub agents: access::AgentsMeta,
    pub remote: access::RemoteMeta,
    /// The controller plugged in, like "APC mini mk2".
    pub controller: Option<String>,
    /// The controllers the app knows, from the bundled and your own profiles.
    pub controllers: Vec<String>,
    /// Profile files in the controllers folder that couldn't be read.
    pub controller_problems: Vec<String>,
    /// Named colors saved on this computer, for every show.
    pub colors: Vec<colors::SavedColor>,
}

pub(crate) struct Inner {
    pub session: Session,
    pub output: Box<dyn Output>,
    pub enttec_port: Option<PathBuf>,
    pub show_path: PathBuf,
    pub dirty: bool,
    pub last_change: Instant,
    pub saved_once: bool,
    pub last_save_error: Option<String>,
    pub resumed: Option<String>,
    pub open_problem: Option<String>,
    pub inhibitor: Option<Inhibitor>,
    pub resume_written: Option<(Option<u32>, u32)>,
}

pub(crate) struct App {
    pub inner: Mutex<Inner>,
    pub started: Instant,
    pub data_dir: PathBuf,
    pub allowed_origins: Vec<String>,
    /// Bumped whenever the state the screens draw changes.
    pub revision: watch::Sender<u64>,
    /// The latest frame, as JSON.
    pub frame: watch::Sender<Arc<str>>,
    /// Agents and the phone/tablet remote.
    pub access: Mutex<Access>,
    /// Bumped when remote devices may have lost access, so their
    /// connections check again.
    pub remote_gate: watch::Sender<u64>,
    /// The port the screens are served on.
    pub port: u16,
    pub ui_dir: Option<PathBuf>,
    pub lan_addrs: Option<Vec<std::net::IpAddr>>,
    /// The controller plugged in, if any.
    pub controller: Mutex<Option<controllers::Profile>>,
    /// The controller profiles the app knows.
    pub profiles: Vec<controllers::Profile>,
    pub profile_problems: Vec<String>,
    /// Set when the server stops, so background threads finish.
    pub closed: AtomicBool,
}

impl App {
    pub fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    pub fn lock(&self) -> MutexGuard<'_, Inner> {
        // A panic while holding the lock shouldn't stop the show.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Change the saved colors and write them to the settings.
    pub(crate) fn edit_colors(
        &self,
        f: impl FnOnce(&mut Vec<colors::SavedColor>) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut access = self.access();
        f(&mut access.colors)?;
        self.remember("colors", serde_json::json!(access.colors));
        Ok(())
    }

    pub fn bump(&self) {
        self.revision.send_modify(|r| *r += 1);
    }

    fn shows_dir(&self) -> PathBuf {
        self.data_dir.join("shows")
    }

    fn resume_path(&self) -> PathBuf {
        self.data_dir.join("resume.json")
    }

    fn settings_path(&self) -> PathBuf {
        self.data_dir.join("settings.json")
    }

    pub fn list_shows(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.shows_dir())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if p.extension()? != "json" {
                    return None;
                }
                Some(p.file_stem()?.to_string_lossy().into_owned())
            })
            .collect();
        names.sort_by_key(|n| n.to_lowercase());
        names
    }

    pub fn show_path_for(&self, name: &str) -> Result<PathBuf, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("give the show a name".into());
        }
        if name.contains(['/', '\\', '\0']) || name.starts_with('.') {
            return Err("show names can't contain / or start with a dot".into());
        }
        Ok(self.shows_dir().join(format!("{name}.json")))
    }

    /// Rename the show, and move its file and backups to the new name so
    /// the Open list matches. Not undoable, like Save as.
    pub fn rename_show(&self, inner: &mut Inner, name: &str) -> Result<(), String> {
        // Checks the name; the file stays in its own folder (`--show`).
        self.show_path_for(name)?;
        let old_path = inner.show_path.clone();
        let new_path = old_path.with_file_name(format!("{}.json", name.trim()));
        if new_path != old_path {
            // On Windows and macOS "christmas" and "Christmas" are one file.
            let same_file = std::fs::canonicalize(&new_path)
                .ok()
                .is_some_and(|p| std::fs::canonicalize(&old_path).ok() == Some(p));
            if new_path.exists() && !same_file {
                return Err(format!("there's already a show called \"{}\"", name.trim()));
            }
            if old_path.exists() {
                std::fs::rename(&old_path, &new_path)
                    .map_err(|e| format!("Couldn't rename the show file: {e}"))?;
                for n in 1..=showfile::BACKUPS {
                    let from = showfile::backup_path(&old_path, n);
                    if from.exists() {
                        let _ = std::fs::rename(&from, showfile::backup_path(&new_path, n));
                    }
                }
            }
        }
        inner.show_path = new_path;
        inner.session.show.name = name.trim().to_string();
        inner.resume_written = None;
        self.save(inner, false)
    }

    /// "Delete" a show from the Open list: its file becomes `name.json.bak`
    /// (left out of the list, and easy to bring back by renaming), and its
    /// backups go with it as `name.json.bak.bak1` and so on, so a new show
    /// of the same name never mixes them up. If it's the open show, the
    /// first other show opens, or a new one with the same lights if there's
    /// none.
    pub fn delete_show(&self, inner: &mut Inner, name: &str) -> Result<(), String> {
        if inner.inhibitor.is_some() {
            return Err("turn off show mode to delete a show".into());
        }
        let old_path = self.show_path_for(name)?;
        // The same file, however `--show` spelled it (or the case it used,
        // on Windows and macOS).
        let open = old_path == inner.show_path
            || std::fs::canonicalize(&old_path)
                .ok()
                .is_some_and(|p| std::fs::canonicalize(&inner.show_path).ok() == Some(p));
        if !open && !old_path.exists() {
            return Err(format!("there's no show called \"{}\"", name.trim()));
        }
        // Keep the latest changes in the file that's set aside.
        if open && inner.dirty {
            self.save(inner, false)?;
        }
        if old_path.exists() {
            let stem = old_path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let bak = (1..)
                .map(|i| match i {
                    1 => format!("{stem}.json.bak"),
                    i => format!("{stem} ({i}).json.bak"),
                })
                .map(|name| old_path.with_file_name(name))
                .find(|p| !p.exists())
                .expect("a free name");
            std::fs::rename(&old_path, &bak)
                .map_err(|e| format!("Couldn't delete the show: {e}"))?;
            for n in 1..=showfile::BACKUPS {
                let from = showfile::backup_path(&old_path, n);
                if from.exists() {
                    let _ = std::fs::rename(&from, showfile::backup_path(&bak, n));
                }
            }
        }
        if !open {
            // The next start mustn't bring it back as an empty show.
            self.remember_last_show(&inner.show_path);
            return Ok(());
        }

        // Open the first other show that loads.
        let next = self.list_shows().into_iter().find_map(|name| {
            let path = self.show_path_for(&name).ok()?;
            Some((showfile::load(&path).ok()?, path))
        });
        inner.dirty = false;
        inner.saved_once = false;
        inner.resumed = None;
        inner.resume_written = None;
        match next {
            Some((show, path)) => {
                inner.session.replace_show(show);
                inner.show_path = path;
                self.remember_last_show(&inner.show_path);
            }
            None => {
                // Nothing left: a new show on the same stage.
                let path = (1..)
                    .map(|i| match i {
                        1 => "My show".to_string(),
                        i => format!("My show {i}"),
                    })
                    .map(|name| self.shows_dir().join(format!("{name}.json")))
                    .find(|p| !p.exists())
                    .expect("a free name");
                let name = path.file_stem().unwrap().to_string_lossy().into_owned();
                let mut show = Show::empty(&name);
                show.lights = inner.session.show.lights.clone();
                show.cable_order = inner.session.show.cable_order.clone();
                inner.session.replace_show(show);
                inner.show_path = path;
                // Unsaved until it is, so autosave tries again if this fails.
                inner.dirty = true;
                self.save(inner, true)?;
            }
        }
        Ok(())
    }

    /// Show the shows folder in the system's file manager.
    pub fn open_shows_folder(&self) -> Result<(), String> {
        let dir = self.shows_dir();
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Couldn't make the shows folder: {e}"))?;
        let program = if cfg!(windows) {
            "explorer"
        } else if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        let mut child = std::process::Command::new(program)
            .arg(&dir)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("Couldn't open {}: {e}", dir.display()))?;
        // Reap it so it doesn't linger as a zombie.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }

    pub fn access(&self) -> MutexGuard<'_, Access> {
        self.access.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// What the top bar needs. `local` is false for phones and tablets, which
    /// don't get the agent token or the join code.
    pub fn meta(&self, inner: &Inner, local: bool) -> Meta {
        let access = self.access();
        let connected = self
            .controller
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        Meta {
            agents: access.agents_meta(self.port, local),
            remote: access.remote_meta(local, self.port),
            show_file: inner
                .show_path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
            output: inner.output.kind(),
            output_status: inner.output.status(),
            show_mode: inner.inhibitor.is_some(),
            unsaved: inner.dirty,
            last_save_error: inner.last_save_error.clone(),
            resumed: inner.resumed.clone(),
            open_problem: inner.open_problem.clone(),
            shows: self.list_shows(),
            controller: connected.as_ref().map(|p| p.name.clone()),
            controllers: self.profiles.iter().map(|p| p.name.clone()).collect(),
            controller_problems: self.profile_problems.clone(),
            colors: access.colors.clone(),
        }
    }

    /// Save the show now. `backup` keeps the old file in the backups.
    pub fn save(&self, inner: &mut Inner, backup: bool) -> Result<(), String> {
        let backup = backup || !inner.saved_once;
        match showfile::save(&inner.show_path, &inner.session.show, backup) {
            Ok(()) => {
                inner.dirty = false;
                inner.saved_once = true;
                inner.last_save_error = None;
                self.remember_last_show(&inner.show_path);
                Ok(())
            }
            Err(e) => {
                let msg = format!("Couldn't save the show: {e}");
                inner.last_save_error = Some(msg.clone());
                Err(msg)
            }
        }
    }

    pub(crate) fn read_settings(&self) -> serde_json::Map<String, serde_json::Value> {
        std::fs::read(self.settings_path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub(crate) fn remember(&self, key: &str, value: serde_json::Value) {
        let mut settings = self.read_settings();
        if settings.get(key) == Some(&value) {
            return;
        }
        settings.insert(key.into(), value);
        let _ = showfile::write_atomic(
            &self.settings_path(),
            serde_json::to_string_pretty(&settings).unwrap().as_bytes(),
        );
    }

    fn remember_last_show(&self, path: &Path) {
        self.remember("last_show", serde_json::json!(path));
    }

    pub(crate) fn remember_output(&self, kind: OutputKind) {
        self.remember("output", serde_json::json!(kind));
    }

    fn last_show(&self) -> Option<PathBuf> {
        self.read_settings()
            .get("last_show")?
            .as_str()
            .map(PathBuf::from)
    }

    fn last_output(&self) -> Option<OutputKind> {
        serde_json::from_value(self.read_settings().get("output")?.clone()).ok()
    }

    /// Keep the resume file in step with the live cue and master.
    fn write_resume(&self, inner: &mut Inner) {
        let cue = inner.session.current_cue_id();
        let master = (inner.session.master() * 1000.0).round() as u32;
        if inner.resume_written == Some((cue, master)) {
            return;
        }
        let info = ResumeInfo {
            show_path: inner.show_path.clone(),
            cue,
            cue_name: inner
                .session
                .current()
                .and_then(|i| inner.session.show.cues.get(i))
                .map(|c| c.name.clone()),
            master: inner.session.master(),
        };
        if showfile::write_resume(&self.resume_path(), &info).is_ok() {
            inner.resume_written = Some((cue, master));
        }
    }

    pub fn apply(&self, cmd: Command) -> Result<(), String> {
        let now = self.now();
        let mut inner = self.lock();
        // Every way in (screens, phones, agents, controllers) comes through
        // here, and show mode ends a running check, so the two never overlap.
        if cmd == Command::StartLineCheck && inner.inhibitor.is_some() {
            return Err("turn off show mode to run a line check".into());
        }
        let outcome = inner.session.apply(cmd, now)?;
        if outcome.show_changed {
            inner.dirty = true;
            inner.last_change = Instant::now();
        }
        self.write_resume(&mut inner);
        drop(inner);
        self.bump();
        Ok(())
    }
}

/// The show to start with, and what to tell the user about it.
struct Startup {
    show: Show,
    path: PathBuf,
    resume: Option<ResumeInfo>,
    /// The last show couldn't be opened.
    problem: Option<String>,
}

/// Open the show to start with, and work out whether we crashed last time.
/// A show that's there but can't be opened is left alone: the app starts a
/// new, empty show beside it, so saving never writes over it.
fn startup(config: &Config, app_dirs: &AppDirs) -> Startup {
    let resume = showfile::read_resume(&app_dirs.resume);
    let path = config
        .show
        .clone()
        .or_else(|| resume.as_ref().map(|r| r.show_path.clone()))
        .or_else(|| app_dirs.last_show.clone())
        .unwrap_or_else(|| app_dirs.shows.join("My show.json"));
    let stem = |p: &Path| {
        p.file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "My show".into())
    };
    let mut problem = None;
    let (show, path) = match showfile::load(&path) {
        Ok(show) => (show, path),
        // A first run: an empty stage, since other people's rigs aren't ours.
        Err(_) if !path.exists() => (Show::empty(&stem(&path)), path),
        Err(e) => {
            let old = stem(&path);
            let dir = path.parent().unwrap_or(&app_dirs.shows).to_path_buf();
            let new = (1..)
                .map(|i| match i {
                    1 => format!("{old} (new)"),
                    i => format!("{old} (new {i})"),
                })
                .map(|name| dir.join(format!("{name}.json")))
                .find(|p| !p.exists())
                .expect("a free name");
            let msg = format!(
                "Couldn't open \"{old}\": {e}. It's left as it was, and this is a new, empty show, \"{}\".",
                stem(&new)
            );
            eprintln!("{msg}");
            problem = Some(msg);
            (Show::empty(&stem(&new)), new)
        }
    };
    let resume = resume.filter(|r| r.show_path == path);
    Startup {
        show,
        path,
        resume,
        problem,
    }
}

struct AppDirs {
    resume: PathBuf,
    shows: PathBuf,
    last_show: Option<PathBuf>,
}

/// A running server. Dropping it doesn't stop it; call [`Running::shutdown`].
pub struct Running {
    pub addr: SocketAddr,
    stop: Option<oneshot::Sender<()>>,
    task: tokio::task::JoinHandle<()>,
}

impl Running {
    pub fn url(&self) -> String {
        format!("http://{}/", self.addr)
    }

    /// Save, clear the crash marker and stop.
    pub async fn shutdown(mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        let _ = self.task.await;
    }

    /// Wait until the server stops by itself (it doesn't, normally).
    pub async fn wait(self) {
        let _ = self.task.await;
    }
}

pub async fn start(config: Config) -> std::io::Result<Running> {
    std::fs::create_dir_all(config.data_dir.join("shows"))?;

    let listener =
        tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], config.port))).await?;
    let addr = listener.local_addr()?;

    let mut allowed_origins = vec![
        format!("http://127.0.0.1:{}", addr.port()),
        format!("http://localhost:{}", addr.port()),
        // The Tauri window, should it ever load bundled pages.
        "tauri://localhost".to_string(),
        "http://tauri.localhost".to_string(),
    ];
    if config.dev {
        allowed_origins.push("http://localhost:5173".into());
        allowed_origins.push("http://127.0.0.1:5173".into());
    }

    let settings_probe = Access::default();
    let (profiles, profile_problems) =
        controllers::Profile::load(&config.data_dir.join("controllers"));
    for problem in &profile_problems {
        eprintln!("Controller profile left out: {problem}");
    }
    let dirs_probe = App {
        inner: Mutex::new(Inner {
            session: Session::new(Show::empty(""), Library::default()),
            output: Box::new(Simulator),
            enttec_port: None,
            show_path: PathBuf::new(),
            dirty: false,
            last_change: Instant::now(),
            saved_once: false,
            last_save_error: None,
            resumed: None,
            open_problem: None,
            inhibitor: None,
            resume_written: None,
        }),
        started: Instant::now(),
        data_dir: config.data_dir.clone(),
        allowed_origins,
        revision: watch::channel(0).0,
        frame: watch::channel(Arc::from("{}")).0,
        access: Mutex::new(settings_probe),
        remote_gate: watch::channel(0).0,
        port: addr.port(),
        ui_dir: config.ui_dir.clone(),
        lan_addrs: config.lan_addrs.clone(),
        controller: Mutex::new(None),
        profiles,
        profile_problems,
        closed: AtomicBool::new(false),
    };
    {
        let saved = dirs_probe.read_settings();
        let loaded = Access::load(&saved);
        if saved.get("agent_token").and_then(|t| t.as_str()) != Some(loaded.agent_token.as_str()) {
            dirs_probe.remember("agent_token", loaded.agent_token.clone().into());
        }
        *dirs_probe.access() = loaded;
    }
    let app_dirs = AppDirs {
        resume: dirs_probe.resume_path(),
        shows: dirs_probe.shows_dir(),
        last_show: dirs_probe.last_show(),
    };
    let Startup {
        show,
        path: show_path,
        resume,
        problem,
    } = startup(&config, &app_dirs);
    {
        let mut inner = dirs_probe.lock();
        inner.session.replace_show(show);
        inner.open_problem = problem;
        inner.session.lib = Library::full();
        if let Some(r) = &resume {
            // We crashed. Pick up at the same cue with no fade, so the lights
            // never drop to dark.
            inner.session.resume_at(r.cue, r.master);
            if inner.session.current().is_some() {
                let name = inner
                    .session
                    .current()
                    .and_then(|i| inner.session.show.cues.get(i))
                    .map(|c| c.name.clone())
                    .unwrap_or_default();
                let n = inner.session.current().unwrap() + 1;
                inner.resumed = Some(format!(
                    "The app restarted unexpectedly, so it picked up at cue {n} ({name})."
                ));
            }
        }
        inner.show_path = show_path;
        let kind = config
            .output
            .or_else(|| dirs_probe.last_output())
            .unwrap_or(OutputKind::Sim);
        inner.output = output::open(kind, config.enttec_port.clone());
        inner.enttec_port = config.enttec_port.clone();
    }
    let app = Arc::new(dirs_probe);
    if config.controller {
        controllers::midi::spawn(&app, app.profiles.clone());
    }
    {
        let mut inner = app.lock();
        app.write_resume(&mut inner);
    }

    // Read QLC+'s fixture library in the background so the first search is
    // quick.
    std::thread::spawn(Library::bundled_counts);

    let router = build_router(&app, Via::Local);
    if app.access().remote_on
        && let Err(e) = remote::open_listeners(&app)
    {
        app.access().remote_problem = Some(e);
    }

    let (stop_tx, stop_rx) = oneshot::channel::<()>();
    let task = tokio::spawn(run(app, listener, router, stop_rx));
    Ok(Running {
        addr,
        stop: Some(stop_tx),
        task,
    })
}

/// The routes, for the laptop's own listener or a local network one.
pub(crate) fn build_router(app: &Arc<App>, via: Via) -> Router {
    let index = app.ui_dir.as_ref().map(|d| d.join("index.html"));
    let mut router = Router::new()
        .route("/ws", get(ws::handler))
        .route("/health", get(|| async { "ok" }))
        .route("/api/session", get(remote::session_info))
        .route("/api/join", post(remote::join))
        .route("/api/fixtures", get(fixtures));
    if matches!(via, Via::Local) {
        router = router
            .route(
                "/mcp",
                post(agents::handle)
                    .get(agents::not_allowed)
                    .delete(agents::not_allowed),
            )
            .route("/api/remote/qr.svg", get(remote::qr));
    } else {
        // Phones never reach the agent door or the QR code.
        router = router
            .route("/mcp", any(|| async { StatusCode::NOT_FOUND }))
            .route(
                "/api/remote/qr.svg",
                any(|| async { StatusCode::NOT_FOUND }),
            );
    }
    router = match (&app.ui_dir, index) {
        (Some(dir), Some(index)) if index.exists() => {
            router.fallback_service(ServeDir::new(dir).fallback(ServeFile::new(index)))
        }
        _ => router.fallback(no_ui),
    };
    if matches!(via, Via::Lan(_)) {
        // Last, so it sees every request, the pages included.
        router = router.layer(axum::middleware::from_fn_with_state(
            app.clone(),
            remote::mark_reached,
        ));
    }
    router.layer(Extension(via)).with_state(app.clone())
}

#[derive(serde::Deserialize)]
struct FixtureQuery {
    #[serde(default)]
    q: String,
    #[serde(default)]
    limit: Option<usize>,
}

/// Search the fixture library: `/api/fixtures?q=chauvet par`.
async fn fixtures(
    AxState(app): AppState,
    Extension(via): Extension<Via>,
    headers: HeaderMap,
    Query(q): Query<FixtureQuery>,
) -> Response {
    if !remote::allowed(&app, via, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let limit = q.limit.unwrap_or(40).min(200);
    let query = q.q;
    let found = tokio::task::spawn_blocking(move || Library::full().search(&query, limit))
        .await
        .unwrap_or_default();
    Json(found).into_response()
}

async fn no_ui() -> Response {
    (
        StatusCode::OK,
        Html(
            "<!doctype html><title>Cuelight</title><body style=\"font-family:sans-serif;padding:2em\">\
             <h1>The screens aren't built yet</h1>\
             <p>Run <code>npm install</code> and <code>npm run build</code> in the <code>ui</code> folder, then restart.</p>",
        ),
    )
        .into_response()
}

pub(crate) fn origin_ok(app: &App, headers: &HeaderMap) -> bool {
    match headers.get("origin") {
        // Not a browser page (tests, curl): a web page always sends Origin.
        None => true,
        Some(o) => o
            .to_str()
            .map(|o| app.allowed_origins.iter().any(|a| a == o))
            .unwrap_or(false),
    }
}

pub(crate) type AppState = AxState<Arc<App>>;

async fn run(
    app: Arc<App>,
    listener: tokio::net::TcpListener,
    router: Router,
    stop: oneshot::Receiver<()>,
) {
    let engine = tokio::spawn(engine_loop(app.clone()));
    let autosave = tokio::spawn(autosave_loop(app.clone()));
    let server = axum::serve(listener, router).with_graceful_shutdown(async {
        let _ = stop.await;
    });
    if let Err(e) = server.await {
        eprintln!("Server stopped: {e}");
    }
    engine.abort();
    autosave.abort();
    app.closed.store(true, Ordering::Relaxed);
    remote::close_listeners(&app);
    // Clean exit: save, drop the crash marker, let the screen sleep again.
    let mut inner = app.lock();
    if inner.dirty {
        let _ = app.save(&mut inner, false);
    }
    let inhibitor = inner.inhibitor.take();
    drop(inner);
    // Letting go can wait on D-Bus, so not while holding the app lock.
    drop(inhibitor);
    showfile::clear_resume(&app.resume_path());
    // Leave the lights as they are: the ENTTEC holds the last look.
}

async fn engine_loop(app: Arc<App>) {
    let mut tick = tokio::time::interval(Duration::from_micros(1_000_000 / ENGINE_HZ));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut last_status: Option<OutputStatus> = None;
    loop {
        tick.tick().await;
        let now = app.now();
        let (json, status, moved_on) = {
            let mut inner = app.lock();
            let moved_on = inner.session.tick(now);
            let (universe, frame) = inner.session.frame(now);
            inner.output.send(&universe);
            let used = inner
                .session
                .show
                .lights
                .iter()
                .map(|l| engine::patch::footprint(l, &inner.session.lib).1 as usize)
                .max()
                .unwrap_or(0)
                .min(512);
            let msg = serde_json::json!({
                "type": "frame",
                "frame": frame,
                "dmx": &universe[..used],
            });
            (msg.to_string(), inner.output.status(), moved_on)
        };
        app.frame.send_replace(Arc::from(json));
        if moved_on || last_status.as_ref() != Some(&status) {
            last_status = Some(status);
            app.bump();
        }
    }
}

async fn autosave_loop(app: Arc<App>) {
    let mut tick = tokio::time::interval(Duration::from_millis(500));
    loop {
        tick.tick().await;
        let mut inner = app.lock();
        if inner.dirty && inner.last_change.elapsed() >= AUTOSAVE_AFTER {
            let was_error = inner.last_save_error.clone();
            let _ = app.save(&mut inner, false);
            if inner.last_save_error != was_error || !inner.dirty {
                drop(inner);
                app.bump();
            }
        }
    }
}

impl controllers::midi::Host for App {
    fn view(&self) -> controllers::View {
        let inner = self.lock();
        controllers::View::read(&inner.session, self.now())
    }

    fn run(&self, cmd: Command) {
        // A press that doesn't apply (like a cue that was just deleted) is
        // simply ignored.
        let _ = self.apply(cmd);
    }

    fn connected(&self, profile: Option<&controllers::Profile>) {
        *self.controller.lock().unwrap_or_else(|e| e.into_inner()) = profile.cloned();
        self.bump();
    }

    fn closed(&self) -> bool {
        self.closed.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use controllers::midi::Host;

    fn app() -> App {
        App {
            inner: Mutex::new(Inner {
                session: Session::new(Show::church_rig("t"), Library::builtin()),
                output: Box::new(Simulator),
                enttec_port: None,
                show_path: PathBuf::new(),
                dirty: false,
                last_change: Instant::now(),
                saved_once: false,
                last_save_error: None,
                resumed: None,
                open_problem: None,
                inhibitor: None,
                resume_written: None,
            }),
            started: Instant::now(),
            // Never made, so nothing gets written.
            data_dir: PathBuf::from("/nonexistent/cuelight-test"),
            allowed_origins: vec![],
            revision: watch::channel(0).0,
            frame: watch::channel(Arc::from("{}")).0,
            access: Mutex::new(Access::default()),
            remote_gate: watch::channel(0).0,
            port: 0,
            ui_dir: None,
            lan_addrs: None,
            controller: Mutex::new(None),
            profiles: vec![],
            profile_problems: vec![],
            closed: AtomicBool::new(false),
        }
    }

    #[test]
    fn a_controller_cant_start_a_line_check_in_show_mode() {
        let app = app();
        app.lock().inhibitor = Some(Inhibitor::none());
        Host::run(&app, Command::StartLineCheck);
        assert!(!app.lock().session.line_check_running());
        app.lock().inhibitor = None;
        Host::run(&app, Command::StartLineCheck);
        assert!(app.lock().session.line_check_running());
    }
}
