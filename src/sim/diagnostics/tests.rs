use super::*;
use crate::sim::{DocWire, ScreenMode, ScreenPalette, SpeakerMode};
use bevy::math::Vec2;

fn node(doc: &mut CircuitDocument, kind: GateKind, label: &str) -> Uuid {
    let mut n = DocNode::new(kind, Vec2::ZERO);
    if !label.is_empty() {
        n.label = Some(label.to_string());
    }
    let id = n.id;
    doc.nodes.push(n);
    id
}

fn wire(doc: &mut CircuitDocument, from: Uuid, from_pin: u8, to: Uuid, to_pin: u8) -> Uuid {
    let w = DocWire::new(from, from_pin, to, to_pin);
    let id = w.id;
    doc.wires.push(w);
    id
}

fn ws(root: CircuitDocument) -> WorkspaceDocument {
    WorkspaceDocument::new(root)
}

fn speaker() -> GateKind {
    GateKind::Speaker {
        mode: SpeakerMode::Level,
        w: 1,
        signed: false,
        clock: 0,
        volume: 100,
        pan: 0,
    }
}

fn kinds(report: &Report) -> Vec<Kind> {
    report.items.iter().map(|d| d.kind).collect()
}

/// `Input A -> NOT -> Output Y`.
fn inverter() -> (CircuitDocument, Uuid, Uuid, Uuid) {
    let mut c = CircuitDocument::new("top");
    let a = node(&mut c, GateKind::Input { w: 1 }, "A");
    let n = node(&mut c, GateKind::Not { w: 1 }, "");
    let y = node(&mut c, GateKind::Output { w: 1 }, "Y");
    wire(&mut c, a, 0, n, 0);
    wire(&mut c, n, 0, y, 0);
    (c, a, n, y)
}

#[test]
fn a_clean_circuit_has_no_diagnostics() {
    let (c, ..) = inverter();
    let report = analyze(&ws(c), &[]);
    assert!(report.is_empty(), "{:?}", report.items);
    assert_eq!((report.errors(), report.warnings()), (0, 0));
}

#[test]
fn an_unconnected_input_is_named_and_pointed_at() {
    let mut c = CircuitDocument::new("top");
    let a = node(&mut c, GateKind::Input { w: 1 }, "A");
    let and = node(&mut c, GateKind::And { w: 1 }, "g");
    let y = node(&mut c, GateKind::Output { w: 1 }, "Y");
    wire(&mut c, a, 0, and, 0);
    wire(&mut c, and, 0, y, 0);
    let id = c.id;
    let report = analyze(&ws(c), &[]);
    assert_eq!(kinds(&report), [Kind::UnconnectedInput]);
    let d = &report.items[0];
    assert!(
        d.message.contains("input b") && d.message.contains("AND \"g\""),
        "{}",
        d.message
    );
    assert_eq!(
        d.target,
        Some(Target {
            circuit: id,
            gate: Some(and),
            wire: None
        })
    );
    assert_eq!(report.warnings(), 1);
}

#[test]
fn a_part_whose_results_reach_nothing_has_no_effect() {
    let (mut c, a, ..) = inverter();
    let dead = node(&mut c, GateKind::Not { w: 1 }, "");
    wire(&mut c, a, 0, dead, 0);
    let report = analyze(&ws(c), &[]);
    assert_eq!(kinds(&report), [Kind::NoEffect]);
    assert_eq!(report.items[0].target.unwrap().gate, Some(dead));
}

#[test]
fn an_output_that_drives_nothing_is_reported_when_the_part_is_used() {
    let mut c = CircuitDocument::new("top");
    let a = node(&mut c, GateKind::Input { w: 4 }, "A");
    let b = node(&mut c, GateKind::Input { w: 4 }, "B");
    let add = node(&mut c, GateKind::Add { w: 4 }, "");
    let y = node(&mut c, GateKind::Output { w: 4 }, "Y");
    wire(&mut c, a, 0, add, 0);
    wire(&mut c, b, 0, add, 1);
    // The carry in is not connected either: it is reported on its own.
    wire(&mut c, add, 0, y, 0);
    let report = analyze(&ws(c), &[]);
    assert!(
        kinds(&report).contains(&Kind::UnusedOutput),
        "{:?}",
        report.items
    );
    let unused: Vec<_> = report
        .items
        .iter()
        .filter(|d| d.kind == Kind::UnusedOutput)
        .collect();
    assert_eq!(unused.len(), 1);
    assert!(unused[0].message.contains("ADD"), "{}", unused[0].message);
    assert_eq!(unused[0].target.unwrap().gate, Some(add));
}

