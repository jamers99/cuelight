//! The lighting engine: lights, scenes, cues, fades, master, blackout and the
//! simulator state. No screens and no hardware, so `cargo test` covers it.
//!
//! Words: a **scene** is a saved look (color and brightness per light); a
//! **cue** is a step in the cue list that plays a scene with a fade time.

pub mod fixture;
pub mod linecheck;
pub mod patch;
pub mod playback;
pub mod render;
pub mod session;
pub mod show;
pub mod showfile;

pub use fixture::{FixtureDef, FixtureRef, FixtureSummary, Library, LightInfo};
pub use playback::Look;
pub use render::{SimLight, UNIVERSE_SIZE, Universe, render, simulate};
pub use session::{Command, Frame, Outcome, Session, State};
pub use show::{Cue, Light, LightLevel, Rgb, Scene, Show, Spot};
