# Notes for Claude Code

This repo is James's own lighting app for a church theatre rig (six lights, one
ENTTEC DMX USB Pro, Linux laptop running Omarchy/Arch). Read `docs/PLAN.md`
before starting work: it has the stack, the core model, playback rules,
show-day safety rules and the ordered first-version steps. The plan is a copy of
a Claude Doc; if they disagree, ask.

## Where things stand

First version steps (from the plan):

1. Prove the hardware: `dmx-test` turns channel 1 up through the ENTTEC. **Code
   done; not yet tried on the real box.**
2. Engine and simulator: the six lights patched at 1, 11, 21, 31, 41, 51
   (Fresnels are EVE F-50Z 3-channel at 1 and 51; Q12 ILS 9-channel at 11, 21,
   31, 41), with the 2D stage view glowing from the output.
3. Scenes: pick lights, set color and brightness, save.
4. Cue list: scenes in order with fade times, GO on the space bar, Back, now/next shown large.
5. Live: master fader and blackout.
6. Save and open the show file, with autosave.
7. Tauri window.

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
- When the Tauri crate is added, keep it out of the workspace's
  `default-members` so `cargo test` works without WebKitGTK.
- Run `cargo fmt --all`, `cargo clippy --all-targets` and `cargo test` before
  committing.
