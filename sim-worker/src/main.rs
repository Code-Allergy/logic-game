//! The simulator in a dedicated Web Worker (see `docs/web-worker-plan.md`).
//! Builds for wasm32 only; natively this binary does nothing.

#[cfg(target_arch = "wasm32")]
mod worker;

fn main() {
    #[cfg(target_arch = "wasm32")]
    worker::start();
}
