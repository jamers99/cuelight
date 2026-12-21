# Cuelight

A simple, modern lighting app for a small theatre rig, built to run on Linux.
It drives an ENTTEC DMX USB Pro and has a 2D stage simulator, so shows can be
built at home without the lights connected.

The full plan is in [docs/PLAN.md](docs/PLAN.md).

## What it does (first version)

- **Stage view**: your lights from above, glowing in the color and
  brightness they are really putting out.
- **Set up lights**: click lights (or a group), pick a color and brightness.
- **Cues**: record what's on stage as a cue, with a fade time. Rename,
  reorder, update or delete cues in the list.
- **GO**: the space bar (or the big button) plays the next cue. Back goes
  back. Now and next are shown large. GO is debounced, and holding the
  space bar down only fires once.
- **Live**: master fader and a blackout button.
- **Saving**: autosaves a moment after every change and keeps five backups.
  Undo and redo (Ctrl+Z, Ctrl+Shift+Z).
- **Show mode**: hides the editing tools and keeps the screen from locking.
- **If it crashes**: it comes back at the same cue with no fade, so the stage
  never drops to dark, and says so at the top of the screen.
- **Simulator or ENTTEC**: switch with the pill at the top right. It
  remembers which one you picked.

## Setting up lights

The first time it opens, the stage is empty: press **Set up lights** (or let
an agent do it). After that, **File → New show…** starts a new cue list with
the lights from the show that's open; untick the box to start a show for
another stage with no lights.

The **Fixtures** tab lists every light with its DMX channels. Search QLC+'s
fixture library (about 1,700 lights) by maker or model, pick a mode, say how
many, and add them. The app picks free channels, or you can give a start
channel. It refuses lights that overlap or run past channel 512. Drag lights on
the stage to place them, and give them a group so they can be picked together.
Drag the + on each beam to aim where its light lands on the stage; double-click
it, or press **Put it back**, for the default.

## Phones and tablets

The laptop stays plugged into the ENTTEC. Press **Connect** at the top right
and turn on **Phones and tablets**. Scan the QR code on the same Wi-Fi, or open
the address shown and type the 6-digit code. Joined devices can run cues, set
lights and use blackout, but only the laptop can switch the output or change the
agent and remote settings. Turn it off, or press **Forget them**, to send everyone away.

By default the app listens on this computer's Wi-Fi and wired addresses. Use
`--lan IP` (more than once if needed) to pick the address yourself.

## Controllers (APC mini mk2)

Plug an Akai APC mini mk2 into the laptop and the app finds it within a couple
of seconds (Connect shows it). Unplug it any time. Its layout comes from a
profile file, `crates/controllers/profiles/apc-mini-mk2.json`:

- **Top 6 rows of pads:** cues 1 to 48. Green is the live cue, bright white is
  next. Right-hand buttons 1 and 2 show the previous and next 48 cues.
- **Row 7:** colors for the lights picked with the buttons above the faders.
  A button picks just that light, like clicking it on the stage. Hold Shift
  to add lights or drop one, like Shift-click. Press the only picked light
  again to unpick it.
- **Bottom row:** Back, Back, Clear live, blank, Blackout, GO, GO, GO.
- **Faders 1 to 8:** lights 1 to 8, as live changes. **Fader 9:** master.

A fader only takes over once it reaches the level it controls, so touching one
never makes a light jump. Use `--no-controller` to leave it alone. On Linux
the app needs ALSA (`alsa-lib` on Arch), which the packages pull in.

### Another controller, or a different layout

Copy the APC mini mk2 profile into the `controllers` folder in the app's data
folder (`~/.local/share/cuelight/controllers/` on Linux) and change it.
A file with the same `name` replaces the bundled one, and a new name adds
another controller. The app reads the folder when it starts, and Connect lists
any file it couldn't read.

A profile says how to find the controller's MIDI port (`ports`), what its
pads, buttons and faders are (`controls`: a note or `cc`, where it sits, and
an `action`), and how to light them (`feedback`). Actions: `go`, `back`,
`clear_live`, `blackout`, `shift`, `previous_page`, `next_page`, `master`,
`{"cue": n}`, `{"color": "#ff0000"}`, `{"pick_light": n}` and
`{"light_level": n}`. It's the same idea as QLC+'s `.qxi` input profiles,
except ours also say what each control does, so there's nothing to set up
after plugging it in.

### Try it without the controller

`crates/controller-sim` is a separate little program that draws the
controller on screen and opens MIDI ports named after it, so the app finds it
like the real one (Linux and macOS):

```sh
cargo run -p server            # the app, in one terminal
cargo run -p controller-sim    # then open http://127.0.0.1:7710/
```

`--profile my-controller.json` draws another profile, and `--lan` lets a
tablet open it. Windows can't do this, because programs there can't open their
own MIDI ports.

## AI agents

Agents are for setup, like "make a show for a Christmas event with these
lights". In **Connect**, turn on **AI agents** and copy the command. On the
same laptop:

```sh
claude mcp add --transport http cuelight http://127.0.0.1:7700/mcp --header "Authorization: Bearer TOKEN"
```

The agent can read the show, add and place lights, set lights, and record or
edit cues. In show mode it can only read. While an agent is changing things a
banner shows at the top with a **Stop agents** button, and every change can be
undone. The endpoint only answers on 127.0.0.1, and **New token** cuts off
anything that had the old one.

## Run it

