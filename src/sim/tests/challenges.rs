//! The build-it challenges: every challenge has a reference solution that
//! passes, wrong circuits fail with the first failing case, and the
//! manifest entries are validated when the catalog loads.

use super::*;
use crate::sim::challenges::{
    Challenge, ChallengeTest, Failure, PRIMITIVE_TYPES, Port, formula_cases, type_name,
};
use crate::sim::demos::{EMBEDDED, MANIFEST_FILE};
use crate::sim::source;

fn challenge(id: &str) -> &'static Challenge {
    demos()
        .challenge(id)
        .unwrap_or_else(|| panic!("no challenge {id}"))
}

/// A circuit written as the root circuit `main` of a version 6 file.
fn circuit(nodes: &str, wires: &str) -> WorkspaceDocument {
    let text = format!(
        r#"{{"format": "gatequest-workspace", "version": 6, "root": "main",
            "circuits": [{{"name": "main", "nodes": [{nodes}], "wires": [{wires}]}}]}}"#
    );
    let file = source::parse(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    source::expand(&file, "tests/challenge", &demos().externals())
        .unwrap_or_else(|e| panic!("{e}\n{text}"))
        .workspace
}

/// The reference solution of each challenge.
fn solution(id: &str) -> WorkspaceDocument {
    match id {
        // The lesson's AND, with ports named as the player's might be: the
        // check finds them by kind.
        "first_light" => circuit(
            r#"{"name": "switch_1", "type": "Input", "at": [0, 80]},
               {"name": "switch_2", "type": "Input", "at": [0, -40]},
               {"name": "and", "type": "And", "at": [200, 20]},
               {"name": "lamp", "type": "Output", "at": [400, 20]}"#,
            r#"["switch_1", "and.a"], ["switch_2", "and.b"], ["and", "lamp"]"#,
        ),
        "and_from_nand" => circuit(
            r#"{"name": "A", "type": "Input", "at": [0, 40]},
               {"name": "B", "type": "Input", "at": [0, -40]},
               {"name": "n1", "type": "Nand", "at": [160, 0]},
               {"name": "n2", "type": "Nand", "at": [320, 0]},
               {"name": "Y", "type": "Output", "at": [480, 0]}"#,
            r#"["A", "n1.a"], ["B", "n1.b"], ["n1", "n2.a", "n2.b"], ["n2", "Y"]"#,
        ),
        "xor_from_nand" => circuit(
            r#"{"name": "A", "type": "Input", "at": [0, 40]},
               {"name": "B", "type": "Input", "at": [0, -40]},
               {"name": "n1", "type": "Nand", "at": [160, 0]},
               {"name": "n2", "type": "Nand", "at": [320, 80]},
               {"name": "n3", "type": "Nand", "at": [320, -80]},
               {"name": "n4", "type": "Nand", "at": [480, 0]},
               {"name": "Y", "type": "Output", "at": [640, 0]}"#,
            r#"["A", "n1.a", "n2.a"], ["B", "n1.b", "n3.a"], ["n1", "n2.b", "n3.b"],
               ["n2", "n4.a"], ["n3", "n4.b"], ["n4", "Y"]"#,
        ),
        "half_adder" => circuit(
            r#"{"name": "A", "type": "Input", "at": [0, 40]},
               {"name": "B", "type": "Input", "at": [0, -40]},
               {"name": "x", "type": "Xor", "at": [160, 40]},
               {"name": "c", "type": "And", "at": [160, -40]},
               {"name": "Sum", "type": "Output", "at": [480, 40]},
               {"name": "Carry", "type": "Output", "at": [480, -40]}"#,
            r#"["A", "x.a", "c.a"], ["B", "x.b", "c.b"], ["x", "Sum"], ["c", "Carry"]"#,
        ),
        // Two half adders (the level's own demo) and an OR.
        "full_adder" => circuit(
            r#"{"name": "A", "type": "Input", "at": [0, 80]},
               {"name": "B", "type": "Input", "at": [0, 0]},
               {"name": "Cin", "type": "Input", "at": [0, -80]},
               {"name": "ha1", "use": "half_adder/half_adder", "at": [160, 40]},
               {"name": "ha2", "use": "half_adder/half_adder", "at": [320, 0]},
               {"name": "o", "type": "Or", "at": [480, -120]},
               {"name": "Sum", "type": "Output", "at": [640, 40]},
               {"name": "Cout", "type": "Output", "at": [640, -40]}"#,
            r#"["A", "ha1.A"], ["B", "ha1.B"], ["ha1.Sum", "ha2.A"], ["Cin", "ha2.B"],
               ["ha1.Carry", "o.a"], ["ha2.Carry", "o.b"], ["ha2.Sum", "Sum"], ["o", "Cout"]"#,
        ),
        // Eight full adders, the carries chained.
        "adder8" => circuit(
            r#"{"name": "A", "type": "Input", "w": 8, "at": [0, 80]},
               {"name": "B", "type": "Input", "w": 8, "at": [0, 0]},
               {"name": "Cin", "type": "Input", "at": [0, -80]},
               {"name": "fa", "use": "full_adder/full_adder", "at": [320, 280],
                "count": 8, "step": [0, -80]},
               {"name": "Sum", "type": "Output", "w": 8, "at": [640, 40]},
               {"name": "Cout", "type": "Output", "at": [640, -40]}"#,
            r#"["A", "fa.A"], ["B", "fa.B"], ["Cin", "fa[0].Cin"],
               ["fa[0..7].Cout", "fa[1..8].Cin"], ["fa.Sum", "Sum"], ["fa[7].Cout", "Cout"]"#,
        ),
        "mux2" => circuit(
            r#"{"name": "A", "type": "Input", "at": [0, 80]},
               {"name": "B", "type": "Input", "at": [0, 0]},
               {"name": "Sel", "type": "Input", "at": [0, -80]},
               {"name": "n", "type": "Not", "at": [160, -80]},
               {"name": "a1", "type": "And", "at": [320, 80]},
               {"name": "a2", "type": "And", "at": [320, -40]},
               {"name": "o", "type": "Or", "at": [480, 0]},
               {"name": "Y", "type": "Output", "at": [640, 0]}"#,
            r#"["Sel", "n", "a2.b"], ["A", "a1.a"], ["n", "a1.b"], ["B", "a2.a"],
               ["a1", "o.a"], ["a2", "o.b"], ["o", "Y"]"#,
        ),
        "decoder2" => circuit(
            r#"{"name": "S", "type": "Input", "w": 2, "at": [0, 0]},
               {"name": "s0", "type": "Split", "w": 2, "lo": 0, "len": 1, "at": [160, 80]},
               {"name": "s1", "type": "Split", "w": 2, "lo": 1, "len": 1, "at": [160, -80]},
               {"name": "n0", "type": "Not", "at": [320, 80]},
               {"name": "n1", "type": "Not", "at": [320, -80]},
               {"name": "y0", "type": "And", "at": [480, 120]},
               {"name": "y1", "type": "And", "at": [480, 40]},
               {"name": "y2", "type": "And", "at": [480, -40]},
               {"name": "y3", "type": "And", "at": [480, -120]},
               {"name": "Y0", "type": "Output", "at": [640, 120]},
               {"name": "Y1", "type": "Output", "at": [640, 40]},
               {"name": "Y2", "type": "Output", "at": [640, -40]},
               {"name": "Y3", "type": "Output", "at": [640, -120]}"#,
            r#"["S", "s0", "s1"], ["s0", "n0", "y1.b", "y3.b"], ["s1", "n1", "y2.a", "y3.a"],
               ["n0", "y0.b", "y2.b"], ["n1", "y0.a", "y1.a"],
               ["y0", "Y0"], ["y1", "Y1"], ["y2", "Y2"], ["y3", "Y3"]"#,
        ),
        // Two NORs with a Delay in the loop (as the level's demo).
        "sr_latch" => circuit(
            r#"{"name": "S", "type": "Input", "at": [0, 40]},
               {"name": "R", "type": "Input", "at": [0, -40]},
               {"name": "nor_s", "type": "Nor", "at": [160, 40]},
               {"name": "nor_r", "type": "Nor", "at": [320, -40]},
               {"name": "state", "type": "Delay", "at": [480, 120]},
               {"name": "Q", "type": "Output", "at": [640, 40]}"#,
            r#"["S", "nor_s.a"], ["state", "nor_s.b", "Q"], ["R", "nor_r.a"],
               ["nor_s", "nor_r.b"], ["nor_r", "state"]"#,
        ),
        // Q = En ? D : Q, through a Delay.
        "d_latch" => circuit(
            r#"{"name": "D", "type": "Input", "at": [0, 40]},
               {"name": "En", "type": "Input", "at": [0, -40]},
               {"name": "m", "type": "Mux", "at": [160, 0]},
               {"name": "state", "type": "Delay", "at": [320, 0]},
               {"name": "Q", "type": "Output", "at": [480, 0]}"#,
            r#"["En", "m.sel"], ["state", "m.a", "Q"], ["D", "m.b"], ["m", "state"]"#,
        ),
        "register4" => circuit(
            r#"{"name": "D", "type": "Input", "w": 4, "at": [0, 40]},
               {"name": "Load", "type": "Input", "at": [0, -40]},
               {"name": "m", "type": "Mux", "w": 4, "at": [160, 0]},
               {"name": "state", "type": "Delay", "w": 4, "at": [320, 0]},
               {"name": "Q", "type": "Output", "w": 4, "at": [480, 0]}"#,
            r#"["Load", "m.sel"], ["state", "m.a", "Q"], ["D", "m.b"], ["m", "state"]"#,
        ),
        "counter4" => counter(1),
        // A Rom of the segment patterns, split into the seven bits.
        "seg7" => circuit(
            &format!(
                r#"{{"name": "D", "type": "Input", "w": 4, "at": [0, 0]}},
                   {SEG7_ROM},
                   {SEGMENTS}"#
            ),
            r#"["D", "rom"], ["rom", "s"], ["s[0]", "a"], ["s[1]", "b"], ["s[2]", "c"],
               ["s[3]", "d"], ["s[4]", "e"], ["s[5]", "f"], ["s[6]", "g"]"#,
        ),
        "count_display" => count_display(9),
        other => panic!("no reference solution for challenge {other}"),
    }
}

