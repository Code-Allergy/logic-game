//! The page's side of the simulator worker (`docs/web-worker-plan.md`):
//! start the worker, move [`logi_sim::wire`] messages across the boundary.
//! The worker itself is the `sim-worker` binary. wasm32 only.

#[cfg(target_arch = "wasm32")]
pub mod client;
