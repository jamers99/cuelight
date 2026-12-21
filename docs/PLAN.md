# Lighting app plan (from QLC+)

Dec 13, 2026 · James Esh. Copied from the Claude Doc "Lighting app plan (from QLC+)" on Dec 15, 2026. This file is now the living version; the doc was archived on Dec 20, 2026 and is out of date.

## Recommendation in short

Build a fresh app, borrow three things from QLC+, and let it take over for the May show while QLC+ stays your backup for Christmas.

- **The hard part is smaller than it looks.** Your ENTTEC DMX USB Pro does its own DMX timing. Driving it is one short message, about 518 bytes, sent roughly 40 times a second.
- **Borrow from QLC+:** the ENTTEC Pro message format, the fixture files (QLC+ already has your SlimPAR Q12 ILS, and you wrote the EVE F-50Z one), and the idea of cue lists with fade times.
- **Skip from QLC+:** functions, the virtual console, RGB matrices, scripts, EFX and the 3D view. That's where most of the confusion comes from.
- **Stack:** a Rust engine with Svelte screens in a Tauri window. The two talk over a local WebSocket, so the same screens also run in a plain browser for testing, and later on a phone as a remote.
- **Simulator from day one:** a 2D picture of your two stands where each light glows in the color it would be. The app sends DMX to the picture instead of the ENTTEC, so you can build cues at home.

## Talking to the ENTTEC on Linux

Your box is the USB Pro, the easy kind, so this part is about a day of work, not a research project.

|  | ENTTEC DMX USB Pro (yours) | ENTTEC Open DMX |
| --- | --- | --- |
| What's inside | A small computer that does the DMX timing | Just a USB-to-serial chip |
| What the app sends | One framed message per update | Raw DMX, with the app making the timing pulses itself |
| How hard | Easy | Fussy: QLC+ busy-waits to hit 110 µs breaks |

**The message QLC+ sends** (in `plugins/dmxusb/src/enttecdmxusbpro.cpp`):

1. Start byte `0x7E`, then label `0x06` (send DMX).
2. Length, low byte then high byte: 513.
3. Start code `0x00`, then the 512 channel values.
4. End byte `0xE7`.

QLC+ sends this 44 times a second (`DEFAULT_OUTPUT_FREQUENCY` in `dmxusbwidget.h`). It sleeps between frames to keep the rate steady and logs a warning if it falls behind.

**How QLC+ opens the box on Linux:** through libftdi, at 250,000 baud, 8 data bits, 2 stop bits, with no flow control, RTS cleared and the buffers flushed. libftdi unhooks Linux's own driver while QLC+ has the box open, so close QLC+ before running your app, or the port won't be there.

**Simpler route for your app:** Linux already shows the ENTTEC as a serial port through its built-in FTDI driver. The Rust `serialport` crate can open it and write the message, with no libftdi. OLA, another open-source lighting tool, drives the Pro this way, and the baud rate doesn't seem to matter (OLA uses 115,200, QLC+ 250,000). I haven't tested it on your box yet.

- **Permissions:** the serial port belongs to the `uucp` group on Arch. QLC+'s udev rule doesn't help here, because it only covers the raw USB device, not the serial port. The packages install `70-cuelight-enttec.rules`, which tags the ENTTEC's serial port `uaccess` so whoever is signed in at the screen can open it, with no group to join or new login. (Joining `uucp` also works, but on Omarchy the new group only reaches launcher apps after a reboot, because the systemd user manager keeps the old groups across log outs.)
- **Use the stable name:** open `/dev/serial/by-id/usb-ENTTEC_DMX_USB_PRO_…`, not `/dev/ttyUSB0`, which can become `ttyUSB1` after a replug.
- **If the port is busy or vanishes:** ModemManager and brltty are known to grab USB serial chips. A udev rule with `ENV{ID_MM_DEVICE_IGNORE}="1"` keeps ModemManager off it.
- **Unplugged mid-show:** show a big "DMX disconnected" banner, retry every second, and resend the current look as soon as it's back.
- **Fallback:** the `libftdi1-sys` crate talks to the chip the way QLC+ does, but it's a thin wrapper, so only reach for it if the serial route fails.

**Worth porting:** the message builder and the steady send loop that resends the whole universe every frame, about 100 lines. The Pro keeps its own refresh and always outputs the newest values, so a plain thread sending about 40 times a second is plenty; no special timing tricks. Not worth porting: the plugin system and the 15 other drivers.

## Fixture definitions

Read QLC+ fixture files (`.qxf`) directly, because your two light types are already covered that way.

