# simple-lights (working name)

A simple, modern lighting app for a small theatre rig, built to run on Linux.
It drives an ENTTEC DMX USB Pro and has a 2D stage simulator, so shows can be
built at home without the lights connected.

The full plan is in [docs/PLAN.md](docs/PLAN.md). The name is a placeholder.

## Status

Step 1 of the first version: prove the hardware.

- `crates/dmx-output`: the ENTTEC Pro message, finding and opening the box on
  Linux with plain-language errors, and a sender thread that resends the
  universe about 40 times a second and reconnects after an unplug.
- `crates/dmx-test`: a small command that turns one channel up.

## Try it with the ENTTEC

```sh
# Once: let your user open serial ports (Arch). Then log out and back in.
sudo usermod -aG uucp $USER

# Close QLC+ first. It holds the box while it's open.
cargo run -p dmx-test -- --list
cargo run -p dmx-test                      # channel 1 to full for 5 s
cargo run -p dmx-test -- --channel 11 --level 128 --seconds 10
```

`dmx-test` exits with 2 if no box is found, 3 if it's busy, 4 if permissions
block it, and 5 if the box disappears mid-test.

## Develop

```sh
cargo test
cargo clippy --all-targets
cargo fmt --all
```

No hardware or system libraries are needed to build or test. `serialport` is
built without its `libudev` feature, so cloud machines need nothing extra.