#[test]
fn a_constant_into_a_logic_gate_is_reported_on_its_wire() {
    let mut c = CircuitDocument::new("top");
    let a = node(&mut c, GateKind::Input { w: 1 }, "A");
    let k = node(&mut c, GateKind::Const { w: 1, value: 1 }, "");
    let and = node(&mut c, GateKind::And { w: 1 }, "");
    let y = node(&mut c, GateKind::Output { w: 1 }, "Y");
    wire(&mut c, a, 0, and, 0);
    let w = wire(&mut c, k, 0, and, 1);
    wire(&mut c, and, 0, y, 0);
    let report = analyze(&ws(c), &[]);
    assert_eq!(kinds(&report), [Kind::ConstantInput]);
    let target = report.items[0].target.unwrap();
    assert_eq!((target.gate, target.wire), (Some(and), Some(w)));
    assert!(report.items[0].message.contains("constant 1"));
}

#[test]
fn unused_ports_are_reported_in_the_circuit_that_has_them() {
    // A chip with an input it ignores and an output nothing drives.
    let mut def = CircuitDocument::new("chip");
    let i = node(&mut def, GateKind::Input { w: 1 }, "unused_in");
    let j = node(&mut def, GateKind::Input { w: 1 }, "j");
    let o = node(&mut def, GateKind::Output { w: 1 }, "o");
    let open = node(&mut def, GateKind::Output { w: 1 }, "open");
    wire(&mut def, j, 0, o, 0);
    let def_id = def.id;
    let mut root = CircuitDocument::new("top");
    let a = node(&mut root, GateKind::Input { w: 1 }, "A");
    let b = node(&mut root, GateKind::Input { w: 1 }, "B");
    let chip = node(&mut root, GateKind::SubCircuit { definition: def_id }, "");
    let y = node(&mut root, GateKind::Output { w: 1 }, "Y");
    // Pins are in label order: inputs j, unused_in; outputs o, open.
    wire(&mut root, a, 0, chip, 0);
    wire(&mut root, b, 0, chip, 1);
    wire(&mut root, chip, 0, y, 0);
    let mut w = ws(root);
    w.define(def);
    let report = analyze(&w, &[]);
    let ports: Vec<_> = report
        .items
        .iter()
        .filter(|d| d.kind == Kind::UnusedPort)
        .collect();
    assert_eq!(ports.len(), 2, "{:?}", report.items);
    let targets: HashSet<_> = ports.iter().map(|d| d.target.unwrap()).collect();
    assert!(targets.contains(&Target {
        circuit: def_id,
        gate: Some(i),
        wire: None
    }));
    assert!(targets.contains(&Target {
        circuit: def_id,
        gate: Some(open),
        wire: None
    }));
    assert!(
        ports[0].message.starts_with("In chip chip:"),
        "{}",
        ports[0].message
    );
    // The chip's unused output is also an output that drives nothing.
    assert_eq!(report.of_kind(Kind::UnusedOutput), 1);
}

#[test]
fn a_speaker_or_screen_with_nothing_driving_it_is_reported_once() {
    let mut c = CircuitDocument::new("top");
    let s = node(&mut c, speaker(), "beeper");
    let screen = node(
        &mut c,
        GateKind::Screen {
            mode: ScreenMode::Scanline,
            width: 16,
            height: 16,
            palette: ScreenPalette::Gray,
            scale: 2,
            visible: None,
        },
        "",
    );
    let report = analyze(&ws(c), &[]);
    let sinks: Vec<_> = report
        .items
        .iter()
        .filter(|d| d.kind == Kind::UndrivenSink)
        .collect();
    assert_eq!(sinks.len(), 2, "{:?}", report.items);
    assert_eq!(
        report.of_kind(Kind::UnconnectedInput),
        0,
        "its pins are not listed again"
    );
    let gates: HashSet<_> = sinks.iter().map(|d| d.target.unwrap().gate).collect();
    assert_eq!(gates, HashSet::from([Some(s), Some(screen)]));
}