You need Rust and Node 22.

```sh
cd ui && npm install && npm run build && cd ..

# In a browser: open the address it prints (http://127.0.0.1:7700/)
cargo run -p server

# Or in its own window (needs WebKitGTK; on Arch: sudo pacman -S webkit2gtk-4.1)
cargo run -p app
```

Shows are kept in `~/.local/share/cuelight/shows/`.

Options for `cargo run -p server --`: `--enttec` or `--sim` to pick the output,
`--enttec-port /dev/ttyUSB0`, `--port`, `--show PATH`, `--data-dir DIR`,
`--lan IP`, `--ui DIR`, `--dev`, `--no-controller`.

If the window is blank on an NVIDIA laptop, start it with
`WEBKIT_DISABLE_DMABUF_RENDERER=1`.

## Install it

The **Packages** workflow on GitHub builds installers. Open the latest run under
Actions and download the one you need:

- **Arch / Omarchy:** `arch-package`, then `sudo pacman -U cuelight-git-*.pkg.tar.zst`.
  Or build it yourself: `cd packaging/arch && makepkg -si`.
- **Debian / Ubuntu:** `linux-packages`, then `sudo apt install ./Cuelight_*.deb`.
  Fedora gets the `.rpm` from the same download.
- **AppImage:** runs anywhere, but doesn't install the firewall profile below.
- **Windows:** `windows-installer`. It asks for admin rights so it can let
  phones in through Windows Firewall (TCP 7700, private networks only). Wi-Fi
  marked Public still blocks phones.

The packages give you two commands: `cuelight-app` opens the window, and
`cuelight` runs with no window (same options as `cargo run -p server --`).
On Windows, run `cuelight-app.exe --serve` from the install folder for no window.

### Letting phones in (Linux)

The Linux packages ship a firewall profile but don't turn it on. Once:

```sh
sudo ufw allow Cuelight                   # ufw (Omarchy)
sudo firewall-cmd --permanent --add-service=cuelight && sudo firewall-cmd --reload   # firewalld (Fedora)
```

Keep the port at 7700, since the profile and the Windows rule only open 7700.

To build an installer here: `cd crates/app && npx @tauri-apps/cli@2 build`.

## At church with the ENTTEC

```sh
# Close QLC+ first. It takes the box over while it's open; after closing it,
# unplug the box and plug it back in.
cargo run -p dmx-test -- --list
cargo run -p dmx-test                      # channel 1 to full for 5 s
cargo run -p dmx-test -- --channel 11 --level 128 --seconds 10
```

`dmx-test` exits with 2 if no box is found, 3 if it's busy or taken by another
program, 4 if permissions block it, and 5 if the box disappears mid-test.

The installed packages (Arch, .deb, .rpm) add
`/usr/lib/udev/rules.d/70-cuelight-enttec.rules`, which lets whoever is signed
in at the laptop use the box, so there's no group to join. The AppImage can't
install it.

To try a local build with the box on Arch, install it the way a release is
installed, rule included (uncommitted changes and all):

```sh
scripts/install-local.sh               # build, package, sudo pacman -U
scripts/install-local.sh --build-only  # just build the package into target/
```

Over SSH the rule doesn't apply (it's for the person at the screen); add
yourself to `uucp` (`dialout` on Debian) for that.

Then run the app and switch the pill at the top right to ENTTEC.

The EVE F-50Z fixture file (`crates/engine/fixtures/Chauvet-EVE-F-50Z.qxf`)
was written from the manual and hasn't been checked on the real light yet.

## Develop

```sh
cargo test                       # engine, server (no hardware or WebKit needed)
cargo clippy --all-targets
cargo fmt --all

cd ui
npm run dev                      # screens with hot reload; run `cargo run -p server -- --dev` too
npm run check && npm test        # types and unit tests
npm run e2e                      # Playwright, Chromium and WebKit (after npm run build)
```

`cargo test` skips the window app (`crates/app`). Build it with
`cargo build -p app`; that needs the WebKitGTK development libraries.

## Layout

- `crates/dmx-output`: the outputs, each a plug-in behind one trait
  (`outputs.rs`: the simulator and the ENTTEC), the ENTTEC Pro message,
  finding the box, and a sender thread that resends about 40 times a second
  and reconnects after an unplug.
- `crates/controllers`: MIDI controllers. Profile files in `profiles/`, the
  code that turns presses into show commands and the show into pad lights,
  and the MIDI glue that finds and runs a plugged-in controller.
- `crates/controller-sim`: the on-screen controller, a separate program.
- `crates/dmx-test`: a small command that turns one channel up.
- `crates/engine`: fixtures (QLC+ `.qxf` files and the bundled library), the
  patch, the show, scenes, cues, fades, master, blackout, undo. No IO, no
  clock: time is passed in.
- `crates/server`: runs the engine at 40 Hz, sends to the output, serves the
  screens and a WebSocket, the agents' MCP endpoint at `/mcp`, the phone join
  page and QR code, autosaves and handles crash resume.
- `crates/app`: the Tauri window. It runs the server inside the app.
- `ui`: the Svelte 5 screens. Under 700 px wide it shows the phone layout.
- `scripts/update-fixtures.sh`: refreshes the bundled fixture library from
  QLC+.

## Credits

The fixture library and two fixture files come from
[QLC+](https://github.com/mcallegari/qlcplus) (Apache 2.0). See
`crates/engine/fixtures/README.md`.
