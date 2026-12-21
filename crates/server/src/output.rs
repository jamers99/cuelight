//! Where the DMX goes. The outputs themselves live in the dmx-output crate,
//! each one a plug-in; this re-exports them for the rest of the server.

pub use dmx_output::outputs::{
    OUTPUTS, Output, OutputInfo, OutputKind, OutputStatus, Simulator, open,
};