/// The digit patterns 0 to 9 in a Rom (bit 0 is segment a) and the Split
/// that takes a word apart.
const SEG7_ROM: &str = r#"{"name": "rom", "type": "Rom", "addr_bits": 4, "w": 7,
    "contents": ["0x3F", "0x06", "0x5B", "0x4F", "0x66", "0x6D", "0x7D", "0x07", "0x7F", "0x6F"],
    "at": [160, 0]},
    {"name": "s", "type": "Split", "w": 7, "lo": "{i}", "len": 1, "at": [320, 240],
     "count": 7, "step": [0, -80]}"#;

/// The segment outputs, in the shape of a digit as the starter has them.
const SEGMENTS: &str = r#"{"name": "a", "type": "Output", "at": [520, 160]},
    {"name": "f", "type": "Output", "at": [440, 80]},
    {"name": "b", "type": "Output", "at": [600, 80]},
    {"name": "g", "type": "Output", "at": [520, 0]},
    {"name": "e", "type": "Output", "at": [440, -80]},
    {"name": "c", "type": "Output", "at": [600, -80]},
    {"name": "d", "type": "Output", "at": [520, -160]}"#;

/// A counter that goes back to 0 after `last`, shown on the digit.
fn count_display(last: u64) -> WorkspaceDocument {
    circuit(
        &format!(
            r#"{{"name": "En", "type": "Input", "at": [0, 0]}},
               {{"name": "one", "type": "Const", "w": 4, "value": 1, "at": [-160, -80]}},
               {{"name": "zero", "type": "Const", "w": 4, "value": 0, "at": [-160, -160]}},
               {{"name": "last", "type": "Const", "w": 4, "value": {last}, "at": [-160, -240]}},
               {{"name": "inc", "type": "Add", "w": 4, "at": [0, -80]}},
               {{"name": "wrap", "type": "Eq", "w": 4, "at": [0, -240]}},
               {{"name": "m", "type": "Mux", "w": 4, "at": [80, -160]}},
               {{"name": "reg", "type": "Register", "w": 4, "at": [120, 0]}},
               {{"name": "Count", "type": "Output", "w": 4, "at": [520, 320]}},
               {SEG7_ROM},
               {SEGMENTS}"#
        ),
        r#"["En", "reg.en"], ["reg", "inc.a", "wrap.a", "Count", "rom"], ["one", "inc.b"],
           ["last", "wrap.b"], ["inc.sum", "m.a"], ["zero", "m.b"], ["wrap", "m.sel"],
           ["m", "reg.d"], ["rom", "s"], ["s[0]", "a"], ["s[1]", "b"], ["s[2]", "c"],
           ["s[3]", "d"], ["s[4]", "e"], ["s[5]", "f"], ["s[6]", "g"]"#,
    )
}

