//! The simulator's wasm JIT puts the functions it generates in the
//! module's function table, which must be able to grow (otherwise the
//! interpreter runs): link the worker with `--growable-table`.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        println!("cargo::rustc-link-arg-bins=--growable-table");
    }
}
