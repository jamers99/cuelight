# Notes for Claude Code

This repo is James's own lighting app for a church theatre rig (six lights, one
ENTTEC DMX USB Pro, Linux laptop running Omarchy/Arch). Read `docs/PLAN.md`
before starting work: it has the stack, the core model, playback rules,
show-day safety rules and the ordered first-version steps. The plan is a copy of
a Claude Doc; if they disagree, ask.

## Where things stand

The first version (steps 1 to 7 of the plan) is built and pushed. Not yet tried
on the real box: the ENTTEC output, whether the Pro holds its last look while
the app restarts, the EVE F-50Z fixture file (written from the manual, marked
unverified), and show mode's screen lock on Omarchy (`systemd-inhibit`).

Decisions made while building, beyond the plan:

- After a crash the app resumes at the same cue with no fade on its own (a
  resume file in the data dir is removed on clean exit), and offers "fade out
  and start from top" in a banner.
- The output (sim or ENTTEC) is remembered in `settings.json`.
- Every cue stores the whole look; lights not in a cue's scene are off.

## Testing notes

- `ui` pins TypeScript 6 because svelte-check doesn't support 7 yet.
- Playwright's browser download is blocked on the cloud machines used so far;
  CI runs `npm run e2e`. Locally on such a machine, WebKitWebDriver
  (`apt install webkit2gtk-driver`) with
  `/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1/MiniBrowser --automation` under
  Xvfb drives the same engine Tauri uses.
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
