//! The sound report: render, measure, draw, bake and publish the game's
//! sounds (docs/audio.md, "Auditioning and reviewing sounds").
//!
//! `cargo run --example sound_report -- --help`

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(gate_quest::audio::analysis::report::cli(&args));
}
