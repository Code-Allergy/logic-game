//! Tests of `make_chip`, `copy_of` and `expand`.

use serde_json::{Value, json};

use super::{adder8, edit, empty, refused};
use crate::mcp::{chips, testing, view};
use crate::sim::{CircuitDocument, CircuitLibrary, GateKind, WorkspaceDocument};

/// One part of `kind` between ports named after its pins, as chip `name`.
fn wrapper(name: &str, entry: Value) -> Value {
    let kind: GateKind = serde_json::from_value(entry.clone()).expect("a kind");
    let library = CircuitLibrary::default();
    let (ins, outs) = library.pins(&kind).unwrap();
    let (in_names, out_names) = library.pin_names(&kind);
    let mut add = vec![];
    let mut wire = vec![];
    let mut part = entry.as_object().unwrap().clone();
    part.insert("name".into(), "part".into());
    add.push(Value::Object(part));
    for (w, n) in ins.iter().zip(&in_names) {
        add.push(json!({"name": format!("i_{n}"), "type": "Input", "w": w}));
        wire.push(json!([format!("i_{n}"), format!("part.{n}")]));
    }
    for (w, n) in outs.iter().zip(&out_names) {
        add.push(json!({"name": format!("o_{n}"), "type": "Output", "w": w}));
        wire.push(json!([format!("part.{n}"), format!("o_{n}")]));
    }
    json!({"circuit": name, "ops": [{"add": add}, {"wire": wire}]})
}

#[test]
fn every_word_level_kind_expands_to_gates_that_do_the_same() {
    let kinds = [
        json!({"type": "Not", "w": 5}),
        json!({"type": "And", "w": 5}),
        json!({"type": "Or", "w": 5}),
        json!({"type": "Xor", "w": 5}),
        json!({"type": "Nand", "w": 5}),
        json!({"type": "Nor", "w": 5}),
        json!({"type": "Xnor", "w": 5}),
        json!({"type": "Mux", "w": 5}),
        json!({"type": "Switch", "w": 5}),
        json!({"type": "Add", "w": 6}),
        json!({"type": "Add", "w": 1}),
        json!({"type": "Eq", "w": 5}),
        json!({"type": "LtU", "w": 5}),
        json!({"type": "ReduceOr", "w": 5}),
        json!({"type": "ReduceAnd", "w": 5}),
        json!({"type": "ReduceXor", "w": 5}),
        json!({"type": "Delay", "w": 4}),
        json!({"type": "Register", "w": 4}),
        json!({"type": "DLatch", "w": 4}),
        // Wide parts, built from chunks, and the edge cases of the
        // chunking: 1-bit rests, a rest of several bits, one bit.
        json!({"type": "Add", "w": 64}),
        json!({"type": "Add", "w": 9}),
        json!({"type": "Add", "w": 20}),
        json!({"type": "Register", "w": 32}),
        json!({"type": "Not", "w": 17}),
        json!({"type": "Mux", "w": 16}),
        json!({"type": "Mux", "w": 9}),
        json!({"type": "Switch", "w": 12}),
        json!({"type": "LtU", "w": 16}),
        json!({"type": "LtU", "w": 9}),
        json!({"type": "LtU", "w": 13}),
        json!({"type": "LtU", "w": 1}),
        json!({"type": "Eq", "w": 16}),
        json!({"type": "Eq", "w": 9}),
        json!({"type": "Eq", "w": 1}),
        json!({"type": "ReduceXor", "w": 16}),
        json!({"type": "ReduceOr", "w": 9}),
        json!({"type": "ReduceAnd", "w": 64}),
        json!({"type": "ReduceXor", "w": 2}),
    ];
    let mut edits = Vec::new();
    for (i, kind) in kinds.iter().enumerate() {
        edits.push(wrapper(&format!("word{i}"), kind.clone()));
        edits.push(json!({"circuit": format!("gates{i}"), "ops": [
            {"copy_of": format!("word{i}")},
            {"expand": ["part"]},
            {"tests": [{"name": "same", "equivalent": {"to": format!("word{i}"), "samples": 400, "seed": i}}]}
        ]}));
    }
    let (ws, report) = edit(&empty(), json!({"edits": edits}));
    assert!(report.build.is_ok(), "{report}");
    let suite = testing::run_suite(&ws, None, None).unwrap();
    assert_eq!(suite.failed(), 0, "{}", suite.text());
    assert_eq!(suite.results.len(), kinds.len());

    // The gate chips hold 1-bit gates, wiring and chips only.
    for def in ws.definitions.values() {
        if !def.name.starts_with("word") && !def.name.starts_with("gates") {
            check_generated(&ws, def);
        }
    }

    let chip = |name: &str| {
        ws.definitions
            .values()
            .find(|d| d.name == name)
            .unwrap_or_else(|| panic!("no chip {name}"))
    };
    let text = view::outline(&ws, chip("Add_6_gates"), None, 200);
    assert!(
        text.contains("ports: in a[6] b[6] cin | out cout sum[6]"),
        "{text}"
    );
    // Six full adder cells, carries chained.
    assert!(
        text.starts_with("circuit \"Add_6_gates\" (chip): 11 parts"),
        "{text}"
    );
    assert!(text.contains("chips: full_adder_cell x6"), "{text}");
    assert!(
        text.contains("fa[1]  full_adder_cell  a<-a:1  b<-b:1  cin<-fa[0].cout"),
        "{text}"
    );
    let cell = view::outline(&ws, chip("full_adder_cell"), None, 200);
    assert!(
        cell.starts_with("circuit \"full_adder_cell\" (chip): 10 parts, 12 wires"),
        "{cell}"
    );
    // A 64-bit adder is eight 8-bit ones.
    let wide = view::outline(&ws, chip("Add_64_gates"), None, 200);
    assert!(wide.contains("chips: Add_8_gates x8"), "{wide}");
    assert!(
        wide.contains("byte[7]  Add_8_gates  a<-a:56..64  b<-b:56..64  cin<-byte[6].cout"),
        "{wide}"
    );
}

