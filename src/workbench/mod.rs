//! The workbench: everything an assistant or a script does to circuits,
//! on documents, with no protocol, no window and no Bevy app
//! (`docs/cli.md`, `docs/mcp-server.md`, "Layers").
//!
//! The MCP server ([`crate::mcp`]) and the `gatequest` command line are
//! two thin adapters over it.
//!
//! - [`session`] – the tools as plain functions on one open workspace.
//! - [`batch`] – the batch editor: one pure function that applies a list
//!   of operations to a workspace document.
//! - [`view`] – text views of a circuit.
//! - [`testing`] – stored tests of chips, run as a suite.
//! - [`compiled`] – what the compiler makes of a circuit, build errors
//!   with parts named, and the tests that pin it.
//! - [`rig`] – a private simulation of one circuit, with signals by name.
//! - [`run`] – experiment scripts on a rig: stimulus, expectations,
//!   recordings, comparison with a trace, snapshots.
//! - [`memfile`] – memory contents from files (ROM images).
//! - [`import`] – Verilog import.
//! - [`chips`] – chips made from parts of a circuit, and expanded again.
//! - [`open`] – workspaces by path, built-in demo or store name.
//! - [`console`] – the NES and Game Boy consoles: frames, real time,
//!   cartridges.
//! - [`machine`] – one circuit compiled and run for a while, timed.
//! - [`scenes`] – the performance scene catalog's runner (native only):
//!   `gatequest bench` and `cargo xtask perf scenes` both run it.
//! - [`suite`] – the native suite runner: large CPU test suites (Tom
//!   Harte's single-step tests, nestest, Klaus Dormann's, blargg's) run
//!   on every core.
//!
//! Nothing here uses a Bevy path (a test checks it): the workbench works on
//! the document types of [`crate::sim`] and on `logi_sim`. Those types
//! still live in the game crate, so the workbench is a module of it, not
//! a crate of its own.

pub mod batch;
pub mod chips;
pub mod compiled;
pub mod console;
pub mod import;
pub mod machine;
pub mod memfile;
pub mod open;
pub mod rig;
pub mod run;
#[cfg(not(target_arch = "wasm32"))]
pub mod scenes;
pub mod session;
pub mod suite;
pub mod testing;
pub mod view;

#[cfg(test)]
mod boundary {
    /// No file of the workbench names Bevy: it must stay usable without
    /// an app, by the server and the command line alike.
    #[test]
    fn the_workbench_does_not_name_bevy() {
        fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).expect("reads src/workbench") {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    walk(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let text = std::fs::read_to_string(&path).expect("reads a source file");
                    // (Spelled in two halves so that this file passes.)
                    let paths = [concat!("bevy", "::"), concat!("bevy", "_")];
                    if paths.iter().any(|p| text.contains(p)) {
                        out.push(path.display().to_string());
                    }
                }
            }
        }
        let mut named = Vec::new();
        walk(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/workbench"),
            &mut named,
        );
        assert!(named.is_empty(), "these name Bevy: {named:?}");
    }
}