**What a `.qxf` holds:** an XML file per light model. It lists each channel by name with a preset that says what it does, like `IntensityRed` or `IntensityMasterDimmer`. It lists the value ranges for channels like strobe, then the modes, each an ordered list of channels. The Q12 ILS file has a 9-channel and a 4-channel mode, exactly the ones you set on the lights.

| Source | Size | Your lights | License |
| --- | --- | --- | --- |
| QLC+ library (`resources/fixtures`) | 1,782 files | Q12 ILS yes, EVE F-50Z no (you have your own file) | Apache 2.0 |
| Open Fixture Library | Large, web editor | Q12 BT yes, Q12 ILS and EVE F-50Z no | MIT |

Open Fixture Library keeps fixtures in a clean JSON format and can export QLC+ files, so it's a good second source later.

**How the app should use them:** the presets are the useful part. They let the app show a color picker and a brightness slider instead of nine raw channels. Ship a small built-in set (your two lights plus generic dimmer and RGB), and add an "import .qxf" button for anything new.

## Core model

A theatre show really needs four things: lights, scenes, a cue list with fades, and a GO button. QLC+ wraps those in ten kinds of "function" plus a console you design yourself, which is why it feels crowded.

| QLC+ concept | What it does | Your app | When |
| --- | --- | --- | --- |
| Fixtures + modes | Which light, which DMX address, which channel layout | **Lights:** name, type, address, spot on the stage | First |
| Scene | A saved set of channel values | **Scenes:** set with color and brightness controls, per light or for all | First |
| Cue stack / chaser | Steps played in order with fade in, hold, fade out | **Cue list:** scenes in order, each with a fade time, plus GO and Back | First |
| Simple Desk, grand master, blackout | Raw sliders and overall level | **Live panel:** master fader, blackout, a quick override per light | First |
| Fixture groups, palettes | Reusable selections and colors | Groups ("left stand"), saved colors | Later |
| EFX, RGB matrix, chaser loops | Movement and color effects | A few effects (pulse, chase, rainbow) | Later |
| Input profiles | MIDI controllers | Your APC mini mk2 pads as GO and faders | Later |
| Show (timeline), audio, scripts | Cues timed to music | Maybe never | Later |
| Virtual Console | A panel of buttons and sliders you build | Not needed: the cue list and live panel are the console | Skip |

**Lights live in each show, for now.** A show file holds its own lights, so it opens anywhere on its own and its cues never change behind its back. "New show…" copies the lights from the open show, which covers the usual "one rig, many shows" case; untick its box to start with an empty stage instead. A first run starts with an empty stage and a "Set up lights" prompt, since the church rig only suits this stage (it stays as test data). A rig kept apart from shows is on hold until there's a solid plan: scenes store levels per light, so changing a shared rig would quietly change older shows' cues. A possible next step: "Use lights from another show…" in fixture setup, warning when cues use lights that would go.

**Under the hood, one loop does it all.** About 40 times a second the app works out every channel from the current cue, how far the fade has gone (measured by the clock, not by counting ticks) and any live changes. Each light gets one "intensity" value. Lights with a dimmer channel use it; lights without one, like the Q12 in 4-channel mode, have their colors scaled by it. The master fader and blackout act on intensity, so they work on every light. With one cue list and a live panel, the latest change simply wins; QLC+'s mixing rules between several playbacks (`engine/src/universe.cpp`) can wait. Keeping this engine separate from the screens makes it easy to test, and it's what lets the simulator work.

**Playback rules to decide up front**

- **Every cue stores the whole look.** Simpler for beginners than "tracking", where cues only store changes.
- **GO during a fade** starts the next fade from wherever the lights are right now.
- **Back** fades to the previous cue using a set time.
- **Blackout** is a mask on the output: fades keep running underneath, and releasing it returns to where the show is.
- **Live panel changes** are temporary and clear on the next GO, unless you save them into a scene.
- **Lights fading up from dark** jump to their new color first, so nobody sees them sweep through the old color.
- **Channel defaults:** each fixture channel gets a safe default, not just zero. On the Q12 ILS, Color Macros and Program at 0, Strobe in its "open" range, and Dimmer Speed set to a known mode so the light's own smoothing doesn't fight the app's fades.

## Simulator

Make "where the DMX goes" a setting, with two choices: the ENTTEC or the simulator. Everything else in the app works the same either way, so cues built at home run unchanged at church.

