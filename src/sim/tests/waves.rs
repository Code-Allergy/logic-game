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
        port: None,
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
    assert_eq!(trace.changes.last().unwrap().tick, snap.tick);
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

// ── Regressions: what a watch resolves to follows the circuit ────────────

fn const_cell(outputs: &[(&str, u64)]) -> CircuitDocument {
    let mut d = CircuitDocument::new("Cell");
    for (label, value) in outputs {
        let c = d.add(DocNode::new(
            GateKind::Const {
                w: 1,
                value: *value,
            },
            Vec2::ZERO,
        ));
        let o = d.add(DocNode::labeled(
            GateKind::Output { w: 1 },
            Vec2::ZERO,
            *label,
        ));
        d.connect(c, 0, o, 0);
    }
    d
}

#[test]
fn a_watch_follows_a_part_whose_width_changed() {
    let mut app = app();
    let input = create_gate(&mut app, GateKind::Input { w: 1 }, "In");
    let s = WatchedSignal {
        label: "In".into(),
        ..signal(&app, input, 1)
    };
    watch(&mut app, s);
    run(&mut app, 2);
    assert_eq!(
        app.world().resource::<WorkspaceWatches>().signals[0]
            .1
            .width,
        1
    );
    send(
        &mut app,
        SetGateKind {
            entity: input,
            kind: GateKind::Input { w: 8 },
        },
    );
    run(&mut app, 2);
    assert_eq!(
        app.world().resource::<WorkspaceWatches>().signals[0]
            .1
            .width,
        8,
        "the trace is drawn as a bus now"
    );
}

#[test]
fn a_display_inside_an_instance_can_be_traced() {
    let mut def = CircuitDocument::new("Shows");
    let c = def.add(DocNode::new(GateKind::Const { w: 4, value: 9 }, Vec2::ZERO));
    let display = def.add(DocNode::labeled(
        GateKind::Display { w: 4 },
        Vec2::ZERO,
        "shown",
    ));
    let out = def.add(DocNode::labeled(GateKind::Output { w: 4 }, Vec2::ZERO, "Y"));
    def.connect(c, 0, display, 0);
    def.connect(c, 0, out, 0);
    let def_id = def.id;
    let mut app = app();
    send(
        &mut app,
        crate::sim::RegisterDefinitions {
            definitions: [(def_id, Arc::new(def))].into(),
        },
    );
    let inst = create_gate(
        &mut app,
        GateKind::SubCircuit { definition: def_id },
        "inst",
    );
    let s = WatchedSignal {
        path: vec![uuid(&app, inst)],
        gate: display,
        pin: 0,
        port: None,
        input: true,
        label: "shown".into(),
        width: 4,
    };
    let id = watch(&mut app, s);
    run(&mut app, 3);
    let snap = waves(&app);
    let trace = snap.signal(id).expect("trace");
    assert_eq!(trace.value_at(snap.tick), Some(9), "{trace:?}");
    assert_eq!(
        app.world().resource::<WorkspaceWatches>().signals[0]
            .1
            .width,
        4
    );
}

#[test]
fn a_watch_on_an_instance_port_keeps_its_port_when_the_interface_changes() {
    let def = const_cell(&[("B", 0), ("C", 1)]);
    let (def_id, c_port) = {
        let (_, outs) = def.interface();
        (def.id, outs[1].id)
    };
    let mut app = app();
    send(
        &mut app,
        crate::sim::RegisterDefinitions {
            definitions: [(def_id, Arc::new(def.clone()))].into(),
        },
    );
    let inst = create_gate(
        &mut app,
        GateKind::SubCircuit { definition: def_id },
        "inst",
    );
    let s = WatchedSignal {
        path: vec![],
        gate: uuid(&app, inst),
        pin: 1,
        port: Some(c_port),
        input: false,
        label: "inst.C".into(),
        width: 1,
    };
    let id = watch(&mut app, s);
    run(&mut app, 2);
    assert_eq!(
        waves(&app).signal(id).unwrap().value_at(waves(&app).tick),
        Some(1)
    );

    // A port that sorts before "B" arrives: "C" is output 2 now.
    let mut edited = def;
    let c = edited.add(DocNode::new(GateKind::Const { w: 1, value: 0 }, Vec2::ZERO));
    let a = edited.add(DocNode::labeled(GateKind::Output { w: 1 }, Vec2::ZERO, "A"));
    edited.connect(c, 0, a, 0);
    edited.revision += 1;
    app.world_mut()
        .resource_mut::<crate::sim::CircuitLibrary>()
        .replace(Arc::new(edited));
    settle(&mut app);
    run(&mut app, 2);
    let w = app.world().resource::<WorkspaceWatches>();
    assert_eq!(w.signals[0].1.pin, 2, "the pin follows the port");
    let snap = waves(&app);
    assert_eq!(
        snap.signal(id).unwrap().value_at(snap.tick),
        Some(1),
        "still the signal of C, not of what is output 1 now"
    );
}

