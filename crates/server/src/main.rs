//! Starts the lighting app's server and prints the address to open.

use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    server::cli::run(&args, None).await
}