- **What you see:** a flat, top-down sketch of the stage with your two stands. Each light is a circle in its real spot that glows in the color and brightness it would put out, with a soft pool of light on the stage floor in front of it. Draw the glow with gradients, not blur filters, which are slow in Tauri's WebKit.
- **How it gets the color:** from the fixture file's presets. Red, green, blue and amber mix into one color, then the dimmer scales it. The fresnels show as warm white, and strobe makes the circle flash.
- **Fades look real:** the simulator reads the same 40-times-a-second output the ENTTEC would, so you watch a 3-second fade play out.
- **Raw values on demand:** a small panel showing all channels, for checking addresses.
- **Use it at church too:** run the simulator next to the ENTTEC so the screen matches the stage while you program.

No 3D, no beams, no room model. QLC+ 5's 3D view is far more work than this and isn't needed to plan a show. You can add a photo of the stage as the background later.

*Diagram: One screen runs the show: stage, cues and a big GO (main screen mockup · first version)*

Your six lights glow on a simple top-down stage in the colors they'd show, beside the cue list, a big GO, the master fader and blackout. It looks and works the same at home on the simulator as it does at church with the ENTTEC plugged in.

## License

QLC+ is Apache 2.0 (its `COPYING` file), so you can learn from it, port pieces of it and ship your app however you like, even closed source.

- **Reading it and writing your own code from what you learned:** no strings at all.
- **Copying or translating actual code or fixture files:** keep a copy of the Apache license with your app, credit QLC+, and mark the files you changed.
- **The name:** don't call your app QLC or anything that sounds like it.
- **One exception:** the HID plugin's `hidapi` files mention the GPL. You won't need them, so leave them alone.

Open Fixture Library is MIT, which asks only that you keep its license notice.

## Stack and first version

Put the timing-sensitive work in Rust and the screens in Svelte, joined by a WebSocket, so the engine stays smooth and everything can be tested on a cloud machine with no lights attached.

**How the pieces fit**

- **Engine (Rust library):** lights, scenes, cues, fades, intensity and the simulator state. No screens and no hardware, so `cargo test` covers it all.
- **Outputs:** the ENTTEC (via `serialport` on its own plain thread, about 40 frames a second) or the simulator. Both take the same 512 values.
- **Server (Rust, `axum` with its `ws` feature, on `tokio`):** serves the screens and a WebSocket on `127.0.0.1`. It sends the current state and live channel values about 30 times a second and takes commands like GO, "set this light red" or "save". It accepts only its own pages (an Origin check), so a random website can't send GO. `serde` turns messages into JSON, and `ts-rs` writes matching TypeScript types.
- **Screens (Svelte 5 with Vite):** stage view in SVG, cue list, scenes, live panel. Opened in Chrome during development and tests.
- **Tauri 2 window:** for the real app, Tauri starts the engine and points its window at the engine's own server, so the window and the browser load exactly the same thing. `tauri-plugin-single-instance` stops two copies fighting over the ENTTEC.
- **Phones and tablets:** the server is the main program. Run it on the laptop plugged into the ENTTEC, and open the same page on a tablet or phone over the Wi-Fi. A Remote screens switch makes it listen on the network and shows a QR code and a short join code, so nobody else on the Wi-Fi can take the lights. If a tablet drops off, the laptop keeps running the show. The Tauri window stays as the small one-file app around the same server.
- **Show file:** one JSON file with a version number, saved safely (write a temp file, then swap it in) with a few rolling backups. Edits go through commands, which makes undo straightforward.
- **Fixture files:** read `.qxf` XML with `quick-xml`.

**Testing**

1. **Engine:** `cargo test` for fade math, intensity, GO and Back, GO during a fade, blackout, and reading the Q12 ILS file.
2. **ENTTEC message:** a test that checks the exact bytes against the layout in QLC+, written to a fake port, so no box is needed.
3. **Screens:** Playwright starts the server with the simulator, presses GO, and checks the stage view shows the right colors after the fade. Run it in WebKit as well as Chrome. Playwright's WebKit is close to, not the same as, Tauri's, so add one smoke test of the real Tauri window (`tauri-driver` under a virtual display).
4. **Hardware:** a small `dmx-test` command that turns one channel up and says plainly whether the box is missing, busy or blocked by permissions.

On cloud machines, keep the Tauri crate out of the default build (it needs the WebKit dev libraries), and install `libudev-dev` and `pkg-config` for `serialport`.

**Tauri on Linux, worth knowing**

- Tauri uses the system's WebKitGTK, not Chrome. On Arch that's the `webkit2gtk-4.1` package. It's lighter than Electron but can be a little slower than Chrome for heavy animation, so keep the stage view simple and test it in Tauri, not only the browser.
- Some NVIDIA setups show a blank window; setting `WEBKIT_DISABLE_DMABUF_RENDERER=1` is the usual fix.
- Cloud machines don't need Tauri at all. They run the engine and the browser version, which is why the WebSocket split matters.