/// A Register fed its own value plus `step`.
fn counter(step: u64) -> WorkspaceDocument {
    circuit(
        &format!(
            r#"{{"name": "En", "type": "Input", "at": [0, 0]}},
               {{"name": "one", "type": "Const", "w": 4, "value": {step}, "at": [0, -80]}},
               {{"name": "inc", "type": "Add", "w": 4, "at": [160, -40]}},
               {{"name": "reg", "type": "Register", "w": 4, "at": [320, 0]}},
               {{"name": "Count", "type": "Output", "w": 4, "at": [480, 0]}}"#
        ),
        r#"["En", "reg.en"], ["reg", "inc.a", "Count"], ["one", "inc.b"], ["inc.sum", "reg.d"]"#,
    )
}

fn case(f: Option<Failure>) -> crate::sim::challenges::FailedCase {
    match f {
        Some(Failure::Case(c)) => *c,
        other => panic!("expected a failing case, got {other:?}"),
    }
}

fn names(signals: &[crate::sim::challenges::Signal]) -> Vec<(String, u64)> {
    signals.iter().map(|s| (s.name.clone(), s.value)).collect()
}

fn pairs(list: &[(&str, u64)]) -> Vec<(String, u64)> {
    list.iter().map(|(n, v)| (n.to_string(), *v)).collect()
}

#[test]
fn levels_one_to_seven_have_challenges() {
    let catalog = demos();
    for level in 1..=7 {
        assert!(
            catalog.challenges.iter().any(|c| c.level == level),
            "level {level} has no challenge"
        );
    }
    // In level order, at known levels, with briefs and starters.
    assert!(
        catalog
            .challenges
            .windows(2)
            .all(|w| w[0].level <= w[1].level)
    );
    for c in &catalog.challenges {
        assert!(catalog.levels.iter().any(|l| l.level == c.level));
        assert!(!c.brief.is_empty() && !c.title.is_empty());
        // Every challenge helps: hints, and the demo that shows it built.
        // (A guided challenge's steps are its hints.)
        assert!(
            c.hints.len() >= 2 || !c.guide.is_empty(),
            "{} needs hints",
            c.id
        );
        let demo = c
            .demo
            .as_deref()
            .unwrap_or_else(|| panic!("{} has no demo", c.id));
        assert!(catalog.get(demo).is_some(), "{}: {demo}", c.id);
        assert!(!c.inputs.is_empty() && !c.outputs.is_empty(), "{}", c.id);
        // The starter is just the labelled ports.
        assert!(c.starter.root.nodes.iter().all(|n| n.kind.is_port()));
        assert!(c.starter.root.wires.is_empty());
        assert!(c.starter.definitions.is_empty());
        assert!(
            catalog
                .challenge_for_workspace(&c.workspace_name())
                .is_some()
        );
        assert!(
            catalog
                .get(&c.id)
                .is_none_or(|d| d.id != c.workspace_name())
        );
    }
}

#[test]
fn every_reference_solution_passes() {
    for c in &demos().challenges {
        let report = c.check(&solution(&c.id));
        assert!(report.passed(), "{}: {}", c.id, report.summary());
        assert!(report.cases > 0);
        assert!(
            report.summary().starts_with("Passed"),
            "{}",
            report.summary()
        );
    }
}

