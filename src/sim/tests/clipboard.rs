//! Copy, cut, paste and duplicate (`crate::sim::clipboard`).

use super::*;
use crate::sim::clipboard::{PASTE_STEP, looks_like_circuit_text};
use crate::sim::{
    AuthoringFeedback, CircuitLibrary, ClipContent, Clipboard, ClipboardCommand, DisplayConfig,
    DisplayRadix, InputDrive, MultiSelection, READ_ONLY_MESSAGE, RegisterDefinitions, SelectedGate,
    UndoHistory,
};

/// The runtime with the editor's selection, kept consistent as the
/// view plugin keeps it (after a paste has selected what it spawned).
fn clip_app() -> App {
    let mut app = app();
    app.init_resource::<SelectedGate>()
        .init_resource::<MultiSelection>()
        .add_systems(
            Update,
            crate::sim::multi_select::prune_multi_selection_system
                .after(crate::sim::clipboard::apply_clipboard_system),
        );
    app
}

fn gates(app: &mut App) -> Vec<(Entity, Uuid, String, GateKind, Vec2)> {
    let mut q = app
        .world_mut()
        .query::<(Entity, &GateIdentity, &GateLabel, &GateType, &Transform)>();
    let mut v: Vec<_> = q
        .iter(app.world())
        .map(|(e, id, l, t, tr)| {
            (
                e,
                id.uuid,
                l.value.clone(),
                t.kind.clone(),
                tr.translation.truncate(),
            )
        })
        .collect();
    v.sort_by(|a, b| a.2.cmp(&b.2));
    v
}

fn labelled(app: &mut App, label: &str) -> (Entity, Uuid, Vec2) {
    let g = gates(app)
        .into_iter()
        .find(|g| g.2 == label)
        .unwrap_or_else(|| panic!("no part labelled {label}"));
    (g.0, g.1, g.4)
}

fn labels(app: &mut App) -> Vec<String> {
    gates(app).into_iter().map(|g| g.2).collect()
}

fn feedback(app: &App) -> Option<String> {
    app.world().resource::<AuthoringFeedback>().message.clone()
}

fn selection(app: &App) -> Vec<Entity> {
    let selected = app.world().resource::<SelectedGate>().0;
    app.world().resource::<MultiSelection>().all(selected)
}

fn paste(app: &mut App) {
    send(
        app,
        ClipboardCommand::Paste {
            system_text: None,
            at: None,
        },
    );
}

/// `A` → NOT `n` → `Y`.
fn not_circuit(app: &mut App) -> (Entity, Entity, Entity) {
    let a = create_gate(app, GateKind::Input { w: 1 }, "A");
    let n = create_gate(app, GateKind::Not { w: 1 }, "n");
    let y = create_gate(app, GateKind::Output { w: 1 }, "Y");
    create_wire(app, a, 0, n, 0);
    create_wire(app, n, 0, y, 0);
    (a, n, y)
}

#[test]
fn copy_and_paste_one_part() {
    let mut app = clip_app();
    let a = create_gate(&mut app, GateKind::Input { w: 4 }, "A");
    set_input(&mut app, "A", 5);
    let (_, id, at) = labelled(&mut app, "A");
    send(&mut app, ClipboardCommand::Copy(vec![a]));
    assert!(!app.world().resource::<Clipboard>().is_empty());
    assert_eq!(labels(&mut app), ["A"], "a copy changes nothing");

    paste(&mut app);
    // A port's label names a pin: the copy gets the next free one.
    assert_eq!(labels(&mut app), ["A", "A 2"]);
    let (copy, copy_id, copy_at) = labelled(&mut app, "A 2");
    assert_ne!(copy_id, id, "a new part");
    assert_eq!(copy_at, at + PASTE_STEP);
    assert_eq!(app.world().get::<InputDrive>(copy).unwrap().value, 5);
    assert_eq!(selection(&app), [copy], "the copy is selected");
    assert_eq!(root_node_count(&app), 2, "and simulated");

    // Again: one step further, not on top of the first copy.
    paste(&mut app);
    let (third, _, third_at) = labelled(&mut app, "A 3");
    assert_eq!(third_at, at + PASTE_STEP * 2.0);
    assert_eq!(selection(&app), [third]);
}

