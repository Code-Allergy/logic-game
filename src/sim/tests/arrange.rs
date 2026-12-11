//! Nudging, rotating and flipping the selection (`crate::sim::arrange`):
//! each is one undo step, the wires stay on their pins, a demo refuses
//! it, and in a definition's view it edits the definition.

use std::collections::HashMap;

use super::*;
use crate::sim::arrange::{NUDGE_STEP, SINGLE_PART_MESSAGE};
use crate::sim::{
    ActiveCircuit, Arrange, ArrangeCommand, AuthoringFeedback, CircuitLibrary, CloseView,
    GateMoved, HistoryCommand, InstanceViewItem, OpenDefinitionView, READ_ONLY_MESSAGE,
    RegisterDefinitions, UndoHistory,
};

fn at(app: &App, e: Entity) -> Vec2 {
    app.world()
        .get::<Transform>(e)
        .unwrap()
        .translation
        .truncate()
}

fn move_to(app: &mut App, e: Entity, position: Vec2) {
    let gate_uuid = uuid(app, e);
    send(
        app,
        GateMoved {
            gate_uuid,
            position,
        },
    );
}

fn undo_steps(app: &App) -> usize {
    app.world().resource::<UndoHistory>().undo_len()
}

fn arrange(app: &mut App, parts: Vec<Entity>, op: Arrange) {
    send(app, ArrangeCommand { parts, op });
}

/// `A` → NOT `n` → `Y`, laid out left to right on the grid.
fn laid_out(app: &mut App) -> [Entity; 3] {
    let a = create_gate(app, GateKind::Input { w: 1 }, "A");
    let n = create_gate(app, GateKind::Not { w: 1 }, "n");
    let y = create_gate(app, GateKind::Output { w: 1 }, "Y");
    create_wire(app, a, 0, n, 0);
    create_wire(app, n, 0, y, 0);
    move_to(app, a, Vec2::new(-100.0, 0.0));
    move_to(app, n, Vec2::new(0.0, 0.0));
    move_to(app, y, Vec2::new(100.0, 40.0));
    [a, n, y]
}

#[test]
fn each_arrangement_is_one_step_and_undoes() {
    let mut app = app();
    let [a, n, y] = laid_out(&mut app);
    let parts = vec![a, n, y];
    let start: Vec<Vec2> = parts.iter().map(|e| at(&app, *e)).collect();
    let wires_before: Vec<WireEndpoints> = wires(&mut app).into_iter().map(|w| w.1).collect();

    for op in [
        Arrange::Nudge(Vec2::new(NUDGE_STEP, 0.0)),
        Arrange::RotateCw,
        Arrange::RotateCcw,
        Arrange::FlipHorizontal,
        Arrange::FlipVertical,
    ] {
        let steps = undo_steps(&app);
        arrange(&mut app, parts.clone(), op);
        let now: Vec<Vec2> = parts.iter().map(|e| at(&app, *e)).collect();
        assert_ne!(now, start, "{op:?} moved the parts");
        assert_eq!(undo_steps(&app), steps + 1, "{op:?} is one step");
        // The wires stay on their pins and the circuit still works.
        let wires_now: Vec<WireEndpoints> = wires(&mut app).into_iter().map(|w| w.1).collect();
        assert_eq!(wires_now, wires_before, "{op:?}");
        assert!(wires(&mut app).iter().all(|w| w.2.connected));
        run(&mut app, 1);
        assert_eq!(value_at(&mut app, "Y"), 1, "{op:?}: NOT of 0");
        // And the design saw the move.
        let doc = root_doc(&mut app);
        let n_doc = doc.nodes.iter().find(|d| d.id == uuid(&app, n)).unwrap();
        assert_eq!(Vec2::new(n_doc.x, n_doc.y), at(&app, n));

        send(&mut app, HistoryCommand::Undo);
        let back: Vec<Vec2> = parts.iter().map(|e| at(&app, *e)).collect();
        assert_eq!(back, start, "{op:?} undoes");
    }
}

/// An arrow held to repeat the nudge is one step, however many nudges.
#[test]
fn a_held_arrow_is_one_step() {
    let mut app = app();
    let parts = laid_out(&mut app).to_vec();
    let start = at(&app, parts[0]);
    let steps = undo_steps(&app);
    app.world_mut().resource_mut::<UndoHistory>().key_hold = true;
    for _ in 0..5 {
        arrange(
            &mut app,
            parts.clone(),
            Arrange::Nudge(Vec2::X * NUDGE_STEP),
        );
    }
    assert_eq!(at(&app, parts[0]), start + Vec2::X * 5.0 * NUDGE_STEP);
    assert_eq!(undo_steps(&app), steps, "not yet: the key is held");
    app.world_mut().resource_mut::<UndoHistory>().key_hold = false;
    app.update();
    assert_eq!(undo_steps(&app), steps + 1, "let go: one step");
    send(&mut app, HistoryCommand::Undo);
    assert_eq!(at(&app, parts[0]), start, "the whole hold undoes");
}