#[test]
fn a_chip_with_a_speaker_inside_is_not_a_part_with_no_effect() {
    let mut def = CircuitDocument::new("beeper");
    let i = node(&mut def, GateKind::Input { w: 1 }, "i");
    let s = node(&mut def, speaker(), "");
    wire(&mut def, i, 0, s, 0);
    let def_id = def.id;
    let mut root = CircuitDocument::new("top");
    let a = node(&mut root, GateKind::Input { w: 1 }, "A");
    let chip = node(&mut root, GateKind::SubCircuit { definition: def_id }, "");
    wire(&mut root, a, 0, chip, 0);
    let mut w = ws(root);
    w.define(def);
    let report = analyze(&w, &[]);
    assert!(report.is_empty(), "{:?}", report.items);
}

#[test]
fn two_wires_into_one_pin_are_an_error_at_the_last_wire() {
    let (mut c, a, n, _) = inverter();
    let b = node(&mut c, GateKind::Input { w: 1 }, "B");
    let second = wire(&mut c, b, 0, n, 0);
    let report = analyze(&ws(c), &[]);
    let multi: Vec<_> = report
        .items
        .iter()
        .filter(|d| d.kind == Kind::MultipleDrivers)
        .collect();
    assert_eq!(multi.len(), 1, "{:?}", report.items);
    let t = multi[0].target.unwrap();
    assert_eq!((t.gate, t.wire), (Some(n), Some(second)));
    assert_eq!(report.errors(), 1);
    assert!(
        report.items[0].severity() == Severity::Error,
        "errors come first"
    );
    let _ = a;
}

#[test]
fn a_wire_between_widths_that_differ_is_an_error() {
    let mut c = CircuitDocument::new("top");
    let a = node(&mut c, GateKind::Input { w: 8 }, "A");
    let n = node(&mut c, GateKind::Not { w: 1 }, "");
    let y = node(&mut c, GateKind::Output { w: 1 }, "Y");
    let bad = wire(&mut c, a, 0, n, 0);
    wire(&mut c, n, 0, y, 0);
    let report = analyze(&ws(c), &[]);
    assert_eq!(kinds(&report), [Kind::WidthMismatch]);
    let d = &report.items[0];
    assert!(
        d.message.contains("8 bits") && d.message.contains("1-bit"),
        "{}",
        d.message
    );
    assert_eq!(d.target.unwrap().wire, Some(bad));
}

#[test]
fn a_very_long_path_is_reported_at_its_last_gate() {
    let mut c = CircuitDocument::new("top");
    let a = node(&mut c, GateKind::Input { w: 1 }, "A");
    let y = node(&mut c, GateKind::Output { w: 1 }, "Y");
    let mut from = a;
    let mut last = a;
    for _ in 0..(LONG_PATH_LEVELS + 6) {
        let n = node(&mut c, GateKind::Not { w: 1 }, "");
        wire(&mut c, from, 0, n, 0);
        from = n;
        last = n;
    }
    wire(&mut c, from, 0, y, 0);
    let id = c.id;
    let report = analyze(&ws(c), &[]);
    assert_eq!(kinds(&report), [Kind::LongPath], "{:?}", report.items);
    assert_eq!(
        report.items[0].target,
        Some(Target {
            circuit: id,
            gate: Some(last),
            wire: None
        })
    );
    // A short one is not.
    let (c, ..) = inverter();
    assert!(analyze(&ws(c), &[]).is_empty());
}

#[test]
fn a_build_loop_points_into_the_chip_its_path_leads_to() {
    let mut def = CircuitDocument::new("chip");
    let inside = node(&mut def, GateKind::Not { w: 1 }, "");
    let def_id = def.id;
    let mut root = CircuitDocument::new("top");
    let chip = node(&mut root, GateKind::SubCircuit { definition: def_id }, "");
    let root_id = root.id;
    let mut w = ws(root);
    w.define(def);
    let issues = [
        BuildIssue {
            is_loop: true,
            message: "Combinational loop".into(),
            circuit: None,
            nodes: vec![LoopNode {
                path: vec![chip],
                gate: inside,
            }],
        },
        BuildIssue {
            is_loop: false,
            message: "Invalid circuit".into(),
            circuit: None,
            nodes: vec![LoopNode {
                path: Vec::new(),
                gate: chip,
            }],
        },
    ];
    let report = analyze(&w, &issues);
    let found: Vec<_> = report
        .items
        .iter()
        .filter(|d| matches!(d.kind, Kind::Loop | Kind::Invalid))
        .collect();
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].kind, Kind::Loop);
    assert_eq!(
        found[0].target,
        Some(Target {
            circuit: def_id,
            gate: Some(inside),
            wire: None
        })
    );
    // The invalid design is in the root circuit when it says no other.
    assert_eq!(found[1].target.unwrap().circuit, root_id);
    assert_eq!(report.errors(), 2);
}

