//! `gatequest`: the command line over the workbench (`docs/cli.md`).
//!
//! ```sh
//! cargo run --release --bin gatequest -- run nes/workspace --rom game.nes --frames 60
//! cargo run --release --bin gatequest -- test demo:cpu16
//! cargo run --release --bin gatequest -- bench --filter nes.nestest --rounds 2
//! ```
//!
//! A thin adapter: every command is a few calls into
//! `gate_quest::workbench`, as every MCP tool is. No window, no Bevy app.

#[cfg(not(target_arch = "wasm32"))]
mod args;
#[cfg(not(target_arch = "wasm32"))]
mod bench;
#[cfg(not(target_arch = "wasm32"))]
mod commands;

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    commands::main()
}
