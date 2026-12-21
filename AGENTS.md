# Notes for coding agents

(`CLAUDE.md` just imports this file.)

This repo is James's own lighting app for a church theatre rig (six lights, one
ENTTEC DMX USB Pro, Linux laptop running Omarchy/Arch). Read `docs/PLAN.md`
before starting work: it has the stack, the core model, playback rules,
show-day safety rules and the ordered first-version steps. It started as a copy
of a Claude Doc, but that doc is archived and out of date: this file is the plan
now, so keep it up to date when decisions change.

## Where things stand

The first version (steps 1 to 7 of the plan) is built and pushed, and so are
step 8 (agent control over MCP, for setup), step 9 (fixture setup and the
phone and tablet remote with a QR code), step 10 (the calmer design pass) and
step 11 (installable packages that open the firewall port at install time).
Step 12 (groups for older shows) is on hold: James finds shift-click and
All colors / All white enough for now. After that came the APC mini mk2 pads
and faders (from the plan's "later" list), not yet tried with a real one, and
step 13: inputs and outputs as plug-ins (controller profile files, output
plug-ins, the separate on-screen controller).
Not yet tried on a real phone or with a real Claude Code client. Not yet tried
on the real box: the ENTTEC output, whether the Pro holds its last look while
the app restarts, the EVE F-50Z fixture file (written from the manual, marked
unverified), and show mode's screen lock on Omarchy (`systemd-inhibit`).

Decisions made while building, beyond the plan:

- After a crash the app resumes at the same cue with no fade on its own (a
  resume file in the data dir is removed on clean exit), and offers "fade out
  and start from top" in a banner.
- The output (sim or ENTTEC) is remembered in `settings.json`.
- Renaming the show (the name at top left) renames its file and backups too,
  so the File menu's Open list matches, in the folder the file is already in
  (`--show` can open one elsewhere). The name isn't undoable: undo and redo
  keep the current name, so it never drifts from the file name.
  File → Open shows folder (laptop only) opens `<data dir>/shows` with
  `xdg-open`, `open` or `explorer`.
- Show mode and the focused window take the same lock (`showmode.rs`): an
  idle-only `systemd-inhibit` (not sleep), which ends with the app even on a
  crash. The window app holds it while it has focus and lets go 5 s after
  losing it (`crates/app/src/screen_on.rs`).
- Every cue stores the whole look; lights not in a cue's scene are off.
- Each show file holds its own lights (no shared rig yet, see PLAN.md). A
  first run has an empty stage; `Show::church_rig` is test data only, and
  the browser tests copy `ui/tests/church-rig.json` in as "My show". New
  show copies the open show's lights unless `keep_lights` is false. If the
  last show is there but won't open, the app leaves it alone, starts an
  empty "<name> (new)" beside it and says so in a banner (`open_problem`).
- MCP is hand-rolled in `crates/server` (JSON-RPC over HTTP at `/mcp`), not a
  crate. Agents send the same engine commands as the screens. Off by default,
  bearer token, 127.0.0.1 only, read-only in show mode.
- Phones join over the LAN with a 6-digit code (cookie `lights_remote`, locks
  after 20 wrong codes). Only the laptop can switch output or change agent or remote
  settings. The server checks the Host header on both listeners.
- Joined phones and tablets keep their screen on (`ui/src/lib/keepAwake.ts`).
  Browsers only offer the Screen Wake Lock API on https or localhost, so on
  the LAN's plain http it plays a tiny silent looping video instead
  (`ui/public/keep-awake.*`, the NoSleep.js trick), started by a tap. Not yet
  tried on a real phone.
- The phone layout has two tabs: Run (playback and the cue list) and Stage.
- Where the cue list isn't editable (show mode, phones), tapping anywhere on
  a cue's row goes to it; while editing, only the number does.
- Lock order: `App::lock()` before `App::access()`.
- Screens use in-app dialogs (`dialogs.svelte.ts`), never `prompt()` or
  `confirm()`.
- Design: the "instrument" look in `app.css`, like a lighting desk. Buttons
  are graphite keys; `.led` gives a key an indicator light that `.on` lights.
  `.lcd` is a backlit display (stage, Now/Next, cue list, readouts). Range
  inputs are faders and need `--fill` set. IBM Plex Sans, Condensed (labels,
  keys) and Mono (numbers), bundled with @fontsource. One accent, orange, for
  what's picked or on; GO stays the one bright green key. No glow. James finds
  stock dark-dashboard and serif-plus-mono "AI app" looks cliché.

## Running and installing from the checkout

README's **Development** section has both ways: running it straight from the
checkout (`cargo run -p server` or `-p app`, after building `ui`), and
installing this checkout the way a release installs (`mise run install`), so
the udev rule and firewall step are in place too. Use the install when trying
something on the real box with the ENTTEC or phones.

## Testing notes

- `ui` uses TypeScript 7, which svelte-check still calls experimental; it
  needs the `contentMappers` entry in `ui/tsconfig.json` to check `.svelte` files.
- Playwright's browser download is blocked on the cloud machines used so far;
  CI runs `npm run e2e`. Locally on such a machine, WebKitWebDriver
  (`apt install webkit2gtk-driver`) with
  `/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1/MiniBrowser --automation` under
  Xvfb drives the same engine Tauri uses.
- Browser tests use `--lan 127.0.0.2` so a "phone" can join from another
  address on the same machine.
- The window app builds on Ubuntu with libwebkit2gtk-4.1-dev,
  libayatana-appindicator3-dev, librsvg2-dev, libxdo-dev and libssl-dev.

## Rules of the road

- Stack: Rust engine (no IO, fully covered by `cargo test`), `dmx-output` for
  hardware, axum + WebSocket server on 127.0.0.1, Svelte 5 + Vite screens, Tauri 2
  window pointed at the engine's own server. Keep it testable on a cloud machine
  with no lights attached.
- Words: a **scene** is a saved look (color and brightness per light); a **cue**
  is a step in the cue list that plays a scene with a fade time. Use these terms
  in code and UI.
- Beginner first: fewer, clearer controls beat more options. Don't bring back
  QLC+ ideas the plan lists under "Skip".
- Show-day safety matters more than features: never go dark on its own after a
  crash, debounce GO, keep the screen from locking in show mode.
- QLC+ (Apache 2.0) is reference only. If you port code or fixture files from
  it, keep the Apache license, credit QLC+, and mark what changed.
- Keep `crates/app` out of the workspace's `default-members` so `cargo test`
  works without WebKitGTK.
- Run `cargo fmt --all`, `cargo clippy --all-targets` and `cargo test` before
  committing, and `npm run check && npm test` in `ui` when the screens change.

Packaging and releases:

- Linux is mise only, like steno: a release carries
  `cuelight-linux-x86_64.tar.gz` (the app binary renamed `cuelight`, plus
  `ui/`), built by `scripts/build-linux.sh`. `mise use -g
  github:jamers99/cuelight` puts it on PATH. The app finds its screens in
  `ui/` beside itself (`Config::default_ui_dir`), on Windows too.
- `cuelight install` (`crates/server/src/install.rs`) adds the app-menu entry
  and icon under `~/.local/share`, pointing through mise's `latest` folder so
  `mise up` needs no reinstall, then pipes `packaging/linux/cuelight-setup.sh`
  (built in with `include_str!`) to `sudo sh -s`. That script adds the udev
  rule (`/etc/udev/rules.d/70-cuelight-enttec.rules`, tags the ENTTEC's
  serial port `uaccess` so no `uucp` group is needed) and opens TCP 7700 in
  ufw (with a "Cuelight" app profile) or firewalld's default zone, noting what
  it did in `/var/lib/cuelight/firewall`. With the note there it leaves the
  firewall alone, and the Connect hint says the port is already open
  (`opened` in `firewall_help`, `crates/server/src/remote.rs`).
  `cuelight uninstall` undoes both; shows stay. Install refuses while the
  old `cuelight-git` package (`/usr/lib/Cuelight`) is still installed.
- The app never opens the firewall itself; only `cuelight install` and the
  Windows installer do. The Windows NSIS installer adds and removes a netsh
  rule (`packaging/windows/hooks.nsh`, per-machine install).
- `cuelight --serve` (`cuelight-app.exe --serve` on Windows) runs with no
  window. `cargo run -p server` is the same without WebKit.
- `.github/workflows/packages.yml` builds the Linux tarball and the Windows
  installer and checks each installs (the Linux check unpacks it in a
  mise-like `<version>/` + `latest` layout and runs install and uninstall).
  `release.yml` runs when a release is published on GitHub (tag like
  `v1.2.0`): it calls packages.yml with the tag as `version`, stamped into the
  workspace `Cargo.toml`, and attaches `cuelight-linux-x86_64.tar.gz`,
  `cuelight-windows-x64-setup.exe` and `SHA256SUMS`. Names stay the same in
  every release so mise and `releases/latest/download/` links work. No macOS
  build.
- `mise.toml` pins Node 26 and Rust stable, and has `build`, `install` and
  `test` tasks.
- Not yet tried: a real release through mise, a real Windows install, the
  hint wording on Windows and Mac, the phone remote on a real phone.

Inputs and outputs (modeled on QLC+: code plugins for outputs, profile
files for controllers):

- Outputs: `crates/dmx-output/src/outputs.rs`. Each output is a plug-in
  behind the `Output` trait (`Simulator`, `EnttecOutput`), listed in
  `OUTPUTS` and opened with `open(kind, port)`. The server holds a
  `Box<dyn Output>`. A new DMX box is a new plug-in there.
- Controllers: `crates/controllers`. `profiles/*.json` are bundled with
  `include_str!` (`profile.rs`, `BUNDLED`); user files in
  `<data dir>/controllers/*.json` are added or replace a bundled profile by
  `name`, and broken ones show in Connect. `surface.rs` is the generic
  layout logic (pure, tested): MIDI in to engine commands and pad lights out,
  all driven by the profile's `controls`, `action`s and `feedback`.
  `midi.rs` is the glue (midir, ALSA on Linux) on its own thread behind a
  `Host` trait that the server's `App` implements; it looks every 2 s and
  drops the controller when its port disappears.
- `crates/controller-sim` is the on-screen controller, kept out of the app:
  virtual MIDI ports named "<profile name> (on screen)" plus a plain HTML page
  on 127.0.0.1:7710 (`--no-midi` for just the page; Playwright checks it in
  CI). Virtual ports need Linux or macOS; MIDI can't be tested in the cloud
  container (no /dev/snd/seq).
- Faders use pickup: they take over only once they reach (or cross) the value
  they control, and lose it when something else changes that value.
- Light faders and color pads send `SetLive`, so a GO clears them like any
  live change. Note numbers and palette colors are from Akai's mk2 notes and
  unchecked on a real unit. The older APC mini (mk1) uses other notes and
  is ignored.