#[test]
fn errors_are_listed_before_warnings_and_in_kind_order() {
    let (mut c, _, n, _) = inverter();
    let b = node(&mut c, GateKind::Input { w: 1 }, "B");
    wire(&mut c, b, 0, n, 0);
    node(&mut c, GateKind::Const { w: 1, value: 0 }, "");
    let report = analyze(&ws(c), &[]);
    let order = kinds(&report);
    let mut sorted = order.clone();
    sorted.sort();
    assert_eq!(order, sorted);
    assert_eq!(order[0], Kind::MultipleDrivers);
    assert!(order.contains(&Kind::NoEffect));
}

#[test]
fn every_kind_has_a_title_and_a_severity() {
    for kind in Kind::ALL {
        assert!(!kind.title().is_empty());
    }
    assert_eq!(
        Kind::ALL
            .iter()
            .filter(|k| k.severity() == Severity::Error)
            .count(),
        4
    );
}

/// `cargo test -p gate_quest --lib analysis_cost -- --ignored --nocapture`:
/// what the analysis costs on the big committed workspaces.
#[test]
#[ignore = "a measurement"]
fn analysis_cost() {
    use crate::editor::workspace::parse_workspace_text;
    for (name, text) in [
        ("nes", include_str!("../../../nes/workspace/manifest.json")),
        ("gb", include_str!("../../../gb/workspace/manifest.json")),
        (
            "riscv",
            include_str!("../../../riscv/workspace/manifest.json"),
        ),
        (
            "riscv-os",
            include_str!("../../../riscv-os/workspace/manifest.json"),
        ),
    ] {
        let ws = parse_workspace_text(name, text).unwrap();
        let start = std::time::Instant::now();
        let report = analyze(&ws, &[]);
        let ms = start.elapsed().as_secs_f64() * 1e3;
        let parts: usize = ws.root.nodes.len()
            + ws.definitions
                .values()
                .map(|d| d.nodes.len())
                .sum::<usize>();
        eprintln!(
            "{name}: {parts} parts in {} circuits: {ms:.1} ms, {} errors, {} warnings",
            ws.definitions.len() + 1,
            report.errors(),
            report.warnings()
        );
        for kind in Kind::ALL {
            if report.of_kind(kind) > 0 {
                eprintln!("    {:?}: {}", kind, report.of_kind(kind));
            }
        }
        for d in report.items.iter().filter(|d| d.kind == Kind::NoEffect) {
            eprintln!("      no effect: {}", d.message);
        }
    }
}

fn terminal() -> GateKind {
    GateKind::Terminal {
        cols: 80,
        rows: 24,
        scale: 1,
    }
}

#[test]
fn a_terminal_is_an_effect_so_what_feeds_it_is_not_dead() {
    // Root: the terminal is the only sink.
    let mut c = CircuitDocument::new("top");
    let a = node(&mut c, GateKind::Input { w: 8 }, "A");
    let n = node(&mut c, GateKind::Not { w: 8 }, "");
    let t = node(&mut c, terminal(), "tty");
    wire(&mut c, a, 0, n, 0);
    wire(&mut c, n, 0, t, 0);
    let report = analyze(&ws(c), &[]);
    assert_eq!(report.of_kind(Kind::NoEffect), 0, "{:?}", report.items);

    // The terminal inside a chip, which has no output: an instance of it
    // still matters.
    let mut def = CircuitDocument::new("console");
    let i = node(&mut def, GateKind::Input { w: 8 }, "i");
    let inner = node(&mut def, GateKind::Not { w: 8 }, "");
    let t = node(&mut def, terminal(), "");
    wire(&mut def, i, 0, inner, 0);
    wire(&mut def, inner, 0, t, 0);
    let def_id = def.id;
    let mut root = CircuitDocument::new("top");
    let a = node(&mut root, GateKind::Input { w: 8 }, "A");
    let chip = node(&mut root, GateKind::SubCircuit { definition: def_id }, "");
    wire(&mut root, a, 0, chip, 0);
    let mut w = ws(root);
    w.define(def);
    let report = analyze(&w, &[]);
    assert_eq!(report.of_kind(Kind::NoEffect), 0, "{:?}", report.items);
}

