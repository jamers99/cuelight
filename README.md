# Cuelight

A simple lighting app for a small theatre rig. It drives an ENTTEC DMX USB Pro
and has a stage simulator, so shows can be built at home without the lights.
The plan is in [docs/PLAN.md](docs/PLAN.md).

## Getting started

Download the installer for your computer from the
[latest release](https://github.com/jamers99/cuelight/releases/latest):

| Computer | File | Install |
| --- | --- | --- |
| Windows | `Cuelight_*_x64-setup.exe` | Run it. It asks for admin rights so it can let phones through Windows Firewall. |
| Arch / Omarchy | `cuelight-git-*.pkg.tar.zst` | `sudo pacman -U cuelight-git-*.pkg.tar.zst` |
| Debian / Ubuntu | `Cuelight_*_amd64.deb` | `sudo apt install ./Cuelight_*_amd64.deb` |
| Fedora | `Cuelight-*.x86_64.rpm` | `sudo dnf install ./Cuelight-*.x86_64.rpm` |
| Any Linux | `Cuelight_*_amd64.AppImage` | `chmod +x` it and run it. No firewall or ENTTEC setup, see below. |

Open **Cuelight** from the app menu. The stage starts empty: press **Set up
lights**, search the fixture library (about 1,700 lights from QLC+) for yours,
and drag them into place. Then set a look, record it as a cue, and press the
space bar (or **GO**) to play the next one. Shows autosave, keep five backups,
and live in `~/.local/share/cuelight/shows/` (File → Open shows folder).

To run the lights, plug in the ENTTEC and switch the pill at the top right from
Simulator to ENTTEC. Close QLC+ first: it holds the box while it's open.

Before a show, turn on **Show mode**. It hides the editing tools and keeps the
screen from locking. If the app crashes it comes back at the same cue, so the
stage never drops to dark.

The installers open TCP 7700 in the firewall for phones and let whoever is
signed in use the ENTTEC. The AppImage can't, so there open the port yourself
and join the `uucp` group (`dialout` on Debian).

## Phones and tablets

Press **Connect** and turn on **Phones and tablets**. On the same Wi-Fi, scan
the QR code or open the address and type the 6-digit code. Phones can run cues,
set lights and black out; only the laptop can switch the output or change
settings. **Forget them** sends everyone away. On Windows, Wi-Fi marked Public
still blocks phones.

## Controllers (APC mini mk2)

Plug in an Akai APC mini mk2 and Connect shows it within a couple of seconds.
The top six rows of pads are cues 1 to 48, row 7 is colors for the lights
picked with the buttons above the faders, and the bottom row is Back, Clear
live, Blackout and GO. Faders 1 to 8 are lights 1 to 8, fader 9 is master. A
fader only takes over once it reaches the level it controls.

The layout is a profile file
([`apc-mini-mk2.json`](crates/controllers/profiles/apc-mini-mk2.json)). Copy it
into `~/.local/share/cuelight/controllers/` and edit it to change the layout or
add another controller; a file with the same `name` replaces the bundled one.

## AI agents

Agents are for setup ("make a Christmas show with these lights"). In
**Connect**, turn on **AI agents** and copy the command it shows, for example:

```sh
claude mcp add --transport http cuelight http://127.0.0.1:7700/mcp --header "Authorization: Bearer TOKEN"
```

Agents can add lights and record cues, only read in show mode, and every
change can be undone. **Stop agents** and **New token** cut them off.

## Command-line options

`cuelight` runs with no window (open http://127.0.0.1:7700/ in a browser);
`cuelight-app` opens the window. On Windows, `cuelight-app.exe --serve` runs
with no window. With no window it takes `--enttec` or `--sim`,
`--enttec-port /dev/ttyUSB0`, `--port`, `--show PATH`, `--data-dir DIR`,
`--lan IP` and `--no-controller` (`cargo run -p server --` takes the same).

If the window is blank on an NVIDIA laptop, start it with
`WEBKIT_DISABLE_DMABUF_RENDERER=1`.

## Development

You need Rust and Node 22. The window app also needs WebKitGTK
(`sudo pacman -S webkit2gtk-4.1` on Arch).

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

Builds this checkout (uncommitted changes included) into the same package a
release installs, udev rule and firewall step included. Best for trying a build
on the real box.

```sh
scripts/install-local.sh               # Arch: build, package, sudo pacman -U
scripts/install-local.sh --build-only  # just the package, into target/
```

Elsewhere, build the screens as above, then
`cd crates/app && npx @tauri-apps/cli@2 build` and install the file it puts in
`target/release/bundle/`.

### Tests

```sh
cargo fmt --all && cargo clippy --all-targets && cargo test
cd ui && npm run check && npm test
npm run e2e                    # Playwright, after npm run build
```

`cargo test` skips the window app (`crates/app`), so it runs without WebKitGTK.
`cargo run -p dmx-test -- --list` checks the ENTTEC on its own, and
`cargo run -p controller-sim` draws an on-screen APC mini at
http://127.0.0.1:7710/ that the app picks up like the real one.

### Releasing

On GitHub, draft a new release with a new tag like `v1.2.0` and publish it. The
**Release** workflow builds every installer from that tag, stamped with its
version, and attaches them to the release. The **Packages** workflow builds the
same installers (as run artifacts) when the packaging changes, or by hand.

### Layout

- `crates/engine`: fixtures, the show, scenes, cues, fades, undo. No IO.
- `crates/server`: runs the engine, the output, the screens' WebSocket, the
  phone join page and the agents' MCP endpoint.
- `crates/dmx-output`: outputs (simulator, ENTTEC) as plug-ins.
- `crates/controllers`: MIDI controller profiles and the code that runs them.
- `crates/app`: the Tauri window, which runs the server inside it.
- `crates/controller-sim`, `crates/dmx-test`: the tools above.
- `ui`: the Svelte 5 screens.
- `packaging`: what the installers ship.

## Credits

The fixture library and two fixture files come from
[QLC+](https://github.com/mcallegari/qlcplus) (Apache 2.0). See
`crates/engine/fixtures/README.md`.
