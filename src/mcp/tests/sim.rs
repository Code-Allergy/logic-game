//! Tests of stored tests, the rig and experiment scripts.

use serde_json::{Map, Value, json};

use super::{adder8, edit, empty, refused, scratch};
use crate::editor::workspace::WorkspaceStore;
use crate::mcp::batch::Place;
use crate::mcp::rig::Rig;
use crate::mcp::run::{self, RunState};
use crate::mcp::session::Session;
use crate::mcp::testing;
use crate::sim::WorkspaceDocument;
use crate::sim::demos::catalog;

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        other => panic!("not an object: {other}"),
    }
}

/// Run a script on a fresh simulation of the root.
fn script(ws: &WorkspaceDocument, script: Value) -> run::Outcome {
    let mut state = RunState::new(Rig::build(ws, Place::Root).unwrap());
    run::run(&mut state, &object(script)).unwrap_or_else(|e| panic!("{e}"))
}

fn script_error(ws: &WorkspaceDocument, script: Value) -> String {
    let mut state = RunState::new(Rig::build(ws, Place::Root).unwrap());
    match run::run(&mut state, &object(script)) {
        Ok(o) => panic!("the script should not run: {}", o.text),
        Err(e) => e,
    }
}

/// An 8-bit counter with an enable, a chip `counter` placed twice in the
/// root (`lo` counts, `hi` counts when `lo` is 255), and a RAM and a ROM.
fn machine() -> WorkspaceDocument {
    let (ws, report) = edit(
        &empty(),
        json!({"edits": [
            {"circuit": "counter", "ops": [
                {"add": [
                    {"name": "En", "type": "Input"},
                    {"name": "one", "type": "Const", "w": 8, "value": 1},
                    {"name": "zero", "type": "Const", "value": 0},
                    {"name": "inc", "type": "Add", "w": 8},
                    {"name": "r", "type": "Register", "w": 8},
                    {"name": "Q", "type": "Output", "w": 8},
                    {"name": "Wrap", "type": "Output"}
                ]},
                {"wire": [["r", "inc.a", "Q"], ["one", "inc.b"], ["zero", "inc.cin"],
                          ["inc.sum", "r.d"], ["En", "r.en"], ["inc.cout", "Wrap"]]}
            ]},
            {"ops": [
                {"add": [
                    {"name": "Go", "type": "Input"},
                    {"name": "lo", "use": "counter"},
                    {"name": "hi", "use": "counter"},
                    {"name": "carry", "type": "And"},
                    {"name": "Count", "type": "Output", "w": 16},
                    {"name": "rom", "type": "Rom", "addr_bits": 8, "w": 8},
                    {"name": "Data", "type": "Output", "w": 8},
                    {"name": "ram", "type": "Ram", "addr_bits": 4, "w": 8},
                    {"name": "we", "type": "Input"},
                    {"name": "Mem", "type": "Output", "w": 8}
                ]},
                {"wire": [["Go", "lo.En", "carry.a"], ["lo.Wrap", "carry.b"], ["carry", "hi.En"],
                          ["lo.Q", "Count:0..8", "rom.addr"], ["hi.Q", "Count:8..16"],
                          ["rom", "Data"], ["lo.Q:0..4", "ram.addr"], ["lo.Q", "ram.wdata"],
                          ["we", "ram.we"], ["ram", "Mem"]]}
            ]}
        ]}),
    );
    assert!(report.build.is_ok(), "{report}");
    ws
}

#[test]
fn a_script_sets_runs_expects_and_reads() {
    let ws = machine();
    let out = script(
        &ws,
        json!({"steps": [
            {"set": {"Go": 1}},
            {"until": "Count == 5", "max_ticks": 100},
            {"expect": {"Count": 5, "lo/r": 5, "hi/r.q": 0}},
            {"read": ["Count", "lo/inc.sum", "lo/r:0..2"]},
            {"until": "Count == 0x0102", "max_ticks": 1000},
            {"expect": {"hi/r": 1}}
        ]}),
    );
    assert!(!out.failed, "{}", out.text);
    assert!(
        out.text.contains("until Count == 5: reached at tick"),
        "{}",
        out.text
    );
    assert!(out.text.contains("  Count = 0x0005 (5)"), "{}", out.text);
    assert!(out.text.contains("  lo/inc.sum = 0x06 (6)"), "{}", out.text);
    assert!(out.text.contains("  lo/r:0..2 = 1 (1)"), "{}", out.text);
    assert!(out.text.ends_with("ok\n"), "{}", out.text);

    // A failed expectation ends the run and says what it saw.
    let out = script(
        &ws,
        json!({"steps": [{"set": {"Go": 1}}, {"ticks": 10}, {"expect": {"Count": 3}}, {"ticks": 5}]}),
    );
    assert!(out.failed);
    assert!(
        out.text
            .contains("FAILED steps[2]: expect at tick 10: Count: expected 0x0003, got 0x"),
        "{}",
        out.text
    );
    assert!(out.text.contains("ran 10 ticks"), "{}", out.text);

    let out = script(
        &ws,
        json!({"steps": [{"until": "Count == 9", "max_ticks": 20}]}),
    );
    assert!(out.failed);
    assert!(
        out.text
            .contains("until Count == 9: not reached in 20 ticks (tick 20; Count=0x0000)"),
        "{}",
        out.text
    );
}

/// A script that is refused leaves the session's signal names as they
/// were: its `signals` used to be kept, so a later script read another
/// signal under a name it had given.
#[test]
fn a_refused_script_keeps_the_names_of_the_session() {
    let ws = machine();
    let mut state = RunState::new(Rig::build(&ws, Place::Root).unwrap());
    let run = |state: &mut RunState, script: Value| run::run(state, &object(script));
    let out = run(
        &mut state,
        json!({"signals": {"n": "Count"}, "steps": [{"set": {"Go": 1}}, {"ticks": 3}]}),
    )
    .unwrap();
    assert!(!out.failed, "{}", out.text);
    // Refused at a step, after its names were read; and refused at a name.
    for bad in [
        json!({"signals": {"n": "Data", "m": "Count"}, "steps": [{"read": ["missing"]}]}),
        json!({"signals": {"n": "Data", "not a name": "Count"}, "steps": []}),
    ] {
        run(&mut state, bad).unwrap_err();
    }
    let out = run(&mut state, json!({"steps": [{"expect": {"n": 2}}]})).unwrap();
    assert!(!out.failed, "`n` is still Count: {}", out.text);
    let e = run(&mut state, json!({"steps": [{"read": ["m"]}]})).unwrap_err();
    assert!(e.contains("\"m\""), "`m` was never given: {e}");
    // A script that is read keeps its names, as before.
    run(&mut state, json!({"signals": {"n": "Data"}, "steps": []})).unwrap();
    let out = run(&mut state, json!({"steps": [{"expect": {"n": 2}}]})).unwrap();
    assert!(out.failed, "`n` is Data now: {}", out.text);
}

/// A `restore` of a snapshot that is not there is refused before any
/// step runs: the steps before it used to run and stay run.
#[test]
fn a_restore_of_no_snapshot_runs_nothing() {
    let ws = machine();
    let mut state = RunState::new(Rig::build(&ws, Place::Root).unwrap());
    let run = |state: &mut RunState, script: Value| run::run(state, &object(script));
    let e = run(
        &mut state,
        json!({"steps": [{"set": {"Go": 1}}, {"ticks": 5}, {"restore": "missing"}]}),
    )
    .unwrap_err();
    assert!(e.contains("steps[2]: no snapshot \"missing\""), "{e}");
    assert_eq!(state.rig.tick_count(), 0, "nothing ran");
    // One an earlier step takes is there, and so is one of the session.
    let out = run(
        &mut state,
        json!({"steps": [{"snapshot": "start"}, {"ticks": 5}, {"restore": "start"}]}),
    )
    .unwrap();
    assert!(!out.failed, "{}", out.text);
    run(
        &mut state,
        json!({"steps": [{"ticks": 2}, {"restore": "start"}]}),
    )
    .unwrap();
    assert_eq!(state.rig.tick_count(), 0);
    // One taken only after the restore is not.
    let e = run(
        &mut state,
        json!({"steps": [{"ticks": 2}, {"restore": "later"}, {"snapshot": "later"}]}),
    )
    .unwrap_err();
    assert!(e.contains("(snapshots: start)"), "{e}");
    assert_eq!(state.rig.tick_count(), 0, "nothing ran");
}

