//! A diagnostics hook for measuring the web build in a headless browser
//! (`docs/web-worker-plan.md`, "Verification"): `?bench=<workspace>` opens
//! one of the built-in workspaces (`nes`, `gb`, `riscv`) at once, running
//! unlimited, and the page publishes what a script needs to read as
//! `window.__gq = { tick, frames, mode }`: the simulation's tick count, the
//! number of frames drawn, and where the simulation runs (`worker`,
//! `page`). With `&watch=1` it also traces the first signal it finds (the
//! waveform viewer's recording) and publishes `waveChanges`, the number of
//! value changes recorded. Without the parameter nothing happens.
//!
//! A console with an empty cartridge slot (the built-in NES ships so) is
//! refused rather than run empty: the page publishes `window.__gq =
//! { error }` instead.

use std::sync::Arc;

use bevy::prelude::*;
use js_sys::Reflect;
use wasm_bindgen::JsValue;

use super::waves::{WatchedSignal, WorkspaceWatches};
use super::{GateIdentity, GateProbes, LoadWorkspaceEvent, SimBridge, SimulationConfig};
use crate::GameState;
use crate::editor::workspace::read_workspace;

fn wants_watch() -> bool {
    web_sys::window()
        .and_then(|w| w.location().search().ok())
        .is_some_and(|q| q.contains("watch=1"))
}

fn bench_name() -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    search
        .trim_start_matches('?')
        .split('&')
        .find_map(|kv| kv.strip_prefix("bench="))
        .map(str::to_string)
}

#[allow(clippy::too_many_arguments)]
pub fn web_bench_system(
    mut done: Local<bool>,
    mut refused: Local<bool>,
    mut frames: Local<u64>,
    state: Res<State<GameState>>,
    mut next: ResMut<NextState<GameState>>,
    mut load: MessageWriter<LoadWorkspaceEvent>,
    mut config: ResMut<SimulationConfig>,
    mut bridge: ResMut<SimBridge>,
    watches: Option<ResMut<WorkspaceWatches>>,
    gates: Query<(&GateIdentity, &GateProbes)>,
) {
    let Some(name) = bench_name() else { return };
    if *refused {
        return;
    }
    *frames += 1;
    if !*done {
        if *state.get() != GameState::Simulating {
            next.set(GameState::Simulating);
            return;
        }
        match read_workspace(&name) {
            Ok(ws) if crate::editor::romload::refuse_empty_cartridge(&ws).is_err() => {
                let why = crate::editor::romload::refuse_empty_cartridge(&ws).unwrap_err();
                error!("bench workspace {name}: {why}");
                let gq = js_sys::Object::new();
                let _ = Reflect::set(&gq, &"error".into(), &format!("{name}: {why}").into());
                if let Some(w) = web_sys::window() {
                    let _ = Reflect::set(&w, &"__gq".into(), &gq);
                }
                *refused = true;
                return;
            }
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
    if *done
        && wants_watch()
        && let Some(mut watches) = watches
        && watches.is_empty()
    {
        // The gate with an output of the smallest id.
        let first = gates
            .iter()
            .filter(|(_, p)| p.outputs.iter().any(Option::is_some))
            .map(|(g, _)| g.uuid)
            .min();
        if let Some(gate) = first {
            watches.add(WatchedSignal {
                path: Vec::new(),
                gate,
                pin: 0,
                port: None,
                input: false,
                label: "bench".to_string(),
                width: 1,
            });
        }
    }
    let wave_changes: usize =
        bridge.with_frame(|f| f.waves.signals.iter().map(|s| s.changes.len()).sum());
    let gq = js_sys::Object::new();
    let _ = Reflect::set(&gq, &"waveChanges".into(), &(wave_changes as f64).into());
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