#[test]
fn rotating_twice_the_same_way_and_flipping_twice() {
    let mut app = app();
    let parts = laid_out(&mut app).to_vec();
    let start: Vec<Vec2> = parts.iter().map(|e| at(&app, *e)).collect();
    arrange(&mut app, parts.clone(), Arrange::FlipHorizontal);
    let flipped: Vec<Vec2> = parts.iter().map(|e| at(&app, *e)).collect();
    // A left of n left of Y becomes Y left of n left of A.
    assert!(flipped[0].x > flipped[1].x && flipped[1].x > flipped[2].x);
    arrange(&mut app, parts.clone(), Arrange::FlipHorizontal);
    let back: Vec<Vec2> = parts.iter().map(|e| at(&app, *e)).collect();
    assert_eq!(back, start);

    arrange(&mut app, parts.clone(), Arrange::RotateCw);
    let cw: Vec<Vec2> = parts.iter().map(|e| at(&app, *e)).collect();
    // Left to right becomes top to bottom.
    assert!(cw[0].y > cw[1].y && cw[1].y > cw[2].y, "{cw:?}");
}

#[test]
fn one_part_nudges_but_does_not_rotate() {
    let mut app = app();
    let [a, ..] = laid_out(&mut app);
    let start = at(&app, a);
    let steps = undo_steps(&app);
    arrange(&mut app, vec![a], Arrange::RotateCw);
    assert_eq!(at(&app, a), start);
    assert_eq!(undo_steps(&app), steps, "no step");
    assert_eq!(
        app.world()
            .resource::<AuthoringFeedback>()
            .message
            .as_deref(),
        Some(SINGLE_PART_MESSAGE)
    );
    arrange(
        &mut app,
        vec![a],
        Arrange::Nudge(Vec2::new(0.0, -NUDGE_STEP)),
    );
    assert_eq!(at(&app, a), start - Vec2::new(0.0, NUDGE_STEP));
    assert_eq!(undo_steps(&app), steps + 1);
    // Nothing selected that exists: nothing happens.
    arrange(&mut app, vec![], Arrange::RotateCw);
    assert_eq!(undo_steps(&app), steps + 1);
}

#[test]
fn a_read_only_demo_refuses() {
    let mut app = app();
    let parts = laid_out(&mut app).to_vec();
    let start: Vec<Vec2> = parts.iter().map(|e| at(&app, *e)).collect();
    app.world_mut().resource_mut::<ActiveCircuit>().read_only = true;
    arrange(
        &mut app,
        parts.clone(),
        Arrange::Nudge(Vec2::X * NUDGE_STEP),
    );
    let now: Vec<Vec2> = parts.iter().map(|e| at(&app, *e)).collect();
    assert_eq!(now, start);
    assert_eq!(
        app.world()
            .resource::<AuthoringFeedback>()
            .message
            .as_deref(),
        Some(READ_ONLY_MESSAGE)
    );
}

#[test]
fn in_a_definition_view_it_edits_the_definition() {
    let mut def = CircuitDocument::new("Pair");
    let p = def.add(DocNode::labeled(
        GateKind::Input { w: 1 },
        Vec2::new(-50.0, 0.0),
        "P",
    ));
    let q = def.add(DocNode::labeled(
        GateKind::Output { w: 1 },
        Vec2::new(50.0, 0.0),
        "Q",
    ));
    let id = def.id;
    let mut app = app();
    send(
        &mut app,
        RegisterDefinitions {
            definitions: HashMap::from([(id, Arc::new(def))]),
        },
    );
    send(&mut app, OpenDefinitionView { definition: id });
    let mut q_view = app
        .world_mut()
        .query_filtered::<Entity, With<InstanceViewItem>>();
    let in_view: Vec<Entity> = q_view
        .iter(app.world())
        .filter(|e| app.world().get::<GateIdentity>(*e).is_some())
        .collect();
    assert_eq!(in_view.len(), 2);
    arrange(&mut app, in_view, Arrange::FlipHorizontal);
    send(&mut app, CloseView { to_root: true });
    let library = app.world().resource::<CircuitLibrary>();
    let def = library.get(id).unwrap();
    let x = |node| def.nodes.iter().find(|n| n.id == node).unwrap().x;
    assert_eq!((x(p), x(q)), (50.0, -50.0), "mirrored in the definition");
}

/// The open root circuit as a document.
fn root_doc(app: &mut App) -> CircuitDocument {
    app.world_mut()
        .run_system_once(|reader: CircuitReader| reader.root_document())
        .unwrap()
}
