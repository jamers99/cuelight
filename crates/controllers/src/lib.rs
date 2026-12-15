//! MIDI controllers for the lighting app.
//!
//! A controller is described by a profile file (see `profiles/`): which
//! notes and faders it has, where they sit, what each one does in the show,
//! and how to light its pads. The app ships with a profile for the Akai
//! APC mini mk2 and also loads any `*.json` profiles in its data folder's
//! `controllers/` folder, so another controller needs a file, not code.
//!
//! This follows QLC+, which keeps a controller's layout in an input profile
//! (`.qxi`) and its MIDI handling in a plugin. QLC+'s profiles only name the
//! controls and you bind them by hand; ours also say what each control does,
//! so plugging the controller in is all it takes.
//!
//! - [`profile`] reads and checks profile files.
//! - [`surface`] turns presses into show commands and the show into pad lights.
//! - [`midi`] finds the controller among the MIDI ports and runs it.

pub mod midi;
pub mod profile;
pub mod surface;

pub use profile::{Action, Control, Help, Kind, Profile};
pub use surface::{Leds, Surface, View};