#[test]
fn every_starter_fails() {
    for c in &demos().challenges {
        let report = c.check(&c.starter);
        assert!(!report.passed(), "{}: the empty starter passed", c.id);
        // A starter with its ports fails on a case; one whose ports the
        // player places (the first lesson) fails for want of them.
        assert!(
            matches!(report.failure, Some(Failure::Case(_)))
                || (c.ports_by_kind && matches!(report.failure, Some(Failure::Placed(_)))),
            "{}: {}",
            c.id,
            report.summary()
        );
    }
}

#[test]
fn a_wrong_half_adder_shows_the_first_failing_row() {
    let c = challenge("half_adder");
    // OR for the carry: wrong on the second row.
    let wrong = circuit(
        r#"{"name": "A", "type": "Input", "at": [0, 40]},
           {"name": "B", "type": "Input", "at": [0, -40]},
           {"name": "x", "type": "Xor", "at": [160, 40]},
           {"name": "c", "type": "Or", "at": [160, -40]},
           {"name": "Sum", "type": "Output", "at": [480, 40]},
           {"name": "Carry", "type": "Output", "at": [480, -40]}"#,
        r#"["A", "x.a", "c.a"], ["B", "x.b", "c.b"], ["x", "Sum"], ["c", "Carry"]"#,
    );
    let report = c.check(&wrong);
    assert_eq!(report.cases, 2);
    let f = case(report.failure.clone());
    assert_eq!(f.case, 2);
    assert_eq!(f.tick, None);
    assert_eq!(names(&f.inputs), pairs(&[("A", 0), ("B", 1)]));
    assert_eq!(names(&f.expected), pairs(&[("Sum", 1), ("Carry", 0)]));
    assert_eq!(names(&f.got), pairs(&[("Sum", 1), ("Carry", 1)]));
    assert_eq!(
        report.summary(),
        "Case 2: inputs A=0, B=1; expected Sum=1, Carry=0, got Sum=1, Carry=1."
    );
}

#[test]
fn a_wrong_adder_fails_on_a_sample() {
    let c = challenge("adder8");
    // Every full adder gets Cin: no carry chain.
    let wrong = circuit(
        r#"{"name": "A", "type": "Input", "w": 8, "at": [0, 80]},
           {"name": "B", "type": "Input", "w": 8, "at": [0, 0]},
           {"name": "Cin", "type": "Input", "at": [0, -80]},
           {"name": "fa", "use": "full_adder/full_adder", "at": [320, 280],
            "count": 8, "step": [0, -80]},
           {"name": "Sum", "type": "Output", "w": 8, "at": [640, 40]},
           {"name": "Cout", "type": "Output", "w": 8, "at": [640, -40]}"#,
        r#"["A", "fa.A"], ["B", "fa.B"], ["Cin", "fa.Cin"], ["fa.Sum", "Sum"]"#,
    );
    // Cout is 8 bits wide here: the ports are checked first.
    let report = c.check(&wrong);
    assert!(
        matches!(&report.failure, Some(Failure::Port(p)) if p.contains("Cout")),
        "{}",
        report.summary()
    );
    let wrong = circuit(
        r#"{"name": "A", "type": "Input", "w": 8, "at": [0, 80]},
           {"name": "B", "type": "Input", "w": 8, "at": [0, 0]},
           {"name": "Cin", "type": "Input", "at": [0, -80]},
           {"name": "fa", "use": "full_adder/full_adder", "at": [320, 280],
            "count": 8, "step": [0, -80]},
           {"name": "Sum", "type": "Output", "w": 8, "at": [640, 40]},
           {"name": "Cout", "type": "Output", "at": [640, -40]}"#,
        r#"["A", "fa.A"], ["B", "fa.B"], ["Cin", "fa.Cin"], ["fa.Sum", "Sum"],
           ["fa[7].Cout", "Cout"]"#,
    );
    let report = c.check(&wrong);
    let f = case(report.failure.clone());
    // All-zero and all-ones pass (every bit then carries the same); the
    // first random sample does not.
    assert_eq!(f.case, 3);
    let input = |n: &str| f.inputs.iter().find(|s| s.name == n).unwrap().value;
    let total = input("A") + input("B") + input("Cin");
    assert_eq!(
        names(&f.expected),
        pairs(&[("Sum", total & 0xFF), ("Cout", total >> 8)])
    );
    assert_ne!(f.expected, f.got);
    assert!(
        report.summary().starts_with("Case 3: inputs A="),
        "{}",
        report.summary()
    );
}

#[test]
fn a_latch_without_memory_fails_on_the_hold_step() {
    // Q wired straight to S: right until S drops.
    let c = challenge("sr_latch");
    let wrong = circuit(
        r#"{"name": "S", "type": "Input", "at": [0, 40]},
           {"name": "R", "type": "Input", "at": [0, -40]},
           {"name": "Q", "type": "Output", "at": [480, 0]}"#,
        r#"["S", "Q"]"#,
    );
    let f = case(c.check(&wrong).failure);
    assert_eq!(f.case, 4);
    assert_eq!(f.tick, Some(12));
    assert_eq!(names(&f.inputs), pairs(&[("S", 0), ("R", 0)]));
    assert_eq!(names(&f.expected), pairs(&[("Q", 1)]));
    assert_eq!(names(&f.got), pairs(&[("Q", 0)]));

    // A D latch that is always transparent.
    let c = challenge("d_latch");
    let wrong = circuit(
        r#"{"name": "D", "type": "Input", "at": [0, 40]},
           {"name": "En", "type": "Input", "at": [0, -40]},
           {"name": "Q", "type": "Output", "at": [480, 0]}"#,
        r#"["D", "Q"]"#,
    );
    assert_eq!(case(c.check(&wrong).failure).case, 5);

    // A D latch around the SrLatch primitive is allowed and passes.
    let with_sr = circuit(
        r#"{"name": "D", "type": "Input", "at": [0, 40]},
           {"name": "En", "type": "Input", "at": [0, -40]},
           {"name": "nd", "type": "Not", "at": [160, -80]},
           {"name": "s", "type": "And", "at": [320, 40]},
           {"name": "r", "type": "And", "at": [320, -40]},
           {"name": "l", "type": "SrLatch", "at": [480, 0]},
           {"name": "Q", "type": "Output", "at": [640, 0]}"#,
        r#"["D", "s.a", "nd"], ["En", "s.b", "r.b"], ["nd", "r.a"], ["s", "l.s"], ["r", "l.r"],
           ["l", "Q"]"#,
    );
    let report = c.check(&with_sr);
    assert!(report.passed(), "{}", report.summary());
}