#[test]
fn a_copy_keeps_the_wires_inside_the_selection_only() {
    let mut app = clip_app();
    let (_, n, y) = not_circuit(&mut app);
    send(&mut app, ClipboardCommand::Copy(vec![n, y]));
    paste(&mut app);
    assert_eq!(labels(&mut app), ["A", "Y", "Y 2", "n", "n"]);
    let all = wires(&mut app);
    assert_eq!(all.len(), 3, "A→n is not copied, n→Y is");
    let (y2, y2_id, _) = labelled(&mut app, "Y 2");
    let pasted: Vec<_> = all
        .iter()
        .filter(|(_, ep, _)| ep.sink_gate == y2_id)
        .collect();
    assert_eq!(pasted.len(), 1);
    let source = pasted[0].1.source_gate;
    let new_not = gates(&mut app).into_iter().find(|g| g.1 == source).unwrap();
    assert_eq!(new_not.2, "n");
    assert_ne!(new_not.0, n, "the wire joins the two copies");
    let mut selected = selection(&app);
    selected.sort();
    let mut expected = vec![new_not.0, y2];
    expected.sort();
    assert_eq!(selected, expected, "both copies are selected");

    // The copy simulates: drive its NOT's input from nothing, it outputs 1.
    run(&mut app, 1);
    assert!(wires(&mut app).iter().all(|(_, _, s)| s.connected));
    assert_eq!(value_at(&mut app, "Y 2"), 1);
}

#[test]
fn cut_removes_and_the_first_paste_puts_back() {
    let mut app = clip_app();
    let (_, n, _) = not_circuit(&mut app);
    let (_, _, at) = labelled(&mut app, "n");
    send(&mut app, ClipboardCommand::Cut(vec![n]));
    assert_eq!(labels(&mut app), ["A", "Y"]);
    assert!(wires(&mut app).is_empty(), "its wires go with it");
    assert!(selection(&app).is_empty());

    paste(&mut app);
    let (_, _, back) = labelled(&mut app, "n");
    assert_eq!(back, at, "back where it was");
    paste(&mut app);
    assert_eq!(labels(&mut app), ["A", "Y", "n", "n"]);
}

#[test]
fn duplicate_pastes_one_step_away_and_leaves_the_clipboard() {
    let mut app = clip_app();
    let (a, n, _) = not_circuit(&mut app);
    let (_, _, at) = labelled(&mut app, "n");
    send(&mut app, ClipboardCommand::Duplicate(vec![a, n]));
    assert_eq!(labels(&mut app), ["A", "A 2", "Y", "n", "n"]);
    let copy = gates(&mut app)
        .into_iter()
        .find(|g| g.2 == "n" && g.0 != n)
        .unwrap();
    assert_eq!(copy.4, at + PASTE_STEP);
    assert_eq!(wires(&mut app).len(), 3, "A→n is copied with them");
    assert_eq!(selection(&app).len(), 2);
    assert!(app.world().resource::<Clipboard>().is_empty());
}

#[test]
fn a_paste_is_one_undo_step() {
    let mut app = clip_app();
    let (a, n, y) = not_circuit(&mut app);
    send(&mut app, ClipboardCommand::Copy(vec![a, n, y]));
    let before = app
        .world_mut()
        .run_system_once(|reader: CircuitReader| reader.root_document())
        .unwrap();
    let steps = app.world().resource::<UndoHistory>().undo_len();
    paste(&mut app);
    assert_eq!(labels(&mut app).len(), 6);
    assert_eq!(wires(&mut app).len(), 4);
    assert_eq!(
        app.world().resource::<UndoHistory>().undo_len(),
        steps + 1,
        "three parts and two wires: one step"
    );
    send(&mut app, crate::sim::HistoryCommand::Undo);
    let after = app
        .world_mut()
        .run_system_once(|reader: CircuitReader| reader.root_document())
        .unwrap();
    assert_eq!(after, before);

    // A cut is one step too.
    send(&mut app, ClipboardCommand::Cut(vec![n]));
    let steps = app.world().resource::<UndoHistory>().undo_len();
    send(&mut app, crate::sim::HistoryCommand::Undo);
    assert_eq!(app.world().resource::<UndoHistory>().undo_len(), steps - 1);
    assert_eq!(wires(&mut app).len(), 2, "the part and its wires are back");
}