#[test]
fn a_misspelt_script_runs_nothing_and_says_where() {
    let ws = machine();
    for (bad, said) in [
        (
            json!({"steps": [{"ticks": 5}, {"expect": {"Cuont": 1}}]}),
            "steps[1]: signal \"Cuont\": no part \"Cuont\" in \"test\"",
        ),
        (
            json!({"steps": [{"read": ["lo/nothing"]}]}),
            "no part \"nothing\" in \"counter\"",
        ),
        (
            json!({"steps": [{"read": ["Go/r"]}]}),
            "\"Go\" is not a chip",
        ),
        (
            json!({"steps": [{"set": {"Nope": 1}}]}),
            "there is no input \"Nope\" (inputs: Go, we)",
        ),
        (
            json!({"steps": [{"set": {"Go": 2}}]}),
            "does not fit input \"Go\" (1 bits)",
        ),
        (json!({"steps": [{"jump": 1}]}), "unknown step"),
        (
            json!({"steps": [{"until": "Count == 1"}]}),
            "\"until\" needs \"max_ticks\"",
        ),
        (
            json!({"steps": [{"until": "Count ==", "max_ticks": 5}]}),
            "\"Count ==\"",
        ),
        (
            json!({"steps": [{"compare": {"rows": [[1]]}}]}),
            "put a \"record\" step first",
        ),
        (
            json!({"steps": [{"read": ["ram@0x00..0x200"]}]}),
            "inside the memory's 16 words",
        ),
        (
            json!({"steps": [{"read": ["lo@3"]}]}),
            "\"lo\" is a chip, not a memory",
        ),
        (json!({"steps": [], "speed": 1}), "unknown field \"speed\""),
        (json!({"steps": [{"ticks": 2000000}]}), "limit of ticks"),
        (
            json!({"steps": [{"restore": "never"}]}),
            "no snapshot \"never\" (snapshots: none)",
        ),
    ] {
        let e = script_error(&ws, bad.clone());
        assert!(e.contains(said), "{bad}: {e}");
    }
}