#[test]
fn memories_and_watched_parts_are_observed_so_what_feeds_them_is_not_dead() {
    use crate::sim::waves::WatchedSignal;
    // A RAM nothing reads still holds contents the inspector shows.
    let mut c = CircuitDocument::new("top");
    let a = node(&mut c, GateKind::Input { w: 4 }, "A");
    let n = node(&mut c, GateKind::Not { w: 4 }, "");
    let ram = node(&mut c, GateKind::Ram { addr_bits: 4, w: 4 }, "ram");
    wire(&mut c, a, 0, n, 0);
    wire(&mut c, n, 0, ram, 0);
    let report = analyze(&ws(c), &[]);
    assert_eq!(report.of_kind(Kind::NoEffect), 0, "{:?}", report.items);

    // A watched gate is observed, and so is the chip on the way to it.
    let mut def = CircuitDocument::new("chip");
    let i = node(&mut def, GateKind::Input { w: 1 }, "i");
    let inner = node(&mut def, GateKind::Not { w: 1 }, "probe");
    wire(&mut def, i, 0, inner, 0);
    let def_id = def.id;
    let mut root = CircuitDocument::new("top");
    let a = node(&mut root, GateKind::Input { w: 1 }, "A");
    let chip = node(&mut root, GateKind::SubCircuit { definition: def_id }, "");
    wire(&mut root, a, 0, chip, 0);
    let mut w = ws(root);
    w.define(def.clone());
    let before = analyze(&w, &[]);
    assert!(before.of_kind(Kind::NoEffect) >= 1, "{:?}", before.items);
    w.watches.push(WatchedSignal {
        path: vec![chip],
        gate: inner,
        pin: 0,
        port: None,
        input: false,
        label: "probe".into(),
        width: 1,
    });
    let after = analyze(&w, &[]);
    assert_eq!(after.of_kind(Kind::NoEffect), 0, "{:?}", after.items);
}

/// The committed workspaces' real logic is not reported as having no
/// effect: a part is only reported where it really drives nothing (the
/// NES console has one NOT gate with its output left open), never
/// because a sink kind was not known to the analysis.
#[test]
fn the_shipped_workspaces_have_no_part_that_reaches_nothing() {
    use crate::editor::workspace::parse_workspace_text;
    for (name, text) in [
        ("nes", include_str!("../../../nes/workspace/manifest.json")),
        ("gb", include_str!("../../../gb/workspace/manifest.json")),
        (
            "riscv",
            include_str!("../../../riscv/workspace/manifest.json"),
        ),
        (
            "riscv-os",
            include_str!("../../../riscv-os/workspace/manifest.json"),
        ),
    ] {
        let ws = parse_workspace_text(name, text).unwrap();
        let report = analyze(&ws, &[]);
        let dead: Vec<&str> = report
            .items
            .iter()
            .filter(|d| d.kind == Kind::NoEffect)
            .map(|d| d.message.as_str())
            .collect();
        assert!(
            dead.iter().all(|m| m.contains("its output drives nothing")),
            "{name}: a cone reported dead: {dead:?}"
        );
        assert!(dead.len() <= 2, "{name}: {dead:?}");
        assert_eq!(report.errors(), 0, "{name}: {:?}", report.items);
    }
}