#[test]
fn a_read_only_demo_can_be_copied_from_but_not_changed() {
    let mut app = clip_app();
    app.world_mut().write_message(LoadWorkspaceEvent {
        name: "demo".into(),
        workspace: Arc::new(demo("gates")),
        read_only: true,
        unsaved: false,
    });
    settle(&mut app);
    let before = labels(&mut app);
    let all: Vec<Entity> = gates(&mut app).into_iter().map(|g| g.0).collect();
    send(&mut app, ClipboardCommand::Copy(all.clone()));
    assert!(!app.world().resource::<Clipboard>().is_empty(), "copied");
    assert_eq!(feedback(&app), None);

    for command in [
        ClipboardCommand::Paste {
            system_text: None,
            at: None,
        },
        ClipboardCommand::Cut(all.clone()),
        ClipboardCommand::Duplicate(all.clone()),
    ] {
        app.world_mut().resource_mut::<AuthoringFeedback>().message = None;
        send(&mut app, command.clone());
        assert_eq!(
            feedback(&app).as_deref(),
            Some(READ_ONLY_MESSAGE),
            "{command:?}"
        );
        assert_eq!(labels(&mut app), before, "{command:?}");
    }

    // The copy pastes into the player's own workspace.
    load(
        &mut app,
        WorkspaceDocument::new(CircuitDocument::new("mine")),
    );
    assert!(labels(&mut app).is_empty());
    paste(&mut app);
    let mut pasted = labels(&mut app);
    pasted.sort();
    let mut expected = before.clone();
    expected.sort();
    assert_eq!(pasted, expected);
    assert!(
        !app.world()
            .resource::<crate::sim::ActiveCircuit>()
            .read_only
    );
}

#[test]
fn a_chip_copies_as_an_instance_into_another_workspace() {
    let mut app = clip_app();
    let item = demo("full_adder");
    let (registration, kind) = RegisterDefinitions::chip(&item);
    send(&mut app, registration);
    let chip = create_gate(&mut app, kind.clone(), "FA");
    send(&mut app, ClipboardCommand::Copy(vec![chip]));

    load(
        &mut app,
        WorkspaceDocument::new(CircuitDocument::new("other")),
    );
    let GateKind::SubCircuit { definition } = kind else {
        panic!("a chip");
    };
    app.world_mut()
        .resource_mut::<CircuitLibrary>()
        .definitions
        .clear();
    paste(&mut app);
    let pasted = gates(&mut app);
    assert_eq!(pasted.len(), 1);
    assert_eq!(pasted[0].3, GateKind::SubCircuit { definition });
    assert!(
        app.world()
            .resource::<CircuitLibrary>()
            .get(definition)
            .is_some(),
        "its definition comes with it"
    );
    let workspace = app
        .world_mut()
        .run_system_once(|reader: CircuitReader| reader.workspace())
        .unwrap();
    assert!(
        workspace.definitions.contains_key(&definition),
        "and is saved"
    );
}

#[test]
fn a_readout_keeps_its_format() {
    let mut app = clip_app();
    let d = create_gate(&mut app, GateKind::Display { w: 8 }, "D");
    let config = DisplayConfig {
        radix: DisplayRadix::Binary,
        leading_zeroes: false,
    };
    app.world_mut().entity_mut(d).insert(config);
    send(&mut app, ClipboardCommand::Duplicate(vec![d]));
    let (copy, ..) = labelled(&mut app, "D 2");
    assert_eq!(app.world().get::<DisplayConfig>(copy), Some(&config));
}

// ─────────────────────────────────────────────────────────────────────────────
// The system clipboard's text
// ─────────────────────────────────────────────────────────────────────────────

fn copied_text(app: &mut App, parts: Vec<Entity>) -> String {
    send(app, ClipboardCommand::Copy(parts));
    app.world_mut()
        .resource_mut::<Clipboard>()
        .outgoing
        .take()
        .expect("a copy offers text to the system clipboard")
}