/// Every part of a generated chip is a port, a 1-bit gate or constant,
/// wiring or a chip; every part but the generated adapters has a label;
/// and the circuit is small enough to read.
fn check_generated(ws: &WorkspaceDocument, def: &CircuitDocument) {
    let mut parts = 0;
    for n in &def.nodes {
        let adapter = matches!(n.kind, GateKind::Split { .. } | GateKind::Merge { .. });
        let allowed = n.kind.is_port()
            || adapter
            || matches!(n.kind, GateKind::SubCircuit { .. })
            || (n.kind.width() == Some(1) && !chips::expandable(&n.kind));
        assert!(allowed, "{}: {:?}", def.name, n.kind);
        if !(adapter && n.label.is_none()) {
            parts += 1;
            assert!(n.label.is_some(), "{}: {:?} has no label", def.name, n.kind);
        }
    }
    assert!(
        parts <= MAX_GENERATED_PARTS,
        "{} has {parts} parts:\n{}",
        def.name,
        view::outline(ws, def, None, 200)
    );
}

/// The most parts (not counting generated adapters) a generated circuit
/// may have.
const MAX_GENERATED_PARTS: usize = 70;

#[test]
fn every_gate_chip_is_small_and_made_of_one_bit_gates() {
    let widths = [2u8, 3, 7, 8, 9, 15, 16, 17, 31, 33, 57, 63, 64];
    let types = [
        "Not",
        "And",
        "Or",
        "Xor",
        "Nand",
        "Nor",
        "Xnor",
        "Mux",
        "Switch",
        "Delay",
        "Register",
        "DLatch",
        "Add",
        "Eq",
        "LtU",
        "ReduceOr",
        "ReduceAnd",
        "ReduceXor",
    ];
    let mut add = Vec::new();
    for ty in types {
        for w in widths {
            add.push(json!({"name": format!("{ty}_{w}"), "type": ty, "w": w}));
        }
    }
    let (ws, report) = edit(&empty(), json!({"ops": [{"add": add}, {"expand": true}]}));
    assert_eq!(
        report.circuits[0].expanded,
        types.len() * widths.len(),
        "{report}"
    );
    assert!(report.build.is_ok(), "{report}");
    for def in ws.definitions.values() {
        check_generated(&ws, def);
    }
    // The same request gives the same workspace.
    let (again, _) = edit(&empty(), json!({"ops": [{"add": add}, {"expand": true}]}));
    assert_eq!(again, ws);
}