/// A readout inside a chip is not simulated there (`sim::netlist`): it
/// makes nothing live, in the chip or for the instance.
#[test]
fn a_readout_inside_a_chip_is_not_an_effect() {
    let mut def = CircuitDocument::new("meter");
    let i = node(&mut def, GateKind::Input { w: 1 }, "i");
    let inner = node(&mut def, GateKind::Not { w: 1 }, "");
    let shown = node(&mut def, GateKind::Display { w: 1 }, "");
    wire(&mut def, i, 0, inner, 0);
    wire(&mut def, inner, 0, shown, 0);
    let def_id = def.id;
    let mut root = CircuitDocument::new("top");
    let a = node(&mut root, GateKind::Input { w: 1 }, "A");
    let n = node(&mut root, GateKind::Not { w: 1 }, "feeder");
    let chip = node(&mut root, GateKind::SubCircuit { definition: def_id }, "");
    wire(&mut root, a, 0, n, 0);
    wire(&mut root, n, 0, chip, 0);
    let root_id = root.id;
    let mut w = ws(root);
    w.define(def);
    let report = analyze(&w, &[]);
    let dead: Vec<Target> = report
        .items
        .iter()
        .filter(|d| d.kind == Kind::NoEffect)
        .filter_map(|d| d.target)
        .collect();
    // The feeder and the chip in the root, the NOT inside the chip.
    for (circuit, gate) in [(root_id, n), (root_id, chip), (def_id, inner)] {
        assert!(
            dead.iter()
                .any(|t| t.circuit == circuit && t.gate == Some(gate)),
            "{gate} in {circuit} is not reported: {:?}",
            report.items
        );
    }
    // The readout itself is not listed.
    assert!(dead.iter().all(|t| t.gate != Some(shown)));

    // In the root the same readout is an effect.
    let mut c = CircuitDocument::new("top");
    let a = node(&mut c, GateKind::Input { w: 1 }, "A");
    let n = node(&mut c, GateKind::Not { w: 1 }, "");
    let d = node(&mut c, GateKind::Display { w: 1 }, "");
    wire(&mut c, a, 0, n, 0);
    wire(&mut c, n, 0, d, 0);
    assert_eq!(analyze(&ws(c), &[]).of_kind(Kind::NoEffect), 0);
}

/// A definition's own unused outputs (a carry nobody reads, a latch's Qn)
/// are normal, so a chip's inside is not listed for the circuit that uses
/// it; the same part in the open circuit still is (GATE-311).
#[test]
fn unused_outputs_inside_a_chip_are_not_listed_but_those_in_the_open_circuit_are() {
    let adder = |c: &mut CircuitDocument| node(c, GateKind::Add { w: 4 }, "sum");
    let mut def = CircuitDocument::new("chip");
    let i = node(&mut def, GateKind::Input { w: 4 }, "i");
    let o = node(&mut def, GateKind::Output { w: 4 }, "o");
    let a = adder(&mut def);
    wire(&mut def, i, 0, a, 0);
    wire(&mut def, i, 0, a, 1);
    wire(&mut def, a, 0, o, 0);
    let def_id = def.id;
    let mut root = CircuitDocument::new("top");
    let x = node(&mut root, GateKind::Input { w: 4 }, "X");
    let chip = node(&mut root, GateKind::SubCircuit { definition: def_id }, "");
    let y = node(&mut root, GateKind::Output { w: 4 }, "Y");
    wire(&mut root, x, 0, chip, 0);
    wire(&mut root, chip, 0, y, 0);
    let mut w = ws(root);
    w.define(def);
    let report = analyze(&w, &[]);
    assert_eq!(report.of_kind(Kind::UnusedOutput), 0, "{:?}", report.items);

    // The same adder in the open circuit: its cout is reported.
    let mut root = CircuitDocument::new("top");
    let x = node(&mut root, GateKind::Input { w: 4 }, "X");
    let a = adder(&mut root);
    let y = node(&mut root, GateKind::Output { w: 4 }, "Y");
    wire(&mut root, x, 0, a, 0);
    wire(&mut root, x, 0, a, 1);
    wire(&mut root, a, 0, y, 0);
    let report = analyze(&ws(root), &[]);
    assert_eq!(report.of_kind(Kind::UnusedOutput), 1, "{:?}", report.items);
}

/// A built-in demo is read-only, so a warning in it is noise the player
/// cannot act on: every demo and gallery item opens with none (GATE-311).
#[test]
fn every_built_in_demo_opens_without_errors_or_warnings() {
    let catalog = crate::sim::demos::catalog().unwrap();
    for d in catalog.demos.iter().chain(catalog.gallery.iter()) {
        let shown = analyze_for(&d.workspace, &[], true);
        assert_eq!(shown.errors(), 0, "{}: {:?}", d.id, shown.items);
        assert_eq!(shown.warnings(), 0, "{}: {:?}", d.id, shown.items);
    }
    // An editable copy is still checked in full.
    let counter = catalog.demos.iter().find(|d| d.id == "counter").unwrap();
    assert!(analyze_for(&counter.workspace, &[], false).warnings() > 0);
}