#[test]
fn copied_text_is_a_workspace_that_pastes_in_another_session() {
    let mut app = clip_app();
    let (a, n, y) = not_circuit(&mut app);
    let text = copied_text(&mut app, vec![a, n, y]);
    assert!(looks_like_circuit_text(&text));
    let content = ClipContent::from_text(&text).expect("it reads back");
    assert_eq!(content.circuit.nodes.len(), 3);
    assert_eq!(content.circuit.wires.len(), 2);

    // Another session: an empty in-game clipboard, the text on the system
    // clipboard.
    let mut other = clip_app();
    send(
        &mut other,
        ClipboardCommand::Paste {
            system_text: Some(text.clone()),
            at: None,
        },
    );
    assert_eq!(labels(&mut other), ["A", "Y", "n"]);
    assert_eq!(wires(&mut other).len(), 2);
    run(&mut other, 1);
    assert_eq!(value_at(&mut other, "Y"), 1);

    // Text that is not a circuit is not for the canvas: the in-game copy
    // is pasted.
    send(
        &mut other,
        ClipboardCommand::Paste {
            system_text: Some("just some words".into()),
            at: None,
        },
    );
    assert_eq!(labels(&mut other).len(), 6);
}

#[test]
fn malformed_clipboard_text_is_refused_safely() {
    let mut app = clip_app();
    let (a, n, y) = not_circuit(&mut app);
    let good = copied_text(&mut app, vec![a, n, y]);
    let mut value: serde_json::Value = serde_json::from_str(&good).unwrap();
    let wire_pin = |v: &mut serde_json::Value, pin: u64| {
        v["circuits"][0]["wires"][0]["to"]["pin"] = pin.into();
    };
    let mut bad_pin = value.clone();
    wire_pin(&mut bad_pin, 9);
    let mut bad_node = value.clone();
    bad_node["circuits"][0]["wires"][0]["from"]["node"] = Uuid::new_v4().to_string().into();
    let mut bad_kind = value.clone();
    bad_kind["circuits"][0]["nodes"][0]["kind"] = serde_json::json!({"Hyper": {}});
    let mut far = value.clone();
    far["circuits"][0]["nodes"][0]["x"] = 1.0e30.into();
    let mut v6 = value.clone();
    v6["version"] = 6.into();
    let first_wire = value["circuits"][0]["wires"][0].clone();
    value["circuits"][0]["wires"]
        .as_array_mut()
        .unwrap()
        .push(first_wire);
    let mut doubled = value.clone();
    doubled["circuits"][0]["wires"][2]["id"] = Uuid::new_v4().to_string().into();
    let cut_short = good[..good.len() / 2].to_owned();
    let cases = [
        bad_pin.to_string(),
        bad_node.to_string(),
        bad_kind.to_string(),
        far.to_string(),
        v6.to_string(),
        doubled.to_string(),
        cut_short,
        "{\"format\": \"gatequest-workspace\", \"version\": 5}".to_owned(),
    ];

    let mut fresh = clip_app();
    for text in cases {
        assert!(looks_like_circuit_text(&text), "{text}");
        assert!(ClipContent::from_text(&text).is_err(), "{text}");
        fresh
            .world_mut()
            .resource_mut::<AuthoringFeedback>()
            .message = None;
        send(
            &mut fresh,
            ClipboardCommand::Paste {
                system_text: Some(text.clone()),
                at: None,
            },
        );
        let message = feedback(&fresh).unwrap_or_default();
        assert!(message.starts_with("Cannot paste"), "{message}");
        assert!(labels(&mut fresh).is_empty(), "nothing pasted: {text}");
        assert!(fresh.world().resource::<Clipboard>().is_empty());
    }
    // A text too large is not even parsed.
    let huge = format!(
        "{{\"format\": \"gatequest-workspace\", \"pad\": \"{}\"}}",
        "x".repeat(crate::sim::clipboard::MAX_CLIPBOARD_TEXT)
    );
    assert_eq!(
        ClipContent::from_text(&huge).unwrap_err(),
        "it is too large"
    );
}

/// A chip with a 1-bit input `B`, a NOT and an output `Y`.
fn chip_b() -> CircuitDocument {
    let mut d = CircuitDocument::new("Chip");
    let b = d.add(DocNode::labeled(
        GateKind::Input { w: 1 },
        Vec2::new(-100.0, 0.0),
        "B",
    ));
    let n = d.add(DocNode::labeled(GateKind::Not { w: 1 }, Vec2::ZERO, "not"));
    let y = d.add(DocNode::labeled(
        GateKind::Output { w: 1 },
        Vec2::new(100.0, 0.0),
        "Y",
    ));
    d.connect(b, 0, n, 0);
    d.connect(n, 0, y, 0);
    d
}

