//! The workspace loader the examples share (`examples/workspace/mod.rs`)
//! loads every committed console workspace into a valid design (issue
//! #190). The game crate's `sim::tests::example_loader` checks further
//! that it builds the same design the game does.

#[allow(dead_code)]
#[path = "../examples/workspace/mod.rs"]
mod workspace;

#[test]
fn every_committed_workspace_loads() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for dir in [
        "nes/workspace",
        "gb/workspace",
        "riscv/workspace",
        "riscv-os/workspace",
    ] {
        let loaded = workspace::load(&root.join(dir)).unwrap_or_else(|e| panic!("{dir}: {e}"));
        loaded
            .design
            .validate()
            .unwrap_or_else(|e| panic!("{dir}: {e:?}"));
        assert!(loaded.design.defs.len() > 1, "{dir}");
    }
}
