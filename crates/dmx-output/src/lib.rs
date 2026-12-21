//! DMX output for the lighting app.
//!
//! - [`outputs`] lists the places DMX can go (the simulator, the ENTTEC),
//!   each a plug-in behind one trait.
//! - [`enttec`] builds the ENTTEC DMX USB Pro message.
//! - [`port`] finds and opens the box on Linux and explains failures in plain words.
//! - [`sender`] keeps sending the current universe about 40 times a second and
//!   reconnects if the box is unplugged.

pub mod enttec;
pub mod outputs;
pub mod port;
pub mod sender;

pub use enttec::{Universe, UNIVERSE_SIZE};
pub use port::{enttec_plugged_in, find_enttec, open_enttec, OpenError};
pub use sender::{Config, Sender, Status};