/// The display challenges: a wrong pattern fails on its digit, and a
/// counter that does not wrap after 9 fails when it should.
#[test]
fn a_wrong_digit_and_a_counter_that_does_not_wrap_fail() {
    let seg7 = challenge("seg7");
    let wrong = circuit(
        &format!(
            r#"{{"name": "D", "type": "Input", "w": 4, "at": [0, 0]}},
               {},
               {SEGMENTS}"#,
            // 7 lights f as well, as some displays draw it.
            SEG7_ROM.replace("\"0x07\"", "\"0x27\"")
        ),
        r#"["D", "rom"], ["rom", "s"], ["s[0]", "a"], ["s[1]", "b"], ["s[2]", "c"],
           ["s[3]", "d"], ["s[4]", "e"], ["s[5]", "f"], ["s[6]", "g"]"#,
    );
    let failed = case(seg7.check(&wrong).failure);
    assert_eq!(names(&failed.inputs), pairs(&[("D", 7)]));
    let got: Vec<_> = failed.got.iter().filter(|s| s.name == "f").collect();
    assert_eq!(got[0].value, 1);

    let shown = challenge("count_display");
    // Wraps after 15: right up to 9, wrong at the step after.
    let failed = case(shown.check(&count_display(15)).failure);
    assert!(failed.tick.is_some());
    let count = failed.got.iter().find(|s| s.name == "Count").unwrap();
    assert_eq!(count.value, 10);
    // The digit alone is not enough: the plain 4-bit counter has no
    // segments wired.
    assert!(!shown.check(&counter(1)).passed());
}

