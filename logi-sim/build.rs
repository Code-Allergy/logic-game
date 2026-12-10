//! On wasm32 the JIT's wasm backend (feature `jit`) puts the functions it
//! generates in the module's function table, which must be able to grow:
//! link the crate's own binaries and examples with `--growable-table`.
//! (A binary of another crate that runs the wasm JIT passes it itself, as
//! the game's build script does; without it, compiling fails and the
//! interpreter runs.)

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

/// Every file under `dir`, hashed with its path relative to the crate, in
/// path order (so the hash is the same wherever the sources are).
fn hash_tree(dir: &Path, root: &Path, h: &mut DefaultHasher) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .expect("read the sources")
        .map(|e| e.expect("directory entry").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            hash_tree(&path, root, h);
        } else {
            path.strip_prefix(root).unwrap().hash(h);
            std::fs::read(&path).expect("read a source").hash(h);
        }
    }
}

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    // `wire::BUILD_ID`: which sources the simulator was built from, so
    // that a page and a worker of different deploys can tell.
    println!("cargo::rerun-if-changed=src");
    // Read at run time, not baked in with `env!`: cargo reuses a build
    // script's binary between checkouts that share a target directory, and
    // a path baked in then names whichever checkout compiled it first.
    let dir = std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR");
    let root = Path::new(&dir);
    let mut h = DefaultHasher::new();
    hash_tree(&root.join("src"), root, &mut h);
    std::fs::read(root.join("Cargo.toml")).unwrap().hash(&mut h);
    println!("cargo::rustc-env=LOGI_SIM_SRC_HASH={:016x}", h.finish());
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        println!("cargo::rustc-link-arg-bins=--growable-table");
        println!("cargo::rustc-link-arg-examples=--growable-table");
    }
}