/// Copy an input `X` wired into port `B` of a `chip_b` instance; returns
/// the definition.
fn copy_x_into_b(app: &mut App) -> CircuitDocument {
    let def = chip_b();
    send(
        app,
        RegisterDefinitions {
            definitions: std::collections::HashMap::from([(def.id, Arc::new(def.clone()))]),
        },
    );
    let chip = create_gate(app, GateKind::SubCircuit { definition: def.id }, "C");
    let x = create_gate(app, GateKind::Input { w: 1 }, "X");
    create_wire(app, x, 0, chip, 0);
    send(app, ClipboardCommand::Copy(vec![x, chip]));
    def
}

/// Open an editable workspace that uses its own version of the chip,
/// `kept` (one instance, labelled `mine`).
fn open_with(app: &mut App, kept: CircuitDocument) {
    let mut root = CircuitDocument::new("other");
    root.add(DocNode::labeled(
        GateKind::SubCircuit {
            definition: kept.id,
        },
        Vec2::new(0.0, 300.0),
        "mine",
    ));
    let mut ws = WorkspaceDocument::new(root);
    ws.define(kept);
    load(app, ws);
}

#[test]
fn a_pasted_wire_follows_its_port_into_another_version_of_the_chip() {
    let mut app = clip_app();
    let def = copy_x_into_b(&mut app);
    // This workspace's version has a 1-bit `A` before `B`: `B` is pin 1.
    let mut kept = def.clone();
    kept.add(DocNode::labeled(
        GateKind::Input { w: 1 },
        Vec2::new(-100.0, 50.0),
        "A",
    ));
    kept.revision = 1;
    open_with(&mut app, kept.clone());
    paste(&mut app);

    let kind = GateKind::SubCircuit { definition: def.id };
    let (ins, _) = app.world().resource::<CircuitLibrary>().pin_names(&kind);
    assert_eq!(ins, ["A", "B"], "the workspace keeps its version");
    let chip = gates(&mut app)
        .into_iter()
        .find(|g| g.3 == kind && g.2 != "mine")
        .unwrap();
    let all = wires(&mut app);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].1.sink_gate, chip.1);
    assert_eq!(all[0].1.sink_pin, 1, "on B, not on A");
    assert!(all[0].2.connected);
    assert_eq!(feedback(&app), None);
}

#[test]
fn a_pasted_wire_to_a_port_the_other_version_lacks_is_dropped_and_reported() {
    let mut app = clip_app();
    let def = copy_x_into_b(&mut app);
    // This workspace's version has `A` instead of `B`.
    let mut kept = def.clone();
    kept.nodes.retain(|n| n.label.as_deref() != Some("B"));
    kept.wires.clear();
    kept.add(DocNode::labeled(
        GateKind::Input { w: 1 },
        Vec2::new(-100.0, 50.0),
        "A",
    ));
    kept.revision = 1;
    open_with(&mut app, kept);
    paste(&mut app);

    assert_eq!(gates(&mut app).len(), 3, "the parts are pasted");
    assert!(wires(&mut app).is_empty(), "the wire to B is not put on A");
    let message = feedback(&app).unwrap_or_default();
    assert!(message.contains("\"B\""), "{message}");
}