#[test]
fn expand_names_its_chip_once_and_refuses_what_has_no_gates() {
    let (ws, report) = edit(
        &empty(),
        json!({"ops": [
            {"add": [{"name": "x", "type": "Add", "w": 8, "count": 3}, {"name": "n", "type": "Not"},
                     {"name": "r", "type": "Rom", "addr_bits": 2, "w": 4}]},
            {"expand": true}
        ]}),
    );
    // The three adders share one chip, of a cell; the 1-bit Not and the
    // Rom stay.
    assert_eq!(report.circuits[0].expanded, 3, "{report}");
    assert!(
        report
            .to_string()
            .contains("(3 expanded to gates, 2 chips made)"),
        "{report}"
    );
    assert_eq!(ws.definitions.len(), 2);
    assert_eq!(
        chips::gate_chip_name(&GateKind::Add { w: 8 }),
        "Add_8_gates"
    );
    let e = refused(&ws, json!({"ops": [{"expand": ["r"]}]}));
    assert!(e.contains("has no gate-level form"), "{e}");
    // Expanding again finds nothing left to expand.
    let (_, report) = edit(&ws, json!({"ops": [{"expand": true}]}));
    assert_eq!(report.circuits[0].expanded, 0);
}

#[test]
fn make_chip_moves_parts_into_a_chip_wired_the_same_way() {
    let ws = adder8();
    let (ws, _) = edit(
        &ws,
        json!({"ops": [{"tests": [
            {"name": "adds", "formula": {"expect": {"Sum": "A + B + Cin", "Cout": "(A + B + Cin) >> 8"},
                                         "samples": 300}}]}]}),
    );
    let request = json!({"ops": [{"make_chip": {"parts": ["fa[0..4]"], "name": "low4"}}]});
    let (chipped, report) = edit(&ws, request.clone());
    let c = &report.circuits[0];
    assert_eq!((c.parts_removed, c.parts_added), (4, 1), "{report}");
    assert!(report.build.is_ok(), "{report}");
    // It still adds, and the same request gives the same workspace.
    assert_eq!(
        testing::run_suite(&chipped, Some("main"), None)
            .unwrap()
            .failed(),
        0
    );
    assert_eq!(edit(&ws, request).0, chipped);

    let chip = chipped
        .definitions
        .values()
        .find(|d| d.name == "low4")
        .unwrap();
    let text = view::outline(&chipped, chip, None, 200);
    assert!(text.contains("chips: full_adder x4"), "{text}");
    // Ports are names, so they can be wired by name later.
    let (ins, outs) = chip.interface();
    for port in ins.iter().chain(&outs) {
        let label = port.label.as_deref().unwrap();
        assert!(crate::sim::source::valid_name(label), "{label}");
    }
    let root = view::outline(&chipped, &chipped.root, None, 200);
    assert!(root.contains("low4  low4  "), "{root}");
    assert!(
        root.contains("fa[4]  full_adder  A<-A:4  B<-B:4  Cin<-low4."),
        "{root}"
    );

    // The elements left keep their names; the ones that moved are gone.
    let (_, report) = edit(
        &chipped,
        json!({"ops": [{"unwire": ["fa[5].Cin"]}, {"wire": [["fa[4].Cout", "fa[5].Cin"]]}]}),
    );
    assert!(report.build.is_ok(), "{report}");
    let e = refused(&chipped, json!({"ops": [{"remove": ["fa[2]"]}]}));
    assert!(e.contains("\"fa[2]\" is not there any more"), "{e}");
    let e = refused(&chipped, json!({"ops": [{"unwire": ["fa.Cin"]}]}));
    assert!(
        e.contains("\"fa[0]\" is not there any more; name the elements that are"),
        "{e}"
    );
    let (rest, report) = edit(&chipped, json!({"ops": [{"remove": ["fa"]}]}));
    assert_eq!(report.circuits[0].parts_removed, 4, "{report}");
    assert!(!view::outline(&rest, &rest.root, None, 200).contains("full_adder  "));

    // The chip is a part like any other from here on.
    let (again, _) = edit(
        &chipped,
        json!({"ops": [{"add": [{"name": "spare", "use": "low4"}]}]}),
    );
    assert_eq!(view::status(&again).matches("chip low4").count(), 1);

    for (bad, said) in [
        (
            json!({"parts": ["A"], "name": "x"}),
            "Select at least one part",
        ),
        (
            json!({"parts": ["fa[0]"], "name": "full_adder"}),
            "a chip named \"full_adder\" exists already",
        ),
        (
            json!({"parts": ["fa[0]"], "name": "two words"}),
            "a chip's name is letters, digits and '_'",
        ),
        (
            json!({"parts": ["fa[0]"], "name": "Sum"}),
            "a part is already labelled \"Sum\"",
        ),
        (
            json!({"parts": ["nobody"], "name": "x"}),
            "no node \"nobody\"",
        ),
        (json!({"name": "x"}), "takes {\"parts\""),
    ] {
        let e = refused(&ws, json!({"ops": [{"make_chip": bad.clone()}]}));
        assert!(e.contains(said), "{bad}: {e}");
    }
}

