//! A diagnostics hook for measuring the web build in a headless browser
//! (`docs/web-worker-plan.md`, "Verification"): `?bench=<workspace>` opens
//! one of the built-in workspaces (`nes`, `gb`, `riscv`) at once, running
//! unlimited, and the page publishes what a script needs to read as
//! `window.__gq = { tick, frames, mode }`: the simulation's tick count, the
//! number of frames drawn, and where the simulation runs (`worker`,
//! `page`). Without the parameter nothing happens.

use std::sync::Arc;

use bevy::prelude::*;
use js_sys::Reflect;
use wasm_bindgen::JsValue;

use super::{LoadWorkspaceEvent, SimBridge, SimulationConfig};
use crate::GameState;
use crate::editor::workspace::read_workspace;

fn bench_name() -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    search
        .trim_start_matches('?')
        .split('&')
        .find_map(|kv| kv.strip_prefix("bench="))
        .map(str::to_string)
}

pub fn web_bench_system(
    mut done: Local<bool>,
    mut frames: Local<u64>,
    state: Res<State<GameState>>,
    mut next: ResMut<NextState<GameState>>,
    mut load: MessageWriter<LoadWorkspaceEvent>,
    mut config: ResMut<SimulationConfig>,
    mut bridge: ResMut<SimBridge>,
) {
    let Some(name) = bench_name() else { return };
    *frames += 1;
    if !*done {
        if *state.get() != GameState::Simulating {
            next.set(GameState::Simulating);
            return;
        }
        match read_workspace(&name) {
            Ok(ws) => {
                load.write(LoadWorkspaceEvent {
                    name: name.clone(),
                    workspace: Arc::new(ws),
                    read_only: true,
                    unsaved: false,
                });
                config.unlimited_tick_rate = true;
                bridge.resume();
            }
            // Browser storage is still opening: try again next frame.
            Err(e) => {
                if *frames % 120 == 1 {
                    warn!("bench workspace {name}: {e:?}");
                }
                return;
            }
        }
        *done = true;
    }
    let gq = js_sys::Object::new();
    let _ = Reflect::set(&gq, &"tick".into(), &(bridge.tick_count() as f64).into());
    let _ = Reflect::set(&gq, &"frames".into(), &(*frames as f64).into());
    let _ = Reflect::set(
        &gq,
        &"running".into(),
        &JsValue::from_bool(bridge.is_running()),
    );
    let _ = Reflect::set(&gq, &"mode".into(), &bridge.mode().into());
    if let Some(w) = web_sys::window() {
        let _ = Reflect::set(&w, &"__gq".into(), &gq);
    }
}