/// The first lesson played on documents: each step ticks as the circuit
/// grows, the Output's log only counts once it is built, and the check
/// finds the ports by kind.
#[test]
fn the_first_lesson_runs_step_by_step() {
    use crate::sim::challenges::guide;
    let lesson = challenge("first_light");
    assert!(lesson.ports_by_kind);
    assert_eq!(lesson.guide.len(), 7);
    assert_eq!(
        demos().challenges[0].id,
        "first_light",
        "the track starts with it"
    );
    let steps = &lesson.guide;
    let built = [
        // Nothing yet.
        ("", ""),
        (r#"{"name": "i1", "type": "Input", "at": [0, 80]}"#, ""),
        (
            r#"{"name": "i1", "type": "Input", "at": [0, 80]},
               {"name": "i2", "type": "Input", "at": [0, -40]}"#,
            "",
        ),
        (
            r#"{"name": "i1", "type": "Input", "at": [0, 80]},
               {"name": "i2", "type": "Input", "at": [0, -40]},
               {"name": "g", "type": "And", "at": [200, 20]}"#,
            "",
        ),
        (
            r#"{"name": "i1", "type": "Input", "at": [0, 80]},
               {"name": "i2", "type": "Input", "at": [0, -40]},
               {"name": "g", "type": "And", "at": [200, 20]},
               {"name": "o", "type": "Output", "at": [400, 20]}"#,
            "",
        ),
        (
            r#"{"name": "i1", "type": "Input", "at": [0, 80]},
               {"name": "i2", "type": "Input", "at": [0, -40]},
               {"name": "g", "type": "And", "at": [200, 20]},
               {"name": "o", "type": "Output", "at": [400, 20]}"#,
            r#"["i1", "g.a"], ["i2", "g.b"]"#,
        ),
    ];
    for (n, (nodes, wires)) in built.iter().enumerate() {
        let ws = circuit(nodes, wires);
        assert_eq!(
            guide::current(steps, &ws.root, &[]),
            Some(n),
            "{nodes} {wires}"
        );
        assert!(!guide::watching(steps, &ws.root));
    }
    // Only one AND input wired: step 5 is not met yet.
    let half = circuit(built[5].0, r#"["i1", "g.a"], ["i1", "g.b"]"#);
    assert!(
        !steps[4].when.met(&half.root, &[]),
        "both pins from one Input are not two Inputs"
    );
    let one_pin = circuit(built[5].0, r#"["i1", "g.a"]"#);
    assert!(!steps[4].when.met(&one_pin.root, &[]));
    // The parts bar points at what is missing.
    let empty = circuit("", "");
    assert_eq!(steps[0].when.part_to_place(&empty.root), Some("Input"));
    assert_eq!(steps[2].when.part_to_place(&empty.root), Some("And"));
    assert_eq!(steps[4].when.part_to_place(&empty.root), None);

    // Built: the log starts counting; light it, then dark again.
    let done = circuit(built[5].0, r#"["i1", "g.a"], ["i2", "g.b"], ["g", "o"]"#);
    assert!(guide::watching(steps, &done.root));
    assert_eq!(guide::current(steps, &done.root, &[0]), Some(6));
    assert_eq!(guide::current(steps, &done.root, &[0, 1]), Some(6));
    assert_eq!(guide::current(steps, &done.root, &[0, 1, 0]), None);
    assert!(guide::met(steps, &done.root, &[1, 0]).iter().all(|&m| m));
    let report = lesson.check(&done);
    assert!(report.passed(), "{}", report.summary());

    // Steps never block: the wires before the Output still tick step 5.
    let early = circuit(built[3].0, r#"["i1", "g.a"], ["i2", "g.b"]"#);
    assert_eq!(
        guide::met(steps, &early.root, &[]),
        [true, true, true, false, true, false, false]
    );

    // An OR in place of the AND: the guide is not met and the check fails.
    let or = circuit(
        &built[5].0.replace(r#""type": "And""#, r#""type": "Or""#),
        r#"["i1", "g.a"], ["i2", "g.b"], ["g", "o"]"#,
    );
    assert_eq!(guide::current(steps, &or.root, &[1, 0]), Some(2));
    assert!(matches!(lesson.check(&or).failure, Some(Failure::Case(_))));
    // A third Input: the check says what it needs.
    let extra = circuit(
        &format!(
            r#"{}, {{"name": "i3", "type": "Input", "at": [0, -160]}}"#,
            built[5].0
        ),
        r#"["i1", "g.a"], ["i2", "g.b"], ["g", "o"]"#,
    );
    let Some(Failure::Placed(why)) = lesson.check(&extra).failure else {
        panic!("a placement failure");
    };
    assert_eq!(
        why,
        "it needs 2 Inputs and 1 Output, and has 3 Inputs and 1 Output"
    );
}

#[test]
fn a_counter_that_counts_by_two_fails() {
    let c = challenge("counter4");
    let f = case(c.check(&counter(2)).failure);
    assert_eq!(f.case, 3);
    assert_eq!(f.tick, Some(4));
    assert_eq!(names(&f.expected), pairs(&[("Count", 1)]));
    assert_eq!(names(&f.got), pairs(&[("Count", 2)]));
    assert_eq!(names(&f.inputs), pairs(&[("En", 1)]));
}

#[test]
fn parts_outside_the_rules_are_refused() {
    // XOR from NAND, built with an XOR.
    let c = challenge("xor_from_nand");
    let cheat = circuit(
        r#"{"name": "A", "type": "Input", "at": [0, 40]},
           {"name": "B", "type": "Input", "at": [0, -40]},
           {"name": "x", "type": "Xor", "at": [160, 0]},
           {"name": "Y", "type": "Output", "at": [480, 0]}"#,
        r#"["A", "x.a"], ["B", "x.b"], ["x", "Y"]"#,
    );
    let report = c.check(&cheat);
    match &report.failure {
        Some(Failure::Part { part, circuit, .. }) => {
            assert_eq!(part, "XOR");
            assert_eq!(*circuit, None);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        report.summary(),
        "Not allowed here: XOR. Only NAND (and the ports)."
    );
    // Hidden in a chip: the gates demo's XOR definition is an Xor inside.
    let chip = circuit(
        r#"{"name": "A", "type": "Input", "at": [0, 40]},
           {"name": "B", "type": "Input", "at": [0, -40]},
           {"name": "x", "use": "gates/xor", "at": [160, 0]},
           {"name": "Y", "type": "Output", "at": [480, 0]}"#,
        r#"["A", "x.A"], ["B", "x.B"], ["x", "Y"]"#,
    );
    let report = c.check(&chip);
    assert!(
        matches!(&report.failure, Some(Failure::Part { circuit: Some(c), .. }) if c == "XOR"),
        "{}",
        report.summary()
    );
    // NAND chips are fine: the universal demo's NAND-only XOR.
    let nand_chip = circuit(
        r#"{"name": "A", "type": "Input", "at": [0, 40]},
           {"name": "B", "type": "Input", "at": [0, -40]},
           {"name": "x", "use": "universal/xor", "at": [160, 0]},
           {"name": "Y", "type": "Output", "at": [480, 0]}"#,
        r#"["A", "x.A"], ["B", "x.B"], ["x", "Y"]"#,
    );
    let report = c.check(&nand_chip);
    assert!(report.passed(), "{}", report.summary());

    // The level's own demo, placed as a chip, is the answer: refused.
    let c = challenge("full_adder");
    let demo_chip = circuit(
        r#"{"name": "A", "type": "Input", "at": [0, 80]},
           {"name": "B", "type": "Input", "at": [0, 0]},
           {"name": "Cin", "type": "Input", "at": [0, -80]},
           {"name": "fa", "use": "full_adder/full_adder", "at": [160, 0]},
           {"name": "Sum", "type": "Output", "at": [480, 40]},
           {"name": "Cout", "type": "Output", "at": [480, -40]}"#,
        r#"["A", "fa.A"], ["B", "fa.B"], ["Cin", "fa.Cin"], ["fa.Sum", "Sum"],
           ["fa.Cout", "Cout"]"#,
    );
    let report = c.check(&demo_chip);
    assert!(
        matches!(&report.failure, Some(Failure::Part { part, .. })
            if part == "the Full adder chip"),
        "{}",
        report.summary()
    );
    // And the Add primitive.
    let c = challenge("adder8");
    let add = circuit(
        r#"{"name": "A", "type": "Input", "w": 8, "at": [0, 80]},
           {"name": "B", "type": "Input", "w": 8, "at": [0, 0]},
           {"name": "Cin", "type": "Input", "at": [0, -80]},
           {"name": "add", "type": "Add", "w": 8, "at": [160, 0]},
           {"name": "Sum", "type": "Output", "w": 8, "at": [480, 40]},
           {"name": "Cout", "type": "Output", "at": [480, -40]}"#,
        r#"["A", "add.a"], ["B", "add.b"], ["Cin", "add.cin"], ["add.sum", "Sum"],
           ["add.cout", "Cout"]"#,
    );
    assert!(matches!(
        c.check(&add).failure,
        Some(Failure::Part { part, .. }) if part == "ADD"
    ));

    // What the parts bar greys out.
    let c = challenge("xor_from_nand");
    assert!(c.allows_kind(&GateKind::Nand { w: 1 }));
    assert!(c.allows_kind(&GateKind::Input { w: 1 }));
    assert!(!c.allows_kind(&GateKind::And { w: 1 }));
    let catalog = demos();
    assert!(!c.allows_chip(&catalog.get("universal").unwrap().workspace));
    let c = challenge("adder8");
    assert!(c.allows_chip(&catalog.get("full_adder").unwrap().workspace));
    assert!(!c.allows_chip(&catalog.get("ripple_adder").unwrap().workspace));
    assert!(c.allows_kind(&GateKind::Xor { w: 1 }));
    assert!(!c.allows_kind(&GateKind::Add { w: 8 }));
    assert_eq!(
        c.parts_rule().as_deref(),
        Some("No ADD, the 8-bit ripple-carry adder chip")
    );
}

#[test]
fn missing_ports_and_loops_are_explained() {
    let c = challenge("half_adder");
    // "Carry" relabelled.
    let renamed = circuit(
        r#"{"name": "A", "type": "Input", "at": [0, 40]},
           {"name": "B", "type": "Input", "at": [0, -40]},
           {"name": "Sum", "type": "Output", "at": [480, 40]},
           {"name": "C", "type": "Output", "at": [480, -40]}"#,
        "",
    );
    let report = c.check(&renamed);
    assert_eq!(
        report.failure,
        Some(Failure::Port("there is no output \"Carry\"".into()))
    );
    // A loop of gates with no state in it.
    let looped = circuit(
        r#"{"name": "A", "type": "Input", "at": [0, 40]},
           {"name": "B", "type": "Input", "at": [0, -40]},
           {"name": "x", "type": "Xor", "at": [160, 40]},
           {"name": "Sum", "type": "Output", "at": [480, 40]},
           {"name": "Carry", "type": "Output", "at": [480, -40]}"#,
        r#"["A", "x.a"], ["x", "x.b", "Sum"]"#,
    );
    let report = c.check(&looped);
    assert!(
        matches!(&report.failure, Some(Failure::Build(e)) if e.contains("loop")),
        "{}",
        report.summary()
    );
}

#[test]
fn formula_cases_are_exhaustive_or_seeded() {
    let ports = [
        Port {
            name: "A".into(),
            w: 2,
        },
        Port {
            name: "C".into(),
            w: 1,
        },
    ];
    let all: Vec<Vec<u64>> = formula_cases(&ports, None, 0).collect();
    assert_eq!(all.len(), 8);
    assert_eq!(all[0], [0, 0]);
    assert_eq!(all[1], [1, 0]);
    assert_eq!(all[4], [0, 1]);
    assert_eq!(all[7], [3, 1]);
    let wide = [
        Port {
            name: "A".into(),
            w: 8,
        },
        Port {
            name: "B".into(),
            w: 8,
        },
    ];
    let cases = |n: u32, seed: u64| formula_cases(&wide, Some(n), seed).collect::<Vec<_>>();
    let a = cases(50, 95);
    assert_eq!(a.len(), 52, "all-zero, all-ones and the samples");
    assert_eq!(a[0], [0, 0]);
    assert_eq!(a[1], [255, 255]);
    assert_eq!(a, cases(50, 95), "the same every time");
    assert_ne!(a, cases(50, 96));
    // Cases are made as they are asked for: the most samples a test can
    // name cost nothing until they run (a list of them all would not fit).
    let first: Vec<Vec<u64>> = formula_cases(&wide, Some(u32::MAX), 95).take(52).collect();
    assert_eq!(first, a, "and the first cases do not depend on the count");
    assert!(a.iter().flatten().all(|&v| v <= 255));
    // The 8-bit adder's test samples instead of trying 2^17 cases.
    assert!(matches!(
        challenge("adder8").test,
        ChallengeTest::Formula {
            samples: Some(_),
            ..
        }
    ));
}

/// A formula's expected value is cut to the width of the output it names,
/// also when an input has the same label and another width (the editor
/// allows an input and an output of one label).
#[test]
fn a_formula_expectation_has_the_width_of_the_output_not_of_an_input_of_its_name() {
    use crate::sim::challenges::{Port, PortTest, load_test};
    let mut d = CircuitDocument::new("c");
    let at = Vec2::new;
    d.add(DocNode::labeled(
        GateKind::Input { w: 1 },
        at(-100.0, 60.0),
        "A",
    ));
    let k = d.add(DocNode::new(
        GateKind::Const { w: 8, value: 255 },
        at(-100.0, 0.0),
    ));
    let out = d.add(DocNode::labeled(
        GateKind::Output { w: 8 },
        at(100.0, 0.0),
        "A",
    ));
    d.connect(k, 0, out, 0);
    let ws = WorkspaceDocument::new(d);
    let design = crate::sim::netlist::design_of(&ws).expect("design");
    let program = logi_sim::compile::compile(&design, &logi_sim::compile::Options::default())
        .expect("compiles");
    let (inputs, outputs) = (
        [Port {
            name: "A".into(),
            w: 1,
        }],
        [Port {
            name: "A".into(),
            w: 8,
        }],
    );
    let test = load_test(
        serde_json::json!({"formula": {"expect": {"A": "255"}}}),
        &inputs,
        &outputs,
    )
    .expect("a test");
    let report = PortTest {
        inputs: &inputs,
        outputs: &outputs,
        test: &test,
    }
    .run(logi_sim::sim::Sim::new(std::sync::Arc::new(program)));
    assert!(report.failure.is_none(), "{:?}", report.failure);
}

/// A test that checks nothing passes on any circuit: a table with no
/// outputs is refused, as a formula or a sequence that expects nothing is.
#[test]
fn a_table_that_checks_no_outputs_is_refused() {
    use crate::sim::challenges::{Port, load_test};
    let (inputs, outputs) = (
        [Port {
            name: "A".into(),
            w: 1,
        }],
        [Port {
            name: "Y".into(),
            w: 1,
        }],
    );
    let e = load_test(
        serde_json::json!({"table": {"inputs": ["A"], "outputs": [], "rows": [[0], [1]]}}),
        &inputs,
        &outputs,
    )
    .unwrap_err();
    assert_eq!(e, "the table checks no outputs");
    load_test(
        serde_json::json!({"table": {"inputs": ["A"], "outputs": ["Y"], "rows": [[0, 1], [1, 0]]}}),
        &inputs,
        &outputs,
    )
    .expect("a table that checks an output");
}

#[test]
fn primitive_type_names_cover_every_part() {
    for (_, kinds) in GateKind::palette(1) {
        for kind in kinds {
            let name = type_name(&kind).unwrap();
            assert!(PRIMITIVE_TYPES.contains(&name.as_str()), "{name}");
        }
    }
    assert_eq!(type_name(&GateKind::SrLatch).as_deref(), Some("SrLatch"));
    assert_eq!(
        type_name(&GateKind::SubCircuit {
            definition: Uuid::nil()
        }),
        None
    );
}

/// Load the catalog with `edit` applied to the manifest's text.
fn load_with(edit: impl Fn(String) -> String) -> Result<DemoCatalog, String> {
    let read = |file: &str| -> Result<String, String> {
        let text = EMBEDDED
            .iter()
            .find(|(n, _)| *n == file)
            .map(|(_, t)| t.to_string())
            .ok_or_else(|| format!("no {file}"))?;
        Ok(if file == MANIFEST_FILE {
            edit(text)
        } else {
            text
        })
    };
    DemoCatalog::load(read, |file| {
        crate::sim::demos::GALLERY_EMBEDDED
            .iter()
            .find(|(n, _)| *n == file)
            .map(|(_, t)| t.to_string())
            .ok_or_else(|| format!("no {file}"))
    })
}

#[test]
fn bad_challenge_entries_are_refused_with_a_message() {
    assert!(load_with(|t| t).is_ok());
    let cases: [(&str, &str, &str); 12] = [
        (
            r#""ports": "by_kind""#,
            r#""ports": "by_name""#,
            "\"ports\": \"by_name\" is not \"by_kind\"",
        ),
        (
            r#""Input": 2}}},"#,
            r#""Inputt": 2}}},"#,
            "\"Inputt\" is not a primitive type",
        ),
        (
            r#""demo": "half_adder""#,
            r#""demo": "half_adderr""#,
            "no demo or gallery item \"half_adderr\"",
        ),
        (
            r#""Sum = A XOR B, Carry = A AND B.""#,
            r#""  ""#,
            "a hint is empty",
        ),
        (
            r#""allowed": ["Nand"]"#,
            r#""allowed": ["Nandd"]"#,
            "not a primitive type",
        ),
        (
            r#""forbidden": ["Add", "half_adder/half_adder"]"#,
            r#""forbidden": ["Add", "half_adder/nope"]"#,
            "no circuit \"half_adder/nope\"",
        ),
        (
            r#""Sum": "A ^ B ^ Cin""#,
            r#""Sum": "A ^ X""#,
            "no input \"X\"",
        ),
        (
            r#""Sum": "A ^ B ^ Cin""#,
            r#""Sum": "A ^""#,
            "unexpected end",
        ),
        (r#", "samples": 300"#, "", "too many to try them all"),
        (
            r#"[0, 1, 1, 0], [1, 0"#,
            r#"[0, 1, 1], [1, 0"#,
            "row 2 has 3 values",
        ),
        (
            r#""id": "mux2",
      "level": 4"#,
            r#""id": "mux2",
      "level": 40"#,
            "level 40 is not in",
        ),
        (
            r#"{"set": {"R": 1}, "ticks": 3, "expect": {"Q": 0}}"#,
            r#"{"set": {"R": 1}, "ticks": 3, "expect": {"Qx": 0}}"#,
            "no output \"Qx\"",
        ),
    ];
    for (from, to, message) in cases {
        let e = load_with(|t| {
            assert!(t.contains(from), "{from}");
            t.replacen(from, to, 1)
        })
        .err()
        .unwrap_or_else(|| panic!("{to} loaded"));
        assert!(e.contains(message), "{e}");
        assert!(e.starts_with("challenge \""), "{e}");
    }
    // A manifest without challenges still loads.
    let catalog = load_with(|t| {
        let at = t.find(",\n  \"challenges\"").unwrap();
        format!("{}\n}}\n", &t[..at])
    })
    .unwrap();
    assert!(catalog.challenges.is_empty());
}
