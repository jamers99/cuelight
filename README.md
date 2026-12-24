# Cuelight

A simple lighting app for a small theatre rig. It drives an ENTTEC DMX USB Pro
and has a stage simulator, so shows can be built at home without the lights.
What's coming next is in the GitHub issues.

## Getting started

**Linux** (with [mise](https://mise.jdx.dev) and WebKitGTK, which Omarchy
has; elsewhere install `webkit2gtk-4.1`):

```bash
mise use -g github:jamers99/cuelight
mise exec -- cuelight install
```

`cuelight install` adds Cuelight to the app menu, then asks for sudo once to
let you use the ENTTEC without joining a group and to open TCP 7700 so phones
can join. **Updates:** `mise up`. `cuelight uninstall` undoes the install
(your shows stay).

**Windows:** download
[`cuelight-windows-x64-setup.exe`](https://github.com/jamers99/cuelight/releases/latest/download/cuelight-windows-x64-setup.exe)
and run it. It asks for admin rights so it can let phones through Windows
Firewall.

Open **Cuelight** from the app menu. The stage starts empty: press **Set up
lights**, search the fixture library (about 1,700 lights from QLC+) for yours,
and drag them into place. Then set a look, record it as a cue, and press the
space bar (or **GO**) to play the next one. Shows autosave, keep five backups,
and live in `~/.local/share/cuelight/shows/` (`%APPDATA%\Cuelight\shows` on
Windows; File → Open shows folder opens it).

To run the lights, plug in the ENTTEC and switch the pill at the top right from
Simulator to ENTTEC. Close QLC+ first: it holds the box while it's open.

Before a show, turn on **Show mode**. It hides the editing tools and keeps the
screen from locking. If the app crashes it comes back at the same cue, so the
stage never drops to dark.

To hurry or stretch fades on the night, use **Fade** under GO: Snap, 2s, 5s
or 10s makes every fade take that time (Blackout too) until you set it back to
Cue, which uses each cue's own time. The saved cue times don't change.

### Preshow check

Before the audience arrives, use **Preshow check** to make sure every light
comes on. It brings up one light at a time at full, in the order the DMX cable
reaches them, and shows its name and address. Press **Yes, it's on** or **No**
for each one (**Previous** goes back). Start it from the laptop's top bar, or
from **Stage** on a phone while you stand by the lights. The app can't see the
lights: DMX only goes one way, so you're the one watching.

At the end you get the list, and for each light that didn't come on, where to
look: the cable into it, or the light's own address, mode and power. It goes by
DMX address until you set the **Cable order** under Fixtures. When it ends, the
stage goes back to how it was. It can't run in show mode.

## Phones and tablets

Press **Connect** and turn on **Phones and tablets**. On the same Wi-Fi, scan
the QR code or open the address and type the 6-digit code. Phones can run cues,
set lights, black out and switch show mode on and off (turning it off asks
first); only the laptop can switch the output or change settings. **Forget
them** sends everyone away. On Windows, Wi-Fi marked Public still blocks phones.

A phone's screen sleeps as usual. To keep it on during a show, lengthen the
screen timeout in the phone's own settings.

## Controllers (APC mini mk2)

Plug in an Akai APC mini mk2 and Connect shows it within a couple of seconds.
The top six rows of pads are cues 1 to 48, row 7 is colors for the lights
picked with the buttons above the faders, and the bottom row is Back, Clear
live, Blackout and GO. Faders 1 to 8 are lights 1 to 8, fader 9 is master. A
fader only takes over once it reaches the level it controls.

The layout is a profile file
([`apc-mini-mk2.json`](crates/controllers/profiles/apc-mini-mk2.json)). Copy it
into `~/.local/share/cuelight/controllers/` (`%APPDATA%\Cuelight\controllers`
on Windows) and edit it to change the layout or add another controller; a file
with the same `name` replaces the bundled one.

## AI agents

Agents are for setup ("make a Christmas show with these lights"). In
**Connect**, turn on **AI agents** and copy the command it shows, for example:

```sh
claude mcp add --transport http cuelight http://127.0.0.1:7700/mcp --header "Authorization: Bearer TOKEN"
```

Agents can add lights and record cues, only read in show mode, and every
change can be undone. **Stop agents** and **New token** cut them off.

## Command-line options

`cuelight` opens the window; `cuelight --serve` runs with no window (open
http://127.0.0.1:7700/ in a browser). `--serve` takes `--enttec` or `--sim`,
`--enttec-port /dev/ttyUSB0`, `--port`, `--show PATH`, `--data-dir DIR`,
`--lan IP` and `--no-controller`, as does `cargo run -p server --`.

If the window is blank on an NVIDIA laptop, start it with
`WEBKIT_DISABLE_DMABUF_RENDERER=1`.

## Development

You need Rust and Node 26 (`mise install` sets both up from `mise.toml`). The
window app also needs WebKitGTK (`sudo pacman -S webkit2gtk-4.1` on Arch).

### Run it from the checkout

Quickest for trying changes. Nothing is installed, so the ENTTEC needs you in
the `uucp` group and phones need the port opened by hand.

```sh
cd ui && npm ci && npm run build && cd ..
cargo run -p server            # in a browser at http://127.0.0.1:7700/
cargo run -p app               # or in its own window
```

For hot reload of the screens, run `cargo run -p server -- --dev` and
`npm run dev` in `ui`.

### Install it from the checkout

Builds this checkout (uncommitted changes included) into the same download a
release has and runs `cuelight install` from it, so the app menu, ENTTEC rule
and firewall are set up too. Best for trying a build on the real box.

```sh
mise run install     # build, then cuelight install (asks for sudo)
mise run build       # just build, into target/dist/
```

The app menu then opens this build until you run `cuelight install` from
mise's copy again. To build the Windows installer (on Windows), build `ui` as above, then
`cd crates/app && npx @tauri-apps/cli@2 build`.

### Tests

```sh
mise run test                  # fmt, clippy, cargo test, then npm run check and npm test in ui
cd ui && npm run e2e           # Playwright, after npm run build
```

`cargo test` skips the window app (`crates/app`), so it runs without WebKitGTK.
`cargo run -p dmx-test -- --list` checks the ENTTEC on its own, and
`cargo run -p controller-sim` draws an on-screen APC mini at
http://127.0.0.1:7710/ that the app picks up like the real one.

### Releasing

On GitHub, draft a new release with a new tag like `v1.2.0` and publish it. The
**Release** workflow builds the Linux download and the Windows installer from
that tag, stamped with its version, and attaches them; `mise up` then finds
it. **CI** runs the tests and builds the app on every push; to try packaging
changes before a release, run **Release** by hand (it builds and checks both
without attaching anything).

### Layout

- `crates/engine`: fixtures, the show, scenes, cues, fades, undo. No IO.
- `crates/server`: runs the engine, the output, the screens' WebSocket, the
  phone join page and the agents' MCP endpoint.
- `crates/dmx-output`: outputs (simulator, ENTTEC) as plug-ins.
- `crates/controllers`: MIDI controller profiles and the code that runs them.
- `crates/app`: the Tauri window, which runs the server inside it.
- `crates/controller-sim`, `crates/dmx-test`: the tools above.
- `ui`: the Svelte 5 screens.
- `packaging`: the root setup `cuelight install` runs, and the Windows
  installer's firewall hook. `scripts/build-linux.sh` builds the Linux download.

## Credits

The fixture library and two fixture files come from
[QLC+](https://github.com/mcallegari/qlcplus) (Apache 2.0). See
`crates/engine/fixtures/README.md`.
