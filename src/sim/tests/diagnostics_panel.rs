//! The diagnostics panel's systems (`editor::diagnostics`) in a headless
//! app: what is analysed and when, build errors in the list, and the jump
//! into a chip.

use std::collections::HashMap;
use std::time::Duration;

use super::*;
use crate::editor::diagnostics::{
    DiagnosticsPanel, diagnostics_compute_system, diagnostics_jump_system,
};
use crate::sim::diagnostics::{Kind, Severity};
use crate::sim::{CircuitView, RegisterDefinitions, SelectedGate};

fn panel_app() -> App {
    let mut app = app();
    app.init_resource::<Time>()
        .init_resource::<DiagnosticsPanel>()
        .init_resource::<SelectedGate>()
        .init_resource::<crate::sim::MultiSelection>()
        .add_systems(
            Update,
            (diagnostics_compute_system, diagnostics_jump_system).chain(),
        );
    app
}

/// Frames half a second apart, until the circuit has settled and the
/// analysis of its state is in.
fn analysed(app: &mut App) {
    for _ in 0..200 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(500));
        app.update();
        let panel = app.world().resource::<DiagnosticsPanel>();
        if panel.is_current() && !panel.jumping() {
            return;
        }
    }
    panic!("the analysis never caught up");
}

fn panel(app: &App) -> &DiagnosticsPanel {
    app.world().resource::<DiagnosticsPanel>()
}

#[test]
fn a_state_is_analysed_once_and_an_edit_makes_it_stale_until_it_settles() {
    let mut app = panel_app();
    let a = create_gate(&mut app, GateKind::Input { w: 1 }, "A");
    let n = create_gate(&mut app, GateKind::Not { w: 1 }, "dead");
    create_wire(&mut app, a, 0, n, 0);
    analysed(&mut app);
    assert_eq!(panel(&app).runs, 1);
    let report = panel(&app).report().unwrap().clone();
    assert_eq!(report.of_kind(Kind::NoEffect), 1, "{:?}", report.items);
    let target = report.items[0].target.unwrap();
    assert_eq!(target.gate, Some(uuid(&app, n)));

    // Nothing changes for a long time: nothing is analysed again.
    for _ in 0..60 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(500));
        app.update();
    }
    assert_eq!(panel(&app).runs, 1);
    assert!(panel(&app).is_current());

    // An edit: the old list stays until the new state has settled, then
    // it is analysed once more. (The test clock stands still while the
    // edit's frames pass.)
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::ZERO);
    let y = create_gate(&mut app, GateKind::Output { w: 1 }, "Y");
    create_wire(&mut app, n, 0, y, 0);
    assert!(!panel(&app).is_current());
    assert!(panel(&app).report().is_some(), "the old list stays on show");
    analysed(&mut app);
    assert_eq!(panel(&app).runs, 2);
    assert!(panel(&app).report().unwrap().is_empty());
}

#[test]
fn a_build_error_is_an_error_in_the_list_pointing_at_the_loop() {
    let mut app = panel_app();
    let not = create_gate(&mut app, GateKind::Not { w: 1 }, "loop");
    create_wire(&mut app, not, 0, not, 0);
    let error = app
        .world()
        .resource::<SimDiagnostics>()
        .compile_error
        .clone()
        .expect("the loop is reported");
    assert_eq!(error.issues.len(), 1);
    assert!(error.issues[0].is_loop);
    analysed(&mut app);
    let report = panel(&app).report().unwrap().clone();
    assert_eq!(report.of_kind(Kind::Loop), 1, "{:?}", report.items);
    let d = report.items.iter().find(|d| d.kind == Kind::Loop).unwrap();
    assert_eq!(d.severity(), Severity::Error);
    assert_eq!(d.target.unwrap().gate, Some(uuid(&app, not)));
    assert!(d.message.contains("loop"), "{}", d.message);
    // The loop is at the top of the list.
    assert_eq!(report.items[0].kind, Kind::Loop);
}

#[test]
fn a_jump_opens_the_chip_selects_the_part_and_goes_back_to_the_root() {
    let mut def = CircuitDocument::new("Chip");
    let used = def.add(DocNode::labeled(
        GateKind::Input { w: 1 },
        Vec2::new(-100.0, 0.0),
        "used",
    ));
    let spare = def.add(DocNode::labeled(
        GateKind::Input { w: 1 },
        Vec2::new(-100.0, 80.0),
        "spare",
    ));
    let o = def.add(DocNode::labeled(
        GateKind::Output { w: 1 },
        Vec2::new(100.0, 0.0),
        "o",
    ));
    def.wires.push(crate::sim::DocWire::new(used, 0, o, 0));
    let def_id = def.id;
    let mut app = panel_app();
    send(
        &mut app,
        RegisterDefinitions {
            definitions: HashMap::from([(def_id, Arc::new(def))]),
        },
    );
    let chip = create_gate(
        &mut app,
        GateKind::SubCircuit { definition: def_id },
        "chip",
    );
    let a = create_gate(&mut app, GateKind::Input { w: 1 }, "A");
    let b = create_gate(&mut app, GateKind::Input { w: 1 }, "B");
    let y = create_gate(&mut app, GateKind::Output { w: 1 }, "Y");
    // Pins are in label order: inputs spare, used.
    create_wire(&mut app, a, 0, chip, 0);
    create_wire(&mut app, b, 0, chip, 1);
    create_wire(&mut app, chip, 0, y, 0);
    let stray = create_gate(&mut app, GateKind::Not { w: 1 }, "stray");
    analysed(&mut app);
    let report = panel(&app).report().unwrap().clone();
    let index = report
        .items
        .iter()
        .position(|d| d.kind == Kind::UnusedPort)
        .unwrap_or_else(|| panic!("{:?}", report.items));
    let target = report.items[index].target.unwrap();
    assert_eq!(target.circuit, def_id);
    assert_eq!(target.gate, Some(spare));

    assert!(app.world().resource::<CircuitView>().is_root());
    app.world_mut()
        .resource_mut::<DiagnosticsPanel>()
        .jump_to(index);
    analysed(&mut app);
    let view = app.world().resource::<CircuitView>().clone();
    assert_eq!(view.frames().last().map(|f| f.definition), Some(def_id));
    let selected = app.world().resource::<SelectedGate>().0.expect("selected");
    assert_eq!(uuid(&app, selected), spare);
    assert_eq!(
        app.world()
            .get::<crate::sim::GateLabel>(selected)
            .map(|l| l.value.as_str()),
        Some("spare")
    );

    // A diagnostic of the root, from inside the chip: back to the root.
    let root_item = report
        .items
        .iter()
        .position(|d| d.target.is_some_and(|t| t.gate == Some(uuid(&app, stray))))
        .expect("the stray gate is reported");
    // The part is in a group of parts: the jump leaves it alone selected.
    {
        let mut multi = app.world_mut().resource_mut::<crate::sim::MultiSelection>();
        multi.insert(stray);
        multi.insert(chip);
        multi.insert(y);
    }
    app.world_mut()
        .resource_mut::<DiagnosticsPanel>()
        .jump_to(root_item);
    analysed(&mut app);
    assert!(
        app.world()
            .resource::<crate::sim::MultiSelection>()
            .is_empty(),
        "the group is not selected any more"
    );
    assert!(app.world().resource::<CircuitView>().is_root());
    let selected = app.world().resource::<SelectedGate>().0.expect("selected");
    assert_eq!(selected, stray);
}