#[test]
fn copy_of_starts_a_chip_from_another() {
    let ws = adder8();
    let (ws, report) = edit(
        &ws,
        json!({"circuit": "fa_variant", "ops": [
            {"copy_of": "full_adder"},
            {"remove": ["carry"]}, {"add": [{"name": "carry", "type": "Xor"}]},
            {"wire": [["h1.Carry", "carry.a"], ["h2.Carry", "carry.b"], ["carry", "Cout"]]}
        ]}),
    );
    assert!(report.circuits[0].created, "{report}");
    let original = ws
        .definitions
        .values()
        .find(|d| d.name == "full_adder")
        .unwrap();
    let copy = ws
        .definitions
        .values()
        .find(|d| d.name == "fa_variant")
        .unwrap();
    assert_eq!(original.nodes.len(), copy.nodes.len());
    assert!(copy.nodes.iter().any(|n| n.kind == GateKind::Xor { w: 1 }));
    assert!(
        !original
            .nodes
            .iter()
            .any(|n| n.kind == GateKind::Xor { w: 1 })
    );

    let e = refused(
        &ws,
        json!({"circuit": "full_adder", "ops": [{"copy_of": "half_adder"}]}),
    );
    assert!(
        e.contains("copy_of starts a new chip; \"full_adder\" exists already"),
        "{e}"
    );
    let e = refused(
        &ws,
        json!({"circuit": "n", "ops": [{"copy_of": "nothing"}]}),
    );
    assert!(e.contains("no circuit \"nothing\""), "{e}");
    let e = refused(
        &ws,
        json!({"circuit": "n", "ops": [{"layout": true}, {"copy_of": "half_adder"}]}),
    );
    assert!(e.contains("ops[1]: copy_of: must be the first op"), "{e}");
    // An op after copy_of is numbered as it was written.
    let e = refused(
        &ws,
        json!({"circuit": "n", "ops": [{"copy_of": "half_adder"}, {"remove": ["zz"]}]}),
    );
    assert!(e.contains("ops[1]: remove"), "{e}");
}