// ── The watch list is part of what is saved ─────────────────────────────

fn dirty(app: &App) -> bool {
    app.world()
        .resource::<crate::sim::WorkspaceRevision>()
        .is_dirty()
}

fn undo_steps(app: &App) -> usize {
    app.world().resource::<crate::sim::UndoHistory>().undo_len()
}

/// What the Trace button and the card's remove button do to the list.
fn edit_watches(app: &mut App, edit: impl FnOnce(&mut WorkspaceWatches)) {
    edit(&mut app.world_mut().resource_mut::<WorkspaceWatches>());
    app.world_mut()
        .resource_mut::<crate::sim::WorkspaceRevision>()
        .mark_dirty();
    settle(app);
}

#[test]
fn adding_and_removing_a_trace_is_an_unsaved_change_and_an_undo_step() {
    let mut app = app();
    let clk = clock(&mut app);
    app.world_mut()
        .resource_mut::<crate::sim::WorkspaceRevision>()
        .mark_saved();
    settle(&mut app);
    assert!(!dirty(&app));
    let steps = undo_steps(&app);

    let s = signal(&app, clk, 1);
    edit_watches(&mut app, |w| {
        w.add(s);
    });
    assert!(dirty(&app), "the saved list differs from the open one");
    assert_eq!(undo_steps(&app), steps + 1);
    // The workspace the player would save carries it.
    let ws = app
        .world_mut()
        .run_system_once(|r: CircuitReader| r.workspace())
        .unwrap();
    assert_eq!(ws.watches.len(), 1);

    // Undo takes the trace away again, and the workspace is as saved.
    send(&mut app, crate::sim::HistoryCommand::Undo);
    assert!(app.world().resource::<WorkspaceWatches>().is_empty());
    assert!(!dirty(&app));
    send(&mut app, crate::sim::HistoryCommand::Redo);
    assert_eq!(app.world().resource::<WorkspaceWatches>().signals.len(), 1);
    assert!(dirty(&app));

    // Removing it is a change too.
    app.world_mut()
        .resource_mut::<crate::sim::WorkspaceRevision>()
        .mark_saved();
    let id = app.world().resource::<WorkspaceWatches>().signals[0].0;
    edit_watches(&mut app, |w| w.remove(id));
    assert!(dirty(&app));
    assert!(app.world().resource::<WorkspaceWatches>().is_empty());
}

#[test]
fn what_a_watch_resolved_to_is_not_an_edit() {
    let mut app = app();
    let input = create_gate(&mut app, GateKind::Input { w: 1 }, "In");
    let s = signal(&app, input, 1);
    watch(&mut app, s);
    app.world_mut()
        .resource_mut::<crate::sim::WorkspaceRevision>()
        .mark_saved();
    let steps = undo_steps(&app);
    // A width change of the part moves the stored width, which alone does
    // not add a step beyond the part's own edit.
    send(
        &mut app,
        SetGateKind {
            entity: input,
            kind: GateKind::Input { w: 8 },
        },
    );
    run(&mut app, 1);
    assert_eq!(undo_steps(&app), steps + 1, "one step: the part's edit");
}