**Show-day safety**

- **Crash or restart mid-show:** the Pro most likely keeps showing the last look on its own (test this at church). So never start dark after a crash: autosave the current cue and master, and offer "Resume at cue 12". Start at zero only on a fresh start.
- **Screen lock:** Omarchy locks the screen when idle, and during a long sermon your GO key would go to the lock screen. The app blocks the idle screen lock in show mode and whenever its window is in front (letting go a few seconds after you switch away), and the lock ends with the app even after a crash. Blocking idle also keeps the idle timer from suspending the laptop; a suspend you choose yourself still works. Also set the lid and power settings, and keep the laptop on AC power.
- **Reliable GO:** ignore held-down key repeats, ignore a second GO within about a quarter second, keep Space from also pressing a focused button, and turn off hotkeys while typing in a text box. The APC mini's GO button is a good early addition.

**First version: run your six lights**

1. **Prove the hardware first:** `dmx-test` turns channel 1 up through the ENTTEC on Linux. If that works, the rest is ordinary app work.
2. **Engine and simulator:** your six lights patched at 1, 11, 21, 31, 41 and 51 (Q12 ILS 9-channel, EVE F-50Z 3-channel), with the stage view glowing from the output.
3. **Scenes:** pick lights, set color and brightness, save.
4. **Cue list:** scenes in order with fade times, GO on the space bar, Back, and "now / next" shown large.
5. **Live:** master fader and blackout.
6. **Save and open** the show file, with autosave.
7. **Tauri window:** wrap it all up as an app on your laptop.
8. **Agent control (after the first version):** an MCP server inside the app, so an agent on your laptop can set up lights and build cues. Then Remote screens for phones and tablets. See Agent control below.

**Later:** groups and saved colors, effects, the APC mini mk2, a phone remote (the WebSocket makes this easy, but add a simple PIN before opening it to the church Wi-Fi), Art-Net or sACN, a fixture editor and importing more `.qxf` files.

**Skip for now:** 3D, music timelines, scripts, Open DMX support, more than one universe.

**Timing:** keep QLC+ and your saved project for the Christmas event. Aim to run a rehearsal on the new app early in 2027, well before the May 22 opening.

**Next step:** give this doc to Claude Code and ask it to set up the repo and start with step 1.

## Agent control

Add an MCP server inside the app's own server, at `http://127.0.0.1:7700/mcp`, for setting up shows: "make a show for a Christmas event, I have four PARs on stands and two fresnels". Agents like Claude Code speak MCP already, so they find the tools and their descriptions with no glue code. It runs the same commands the screens send, so undo, autosave and the stage view work the same, and every agent change shows on screen as it happens.

| Option | Verdict |
| --- | --- |
| **MCP server built into the app (pick)** | One set of rules for screens and agents, using the official Rust MCP crate (`rmcp`) on the existing axum server. |
| REST API | Easy to call from a script, but an agent needs a hand-written tool list for it, and it's a second set of routes to keep in step. Add later if a script wants it. |
| Separate MCP program that talks to the WebSocket | Suits clients that only start local programs. Add it as a thin bridge only if a client needs one. |
| Command-line tool (`lights go`) | Fine for scripts, weak for an agent that needs to see what's on stage. |

**Reach:** the laptop only, even when Remote screens is on. The app's settings show the line to connect Claude Code, with your token filled in: `claude mcp add --transport http lights http://127.0.0.1:7700/mcp --header "Authorization: Bearer <token>"`.

**What it exposes:**

| Tool | What it does |
| --- | --- |
| `get_show`, `get_state` | Lights, cues with fade times, current cue, master, blackout, output, show mode |
| `get_stage` | What the simulator shows for each light right now, the same numbers the stage view draws |
| `preview_look` | Takes lights, color and brightness and returns what the stage would show, without touching the output |
| `search_fixtures`, `get_fixture` | Find a light's model in the bundled QLC+ library and see its modes and channels |
| `add_light`, `update_light`, `remove_light` | Patch the rig: name, model, mode, DMX address, group and place on the stage |
| `set_lights`, `clear_live` | Set lights by name, id or group ("left stand"), brightness 0 to 1, color by name or RGB; same as the programmer |
| `record_cue`, `update_cue`, `rename_cue`, `set_cue_fade`, `move_cue`, `delete_cue` | Build and edit the cue list |
| `go`, `back`, `goto_cue` | Step through the cues to check them |
| `undo`, `redo`, `save`, `list_shows`, `open_show`, `new_show` | Show housekeeping, shows picked by name |