#[test]
fn wires_inside_a_pasted_chip_follow_the_ports_of_the_kept_version_of_its_chips() {
    let mut app = clip_app();
    // Parent: P → Child (into B) → Q; Child: B → NOT → Y.
    let child = chip_b();
    let mut parent = CircuitDocument::new("Parent");
    let p = parent.add(DocNode::labeled(
        GateKind::Input { w: 1 },
        Vec2::new(-100.0, 0.0),
        "P",
    ));
    let c = parent.add(DocNode::labeled(
        GateKind::SubCircuit {
            definition: child.id,
        },
        Vec2::ZERO,
        "child",
    ));
    let q = parent.add(DocNode::labeled(
        GateKind::Output { w: 1 },
        Vec2::new(100.0, 0.0),
        "Q",
    ));
    parent.connect(p, 0, c, 0);
    parent.connect(c, 0, q, 0);
    send(
        &mut app,
        RegisterDefinitions {
            definitions: std::collections::HashMap::from([
                (child.id, Arc::new(child.clone())),
                (parent.id, Arc::new(parent.clone())),
            ]),
        },
    );
    let chip = create_gate(
        &mut app,
        GateKind::SubCircuit {
            definition: parent.id,
        },
        "parent",
    );
    let x = create_gate(&mut app, GateKind::Input { w: 1 }, "X");
    let z = create_gate(&mut app, GateKind::Output { w: 1 }, "Z");
    create_wire(&mut app, x, 0, chip, 0);
    create_wire(&mut app, chip, 0, z, 0);
    let original: Vec<u64> = [0, 1]
        .iter()
        .map(|&v| eval(&mut app, &[("X", v)], &["Z"])[0])
        .collect();
    assert_eq!(original, [1, 0]);
    send(&mut app, ClipboardCommand::Copy(vec![chip, x, z]));

    // This workspace's Child has a 1-bit `A` before `B`.
    let mut kept = child.clone();
    kept.add(DocNode::labeled(
        GateKind::Input { w: 1 },
        Vec2::new(-100.0, 50.0),
        "A",
    ));
    kept.revision = 1;
    open_with(&mut app, kept);
    paste(&mut app);

    let library = app.world().resource::<CircuitLibrary>();
    let (child_ins, _) = library.pin_names(&GateKind::SubCircuit {
        definition: child.id,
    });
    assert_eq!(child_ins, ["A", "B"], "the workspace keeps its Child");
    let pasted_parent = library.get(parent.id).expect("Parent comes with the paste");
    let into_child: Vec<_> = pasted_parent
        .wires
        .iter()
        .filter(|w| w.to.node == c)
        .collect();
    assert_eq!(into_child.len(), 1);
    assert_eq!(into_child[0].to.pin, 1, "Parent's wire is on B, not on A");
    assert_eq!(feedback(&app), None);
    let pasted: Vec<u64> = [0, 1]
        .iter()
        .map(|&v| eval(&mut app, &[("X", v)], &["Z"])[0])
        .collect();
    assert_eq!(pasted, original, "it simulates as the copy did");
}

/// From the keyboard with the pointer on the canvas, the copy lands at the
/// pointer (on the grid), and pasting again there cascades.
#[test]
fn a_paste_lands_at_the_pointer() {
    let mut app = clip_app();
    let (a, n, _) = not_circuit(&mut app);
    // A at (0, 0), n at (60, 0): the middle of the copy is (30, 0).
    let n_uuid = uuid(&app, n);
    send(
        &mut app,
        crate::sim::GateMoved {
            gate_uuid: n_uuid,
            position: Vec2::new(60.0, 0.0),
        },
    );
    send(&mut app, ClipboardCommand::Copy(vec![a, n]));
    let pointer = Some(Vec2::new(503.0, -198.0));
    let paste_at = |app: &mut App, at| {
        send(
            app,
            ClipboardCommand::Paste {
                system_text: None,
                at,
            },
        )
    };
    paste_at(&mut app, pointer);
    // The middle goes to (500, -200), the nearest grid point.
    assert_eq!(labelled(&mut app, "A 2").2, Vec2::new(470.0, -200.0));
    let copies: Vec<Vec2> = gates(&mut app)
        .into_iter()
        .filter(|g| g.2 == "n" && g.0 != n)
        .map(|g| g.4)
        .collect();
    assert_eq!(
        copies,
        [Vec2::new(530.0, -200.0)],
        "the copy keeps its shape"
    );
    let steps = app.world().resource::<UndoHistory>().undo_len();

    paste_at(&mut app, pointer);
    assert_eq!(
        labelled(&mut app, "A 3").2,
        Vec2::new(470.0, -200.0) + PASTE_STEP,
        "again at the same place: one step on"
    );
    assert_eq!(
        app.world().resource::<UndoHistory>().undo_len(),
        steps + 1,
        "a paste is one step"
    );

    paste_at(&mut app, Some(Vec2::new(-1000.0, 0.0)));
    assert_eq!(labelled(&mut app, "A 4").2, Vec2::new(-1030.0, 0.0));
    // Off the canvas: from where it was copied.
    paste_at(&mut app, None);
    assert_eq!(labelled(&mut app, "A 5").2, PASTE_STEP);
}
