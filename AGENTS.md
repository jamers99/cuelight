# Notes for coding agents

(`CLAUDE.md` just imports this file.)

This repo is James's own lighting app for a church theatre rig (six lights, one
ENTTEC DMX USB Pro, Linux laptop running Omarchy/Arch). What's next is in the
repo's GitHub issues. The original plan (`docs/PLAN.md`, deleted Dec 22, 2026)
and the list of changes from practice (`docs/NEXT.md`, deleted Dec 23, 2026)
are built and in the git history if you need the reasoning.

## Where things stand

Built: the engine, simulator and ENTTEC output, scenes and cues, show files,
the Tauri window, agent control over MCP (for setup), fixture setup, the phone
and tablet remote with a QR code, the lighting-desk design, installers (mise
plus `cuelight install` on Linux, NSIS on Windows), APC mini mk2 pads and
faders, inputs and outputs as plug-ins (controller profile files, output
plug-ins, the separate on-screen controller), and the preshow check.
Confirmed on the real gear (Dec 22, 2026): the ENTTEC output, reconnecting
after an unplug, the Pro holding its look while the app restarts, the EVE
F-50Z, the phone remote, and a real release through mise. The EVE's strobe and
dimmer speed ranges are still guesses (see its fixture file).
Not yet tried: a real Claude Code client, a real Windows install, the APC
mini mk2, the preshow check on real lights, and whether Omarchy honours the new
ScreenSaver lock in show mode.
James may only use the APC for fading by hand (issue #4), so don't build more
for it unasked.

Playback rules:

- GO during a fade starts the next fade from wherever the lights are now.
- Back fades to the previous cue using its own set time.
- Blackout and master are a mask on the output: fades keep running underneath.
  Blackout cuts straight to dark and back, unless the fade override is on.
- The fade override (Cue, Snap, 2s, 5s, 10s, by GO; Cue means off, each
  cue's own time) makes every fade take
  its time: GO, Back, tapping a cue, an agent's go-to-cue with its own time,
  and Blackout on and off. A cue saved as a 0 s cut takes the override time
  too. Picking a time mid-fade finishes the rest of that fade (and a fading
  blackout) in that time from where the lights are; Snap finishes it at once.
  Setting it back to Cue lets a running fade carry on at its pace. It's live state
  in the session: not saved, not undoable, off when the app starts. Saved
  cue times never change.
- Live changes are temporary and clear on the next GO unless saved to a cue.
- Record and Update during a fade save the look it's heading to, plus live
  changes, and the fade carries on to the saved look in the time it had left.
- Lights fading up from dark jump to their new color first.
- Fades go by the clock, never by counting ticks.
- Fixture channels get safe defaults, not just zero (strobe open, the light's
  own dimmer smoothing off so it doesn't fight the fades).

Preshow check (the line check in code, `crates/engine/src/linecheck.rs`):

- A checklist: one light at a time in cable order, full white, and the person
  answers Yes or No for each; Previous goes back to answer one again. No
  timer. An answer names its light, and one for a light that isn't up (a
  double tap on a phone) is ignored. It's a layer over the output only, past master and blackout. The
  cue, live changes, fades and undo carry on underneath, and nothing about it
  is saved, so a crash comes back at the cue.
- Refused in show mode in `App::apply`, where every way in meets, and turning
  show mode on ends it. Agents have no tool for it.
- GO, Back, going to a cue, start from the top and Blackout (on or off) end it
  first and then act as normal. Live changes, Record and Update are refused
  while it runs, since nobody could see them. Master and the fade override
  just change for after. A change to which lights it would check ends it.
- It belongs to no screen: every screen shows it and can answer or stop it.
- After the last light the results stay up until closed: every light, on or
  not. DMX is one-way, so these are the person's answers. Each No points at
  the cable into it (from the light before, or the ENTTEC box), at the light
  itself (address, mode, power) when one further along came on, or at an
  earlier No to sort out first.
- The cable order is `Show::cable_order`, apart from `lights`, whose order
  controller faders go by. Empty means by address; new lights go on the end.
  Lights the app can't bring up are left out of the check but still count as
  the light before.

Decisions made while building:

- After a crash the app resumes at the same cue with no fade on its own (a
  resume file in the data dir is removed on clean exit), and offers "fade out
  and start from top" in a banner.
- The output (sim or ENTTEC) is remembered in `settings.json`. The data dir
  is `~/.local/share/cuelight` (XDG), or `%APPDATA%\Cuelight` on Windows,
  where the program's own folder is read-only.
- Renaming the show (the name at top left) renames its file and backups too,
  so the File menu's Open list matches, in the folder the file is already in
  (`--show` can open one elsewhere). The name isn't undoable: undo and redo
  keep the current name, so it never drifts from the file name.
  File → Open shows folder (laptop only) opens `<data dir>/shows` with
  `xdg-open`, `open` or `explorer`.
  Each show in File → Open has a trash icon (laptop only, not in show
  mode). It never really deletes: it renames the file to `name.json.bak`
  (`name (2).json.bak` if that's taken), and its numbered backups to
  `name.json.bak.bak1` and so on, so a new show of that name never mixes
  them up. Deleting the open show saves it first, then opens the first other
  show that loads, or a new "My show" with the same lights if none is left.
  Open and delete both update `last_show`, so a clean restart never brings
  a deleted show back empty.
- Show mode and the focused window take the same lock (`showmode.rs`), which
  is two locks: an idle-only `systemd-inhibit` (not sleep), and on Linux an
  `org.freedesktop.ScreenSaver` Inhibit on the session D-Bus (zbus, held on
  our own connection), since Omarchy 4.6's idle service only honours that one
  (tested Dec 21, 2026). Both end with the app even on a crash. Either one
  working is enough; if neither can be taken, the app goes on without it and
  says so in the log only (James asked for no banner). The window app holds
  it while it has focus and lets go 5 s after losing it
  (`crates/app/src/screen_on.rs`).
- Every cue stores the whole look; lights not in a cue's scene are off.
- Each show file holds its own lights (no shared rig: scenes store levels
  per light, so changing one would quietly change older shows' cues). A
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
- Joined phones and tablets sleep as usual: the app doesn't try to keep
  their screen on. To keep one on, set the screen timeout in the phone's own
  settings. (A hidden looping video, the NoSleep.js trick, was tried for
  plain-http pages and didn't work on James's phone; removed Dec 2026.)
- Phones and tablets have the same Program / Show switch as the laptop
  (`ModeSwitch.svelte`). Leaving show mode from a phone or tablet asks first,
  with Cancel focused; the laptop switches straight away.
- Every yes/no question dialog starts with Cancel focused, so Space (GO) or
  Enter out of habit never replaces or deletes anything. Update asks first and
  names the cue, and says which cue is live if it's another one.
- Copy puts a copy right below the cue, with its own copy of the look and the
  same fade, named "<name> copy" ("Cue N copy" if unnamed). It's undoable and
  doesn't change the stage.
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

See README's **Development** section. Run from the checkout for most work;
use `mise run install` when trying something on the real box with the ENTTEC
or phones, so the udev rule and firewall step are in place.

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
  QLC+'s functions, virtual console, RGB matrices, EFX, scripts, music
  timelines or 3D view. One universe, and no Open DMX support.
- Show-day safety matters more than features: never go dark on its own after a
  crash, debounce GO, keep the screen from locking in show mode.
- QLC+ (Apache 2.0) is reference only. If you port code or fixture files from
  it, keep the Apache license, credit QLC+, and mark what changed.
- Keep `crates/app` out of the workspace's `default-members` so `cargo test`
  works without WebKitGTK.
- Run `cargo fmt --all`, `cargo clippy --all-targets` and `cargo test` before
  committing, and `npm run check && npm test` in `ui` when the screens change.

Packaging and releases:

- Linux is mise only, like steno. `scripts/build-linux.sh` builds
  `cuelight-linux-x86_64.tar.gz` (the `cuelight` program and `ui/`, which
  `Config::default_ui_dir` finds beside it, on Windows too).
- `cuelight install` / `uninstall` is `crates/server/src/install.rs`: an
  app-menu entry through mise's `latest` folder (so `mise up` needs nothing
  more), then `packaging/linux/cuelight-setup.sh` piped to `sudo sh -s` for
  the ENTTEC udev rule and the firewall port. Rust picks the firewall
  (`linux_firewall` in `remote.rs`) and the script notes what it opened in
  `/var/lib/cuelight-firewall`, which the Connect hint reads. The app itself
  never opens the firewall; the Windows NSIS installer does it there
  (`packaging/windows/hooks.nsh`).
- `release.yml` runs when a release is published: it stamps the tag's
  version into `Cargo.toml`, builds and checks the Linux tarball (in a
  mise-like layout) and the Windows installer, and attaches them under fixed
  names plus `SHA256SUMS`. Run by hand, it builds and checks without
  attaching. `ci.yml` (tests, browser tests, a Linux build of the app) runs on
  every push. No macOS build.
- Not yet tried: a real Windows install, and the hint wording on Windows and
  Mac.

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
