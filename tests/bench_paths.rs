//! `gatequest bench` and the `scenes` program that `cargo xtask perf
//! scenes` drives are two front ends of one runner
//! (`gate_quest::workbench::scenes`): on the quick tier they give the same
//! scenes, with the same status, metric and unit, in the same result format.
//!
//! The `gatequest` binary runs for real; the xtask side is the call the
//! `scenes` program makes (`perf/src/bin/scenes.rs`: its arguments, to
//! `cli::main`). Both run at a tiny scale with one repetition, so the test
//! checks what is measured and how it is reported, not how fast.
//!
//! Native only, as the runner is.
#![cfg(not(target_arch = "wasm32"))]

use std::path::Path;
use std::process::{Command, ExitCode};

use serde_json::Value;

fn read(path: &Path) -> Value {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).expect("a result file")
}

/// Per scene: status, metric, unit, and the reason of a skip.
fn shape(result: &Value) -> Vec<(String, Value, Value, Value, Value)> {
    let scenes = result["scenes"].as_object().expect("scenes by id");
    scenes
        .iter()
        .map(|(id, s)| {
            (
                id.clone(),
                s["status"].clone(),
                s["metric"].clone(),
                s["unit"].clone(),
                s["reason"].clone(),
            )
        })
        .collect()
}

#[test]
fn gatequest_bench_and_the_xtask_runner_agree_on_the_quick_tier() {
    let dir = std::env::temp_dir().join(format!("gq-bench-paths-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (cli_out, xtask_out) = (dir.join("gatequest.json"), dir.join("scenes.json"));
    let tiny = ["--tier", "quick", "--scale", "0.001", "--reps", "1"];

    let status = Command::new(env!("CARGO_BIN_EXE_gatequest"))
        .arg("bench")
        .args(tiny)
        .arg("--out")
        .arg(&cli_out)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .expect("gatequest runs");
    assert!(status.success(), "gatequest bench: {status}");

    let mut args: Vec<String> = vec!["run".into()];
    args.extend(tiny.iter().map(|s| s.to_string()));
    args.extend(["--out".into(), xtask_out.display().to_string()]);
    assert_eq!(
        gate_quest::workbench::scenes::cli::main(&args),
        ExitCode::SUCCESS
    );

    let (a, b) = (read(&cli_out), read(&xtask_out));
    for key in ["schema", "kind", "tier", "scale"] {
        assert_eq!(a[key], b[key], "{key}");
    }
    let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    assert_eq!(keys(&a), keys(&b), "the same result format");
    let (sa, sb) = (shape(&a), shape(&b));
    assert!(sa.len() >= 40, "{} quick scenes", sa.len());
    assert_eq!(sa, sb);
    let _ = std::fs::remove_dir_all(&dir);
}
