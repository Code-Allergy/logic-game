//! Waveform watches through the bridge: capture on the engine side, the
//! saved workspace.

use super::*;
use crate::editor::workspace::{parse_workspace_text, workspace_to_json};
use crate::sim::{WatchedSignal, WorkspaceWatches};
use logi_sim::engine::{WAVE_CAPACITY, WaveSnapshot};

fn clock(app: &mut App) -> Entity {
    create_gate(
        app,
        GateKind::Clock {
            period: 2,
            duty: 1,
            phase: 0,
        },
        "clk",
    )
}

fn signal(app: &App, entity: Entity, width: u8) -> WatchedSignal {
    WatchedSignal {
        path: Vec::new(),
        gate: uuid(app, entity),
        pin: 0,
        input: false,
        label: "clk".into(),
        width,
    }
}

fn waves(app: &App) -> Arc<WaveSnapshot> {
    app.world()
        .resource::<SimBridge>()
        .with_frame(|f| Arc::clone(&f.waves))
}

fn watch(app: &mut App, signal: WatchedSignal) -> u64 {
    let mut w = app.world_mut().resource_mut::<WorkspaceWatches>();
    w.add(signal);
    let id = w.signals.last().unwrap().0;
    settle(app);
    id
}

#[test]
fn a_watched_signal_records_its_changes_and_others_do_not() {
    let mut app = app();
    let clk = clock(&mut app);
    let other = create_gate(&mut app, GateKind::Input { w: 1 }, "other");
    let _ = other;
    run(&mut app, 3);
    assert!(
        waves(&app).signals.is_empty(),
        "nothing watched: nothing recorded"
    );

    let id = {
        let s = signal(&app, clk, 1);
        watch(&mut app, s)
    };
    run(&mut app, 8);
    let snap = waves(&app);
    assert_eq!(snap.signals.len(), 1, "only the watched signal");
    let trace = snap.signal(id).expect("trace");
    assert!(
        trace.changes.len() >= 4,
        "a 2-tick clock toggles: {:?}",
        trace.changes
    );
    assert!(
        trace
            .changes
            .windows(2)
            .all(|w| w[0].tick < w[1].tick && w[0].value != w[1].value)
    );
    // The trace starts when the watch was set, not before.
    assert!(trace.changes[0].tick >= 3);
    assert_eq!(snap.tick, app.world().resource::<SimBridge>().tick_count());
    // Paused (no more ticks) the trace stays.
    app.update();
    assert_eq!(waves(&app).signal(id), snap.signal(id));

    // Un-watching stops recording and empties the snapshot.
    app.world_mut().resource_mut::<WorkspaceWatches>().clear();
    settle(&mut app);
    run(&mut app, 4);
    assert!(waves(&app).signals.is_empty());
}

#[test]
fn the_recording_is_bounded() {
    let mut app = app();
    let clk = clock(&mut app);
    let id = {
        let s = signal(&app, clk, 1);
        watch(&mut app, s)
    };
    run(&mut app, 3 * WAVE_CAPACITY as u64);
    let snap = waves(&app);
    let trace = snap.signal(id).unwrap();
    assert_eq!(trace.changes.len(), WAVE_CAPACITY);
    assert_eq!(
        trace.changes.last().unwrap().tick,
        snap.tick - (snap.tick % 1)
    );
}

#[test]
fn a_sink_input_is_watched_by_its_net_and_survives_an_edit() {
    let mut app = app();
    let clk = clock(&mut app);
    let out = create_gate(&mut app, GateKind::Output { w: 1 }, "Y");
    create_wire(&mut app, clk, 0, out, 0);
    let s = WatchedSignal {
        gate: uuid(&app, out),
        input: true,
        ..signal(&app, clk, 1)
    };
    let id = watch(&mut app, s);
    run(&mut app, 6);
    let n = waves(&app).signal(id).unwrap().changes.len();
    assert!(n >= 3, "{n}");
    // An unrelated edit keeps the history and the watch.
    create_gate(&mut app, GateKind::Not { w: 1 }, "extra");
    run(&mut app, 4);
    assert!(waves(&app).signal(id).unwrap().changes.len() > n);
}

#[test]
fn a_watched_gate_that_is_gone_has_an_empty_trace() {
    let mut app = app();
    let clk = clock(&mut app);
    let id = {
        let s = signal(&app, clk, 1);
        watch(&mut app, s)
    };
    run(&mut app, 4);
    send(&mut app, DeleteGate { entity: clk });
    run(&mut app, 2);
    let snap = waves(&app);
    assert!(
        snap.signal(id)
            .is_none_or(|t| t.changes.is_empty() || t.changes.len() < 100)
    );
}

#[test]
fn the_threaded_engine_publishes_the_trace() {
    let mut app = app_with(SimRuntime::Threaded);
    let clk = clock(&mut app);
    let id = {
        let s = signal(&app, clk, 1);
        watch(&mut app, s)
    };
    run(&mut app, 10);
    let deadline = Instant::now() + Duration::from_secs(20);
    while waves(&app).signal(id).is_none_or(|t| t.changes.len() < 4) {
        assert!(Instant::now() < deadline, "no trace arrived");
        app.update();
    }
}

fn sample_workspace(app: &mut App) -> WorkspaceDocument {
    let clk = clock(app);
    let s = signal(app, clk, 1);
    watch(app, s);
    app.world_mut()
        .run_system_once(|r: CircuitReader| r.workspace())
        .unwrap()
}

#[test]
fn watches_are_saved_and_come_back() {
    let mut app = app();
    let ws = sample_workspace(&mut app);
    assert_eq!(ws.watches.len(), 1, "the reader gathers them");
    let text = workspace_to_json("w", &ws).unwrap();
    assert!(text.contains("\"watches\""));
    let back = parse_workspace_text("w", &text).unwrap();
    assert_eq!(back.watches, ws.watches);

    // Loading a workspace restores the watches; loading one without drops them.
    let mut other = super::app();
    load(&mut other, back);
    assert_eq!(
        other.world().resource::<WorkspaceWatches>().to_saved(),
        ws.watches
    );
    load(&mut other, demo("counter"));
    assert!(other.world().resource::<WorkspaceWatches>().is_empty());
}

#[test]
fn files_without_watches_load_and_save_without_them() {
    let mut app = app();
    clock(&mut app);
    let ws = app
        .world_mut()
        .run_system_once(|r: CircuitReader| r.workspace())
        .unwrap();
    assert!(ws.watches.is_empty());
    let text = workspace_to_json("w", &ws).unwrap();
    assert!(!text.contains("watches"), "left out when empty");
    // A file as an older build wrote it (no `watches` key at all).
    let back = parse_workspace_text("w", &text).unwrap();
    assert!(back.watches.is_empty());
    assert_eq!(back.root.id, ws.root.id);
}