**Fixtures:** bundle the QLC+ fixture library (about 1,800 `.qxf` files, Apache 2.0) so the agent and a future patch screen can find most common lights. Your own files still load beside them.

**Safety limits:**

- **Off until you turn it on:** a switch, "Let agents set up shows", plus a token the agent must send. The server keeps checking Host and Origin, so a web page can't drive it.
- **No agents during a show:** in show mode agents can read but change nothing, GO included.
- **You can always see and stop it:** each agent change shows as a line in the app ("Agent recorded cue 4, Sunrise"), and a Stop agents button sits in the top bar while one is connected. Every change goes through undo.
- **Checked patching:** addresses stay between 1 and 512 and lights can't overlap.
- **Out of reach:** agents can't switch between simulator and ENTTEC, delete show files, use file paths, or touch strobe. Setting up with the output on the simulator keeps the real lights out of it.

**Where it fits:**

1. Step 8, agent setup and fixture setup: patch commands and the fixture library in the engine; a fixture setup screen to search the library, add, address, name, group and place lights; the `/mcp` endpoint with a token and the on switch; the show-mode lock, activity line and Stop agents; Rust tests that drive it with an MCP client; README steps to connect Claude Code.
2. Step 9, Remote screens: the network switch with QR code and join code, and a phone layout with big GO and Back, now and next, master and blackout.
3. Step 10, design pass: make the whole app look calm and professional, not tacky. One clear type scale, a small dark palette with a single accent colour, quieter borders and buttons, consistent spacing, and no extra glow or gradients. GO stays the one big bright thing. Check every screen on a laptop, a tablet and a phone, and keep the browser tests passing. Followed by the "instrument" look (Dec 2026): the screens are drawn like a lighting desk, with graphite keys that have a small indicator light, backlit displays for the stage, Now/Next and the cue list, fader caps, and IBM Plex type bundled for offline use. Orange marks what's picked or on; GO stays the one big green key. On the Cues screen the stage and light controls sit on the left and playback and the cue list on the right, with Record new cue in view without scrolling; the color sliders fold behind a Mix key and the cue rows' edit keys show on hover.
4. Step 11, installable packages and the firewall. A firewall on the laptop can block phones (seen with ufw on Omarchy: the phone shows a blank page that keeps loading). The app already shows a firewall hint in Connect when no phone gets through within 20 seconds, and it never opens the port itself. The packages should open it at install time, never at runtime. Windows: the Tauri NSIS installer adds an inbound rule for TCP 7700 on Private networks and removes it on uninstall (Wi-Fi marked Public still blocks phones). Linux (.deb, .rpm, Arch PKGBUILD): ship a ufw app profile (`/etc/ufw/applications.d/cuelight`) and a firewalld service (`/usr/lib/firewalld/services/cuelight.xml`) for TCP 7700, and open the port at install time (`ufw allow Cuelight`, or the port in firewalld's default zone), closing it again on removal. Upgrades don't reopen a port someone closed. The AppImage has no install step, so there the hint's fix is `sudo ufw allow Cuelight` or `sudo firewall-cmd --permanent --add-service=cuelight`. macOS: nothing to install; a signed app gets the system's allow prompt. Keep 7700 as the default port so the rules stay valid; the hint already shows a changed port. Still to check: the phone remote end to end on a real phone, and the hint's wording on real Windows and Mac machines.
5. Step 12, groups for older shows (on hold: shift-click and All colors / All white are enough for now): shows saved by the first version have no light groups, so the group buttons and agents' group picks have nothing to work with. Offer a one-time prompt, or group lights by default (for example by stand, or color and white), when such a show opens.
6. APC mini mk2 pads and faders (from the later list): cues on the top six rows, colors on row seven, Back, Clear live, Blackout and GO on the bottom row, faders for lights 1 to 8 and master, with fader pickup.
7. Step 13, inputs and outputs as plug-ins, the way QLC+ does it. Outputs stay code (each DMX box speaks its own protocol): one plug-in each behind an `Output` trait, with the simulator and the ENTTEC built in. Controllers become profile files, like QLC+'s `.qxi` input profiles but also saying what each control does: the APC mini mk2 profile ships with the app, and your own files in the data folder's `controllers/` add another controller or replace the layout. The on-screen controller is a separate program (`controller-sim`) that opens MIDI ports named after a profile, so the app finds it like the real one; you can try a layout at home without the hardware.

## Sources

- [QLC+ source code](https://github.com/mcallegari/qlcplus), read Dec 13, 2026
- [Open Fixture Library](https://github.com/OpenLightingProject/open-fixture-library), read Dec 13, 2026
