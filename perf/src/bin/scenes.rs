//! `scenes`: the scene runner (docs/performance.md, "Scenes"), the program
//! `cargo xtask perf scenes` builds and drives. The runner itself is
//! `gate_quest::workbench::scenes`, which `gatequest bench` runs too.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    gate_quest::workbench::scenes::cli::main(&args)
}