#[test]
fn a_chip_whose_ports_change_keeps_its_placements_wired_by_port() {
    let ws = adder8();
    let (ws, _) = edit(
        &ws,
        json!({"ops": [{"tests": [
            {"name": "adds", "formula": {"expect": {"Sum": "A + B + Cin", "Cout": "(A + B + Cin) >> 8"},
                                         "samples": 200}}]}]}),
    );
    // A new port that sorts before the others moves every pin of the
    // half adder; the full adders that use it must not notice.
    let (wider, report) = edit(
        &ws,
        json!({"circuit": "half_adder", "ops": [
            {"add": [{"name": "AA_debug", "type": "Output"}, {"name": "A0_spare", "type": "Input"}]},
            {"wire": [["x", "AA_debug"]]}
        ]}),
    );
    assert!(report.circuits[0].dropped_wires.is_empty(), "{report}");
    assert_eq!(
        testing::run_suite(&wider, Some("main"), None)
            .unwrap()
            .failed(),
        0
    );

    // A port that goes away takes the wires on it, and says so.
    let (narrower, report) = edit(
        &ws,
        json!({"circuit": "half_adder", "ops": [{"remove": ["Carry"]}]}),
    );
    let dropped = &report.circuits[0].dropped_wires;
    assert_eq!(dropped.len(), 2, "{report}");
    assert!(
        dropped[0].contains("in \"full_adder\" (the port of \"half_adder\" is gone"),
        "{report}"
    );
    assert!(
        testing::run_suite(&narrower, Some("main"), None)
            .unwrap()
            .failed()
            > 0
    );
}

fn rtl(file: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples/rtl")
        .join(file)
}

#[test]
fn a_netlist_is_imported_as_a_workspace_or_as_chips() {
    use crate::editor::workspace::WorkspaceStore;
    use crate::mcp::session::Session;

    let dir = super::scratch("import");
    let mut s = Session::new(WorkspaceStore::in_dir(&dir));
    let out = s
        .import_rtl_tool(&rtl("top.json"), None, None, None, false, false)
        .unwrap();
    assert!(
        out.contains("as new workspace \"top\" (not saved yet)"),
        "{out}"
    );
    assert!(out.contains("build: ok"), "{out}");
    // Every part has a name, so its signals can be read.
    let ws = s.workspace().unwrap();
    for doc in std::iter::once(&ws.root).chain(ws.definitions.values().map(|d| &**d)) {
        let unnamed = doc.nodes.iter().filter(|n| n.label.is_none()).count();
        let adapters = doc
            .nodes
            .iter()
            .filter(|n| {
                n.label.is_none()
                    && matches!(n.kind, GateKind::Split { .. } | GateKind::Merge { .. })
            })
            .count();
        assert_eq!(unnamed, adapters, "{}", doc.name);
    }
    s.workspace_tool("save", None, false).unwrap();

    // Into an open workspace the modules are chips, the top one too.
    s.workspace_tool("new", Some("design"), false).unwrap();
    let out = s
        .import_rtl_tool(&rtl("top.json"), None, None, None, false, false)
        .unwrap();
    assert!(
        out.contains("imported") && out.contains("added chip top:"),
        "{out}"
    );
    let chips = s.workspace().unwrap().definitions.len();
    assert!(chips >= 2, "{out}");
    // Again: refused, or replaced in place.
    let e = s
        .import_rtl_tool(&rtl("top.json"), None, None, None, false, false)
        .unwrap_err();
    assert!(
        e.contains("already has chips named") && e.contains("\"replace\": true"),
        "{e}"
    );
    let out = s
        .import_rtl_tool(&rtl("top.json"), None, None, None, true, false)
        .unwrap();
    assert!(out.contains("replaced chip top:"), "{out}");
    assert_eq!(s.workspace().unwrap().definitions.len(), chips);

    let e = s
        .import_rtl_tool(&rtl("nothing.json"), None, None, None, false, false)
        .unwrap_err();
    assert!(e.contains("nothing.json"), "{e}");
    let e = s
        .import_rtl_tool(
            &rtl("top.json"),
            Some("nomodule"),
            None,
            Some("open"),
            false,
            false,
        )
        .unwrap_err();
    assert!(e.contains("nomodule"), "{e}");
    let _ = std::fs::remove_dir_all(dir);
}

