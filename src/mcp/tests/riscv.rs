//! The committed `riscv` workspace (`riscv/workspace`, built by
//! `riscv/gen/build.py`; `docs/riscv-plan.md`): it loads, and every test
//! stored in it passes. Those are the tests of each chip of the CPU and
//! of the computer, and whole programs run on the root circuit and
//! compared with the reference model (`riscv/model/rv32.py`).

use crate::editor::workspace::parse_workspace_text;
use crate::mcp::testing;

#[test]
fn the_committed_riscv_workspace_passes_its_stored_tests() {
    let text = include_str!("../../../riscv/workspace/manifest.json");
    let ws = parse_workspace_text("riscv", text).expect("the workspace loads");
    let report = testing::run_suite(&ws, None, None).expect("the suite runs");
    assert_eq!(report.failed(), 0, "{}", report.text());
    assert!(
        report.untested.is_empty(),
        "circuits without tests: {:?}",
        report.untested
    );
    // Every chip and the root: none was lost on the way into the file.
    let circuits: std::collections::HashSet<&str> =
        report.results.iter().map(|r| r.circuit.as_str()).collect();
    assert_eq!(circuits.len(), 30, "{circuits:?}");
    assert!(report.results.len() >= 57, "{}", report.text());
}
