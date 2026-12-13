# Lighting app plan (from QLC+)

Dec 13, 2026 · James Esh. Copied from the Claude Doc "Lighting app plan (from QLC+)"; the doc is the living version.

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

- **Permissions:** add your user to the `uucp` group on Arch, then log out and back in. QLC+'s udev rule doesn't help here, because it only covers the raw USB device, not the serial port.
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

*(Mockup in the doc: the main screen with the 2D stage on the left showing the six lights, the cue list on the right with the live cue highlighted and the next cue marked, a big GO and a Back button under it, and the master fader and Blackout under the stage. A pill in the top bar shows the output: simulator or ENTTEC.)*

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
- **Screen lock:** Omarchy locks the screen when idle, and during a long sermon your GO key would go to the lock screen. In show mode the app should block idle and sleep; also set the lid and power settings, and keep the laptop on AC power.
- **Reliable GO:** ignore held-down key repeats, ignore a second GO within about a quarter second, keep Space from also pressing a focused button, and turn off hotkeys while typing in a text box. The APC mini's GO button is a good early addition.

**First version: run your six lights**

1. **Prove the hardware first:** `dmx-test` turns channel 1 up through the ENTTEC on Linux. If that works, the rest is ordinary app work.
2. **Engine and simulator:** your six lights patched at 1, 11, 21, 31, 41 and 51 (Q12 ILS 9-channel, EVE F-50Z 3-channel), with the stage view glowing from the output.
3. **Scenes:** pick lights, set color and brightness, save.
4. **Cue list:** scenes in order with fade times, GO on the space bar, Back, and "now / next" shown large.
5. **Live:** master fader and blackout.
6. **Save and open** the show file, with autosave.
7. **Tauri window:** wrap it all up as an app on your laptop.

**Later:** groups and saved colors, effects, the APC mini mk2, a phone remote (the WebSocket makes this easy, but add a simple PIN before opening it to the church Wi-Fi), Art-Net or sACN, a fixture editor and importing more `.qxf` files.

**Skip for now:** 3D, music timelines, scripts, Open DMX support, more than one universe.

**Timing:** keep QLC+ and your saved project for the Christmas event. Aim to run a rehearsal on the new app early in 2027, well before the May 22 opening.

**Next step:** give this doc to Claude Code and ask it to set up the repo and start with step 1.

## Sources

- [QLC+ source code](https://github.com/mcallegari/qlcplus), read Dec 13, 2026
- [Open Fixture Library](https://github.com/OpenLightingProject/open-fixture-library), read Dec 13, 2026