/// Verilog to a tested gate-level chip: the loop the server is for. Runs
/// only where Yosys is installed.
#[test]
fn verilog_is_the_reference_a_gate_level_chip_is_tested_against() {
    use crate::editor::workspace::WorkspaceStore;
    use crate::mcp::session::Session;

    if std::process::Command::new("yosys")
        .arg("-V")
        .output()
        .is_err()
    {
        eprintln!("yosys is not installed: skipped");
        return;
    }
    let dir = super::scratch("verilog");
    let file = dir.join("adder.v");
    std::fs::write(
        &file,
        "module add_ref(input [7:0] A, input [7:0] B, input Cin, output [7:0] Sum, output Cout);\n\
         \x20 assign {Cout, Sum} = A + B + Cin;\n\
         endmodule\n\
         module counter(input clk, input en, output reg [3:0] q);\n\
         \x20 always @(posedge clk) if (en) q <= q + 4'd1;\n\
         endmodule\n",
    )
    .unwrap();
    let mut s = Session::new(WorkspaceStore::in_dir(&dir));
    s.workspace_tool("new", Some("adders"), false).unwrap();
    // The gate-level adder of the other tests, as chip `add8`.
    let Value::Object(mut request) = super::adder8_request() else {
        unreachable!()
    };
    let Value::Array(edits) = &mut request["edits"] else {
        unreachable!()
    };
    edits[2]["circuit"] = "add8".into();
    s.edit_tool(request, None, false).unwrap();

    let out = s
        .import_rtl_tool(&file, Some("add_ref"), None, None, false, false)
        .unwrap();
    assert!(out.contains("added chip add_ref:"), "{out}");
    let Value::Object(tests) = json!({"circuit": "add8", "ops": [{"tests": [
        {"name": "same as the Verilog", "equivalent": {"to": "add_ref", "samples": 2000}}]}]})
    else {
        unreachable!()
    };
    s.edit_tool(tests, None, false).unwrap();
    let out = s.test_tool(Some("add8"), None).unwrap();
    assert_eq!(out, "1 of 1 tests passed in 1 circuit(s) (2000 cases)\n");

    // A sequential module, run on its own.
    let out = s
        .import_rtl_tool(&file, Some("counter"), None, None, false, false)
        .unwrap();
    assert!(out.contains("added chip counter:"), "{out}");
    let view = s.view_tool(Some("counter"), None, None, None).unwrap();
    assert!(view.contains("ports: in clk en | out q[4]"), "{view}");

    // A Verilog error comes back as Yosys said it.
    std::fs::write(
        &file,
        "module broken(input a, output b); assign b = ; endmodule\n",
    )
    .unwrap();
    let e = s
        .import_rtl_tool(&file, None, None, None, false, false)
        .unwrap_err();
    assert!(
        e.starts_with("yosys failed:") && e.contains("syntax error"),
        "{e}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_large_circuit_gets_groups_that_make_chips() {
    // Four separate chains of 50 inverters each, off one input.
    let mut add = vec![json!({"name": "In", "type": "Input"})];
    let mut wire = Vec::new();
    for c in ["p", "q", "r", "s"] {
        add.push(json!({"name": c, "type": "Not", "count": 50}));
        add.push(json!({"name": format!("{c}_out"), "type": "Output"}));
        wire.push(json!(["In", format!("{c}[0]")]));
        wire.push(json!([format!("{c}[0..49]"), format!("{c}[1..50]")]));
        wire.push(json!([format!("{c}[49]"), format!("{c}_out")]));
    }
    let (ws, report) = edit(&empty(), json!({"ops": [{"add": add}, {"wire": wire}]}));
    let advice = report.advisories.join("\n");
    assert!(advice.contains("has 205 parts in one circuit"), "{advice}");
    assert!(
        advice.contains(
            "4 groups of parts would make chips, the largest of 50 parts with 2 nets crossing"
        ),
        "{advice}"
    );

    let text = view::groups(&ws, &ws.root);
    assert!(
        text.contains("group 1: 50 parts, 2 nets crossing\n  [\"p[0..50]\"]"),
        "{text}"
    );
    // A group is a make_chip away from being a chip.
    let (chipped, report) = edit(
        &ws,
        json!({"ops": [{"make_chip": {"parts": ["p[0..50]"], "name": "chain_p"}}]}),
    );
    assert_eq!(chipped.root.nodes.len(), 156, "{report}");
    assert_eq!(
        crate::mcp::batch::compress_refs(
            ["a[2]", "x", "a[0]", "a[1]", "a[5]", "b[3]"]
                .map(String::from)
                .to_vec()
        ),
        ["a[0..3]", "a[5]", "b[3]", "x"]
    );
    // A small circuit gets no advice.
    assert!(view::groups(&adder8(), &adder8().root).contains("0 group(s)"));
}

#[test]
fn a_chip_that_is_not_placed_yet_is_built_too() {
    // A loop inside a chip nobody uses is still reported.
    let (_, report) = edit(
        &empty(),
        json!({"circuit": "ring", "ops": [
            {"add": [{"name": "a", "type": "Not"}, {"name": "b", "type": "Not"}]},
            {"wire": [["a", "b"], ["b", "a"]]}
        ]}),
    );
    let errors = report.build.unwrap_err();
    assert!(
        errors[0].starts_with("chip \"ring\": a loop of gates with no state in it: a -> b -> a"),
        "{errors:?}"
    );
}

#[test]
fn a_reimported_hierarchy_keeps_the_wires_of_its_new_ports() {
    // A workspace with chips `child` (one input) and `top`, which uses it.
    let (mut ws, _) = edit(
        &empty(),
        json!({"edits": [
            {"circuit": "child", "ops": [
                {"add": [{"name": "B", "type": "Input"}, {"name": "Y", "type": "Output"}]},
                {"wire": [["B", "Y"]]}]},
            {"circuit": "top", "ops": [
                {"add": [{"name": "In", "type": "Input"}, {"name": "c", "use": "child"},
                         {"name": "Out", "type": "Output"}]},
                {"wire": [["In", "c.B"], ["c.Y", "Out"]]}]}
        ]}),
    );
    // The design again: `child` has a new input before `B`, so `B` is now
    // pin 1, and the new `top` is wired for that.
    let (mut again, _) = edit(
        &empty(),
        json!({"edits": [
            {"circuit": "child", "ops": [
                {"add": [{"name": "A", "type": "Input"}, {"name": "B", "type": "Input"},
                         {"name": "g", "type": "And"}, {"name": "Y", "type": "Output"}]},
                {"wire": [["A", "g.a"], ["B", "g.b"], ["g", "Y"]]}]},
            {"ops": [
                {"add": [{"name": "In", "type": "Input"}, {"name": "In2", "type": "Input"},
                         {"name": "c", "use": "child"}, {"name": "Out", "type": "Output"}]},
                {"wire": [["In2", "c.A"], ["In", "c.B"], ["c.Y", "Out"]]}]}
        ]}),
    );
    again.root.name = "top".into();
    let done = crate::mcp::import::add_as_chips(&mut ws, &again, true).unwrap();
    assert!(!done.iter().any(|l| l.contains("dropped wire")), "{done:?}");
    let top = ws.definitions.values().find(|d| d.name == "top").unwrap();
    assert_eq!(top.wires, again.root.wires);
}

/// A chip named for a part's gate-level form that is not of its shape (a
/// port renamed, resized, missing) is refused, not wired by guess; the
/// one made before, unchanged, is used again.
#[test]
fn a_reused_gate_chip_must_have_the_parts_ports() {
    let root = json!({"ops": [
        {"add": [
            {"name": "x", "type": "Input", "w": 8}, {"name": "y", "type": "Input", "w": 8},
            {"name": "g", "type": "And", "w": 8}, {"name": "q", "type": "Output", "w": 8}
        ]},
        {"wire": [["x", "g.a"], ["y", "g.b"], ["g", "q"]]}
    ]});
    let (ws, _) = edit(&empty(), root);
    let (made, report) = edit(&ws, json!({"ops": [{"expand": true}]}));
    assert_eq!(report.circuits[0].expanded, 1, "{report}");
    let another = json!({"ops": [
        {"add": [{"name": "h", "type": "And", "w": 8}]},
        {"expand": ["h"]}
    ]});
    // Unchanged, it is used again.
    let (again, report) = edit(&made, another.clone());
    assert_eq!(report.circuits[0].expanded, 1, "{report}");
    assert_eq!(again.definitions.len(), made.definitions.len());
    for (change, says) in [
        (
            json!({"set": [{"part": "a", "label": "z"}]}),
            "has not one input \"a\"",
        ),
        (
            json!({"set": [{"part": "a", "w": 4}]}),
            "input \"a\" is 4 bits wide, not 8",
        ),
        (json!({"remove": ["a"]}), "it has 1 inputs, not 2"),
    ] {
        let (bad, _) = edit(
            &made,
            json!({"circuit": "And_8_gates", "ops": [change.clone()]}),
        );
        let e = refused(&bad, another.clone());
        assert!(e.contains(says), "{change}: {e}");
        assert!(e.contains("chip \"And_8_gates\""), "{e}");
    }
}

/// The elements of a chip array share pin names only when their chips
/// name their pins alike: an element changed to a chip with pins as wide
/// but named otherwise ends the array, so `arr[1].B` is refused instead of
/// being wired to the second chip's `C` (the first chip's `B` is pin 1).
#[test]
fn array_elements_with_other_pin_names_are_not_one_array() {
    let chips = json!({"edits": [
        {"circuit": "ab", "ops": [{"add": [
            {"name": "A", "type": "Input"}, {"name": "B", "type": "Input"},
            {"name": "Q", "type": "Output"}
        ]}]},
        {"circuit": "bc", "ops": [{"add": [
            {"name": "B", "type": "Input"}, {"name": "C", "type": "Input"},
            {"name": "Q", "type": "Output"}
        ]}]},
        {"circuit": "ab2", "ops": [{"add": [
            {"name": "A", "type": "Input"}, {"name": "B", "type": "Input"},
            {"name": "Q", "type": "Output"}
        ]}]},
        {"ops": [
            {"add": [{"name": "x", "type": "Input"}, {"name": "arr", "use": "ab", "count": 2}]}
        ]}
    ]});
    let (ws, _) = edit(&empty(), chips);
    // Another chip with the same pin names: still one array.
    let (same, _) = edit(
        &ws,
        json!({"ops": [{"set": [{"part": "arr[1]", "use": "ab2"}]}]}),
    );
    let (wired, _) = edit(&same, json!({"ops": [{"wire": [["x", "arr[1].B"]]}]}));
    assert!(wired.root.wires.iter().any(|w| w.to.pin == 1));
    // Pins named otherwise: no array to name.
    let (other, _) = edit(
        &ws,
        json!({"ops": [{"set": [{"part": "arr[1]", "use": "bc"}]}]}),
    );
    let e = refused(&other, json!({"ops": [{"wire": [["x", "arr[1].B"]]}]}));
    assert!(e.contains("no node \"arr\""), "{e}");
}

/// A label on a range of an array would name every element alike; it is
/// refused, while the whole array and one element are relabelled.
#[test]
fn a_label_for_part_of_an_array_is_refused() {
    let (ws, _) = edit(
        &empty(),
        json!({"ops": [{"add": [{"name": "n", "type": "Not", "count": 4}]}]}),
    );
    let e = refused(
        &ws,
        json!({"ops": [{"set": [{"part": "n[1..3]", "label": "inv"}]}]}),
    );
    assert!(e.contains("not a range"), "{e}");
    let (one, _) = edit(
        &ws,
        json!({"ops": [{"set": [{"part": "n[1]", "label": "inv"}]}]}),
    );
    let labels: Vec<_> = one
        .root
        .nodes
        .iter()
        .filter_map(|n| n.label.clone())
        .collect();
    assert!(labels.iter().any(|l| l == "inv"), "{labels:?}");
    let (all, _) = edit(
        &ws,
        json!({"ops": [{"set": [{"part": "n", "label": "inv"}]}]}),
    );
    let mut labels: Vec<_> = all
        .root
        .nodes
        .iter()
        .filter_map(|n| n.label.clone())
        .collect();
    labels.sort();
    assert_eq!(labels, ["inv[0]", "inv[1]", "inv[2]", "inv[3]"]);
}