#[test]
fn recordings_go_to_a_trace_and_compare_with_expected_rows() {
    let ws = machine();
    let dir = scratch("trace");
    let csv = dir.join("out/run.csv");
    let out = script(
        &ws,
        json!({"signals": {"n": "lo/r.q"}, "trace": csv, "steps": [
            {"set": {"Go": 1}},
            {"record": ["n", "Count"], "when": "n & 1"},
            {"ticks": 12}
        ]}),
    );
    assert!(!out.failed, "{}", out.text);
    assert!(out.text.contains("recorded 6 rows:"), "{}", out.text);
    assert!(out.text.contains("n=0x01 Count=0x0001"), "{}", out.text);
    let text = std::fs::read_to_string(&csv).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "tick,n,Count");
    assert_eq!(lines.len(), 7, "{text}");
    assert!(lines[1].ends_with(",0x01,0x0001"), "{text}");

    // The trace is what a later run is compared with: by header names.
    let again = json!({"signals": {"n": "lo/r.q"}, "steps": [
        {"set": {"Go": 1}},
        {"record": ["Count", "n"], "when": "n & 1"},
        {"compare": {"file": csv, "columns": [null, "n", "Count"], "skip_lines": 1}},
        {"ticks": 12}
    ]});
    let out = script(&ws, again.clone());
    assert!(!out.failed, "{}", out.text);
    assert!(out.text.contains("compared 6 rows with"), "{}", out.text);
    assert!(out.text.contains("all match"), "{}", out.text);

    // A changed circuit (the counter adds 2) differs at the first row.
    let (broken, _) = edit(
        &ws,
        json!({"circuit": "counter", "ops": [{"set": {"part": "one", "value": 3}}]}),
    );
    let out = script(&broken, again);
    assert!(out.failed, "{}", out.text);
    assert!(
        out.text.contains("first difference at row 1 of"),
        "{}",
        out.text
    );
    assert!(
        out.text.contains("  n: expected 0x01, got 0x03"),
        "{}",
        out.text
    );
    assert!(
        out.text.contains("rows before it (and the differing one):"),
        "{}",
        out.text
    );

    // Names are case-sensitive: with `c` and `C` both recorded, each
    // column is its own (both used to mean the first, leaving `C`
    // unchecked). Another case still finds a signal where it says one.
    let both = |rows: Value, columns: Value| {
        script(
            &ws,
            json!({"signals": {"c": "Count", "C": "Data"}, "steps": [
                {"set": {"Go": 1}}, {"record": ["c", "C"]},
                {"compare": {"columns": columns, "rows": rows}},
                {"ticks": 2}
            ]}),
        )
    };
    let out = both(json!([[5, 0], [5, 1]]), json!(["C", "c"]));
    assert!(out.failed, "{}", out.text);
    assert!(out.text.contains("C: expected"), "{}", out.text);
    let out = both(json!([[0, 0], [0, 1]]), json!(["C", "c"]));
    assert!(!out.failed, "{}", out.text);
    let out = script(
        &ws,
        json!({"steps": [
            {"set": {"Go": 1}}, {"record": ["Count"]},
            {"compare": {"columns": ["COUNT"], "rows": [[0], [1]]}},
            {"ticks": 2}
        ]}),
    );
    assert!(!out.failed, "{}", out.text);

    // A context too large to keep is refused before anything runs (the
    // row limit is `context + 1`: the largest number overflowed it).
    let e = script_error(
        &ws,
        json!({"steps": [
            {"record": ["Count"]},
            {"compare": {"rows": [[0]], "context": u64::MAX}},
            {"ticks": 1}
        ]}),
    );
    assert!(e.contains("\"context\" is at most 1000"), "{e}");

    // A comparison of nothing but wildcards checks nothing (it would
    // always match): refused before anything runs. A wildcard among
    // values is kept (below).
    for rows in [json!([[]]), json!([[null], []])] {
        let e = script_error(
            &ws,
            json!({"steps": [
                {"record": ["Count"]},
                {"compare": {"rows": rows}},
                {"ticks": 1}
            ]}),
        );
        assert!(e.contains("\"rows\" gives no values"), "{e}");
    }

    // Inline rows, with nothing expected where null; a log with names.
    let out = script(
        &ws,
        json!({"steps": [
            {"set": {"Go": 1}}, {"record": ["Count", "Data"]},
            {"compare": {"rows": [[0, null], [1, 0], [2, 0], [9, 0]], "context": 1}},
            {"ticks": 10}
        ]}),
    );
    assert!(out.failed);
    assert!(
        out.text
            .contains("first difference at row 4 of rows (tick 4)"),
        "{}",
        out.text
    );
    assert!(
        out.text.contains("Count: expected 0x0009, got 0x0003"),
        "{}",
        out.text
    );
    let log = dir.join("cpu.log");
    std::fs::write(&log, "# pc then registers\n0000  NOP   COUNT:0000 X:00\n0001  NOP   COUNT:0001 X:00\n0002  NOP   COUNT:0003\n").unwrap();
    let out = script(
        &ws,
        json!({"steps": [
            {"set": {"Go": 1}}, {"record": ["Count"]},
            {"compare": {"file": log, "radix": 16, "columns": [null]}},
            {"ticks": 10}
        ]}),
    );
    assert!(out.failed);
    assert!(
        out.text.contains("first difference at row 3"),
        "{}",
        out.text
    );

    // A VCD trace holds changes only.
    let vcd = dir.join("run.vcd");
    let out = script(
        &ws,
        json!({"trace": vcd, "steps": [{"record": ["Go", "Count"]}, {"ticks": 3}, {"set": {"Go": 1}}, {"ticks": 4}]}),
    );
    assert!(!out.failed, "{}", out.text);
    let text = std::fs::read_to_string(&vcd).unwrap();
    assert!(
        text.contains("$var wire 1 ! Go $end") && text.contains("$var wire 16 \" Count $end"),
        "{text}"
    );
    assert_eq!(
        text.matches("\n0!").count() + text.matches("\n1!").count(),
        2,
        "{text}"
    );
    // It ends at the last row recorded, not at the last change: a signal
    // that holds still for ten ticks is shown for all ten.
    let csv = dir.join("still.csv");
    let still = |trace: &std::path::Path| json!({"trace": trace, "steps": [{"record": ["Go"]}, {"ticks": 10}]});
    let out = script(&ws, still(&csv));
    assert!(!out.failed, "{}", out.text);
    let csv_text = std::fs::read_to_string(&csv).unwrap();
    let last_tick: u64 = csv_text
        .lines()
        .last()
        .and_then(|l| l.split(',').next()?.parse().ok())
        .unwrap();
    let out = script(&ws, still(&vcd));
    assert!(!out.failed, "{}", out.text);
    let text = std::fs::read_to_string(&vcd).unwrap();
    let times: Vec<u64> = text
        .lines()
        .filter_map(|l| l.strip_prefix('#')?.parse().ok())
        .collect();
    assert!(times.len() == 2 && times[0] < last_tick, "{text}");
    assert_eq!(times.last(), Some(&last_tick), "{text}");
    assert!(text.ends_with(&format!("#{last_tick}\n")), "{text}");
    // A reset takes the tick back; the times of the trace still go up.
    let out = script(
        &ws,
        json!({"trace": vcd, "steps": [
            {"set": {"Go": 1}}, {"record": ["Count"]}, {"ticks": 5}, {"reset": true}, {"ticks": 4}
        ]}),
    );
    assert!(!out.failed, "{}", out.text);
    let text = std::fs::read_to_string(&vcd).unwrap();
    let times: Vec<u64> = text
        .lines()
        .filter_map(|l| l.strip_prefix('#')?.parse().ok())
        .collect();
    assert!(times.len() > 5, "{text}");
    assert!(times.windows(2).all(|w| w[0] < w[1]), "{times:?}");
    // It holds one set of signals. A second `record` is refused before
    // anything runs or the file is opened; a .csv trace takes it.
    let mut state = RunState::new(Rig::build(&ws, Place::Root).unwrap());
    let steps = json!([{"record": ["Go"]}, {"ticks": 5}, {"record": ["Count"]}]);
    let twice = dir.join("twice.vcd");
    let e = run::run(&mut state, &object(json!({"trace": twice, "steps": steps}))).unwrap_err();
    assert!(e.starts_with("steps[2]: a VCD trace holds one set"), "{e}");
    assert_eq!(state.rig.tick_count(), 0, "nothing ran");
    assert!(!twice.exists());
    let csv = dir.join("twice.csv");
    let out = run::run(&mut state, &object(json!({"trace": csv, "steps": steps}))).unwrap();
    assert!(!out.failed, "{}", out.text);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn memories_are_read_loaded_and_stored() {
    let ws = machine();
    let dir = scratch("memory");
    // A file with a 4-byte header, as a ROM dump has.
    let image = dir.join("image.bin");
    let bytes: Vec<u8> = (0..36u8)
        .map(|i| if i < 4 { 0xEE } else { 0xA0 + (i - 4) })
        .collect();
    std::fs::write(&image, &bytes).unwrap();
    let dump = dir.join("ram.hex");
    let out = script(
        &ws,
        json!({"steps": [
            {"load": {"part": "rom", "file": image, "skip": 4, "length": 16, "at": 2}},
            {"load": {"part": "ram", "data": [7, "0x08", 9], "at": 13}},
            {"set": {"Go": 1}}, {"ticks": 4},
            {"expect": {"Count": 3, "Data": 0xA1, "rom@2": 0xA0, "ram@14": 8}},
            {"set": {"we": 1}}, {"ticks": 3},
            {"read": ["rom@0x00..0x06", "ram@0..16"]},
            {"store": {"part": "ram", "file": dump}}
        ]}),
    );
    assert!(!out.failed, "{}", out.text);
    assert!(out.text.contains("loaded 16 words at 2"), "{}", out.text);
    assert!(
        out.text
            .contains("rom@0x00..0x06 0x0000: 00 00 A0 A1 A2 A3"),
        "{}",
        out.text
    );
    assert!(
        out.text.contains("ram@0..16 0x0000: 00 00 00 00 04 05 "),
        "{}",
        out.text
    );
    let stored = std::fs::read_to_string(&dump).unwrap();
    assert!(stored.starts_with("00 00 00 00 04 05 "), "{stored}");
    assert!(stored.trim_end().ends_with("07 08 09"), "{stored}");

    // Loading for a run leaves the workspace alone; `set` with `load`
    // changes the part itself.
    let e = script_error(
        &ws,
        json!({"steps": [{"load": {"part": "rom", "file": image, "at": 250}}]}),
    );
    assert!(e.contains("past the memory's 256 words"), "{e}");
    let (loaded, _) = edit(
        &ws,
        json!({"ops": [{"set": {"part": "rom", "load": {"file": image, "skip": 4, "length": 3}}}]}),
    );
    let rom = loaded
        .root
        .nodes
        .iter()
        .find(|n| n.label.as_deref() == Some("rom"))
        .unwrap();
    assert_eq!(
        rom.kind,
        crate::sim::GateKind::Rom {
            addr_bits: 8,
            w: 8,
            contents: vec![0xA0, 0xA1, 0xA2]
        }
    );
    let e = refused(
        &ws,
        json!({"ops": [{"set": {"part": "lo", "load": {"data": [1]}}}]}),
    );
    assert!(e.contains("is a chip"), "{e}");
    let e = refused(
        &ws,
        json!({"ops": [{"set": {"part": "carry", "load": {"data": [1]}}}]}),
    );
    assert!(e.contains("\"load\" sets the contents of a Rom"), "{e}");
    let e = refused(
        &ws,
        json!({"ops": [{"set": {"part": "rom", "load": {"data": [256]}}}]}),
    );
    assert!(e.contains("wider than the memory's 8 bits"), "{e}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn snapshots_rewind_and_sessions_continue() {
    let dir = scratch("sessions");
    let mut s = Session::new(WorkspaceStore::in_dir(&dir));
    s.workspace_tool("new", Some("machine"), false).unwrap();
    // The session's workspace is the machine.
    let request = json!({"edits": [
        {"circuit": "counter", "ops": [
            {"add": [{"name": "En", "type": "Input"}, {"name": "one", "type": "Const", "w": 8, "value": 1},
                     {"name": "zero", "type": "Const", "value": 0}, {"name": "inc", "type": "Add", "w": 8},
                     {"name": "r", "type": "Register", "w": 8}, {"name": "Q", "type": "Output", "w": 8}]},
            {"wire": [["r", "inc.a", "Q"], ["one", "inc.b"], ["zero", "inc.cin"], ["inc.sum", "r.d"], ["En", "r.en"]]}
        ]},
        {"ops": [{"add": [{"name": "Go", "type": "Input"}, {"name": "c", "use": "counter"},
                          {"name": "Count", "type": "Output", "w": 8}]},
                 {"wire": [["Go", "c.En"], ["c.Q", "Count"]]}]}
    ]});
    s.edit_tool(object(request), None, false).unwrap();

    let run = |s: &mut Session, session: Option<&str>, steps: Value| {
        s.run_tool(None, session, object(json!({"steps": steps})), None)
    };
    let out = run(&mut s, Some("a"), json!([
        {"set": {"Go": 1}}, {"until": "Count == 10", "max_ticks": 50}, {"snapshot": "ten"}, {"ticks": 20}
    ])).unwrap();
    assert!(out.contains("snapshot \"ten\" at tick"), "{out}");
    // The next call goes on from there, and can go back.
    let out = run(
        &mut s,
        Some("a"),
        json!([{"expect": {"Count": 30}}, {"restore": "ten"}, {"expect": {"Count": 10}},
                                            {"ticks": 1}, {"expect": {"Count": 11}}]),
    )
    .unwrap();
    assert!(out.starts_with("session \"a\" continues at tick"), "{out}");
    // A new signal in a later call is readable too, with the state kept.
    let out = run(&mut s, Some("a"), json!([{"expect": {"c/inc.sum": 12}}])).unwrap();
    assert!(out.contains("ok"), "{out}");
    // Without a session every call starts at power-on.
    let out = run(&mut s, None, json!([{"expect": {"Count": 0}}])).unwrap();
    assert!(out.contains("now at tick 0"), "{out}");
    // A failed experiment is the tool's error, with the report.
    let e = run(&mut s, Some("a"), json!([{"expect": {"Count": 99}}])).unwrap_err();
    assert!(e.contains("FAILED steps[0]: expect"), "{e}");

    // An edit drops the session: its simulation is of the old circuit.
    s.edit_tool(
        object(json!({"ops": [{"add": [{"name": "extra", "type": "Not"}]}]})),
        None,
        false,
    )
    .unwrap();
    let out = run(&mut s, Some("a"), json!([{"expect": {"Count": 0}}])).unwrap();
    assert!(out.starts_with("session \"a\" was dropped"), "{out}");

    // A script from a file names its own circuit.
    let file = dir.join("count.json");
    std::fs::write(&file, r#"{"circuit": "counter", "steps": [{"set": {"En": 1}}, {"ticks": 4}, {"expect": {"Q": 3}}]}"#).unwrap();
    let out = s.run_tool(None, None, Map::new(), Some(&file)).unwrap();
    assert!(out.contains("ran 4 ticks"), "{out}");
    let _ = std::fs::remove_dir_all(dir);
}

/// A comparison that ends before its last expected row matched only so
/// far: an experiment says so, and a stored test fails on it (it used to
/// pass with rows never checked). A new recording or comparison ends the
/// one before, whose rows were those of its own recording (a recording of
/// more columns used to index past them).
#[test]
fn an_unfinished_comparison_is_said_and_fails_a_stored_test() {
    let ws = machine();
    let steps = json!([
        {"set": {"Go": 1}}, {"record": ["Count"]},
        {"compare": {"rows": [[0], [99]]}},
        {"ticks": 1}
    ]);
    // As an experiment: not failed, and the line says what was not checked.
    let out = script(&ws, json!({"steps": steps}));
    assert!(!out.failed, "{}", out.text);
    assert_eq!(out.unfinished.len(), 1, "{}", out.text);
    assert!(
        out.text
            .contains("compared 1 of 2 rows of rows: all match so far (the run ended first)"),
        "{}",
        out.text
    );
    // As a stored test: failed.
    let (stored, _) = edit(
        &ws,
        json!({"ops": [{"tests": [{"name": "short", "script": {"steps": steps}}]}]}),
    );
    let suite = testing::run_suite(&stored, None, None).unwrap();
    assert_eq!(suite.failed(), 1, "{}", suite.text());
    assert!(
        suite.text().contains("the rest was never checked"),
        "{}",
        suite.text()
    );
    // The same test with every expected row recorded passes.
    let (stored, _) = edit(
        &ws,
        json!({"ops": [{"tests": [{"name": "whole", "script": {"steps": [
            {"set": {"Go": 1}}, {"record": ["Count"]},
            {"compare": {"rows": [[0], [1]]}},
            {"ticks": 2}
        ]}}]}]}),
    );
    let suite = testing::run_suite(&stored, None, None).unwrap();
    assert_eq!(suite.failed(), 0, "{}", suite.text());

    // Another recording (of more columns) ends the comparison; so does
    // another comparison.
    let out = script(
        &ws,
        json!({"steps": [
            {"set": {"Go": 1}}, {"record": ["Count"]},
            {"compare": {"rows": [[0], [1], [2]]}},
            {"ticks": 1},
            {"record": ["Count", "Data"]},
            {"ticks": 3},
            {"compare": {"rows": [[4, 0], [5, 0], [6, 0]]}},
            {"ticks": 1},
            {"compare": {"rows": [[5, 0]]}},
            {"ticks": 1}
        ]}),
    );
    assert!(!out.failed, "{}", out.text);
    assert_eq!(out.unfinished.len(), 2, "{}", out.text);
    assert!(
        out.text.contains("(another recording began)"),
        "{}",
        out.text
    );
    assert!(
        out.text.contains("(another comparison began)"),
        "{}",
        out.text
    );
    assert!(
        out.text.contains("compared 1 rows with rows: all match"),
        "{}",
        out.text
    );
}

/// A workspace with a chip `wide` of 256 inputs `P000`..`P255`, placed in
/// the root as `w` beside an input `In`, with `wires` in the root; then,
/// as a file of an older version may hold, `extra` more inputs
/// (`P256`...) put into the chip by hand (an edit would refuse them).
fn wide_chip(extra: usize, wires: Value) -> WorkspaceDocument {
    let ports: Vec<Value> = (0..256)
        .map(|i| json!({"name": format!("P{i:03}"), "type": "Input"}))
        .collect();
    let (mut ws, _) = edit(
        &empty(),
        json!({"edits": [
            {"circuit": "wide", "ops": [{"add": ports}]},
            {"ops": [{"add": [{"name": "In", "type": "Input"}, {"name": "w", "use": "wide"}]},
                     {"wire": wires}]}
        ]}),
    );
    let id = *ws
        .definitions
        .iter()
        .find(|(_, d)| d.name == "wide")
        .expect("the chip")
        .0;
    let def = std::sync::Arc::make_mut(ws.definitions.get_mut(&id).unwrap());
    for i in 0..extra {
        def.add(crate::sim::DocNode::labeled(
            crate::sim::GateKind::Input { w: 1 },
            bevy::math::Vec2::new(-400.0, -40.0 * i as f32),
            format!("P{:03}", 256 + i),
        ));
    }
    ws
}

/// A chip is not given more ports on a side than a wire can name: the
/// edit that would is refused, and so is the 257th port of a chip that
/// has 256. A chip that already has more (an older file) can still lose
/// ports.
#[test]
fn a_chip_gets_at_most_256_ports_on_a_side() {
    let ports: Vec<Value> = (0..257)
        .map(|i| json!({"name": format!("P{i:03}"), "type": "Input"}))
        .collect();
    let e = refused(
        &empty(),
        json!({"circuit": "wide", "ops": [{"add": ports}]}),
    );
    assert!(e.contains("257 inputs") && e.contains("at most 256"), "{e}");
    let ws = wide_chip(0, json!([["In", "w.P255"]]));
    let e = refused(
        &ws,
        json!({"circuit": "wide", "ops": [{"add": [{"name": "A", "type": "Input"}]}]}),
    );
    assert!(e.contains("257 inputs"), "{e}");
    // An output is another side: allowed.
    edit(
        &ws,
        json!({"circuit": "wide", "ops": [{"add": [{"name": "Y", "type": "Output"}]}]}),
    );
    // The root is no chip: it may have more.
    let many: Vec<Value> = (0..300)
        .map(|i| json!({"name": format!("S{i:03}"), "type": "Input"}))
        .collect();
    edit(&empty(), json!({"ops": [{"add": many}]}));
    // An older file's chip with 258 inputs: one fewer is accepted, one
    // more is not.
    let old = wide_chip(2, json!([["In", "w.P255"]]));
    edit(
        &old,
        json!({"circuit": "wide", "ops": [{"remove": ["P257"]}]}),
    );
    let e = refused(
        &old,
        json!({"circuit": "wide", "ops": [{"add": [{"name": "A", "type": "Input"}]}]}),
    );
    assert!(e.contains("259 inputs"), "{e}");
}

/// An edit that moves a wired port past the 256th (in a chip an older
/// file left with more ports) drops its wire and says so: the wire used
/// to be rebound to the wrapped pin (pin 0).
#[test]
fn a_port_moved_past_the_256th_drops_its_wire_instead_of_wrapping() {
    let ws = wide_chip(1, json!([["In", "w.P255"], ["In", "w.P000"]]));
    assert_eq!(ws.root.wires.len(), 2);
    // `A` in place of `P256` sorts first: every port moves up by one,
    // `P255` to pin 256.
    let (ws, report) = edit(
        &ws,
        json!({"edits": [{"circuit": "wide", "ops": [
            {"remove": ["P256"]}, {"add": [{"name": "A", "type": "Input"}]}
        ]}]}),
    );
    let pins: Vec<u8> = ws.root.wires.iter().map(|w| w.to.pin).collect();
    assert_eq!(pins, [1], "P000 follows its port; P255's wire is gone");
    assert!(
        report.to_string().contains("past the 256 a wire can reach"),
        "{report}"
    );
}

#[test]
fn stored_tests_run_as_a_suite_and_report_the_first_failing_case() {
    let ws = adder8();
    let (ws, report) = edit(
        &ws,
        json!({"edits": [
            {"circuit": "half_adder", "ops": [{"tests": [
                {"name": "truth", "table": {"inputs": ["A", "B"], "outputs": ["Sum", "Carry"],
                                            "rows": [[0, 0, 0, 0], [0, 1, 1, 0], [1, 0, 1, 0], [1, 1, 0, 1]]}}
            ]}]},
            {"circuit": "full_adder", "ops": [{"tests": [
                {"name": "adds", "formula": {"expect": {"Sum": "A ^ B ^ Cin", "Cout": "(A + B + Cin) >> 1"}}}
            ]}]},
            {"ops": [{"tests": [
                {"name": "adds", "formula": {"expect": {"Sum": "A + B + Cin", "Cout": "(A + B + Cin) >> 8"},
                                             "samples": 200, "seed": 4}},
                {"name": "carries", "sequence": {"steps": [
                    {"set": {"A": 255, "B": 1}, "expect": {"Sum": 0, "Cout": 1}},
                    {"set": {"B": 0}, "expect": {"Sum": 255, "Cout": 0}}]}},
                {"name": "by script", "script": {"steps": [
                    {"set": {"A": 3, "B": 4}}, {"ticks": 1}, {"expect": {"Sum": 7, "fa[0]/h1.Sum": 1}}]}}
            ]}]}
        ]}),
    );
    assert_eq!(
        report.circuits.iter().map(|c| c.tests).collect::<Vec<_>>(),
        [1, 1, 3],
        "{report}"
    );
    assert!(
        report
            .to_string()
            .contains("main: +3 tests -> 30 parts, 50 wires, 3 tests"),
        "{report}"
    );

    let suite = testing::run_suite(&ws, None, None).unwrap();
    assert_eq!(suite.failed(), 0, "{}", suite.text());
    assert_eq!(
        suite.text(),
        "5 of 5 tests passed in 3 circuit(s) (219 cases)\n"
    );
    let one = testing::run_suite(&ws, Some("full_adder"), None).unwrap();
    assert_eq!(
        one.text(),
        "1 of 1 tests passed in 1 circuit(s) (8 cases)\n"
    );

    // The outline and the status list them.
    let text = crate::mcp::view::outline(&ws, &ws.root, None, 5);
    assert!(text.contains("tests: adds, carries, by script"), "{text}");
    assert!(
        crate::mcp::view::status(&ws)
            .contains("chip half_adder: 6 parts, 6 wires, placed 2 time(s), 1 test(s)")
    );

    // Break the half adder: its own test fails, and every test above it.
    let (broken, _) = edit(
        &ws,
        json!({"circuit": "half_adder", "ops": [
            {"remove": ["c"]}, {"add": [{"name": "c", "type": "Or"}]},
            {"wire": [["A", "c.a"], ["B", "c.b"], ["c", "Carry"]]}
        ]}),
    );
    let suite = testing::run_suite(&broken, None, None).unwrap();
    let text = suite.text();
    assert_eq!(suite.failed(), 5, "{text}");
    assert!(text.contains("FAILED half_adder / truth: Case 2: inputs A=0, B=1; expected Sum=1, Carry=0, got Sum=1, Carry=1."), "{text}");
    assert!(
        text.contains(
            "FAILED main / by script: FAILED steps[2]: expect at tick 1: Sum: expected 0x07, got 0x"
        ),
        "{text}"
    );
    assert!(
        text.ends_with("0 of 5 tests passed in 3 circuit(s) (0 cases)\n"),
        "{text}"
    );
    let named = testing::run_suite(&broken, None, Some("truth")).unwrap();
    assert_eq!(named.results.len(), 1);

    // Tests are replaced by name and removed by name.
    let (ws2, report) = edit(
        &ws,
        json!({"ops": [{"remove_tests": ["carries"]},
                       {"tests": {"name": "adds", "table": {"inputs": ["A"], "outputs": ["Sum"], "rows": [[5, 5]]}}}]}),
    );
    assert_eq!(
        (
            report.circuits[0].tests_set,
            report.circuits[0].tests_removed,
            report.circuits[0].tests
        ),
        (1, 1, 2)
    );
    assert_eq!(
        testing::run_suite(&ws2, Some("main"), Some("adds"))
            .unwrap()
            .text(),
        "1 of 1 tests passed in 1 circuit(s) (1 cases)\n"
    );
    let (ws3, _) = edit(&ws2, json!({"ops": [{"remove_tests": true}]}));
    assert!(!ws3.tests.contains_key(&ws3.root.id));
    assert!(
        testing::run_suite(&ws3, Some("main"), None)
            .unwrap_err()
            .contains("has no tests")
    );
}

#[test]
fn a_test_that_cannot_run_is_refused_when_it_is_set() {
    let ws = adder8();
    for (test, said) in [
        (
            json!({"name": "t", "table": {"inputs": ["X"], "outputs": ["Sum"], "rows": [[0, 0]]}}),
            "tests: test \"t\": there is no input \"X\"",
        ),
        (
            json!({"name": "t", "formula": {"expect": {"Sum": "A +"}}}),
            "\"A +\"",
        ),
        (
            json!({"name": "t", "formula": {"expect": {"Sum": "A + B"}}}),
            "give \"samples\"",
        ),
        (
            json!({"name": "t", "wiggle": {}}),
            "unknown kind \"wiggle\"",
        ),
        (json!({"table": {}}), "a test needs a \"name\""),
        (
            json!({"name": "t", "equivalent": {"to": "nothing"}}),
            "no chip \"nothing\"",
        ),
        (
            json!({"name": "t", "equivalent": {"to": "full_adder"}}),
            "the ports differ: this chip has in A[8] B[8] Cin[1] | out Cout[1] Sum[8]; \"full_adder\" has in A[1] B[1] Cin[1]",
        ),
        (
            json!({"name": "t", "script": {"moves": []}}),
            "\"script\" takes",
        ),
    ] {
        let e = refused(&ws, json!({"ops": [{"tests": [test.clone()]}]}));
        assert!(e.contains(said), "{test}: {e}");
    }
    let e = refused(&ws, json!({"ops": [{"remove_tests": ["never"]}]}));
    assert!(e.contains("no test \"never\""), "{e}");
}

#[test]
fn a_gate_level_chip_is_checked_against_its_word_level_reference() {
    // The reference: one Add part with the adder's ports.
    let (ws, _) = edit(
        &adder8(),
        json!({"edits": [
            {"circuit": "add_ref", "ops": [
                {"add": [{"name": "A", "type": "Input", "w": 8}, {"name": "B", "type": "Input", "w": 8},
                         {"name": "Cin", "type": "Input"}, {"name": "add", "type": "Add", "w": 8},
                         {"name": "Sum", "type": "Output", "w": 8}, {"name": "Cout", "type": "Output"}]},
                {"wire": [["A", "add.a"], ["B", "add.b"], ["Cin", "add.cin"], ["add.sum", "Sum"], ["add.cout", "Cout"]]}
            ]},
            {"ops": [{"tests": [{"name": "same as Add", "equivalent": {"to": "add_ref", "samples": 500}}]}]}
        ]}),
    );
    assert_eq!(
        testing::run_suite(&ws, Some("main"), None).unwrap().text(),
        "1 of 1 tests passed in 1 circuit(s) (500 cases)\n"
    );
    // Cut the carry chain between bits 3 and 4.
    let (broken, _) = edit(
        &ws,
        json!({"ops": [{"unwire": ["fa[4].Cin"]}, {"add": [{"name": "nc", "type": "Const", "value": 0}]},
                       {"wire": [["nc", "fa[4].Cin"]]}]}),
    );
    let text = testing::run_suite(&broken, Some("main"), None)
        .unwrap()
        .text();
    assert!(
        text.starts_with("FAILED main / same as Add: case "),
        "{text}"
    );
    assert!(
        text.contains("Sum: this chip gives ") && text.contains("\"add_ref\" gives "),
        "{text}"
    );
}

/// The gallery's 16-bit CPU of gates and its word-level twin: the scale a
/// real design has.
fn cpu(id: &str) -> WorkspaceDocument {
    catalog()
        .expect("demos load")
        .get(id)
        .expect("gallery item")
        .workspace
        .as_ref()
        .clone()
}

#[test]
fn the_gate_level_alu_matches_the_word_level_one() {
    let mut ws = cpu("cpu16");
    ws.absorb(&cpu("cpu16_rtl"));
    let (ws, report) = edit(
        &ws,
        json!({"circuit": "16-bit ALU", "ops": [{"tests": [
            {"name": "same as rtl", "equivalent": {"to": "16-bit ALU (word primitives)", "samples": 3000, "seed": 16}}
        ]}]}),
    );
    assert_eq!(report.circuits[0].tests, 1, "{report}");
    let text = testing::run_suite(&ws, Some("16-bit ALU"), None)
        .unwrap()
        .text();
    assert_eq!(text, "1 of 1 tests passed in 1 circuit(s) (3000 cases)\n");
}

#[test]
fn both_cpus_print_the_primes_and_a_trace_pins_one_down() {
    let dir = scratch("cpu");
    let trace = dir.join("rtl.csv");
    // The word-level CPU runs its program to the halt; its PC goes to a file.
    let rtl = cpu("cpu16_rtl");
    let out = script(
        &rtl,
        json!({"trace": trace, "max_ticks": 200000, "steps": [
            {"record": ["PC", "Out_value"]},
            {"until": "Halted", "max_ticks": 100000},
            {"expect": {"Out_value": 241}}
        ]}),
    );
    assert!(!out.failed, "{}", out.text);
    // The same run again matches its own trace, row for row.
    let replay = json!({"max_ticks": 200000, "steps": [
        {"record": ["PC", "Out_value"]},
        {"compare": {"file": trace, "columns": [null, "PC", "Out_value"], "skip_lines": 1}},
        {"until": "Halted", "max_ticks": 100000}
    ]});
    let out = script(&rtl, replay.clone());
    assert!(!out.failed, "{}", out.text);
    assert!(out.text.contains("all match"), "{}", out.text);
    // With one word of the program changed, the first difference is found.
    let mut state = RunState::new(Rig::build(&rtl, Place::Root).unwrap());
    let mut patched = object(replay);
    let Value::Array(steps) = &mut patched["steps"] else {
        unreachable!()
    };
    steps.insert(
        0,
        json!({"load": {"part": "program", "data": [0, 0, 0, 0, 0, 0], "at": 0}}),
    );
    let out = run::run(&mut state, &patched).unwrap();
    assert!(out.failed, "{}", out.text);
    assert!(out.text.contains("first difference at row"), "{}", out.text);

    // The CPU of gates (thousands of parts) reaches the same answer, and
    // a register deep inside it is readable by path.
    let gates = cpu("cpu16");
    let out = script(
        &gates,
        json!({"max_ticks": 2000000, "steps": [
            {"until": "Halted", "max_ticks": 1000000},
            {"expect": {"Out_value": 241}},
            {"read": ["PC", "data_RAM@0..8"]}
        ]}),
    );
    assert!(!out.failed, "{}", out.text);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_run_can_compile_without_the_optimising_passes() {
    let dir = scratch("off");
    let mut s = Session::new(WorkspaceStore::in_dir(&dir));
    s.workspace_tool("open_demo", Some("cpu16"), false).unwrap();
    let steps = json!([{"until": "Halted", "max_ticks": 1000000}, {"expect": {"Out_value": 241}}]);
    let on = s
        .run_tool(
            None,
            None,
            object(json!({"max_ticks": 2000000, "steps": steps})),
            None,
        )
        .unwrap();
    let off = s
        .run_tool(
            None,
            None,
            object(json!({"max_ticks": 2000000, "off": true, "steps": steps})),
            None,
        )
        .unwrap();
    assert!(
        off.starts_with("compiled with func_match, lift, words off\n"),
        "{off}"
    );
    // The same answer at the same tick, either way.
    assert_eq!(
        off.trim_start_matches("compiled with func_match, lift, words off\n"),
        on
    );
    let one = s
        .run_tool(
            None,
            None,
            object(json!({"off": ["lift"], "steps": [{"ticks": 3}]})),
            None,
        )
        .unwrap();
    assert!(one.starts_with("compiled with lift off\n"), "{one}");
    let e = s
        .run_tool(
            None,
            None,
            object(json!({"off": ["fast"], "steps": []})),
            None,
        )
        .unwrap_err();
    assert!(e.contains("\"off\" takes true, or passes of"), "{e}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_until_is_charged_the_ticks_it_ran() {
    let ws = machine();
    // Reached after 2 of its 10 ticks: the 5 after it fit a budget of 10.
    let out = script(
        &ws,
        json!({"max_ticks": 10, "steps": [
            {"set": {"Go": 1}}, {"until": "Count == 1", "max_ticks": 10}, {"ticks": 5}
        ]}),
    );
    assert!(out.text.contains("ran 7 ticks"), "{}", out.text);
    // The budget still ends a wait that is not reached.
    let e = script_error(
        &ws,
        json!({"max_ticks": 10, "steps": [
            {"ticks": 4}, {"until": "Count == 1", "max_ticks": 10}
        ]}),
    );
    assert!(e.contains("limit of ticks (0 left)"), "{e}");
}

#[test]
fn each_recording_is_reported_with_its_own_columns() {
    let ws = machine();
    let out = script(
        &ws,
        json!({"steps": [
            {"set": {"Go": 1}}, {"record": ["Count"]}, {"ticks": 2},
            {"record": ["Data", "Go"]}, {"ticks": 3}
        ]}),
    );
    let text = &out.text;
    assert!(
        text.contains("recorded 2 rows:") && text.contains("recorded 3 rows:"),
        "{text}"
    );
    assert!(text.contains("tick 1: Count=0x0000\n"), "{text}");
    assert!(text.contains("tick 3: Data=0x00 Go=1\n"), "{text}");
    assert!(!text.contains("tick 1: Data="), "{text}");
}

#[test]
fn expected_rows_are_read_strictly() {
    let ws = machine();
    let dir = scratch("compare-strict");
    let run = |compare: Value| {
        json!({"signals": {"A": "Count", "B": "Data"}, "steps": [
            {"set": {"Go": 1}}, {"record": ["A", "B"]}, {"compare": compare}, {"ticks": 3}
        ]})
    };
    // No rows: refused, where it used to panic at the first recorded row.
    let e = script_error(&ws, run(json!({"rows": []})));
    assert!(e.contains("\"rows\" is empty"), "{e}");
    // A header of names that read as hex values is still a header.
    let log = dir.join("named.log");
    std::fs::write(&log, "A B\n0000 00\n0001 00\n").unwrap();
    let out = script(&ws, run(json!({"file": log, "radix": 16})));
    assert!(!out.failed, "{}", out.text);
    assert!(out.text.contains("compared 2 rows with"), "{}", out.text);
    // A name and its value may be apart (`A: 1`): the value is the name's,
    // whatever the order of the recorded columns.
    std::fs::write(&log, "B: 00 A: 0000\nB: 00  A: 0001\n").unwrap();
    let out = script(&ws, run(json!({"file": log, "radix": 16})));
    assert!(!out.failed, "{}", out.text);
    assert!(out.text.contains("compared 2 rows with"), "{}", out.text);
    std::fs::write(&log, "B: 00 A: 0007\n").unwrap();
    let out = script(&ws, run(json!({"file": log, "radix": 16})));
    assert!(
        out.text.contains("A: expected 0x0007, got 0x0000"),
        "{}",
        out.text
    );
    // A value that cannot be read is an error, not a column left unchecked.
    std::fs::write(&log, "A:GG B:00\n").unwrap();
    let e = script_error(&ws, run(json!({"file": log, "radix": 16})));
    assert!(e.contains("\"A:GG\" is not a value"), "{e}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_bad_set_or_load_costs_no_simulation() {
    let ws = machine();
    let mut state = RunState::new(Rig::build(&ws, Place::Root).unwrap());
    for set in [json!({"Nope": 1}), json!({"Go": 2})] {
        let e = run::run(
            &mut state,
            &object(json!({"steps": [{"ticks": 5}, {"set": set}]})),
        )
        .unwrap_err();
        assert!(e.starts_with("steps[1]: "), "{e}");
        assert_eq!(state.rig.tick_count(), 0, "{e}");
    }
    // A load past the end of the memory is refused before anything runs.
    let e = run::run(
        &mut state,
        &object(json!({"steps": [
            {"ticks": 5}, {"load": {"part": "ram", "data": [1], "at": 16}}
        ]})),
    )
    .unwrap_err();
    assert!(
        e.starts_with("steps[1]: ") && e.contains("past the memory"),
        "{e}"
    );
    assert_eq!(state.rig.tick_count(), 0, "{e}");
    // An address at the end of the address space is refused, not a panic.
    let e = script_error(
        &ws,
        json!({"steps": [{"load": {"part": "ram", "data": [1], "at": "0xFFFFFFFFFFFFFFFF"}}]}),
    );
    assert!(e.contains("past the memory's 16 words"), "{e}");
}

#[test]
fn inputs_keep_their_timing_over_a_recompile_and_a_restore() {
    let ws = machine();
    let mut state = RunState::new(Rig::build(&ws, Place::Root).unwrap());
    let mut run = |steps: Value| {
        let out = run::run(&mut state, &object(json!({"steps": steps}))).unwrap();
        assert!(!out.failed, "{}", out.text);
    };
    // `Go` is set but not seen yet. Reading a new net recompiles: the
    // counter must still not count at the next tick.
    run(json!([{"set": {"Go": 1}}]));
    run(json!([
        {"read": ["lo/inc.sum"]},
        {"ticks": 1}, {"expect": {"Count": 0}},
        {"ticks": 1}, {"expect": {"Count": 1}}
    ]));
    // A snapshot holds the inputs: restored, the counter counts again.
    run(json!([
        {"snapshot": "counting"}, {"set": {"Go": 0}}, {"ticks": 3}, {"expect": {"Count": 2}},
        {"restore": "counting"}, {"expect": {"Count": 1}},
        {"ticks": 2}, {"expect": {"Count": 3}}
    ]));
}

#[test]
fn an_equivalence_test_fails_when_the_ports_no_longer_match() {
    let chip = |name: &str| {
        json!({"circuit": name, "ops": [
            {"add": [{"name": "A", "type": "Input"}, {"name": "X", "type": "Output"},
                     {"name": "Y", "type": "Output"}]},
            {"wire": [["A", "X", "Y"]]}
        ]})
    };
    let (ws, _) = edit(&empty(), json!({"edits": [chip("ref"), chip("dut")]}));
    let (ws, _) = edit(
        &ws,
        json!({"circuit": "dut", "ops": [{"tests": [{"name": "same", "equivalent": {"to": "ref"}}]}]}),
    );
    let text = testing::run_suite(&ws, Some("dut"), None).unwrap().text();
    assert!(text.starts_with("1 of 1 tests passed"), "{text}");
    // The tested chip loses an output: the test no longer covers it.
    let (ws, _) = edit(&ws, json!({"circuit": "dut", "ops": [{"remove": ["Y"]}]}));
    let text = testing::run_suite(&ws, Some("dut"), None).unwrap().text();
    assert!(
        text.starts_with("FAILED dut / same: the ports differ"),
        "{text}"
    );
}

#[test]
fn the_roots_tests_follow_a_save_as() {
    let dir = scratch("save-as-tests");
    let mut s = Session::new(WorkspaceStore::in_dir(&dir));
    s.workspace_tool("new", Some("first"), false).unwrap();
    let request = json!({"ops": [
        {"add": [{"name": "A", "type": "Input"}, {"name": "Y", "type": "Output"}]},
        {"wire": [["A", "Y"]]},
        {"tests": [{"name": "wire", "table": {"inputs": ["A"], "outputs": ["Y"], "rows": [[0, 0], [1, 1]]}}]}
    ]});
    s.edit_tool(object(request), None, false).unwrap();
    s.workspace_tool("save", None, false).unwrap();
    s.workspace_tool("save", Some("second"), false).unwrap();
    let out = s.test_tool(None, None).unwrap();
    assert!(out.starts_with("1 of 1 tests passed"), "{out}");
    // And they are in the next save too.
    s.workspace_tool("save", None, false).unwrap();
    let saved = WorkspaceStore::in_dir(&dir).read("second").unwrap();
    assert_eq!(saved.tests.get(&saved.root.id).map(Vec::len), Some(1));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_kept_session_is_not_continued_as_another_program() {
    let dir = scratch("session-off");
    let mut s = Session::new(WorkspaceStore::in_dir(&dir));
    s.workspace_tool("new", Some("m"), false).unwrap();
    let request = json!({"ops": [
        {"add": [{"name": "En", "type": "Input"}, {"name": "one", "type": "Const", "w": 8, "value": 1},
                 {"name": "zero", "type": "Const", "value": 0}, {"name": "inc", "type": "Add", "w": 8},
                 {"name": "r", "type": "Register", "w": 8}, {"name": "Q", "type": "Output", "w": 8}]},
        {"wire": [["r", "inc.a", "Q"], ["one", "inc.b"], ["zero", "inc.cin"], ["inc.sum", "r.d"], ["En", "r.en"]]}
    ]});
    s.edit_tool(object(request), None, false).unwrap();
    let run = |s: &mut Session, script: Value| s.run_tool(None, Some("a"), object(script), None);

    let out = run(&mut s, json!({"steps": [{"set": {"En": 1}}, {"ticks": 5}]})).unwrap();
    assert!(!out.contains("off"), "{out}");
    // Other passes asked for: a new simulation, compiled that way.
    let out = run(&mut s, json!({"off": true, "steps": [{"ticks": 1}]})).unwrap();
    assert!(
        out.contains("was dropped (it was compiled with every pass on)")
            && out.contains("compiled with func_match, lift, words off")
            && out.contains("now at tick 1"),
        "{out}"
    );
    // Without "off" the session goes on as it was compiled, and says so.
    let out = run(&mut s, json!({"steps": [{"ticks": 1}]})).unwrap();
    assert!(
        out.contains("continues at tick 1 (func_match, lift, words off)"),
        "{out}"
    );
    // `"off": false` asks for every pass again.
    let out = run(&mut s, json!({"off": false, "steps": [{"ticks": 1}]})).unwrap();
    assert!(
        out.contains("was dropped (it was compiled with func_match, lift, words off)")
            && out.contains("now at tick 1"),
        "{out}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_pin_past_the_256th_is_refused_not_wrapped() {
    // A chip with 257 one-bit inputs, `P000` to `P256` (as an older file
    // may hold: an edit no longer makes one).
    let ws = wide_chip(1, json!([["In", "w.P255"]]));
    assert_eq!(ws.root.wires.len(), 1);
    assert_eq!(ws.root.wires[0].to.pin, 255);
    for pin in ["w.P256", "w.256"] {
        let e = refused(&ws, json!({"ops": [{"wire": [["In", pin]]}]}));
        assert!(
            e.contains("a wire reaches the first 256 only"),
            "{pin}: {e}"
        );
    }
}

/// `record_audio`: a circuit's speakers, run from power-on and written as
/// a WAV, with what the sound measures.
#[test]
fn record_audio_writes_the_tune_of_a_circuit_and_says_what_it_measures() {
    let dir = scratch("record_audio");
    let mut s = Session::new(WorkspaceStore::in_dir(&dir));
    s.workspace_tool("open_demo", Some("music_box"), false)
        .unwrap();
    let out = dir.join("tune.wav");
    // Four notes: a second of simulated time at the speaker's 400 kHz.
    let text = s
        .record_audio_tool(None, Some(1.0), None, None, &out)
        .unwrap();
    assert!(
        text.contains("recorded 400000 ticks (1.000 s at 400000 Hz) of 1 speaker"),
        "{text}"
    );
    assert!(text.contains("speaker 0: 1 bit, "), "{text}");
    assert!(text.contains("dc offset"), "{text}");
    // E4 (329.6 Hz), F4 (349.2 Hz), G4 (392 Hz): the strongest line of the
    // middle of the recording is one of the tune's.
    assert!(text.contains("middle: strongest"), "{text}");
    let bytes = std::fs::read(&out).unwrap();
    let pcm = crate::audio::wav::decode(&bytes).unwrap();
    assert_eq!((pcm.channels, pcm.sample_rate), (2, 44_100));
    assert_eq!(pcm.frames(), 44_100);
    assert!(pcm.samples.iter().any(|v| v.abs() > 0.2));
    // The same call again writes the same file: the render is
    // deterministic.
    let again = dir.join("again.wav");
    s.record_audio_tool(None, None, Some(400_000), None, &again)
        .unwrap();
    assert_eq!(std::fs::read(&again).unwrap(), bytes);
    // A circuit with no speaker, no length and nonsense are refused.
    let mut empty = Session::new(WorkspaceStore::in_dir(&dir));
    empty.workspace_tool("new", Some("silent"), false).unwrap();
    let e = empty
        .record_audio_tool(None, Some(1.0), None, None, &out)
        .unwrap_err();
    assert!(e.contains("no speaker"), "{e}");
    let e = s
        .record_audio_tool(None, None, None, None, &out)
        .unwrap_err();
    assert!(e.contains("seconds, or ticks"), "{e}");
    let e = s
        .record_audio_tool(None, Some(-1.0), None, None, &out)
        .unwrap_err();
    assert!(e.contains("above 0"), "{e}");
    let e = s
        .record_audio_tool(None, Some(1.0), None, Some(0.0), &out)
        .unwrap_err();
    assert!(e.contains("tick_rate"), "{e}");
    let _ = std::fs::remove_dir_all(dir);
}

/// A speaker's events are its changes: a recording (`record_audio`, the
/// CLI's audio export) begins with the level each one holds, so that a
/// speaker that changes once during it is heard to change, not taken to
/// have been at its new level all along (a silent WAV).
#[test]
fn record_audio_begins_with_the_level_each_speaker_holds() {
    let (ws, _) = edit(
        &empty(),
        json!({"ops": [
            // High for 100 ticks, low for 100.
            {"add": [
                {"name": "clk", "type": "Clock", "period": 200, "duty": 100, "phase": 0},
                {"name": "spk", "type": "Speaker", "clock": 44100}
            ]},
            {"wire": [["clk", "spk"]]}
        ]}),
    );
    for (at, held) in [(40u64, 1u32), (150, 0)] {
        let mut rig = Rig::of(ws.clone()).unwrap();
        rig.run(at);
        let sites = rig.speakers();
        let rec = rig.record_speakers(&sites, 120);
        let change = at.next_multiple_of(100);
        assert_eq!(rec.events, [(0, at, held), (0, change, 1 - held)]);
        let clocks = [44_100.0];
        let pcm = crate::editor::record::render(&sites, &clocks, &rec, 120);
        assert!(pcm.iter().any(|s| s.abs() > 0.05), "the change is heard");
    }
}

/// A speaker that writes an event every tick loses none of them to its
/// ring, however long the run: the recorder reads between chunks no longer
/// than the ring; and a recording of more than two minutes is refused
/// before anything runs.
#[test]
fn record_audio_loses_no_events_and_refuses_hours() {
    let (ws, _) = edit(
        &empty(),
        json!({"ops": [
            {"add": [
                {"name": "clk", "type": "Clock", "period": 2, "duty": 1, "phase": 0},
                {"name": "spk", "type": "Speaker", "clock": 44100}
            ]},
            {"wire": [["clk", "spk"]]}
        ]}),
    );
    let mut rig = Rig::of(ws).unwrap();
    let sites = rig.speakers();
    assert_eq!(sites.len(), 1);
    // 300 000 ticks, an edge on each: far more than the ring's 16 384.
    let rec = rig.record_speakers(&sites, 300_000);
    assert_eq!(rec.lost, 0);
    // The level held at the start (power-on: low), then an edge a tick.
    assert_eq!(rec.events[0], (0, 0, 0));
    assert_eq!(rec.events.len(), 300_001);
    assert!(rec.events[1..].windows(2).all(|w| w[1].1 == w[0].1 + 1));

    let dir = scratch("record_audio_long");
    let mut s = Session::new(WorkspaceStore::in_dir(&dir));
    s.workspace_tool("open_demo", Some("music_box"), false)
        .unwrap();
    let e = s
        .record_audio_tool(None, Some(3600.0), None, None, &dir.join("long.wav"))
        .unwrap_err();
    assert!(e.contains("at most 120 s"), "{e}");
    let e = s
        .record_audio_tool(
            None,
            None,
            Some(400_000_000 * 2),
            None,
            &dir.join("long.wav"),
        )
        .unwrap_err();
    assert!(e.contains("at most 120 s"), "{e}");
    // A folder that is not there yet is made.
    let nested = dir.join("a").join("b").join("tune.wav");
    s.record_audio_tool(None, None, Some(40_000), None, &nested)
        .unwrap();
    assert!(nested.exists());
    let _ = std::fs::remove_dir_all(dir);
}

/// An echo: a terminal whose `rx` is wired to its `tx`, sending every byte
/// that comes in back out while `Take` is 1.
fn echo_terminal(extra: Value) -> WorkspaceDocument {
    let mut parts = vec![
        json!({"name": "tty", "type": "Terminal", "cols": 20, "rows": 4}),
        json!({"name": "Take", "type": "Input"}),
        json!({"name": "send", "type": "And"}),
    ];
    if let Value::Array(more) = extra {
        parts.extend(more);
    }
    let (ws, report) = edit(
        &empty(),
        json!({"edits": [{"ops": [
            {"add": parts},
            {"wire": [["tty.rx", "tty.tx"], ["tty.rx_ready", "send.a"], ["Take", "send.b"],
                      ["send", "tty.tx_write", "tty.rx_take"]]}
        ]}]}),
    );
    assert!(report.build.is_ok(), "{report}");
    ws
}

#[test]
fn a_script_types_into_a_terminal_and_reads_its_text() {
    let ws = echo_terminal(json!([]));
    let paste: String = "0123456789".repeat(500);
    let out = script(
        &ws,
        json!({"steps": [
            {"set": {"Take": 1}},
            {"type": "hello\r\n$ "},
            {"until_text": "$", "max_ticks": 5000},
            {"expect_text": "hello"},
            {"type": "ls", "terminal": "tty"},
            {"ticks": 10},
            {"expect_text": "$ ls"},
            // More than the queue holds (4096): it all goes through, in order.
            {"type": paste.clone()},
            {"type": "END"},
            {"until_text": "END", "max_ticks": 100000},
            {"expect_text": "6789END"}
        ]}),
    );
    assert!(!out.failed, "{}", out.text);
    assert!(
        out.text.contains("typed 9 byte(s) into tty at tick 0"),
        "{}",
        out.text
    );
    assert!(
        out.text.contains("until_text \"$\": shown at tick"),
        "{}",
        out.text
    );

    // A text that is not there fails, and says what is.
    let out = script(
        &ws,
        json!({"steps": [{"set": {"Take": 1}}, {"type": "abc"}, {"ticks": 10},
                         {"expect_text": "xyz"}]}),
    );
    assert!(out.failed);
    assert!(
        out.text
            .contains("expect_text at tick 10: tty does not show \"xyz\"; it shows:\nabc"),
        "{}",
        out.text
    );
    // Not taken: nothing comes back, and `until_text` gives up.
    let out = script(
        &ws,
        json!({"steps": [{"type": "abc"}, {"until_text": "abc", "max_ticks": 3000}]}),
    );
    assert!(out.failed);
    assert!(
        out.text
            .contains("until_text \"abc\": not shown in 3000 ticks"),
        "{}",
        out.text
    );

    // With two terminals, a step says which.
    let two = echo_terminal(json!([{"name": "other", "type": "Terminal"}]));
    let e = script_error(&two, json!({"steps": [{"type": "x"}]}));
    assert!(e.contains("several terminals"), "{e}");
    let e = script_error(&two, json!({"steps": [{"type": "x", "terminal": "Take"}]}));
    assert!(e.contains("\"Take\" is not a terminal"), "{e}");
    let out = script(
        &two,
        json!({"steps": [{"set": {"Take": 1}}, {"type": "x", "terminal": "tty"}, {"ticks": 5},
                         {"expect_text": "x", "terminal": "tty"}]}),
    );
    assert!(!out.failed, "{}", out.text);
}

/// A snapshot keeps the bytes still waiting to go into a terminal: those
/// typed after it do not leak into the run restored from it.
#[test]
fn a_snapshot_keeps_what_waits_to_be_typed() {
    let ws = echo_terminal(json!([]));
    let flood = "x".repeat(4097);
    let out = script(
        &ws,
        json!({"steps": [
            {"set": {"Take": 1}},
            {"type": "hi"},
            {"ticks": 10},
            {"set": {"Take": 0}},
            {"ticks": 1},
            {"snapshot": "before"},
            // The queue (4096) fills, one byte waits outside it.
            {"type": flood},
            {"ticks": 10},
            {"restore": "before"},
            {"set": {"Take": 1}},
            {"type": "!"},
            {"ticks": 50},
            {"expect_text": "hi!"}
        ]}),
    );
    assert!(!out.failed, "{}", out.text);
}

/// `until_text` runs within what the script has left: its own maximum
/// may be more, and the screen is read after the last ticks too.
#[test]
fn until_text_runs_within_the_scripts_budget() {
    let ws = echo_terminal(json!([]));
    let out = script(
        &ws,
        json!({"max_ticks": 100, "steps": [
            {"set": {"Take": 1}},
            {"type": "hi"},
            {"until_text": "hi", "max_ticks": 10000}
        ]}),
    );
    assert!(!out.failed, "{}", out.text);
    assert!(
        out.text.contains("until_text \"hi\": shown at tick"),
        "{}",
        out.text
    );
    // Not shown within the budget: the limit, not a hang.
    let e = script_error(
        &ws,
        json!({"max_ticks": 100, "steps": [
            {"type": "hi"},
            {"until_text": "hi", "max_ticks": 10000}
        ]}),
    );
    assert!(e.contains("limit of ticks (0 left)"), "{e}");
}

/// A reset clears what a terminal shows, even when the circuit sends more
/// after it than before it by the time the screen is read; bytes the ring
/// lost between two reads show as `[...]`, so no text matches across them.
#[test]
fn a_terminal_restarts_with_a_reset_and_marks_what_it_lost() {
    let ws = echo_terminal(json!([]));
    let out = script(
        &ws,
        json!({"steps": [
            {"set": {"Take": 1}},
            {"type": "hello world"},
            {"ticks": 50},
            {"expect_text": "hello world"},
            {"reset": true},
            {"type": "0123456789abcdefghij"},
            {"ticks": 100},
            {"expect_text": "0123456789abcdefghij"}
        ]}),
    );
    assert!(!out.failed, "{}", out.text);
    // As many bytes after the reset as before it.
    let out = script(
        &ws,
        json!({"steps": [
            {"set": {"Take": 1}}, {"type": "abc"}, {"ticks": 10}, {"expect_text": "abc"},
            {"reset": true}, {"type": "xyz"}, {"ticks": 10}, {"expect_text": "xyz"}
        ]}),
    );
    assert!(!out.failed, "{}", out.text);
    // More than the ring holds (8 KiB) sent between two reads, almost all
    // of it sequences that print nothing: what is left of it lands after
    // the text before the gap, with the marker between them.
    let flood = format!("{}END", "\x1b[m".repeat(2800));
    let steps = |want: &str| {
        json!({"steps": [
            {"set": {"Take": 1}},
            {"type": "start"},
            {"ticks": 20},
            {"expect_text": "start"},
            {"type": flood},
            {"ticks": 9000},
            {"expect_text": want}
        ]})
    };
    let out = script(&ws, steps("start\n[...]\n"));
    assert!(!out.failed, "{}", out.text);
    let out = script(&ws, steps("startEND"));
    assert!(out.failed, "no text matches across the gap: {}", out.text);
}

/// NuttX as the riscv-os workspace ships it, through a script: it boots
/// to its prompt and answers; a reset boots it again with nothing of
/// the run before on the screen; a snapshot taken at the prompt and
/// restored after a command gives the prompt back, and the shell answers
/// from there.
#[test]
fn nuttx_on_riscv_os_boots_again_after_a_reset_and_a_restore() {
    let text = include_str!("../../../riscv-os/workspace/manifest.json");
    let ws = crate::editor::workspace::parse_workspace_text("riscv-os", text).unwrap();
    let out = script(
        &ws,
        json!({"max_ticks": 5_000_000, "steps": [
            {"until_text": "nsh>", "max_ticks": 300000},
            {"type": "echo one\r"},
            {"until_text": "one\nnsh>", "max_ticks": 300000},
            {"reset": true},
            {"until_text": "NuttShell", "max_ticks": 300000},
            {"until_text": "nsh>", "max_ticks": 300000},
            {"snapshot": "prompt"},
            {"type": "echo two\r"},
            {"until_text": "two\nnsh>", "max_ticks": 300000},
            {"restore": "prompt"},
            {"type": "echo three\r"},
            {"until_text": "three\nnsh>", "max_ticks": 300000}
        ]}),
    );
    assert!(!out.failed, "{}", out.text);
    // Nothing of the run before the reset shows after it.
    let e = script(
        &ws,
        json!({"max_ticks": 2_000_000, "steps": [
            {"until_text": "nsh>", "max_ticks": 300000},
            {"type": "echo one\r"},
            {"until_text": "one\nnsh>", "max_ticks": 300000},
            {"reset": true},
            {"until_text": "nsh>", "max_ticks": 300000},
            {"expect_text": "one"}
        ]}),
    );
    assert!(e.failed, "{}", e.text);
}
