//! `bench`: the scene runner (`gate_quest::workbench::scenes`,
//! docs/performance.md "Scenes"), the same one `cargo xtask perf scenes`
//! drives, with an A/B mode against another `gatequest` binary.
//!
//! ```text
//! gatequest bench [run] [--tier T] [--filter F] [--reps N] [--rounds N] [--out FILE] ...
//! gatequest bench list|compare|merge|calibrate|history-line ...
//! gatequest bench --ab <other gatequest> [--rounds N] [run options]
//! ```

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use gate_quest::workbench::scenes::cli;

/// The runner's own commands.
const COMMANDS: [&str; 6] = [
    "list",
    "run",
    "compare",
    "merge",
    "calibrate",
    "history-line",
];

/// Turn `gatequest bench ...` into the runner's arguments: a command
/// first (`run` when none is given), `--json` passed on to `run`.
pub fn runner_args(rest: &[String], json: bool) -> Vec<String> {
    let mut args: Vec<String> = match rest.first() {
        Some(c) if COMMANDS.contains(&c.as_str()) => rest.to_vec(),
        _ => std::iter::once("run".to_string())
            .chain(rest.iter().cloned())
            .collect(),
    };
    if json && args[0] == "run" {
        args.push("--json".into());
    }
    args
}

pub fn main(rest: &[String], json: bool) -> ExitCode {
    if matches!(
        rest.first().map(String::as_str),
        Some("help" | "--help" | "-h")
    ) {
        return cli::main(&["help".to_string()]);
    }
    match rest.iter().position(|a| a == "--ab") {
        Some(i) => match ab(rest, i, json) {
            Ok(code) => code,
            Err(e) => {
                eprintln!("gatequest bench: {e}");
                ExitCode::from(2)
            }
        },
        None => cli::main(&runner_args(rest, json)),
    }
}

/// Run round `r` of a side into the result file given: `Ok(true)` when the
/// run exited successfully, `Ok(false)` when it exited with a failure (a
/// scene failed, or a ROM is missing with `--require-roms`).
type RunRound<'a> = Box<dyn FnMut(usize, &Path) -> Result<bool, String> + 'a>;

/// What the rounds of an A/B gave: each side's result files, and the
/// rounds that wrote a result but exited with a failure.
#[derive(Debug)]
struct Rounds {
    files: [Vec<String>; 2],
    failures: Vec<String>,
}

/// One side of an A/B: its name, and how to run one round of it into a
/// result file.
struct Side<'a> {
    label: &'static str,
    run: RunRound<'a>,
}

/// `rounds` rounds of both sides, alternating the order (A B, B A, ...),
/// each writing `<work>/<label>-<round>.json`. A side that fails a round
/// (an error, or no result written) has that round recorded as failed and
/// the comparison goes on, as `cargo xtask perf scenes ab` does; a side
/// with no round at all is an error. Returns each side's result files.
fn ab_rounds(sides: &mut [Side; 2], rounds: usize, work: &Path) -> Result<Rounds, String> {
    let mut files: [Vec<String>; 2] = [Vec::new(), Vec::new()];
    let mut failures = Vec::new();
    let mut failed: [Vec<String>; 2] = [Vec::new(), Vec::new()];
    for r in 0..rounds {
        let order = if r % 2 == 0 { [0, 1] } else { [1, 0] };
        for side in order {
            let s = &mut sides[side];
            let out = work.join(format!("{}-{r}.json", s.label));
            eprintln!("bench: round {}/{rounds}, {}", r + 1, s.label);
            match (s.run)(r, &out) {
                Ok(ok) if out.exists() => {
                    files[side].push(out.display().to_string());
                    if !ok {
                        failures.push(format!(
                            "{} round {}: a scene failed (or, with --require-roms, a file is \
                             missing)",
                            s.label,
                            r + 1
                        ));
                    }
                }
                Ok(_) => failed[side].push(format!("round {}: wrote no result", r + 1)),
                Err(e) => failed[side].push(format!("round {}: {e}", r + 1)),
            }
            if let Some(f) = failed[side].last().filter(|_| !out.exists()) {
                eprintln!("bench: {} failed, {f}", s.label);
            }
        }
    }
    for (side, s) in sides.iter().enumerate() {
        if files[side].is_empty() {
            return Err(format!(
                "{} failed in every round ({})",
                s.label,
                failed[side].join("; ")
            ));
        }
        if !failed[side].is_empty() {
            eprintln!(
                "bench: {} has {} of {rounds} rounds ({})",
                s.label,
                files[side].len(),
                failed[side].join("; ")
            );
        }
    }
    Ok(Rounds { files, failures })
}

/// The exit code of an A/B: the comparison's, or a failure when a round
/// failed a check although it wrote a result.
fn final_code(compared: ExitCode, failures: &[String]) -> ExitCode {
    if failures.is_empty() || compared != ExitCode::SUCCESS {
        return compared;
    }
    for f in failures {
        eprintln!("bench: {f}");
    }
    ExitCode::from(1)
}

/// Whether `bin` is a `gatequest` with the shared scene runner: its `bench
/// list` with a filter that matches nothing succeeds. An older one reads
/// `list` as a scene name and fails.
fn has_runner(bin: &Path, opts: &[String]) -> Result<(), String> {
    let out = Command::new(bin)
        .args(probe_args(opts))
        .output()
        .map_err(|e| format!("{}: {e}", bin.display()))?;
    if out.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&out.stderr);
    Err(format!(
        "{} has no shared scene runner (`bench list` failed: {}): it is not a gatequest, or one \
         from before the runner moved into it. To compare with an older revision, use `cargo \
         xtask perf scenes ab <rev>`, which builds that revision with the current runner.",
        bin.display(),
        said.lines().next().unwrap_or("").trim()
    ))
}

/// The probe's arguments: a `bench list` that matches no scene, in the
/// checkout the runs will read (`--root`, from the run options).
fn probe_args(opts: &[String]) -> Vec<String> {
    let mut args: Vec<String> = ["bench", "list", "--filter", "no-scene-is-called-this"]
        .map(String::from)
        .to_vec();
    if let Some(i) = opts.iter().position(|a| a == "--root")
        && let Some(root) = opts.get(i + 1)
    {
        args.extend(["--root".to_string(), root.clone()]);
    }
    args
}

/// `--ab B`: rounds alternate between this binary and B (A B, B A, ...),
/// each round a fresh `bench run` of each writing its result; the rounds of
/// each side are merged and compared, B as the base and this one as the
/// head, as `cargo xtask perf scenes ab` compares a revision with the
/// working tree. Both read the catalog and ROMs of this binary's checkout
/// unless `--root` says otherwise.
fn ab(rest: &[String], at: usize, json: bool) -> Result<ExitCode, String> {
    let other = PathBuf::from(
        rest.get(at + 1)
            .ok_or("--ab takes the path of another gatequest binary")?,
    );
    let mut opts: Vec<String> = rest[..at].iter().chain(&rest[at + 2..]).cloned().collect();
    if opts.first().is_some_and(|c| c == "run") {
        opts.remove(0);
    }
    if let Some(c) = opts.first().filter(|c| COMMANDS.contains(&c.as_str())) {
        return Err(format!("--ab runs scenes; it does not go with \"{c}\""));
    }
    for own in ["--out", "--label"] {
        if opts.iter().any(|a| a == own) {
            return Err(format!(
                "{own} does not go with --ab: each round writes its own result; with --json \
                 the merged results of both sides are printed"
            ));
        }
    }
    // --rounds counts A/B rounds here; each run is one round of its own.
    let mut rounds = 3usize;
    if let Some(i) = opts.iter().position(|a| a == "--rounds") {
        let n = opts.get(i + 1).ok_or("--rounds takes a number")?;
        rounds = n
            .parse::<usize>()
            .map_err(|_| "--rounds takes a number")?
            .max(1);
        opts.drain(i..i + 2);
    }
    // The compare options go to the comparison, not to the runs.
    let mut compare_opts = Vec::new();
    for flag in ["--md", "--fail-on-slower"] {
        if let Some(i) = opts.iter().position(|a| a == flag) {
            opts.remove(i);
            compare_opts.push(flag.to_string());
        }
    }
    if let Some(i) = opts.iter().position(|a| a == "--floor") {
        let v = opts.get(i + 1).ok_or("--floor takes a percentage")?.clone();
        opts.drain(i..i + 2);
        compare_opts.extend(["--floor".to_string(), v]);
    }
    if !opts.iter().any(|a| a == "--root") {
        opts.push("--root".into());
        opts.push(
            gate_quest::workbench::scenes::repo_root()
                .display()
                .to_string(),
        );
    }
    has_runner(&other, &opts)?;
    let this = std::env::current_exe().map_err(|e| e.to_string())?;
    let work = std::env::temp_dir().join(format!("gatequest-ab-{}", std::process::id()));
    std::fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    let child = |bin: PathBuf, label: &'static str| {
        let opts = opts.clone();
        move |r: usize, out: &Path| -> Result<bool, String> {
            Command::new(&bin)
                .args(["bench", "run"])
                .args(&opts)
                .args(["--label", &format!("{label}-{r}")])
                .arg("--out")
                .arg(out)
                .stdout(Stdio::null())
                .status()
                .map(|status| status.success())
                .map_err(|e| format!("{}: {e}", bin.display()))
        }
    };
    let mut sides = [
        Side {
            label: "head",
            run: Box::new(child(this, "head")),
        },
        Side {
            label: "base",
            run: Box::new(child(other.clone(), "base")),
        },
    ];
    let result = ab_rounds(&mut sides, rounds, &work).and_then(|r| {
        compare_sides(&r.files, &work, json, &other, &compare_opts)
            .map(|code| final_code(code, &r.failures))
    });
    // Whatever happened, the round files go.
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// Merge each side's rounds and compare them (base: side 1, head: side 0),
/// or print both merged results with `json`.
fn compare_sides(
    files: &[Vec<String>; 2],
    work: &Path,
    json: bool,
    other: &Path,
    compare_opts: &[String],
) -> Result<ExitCode, String> {
    let merged = |side: usize, name: &str| -> Result<String, String> {
        let out = work.join(format!("{name}.json"));
        let mut args = vec![
            "merge".to_string(),
            "--out".into(),
            out.display().to_string(),
        ];
        args.extend(files[side].iter().cloned());
        if cli::main(&args) != ExitCode::SUCCESS {
            return Err("merging the results failed".into());
        }
        Ok(out.display().to_string())
    };
    let (head, base) = (merged(0, "head")?, merged(1, "base")?);
    if json {
        // The two merged result files, for a script to compare itself.
        let read = |p: &str| -> Result<serde_json::Value, String> {
            let text = std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"))?;
            serde_json::from_str(&text).map_err(|e| format!("{p}: {e}"))
        };
        println!(
            "{}",
            serde_json::json!({
                "base": read(&base)?,
                "head": read(&head)?,
                "base_binary": other.display().to_string(),
            })
        );
        return Ok(ExitCode::SUCCESS);
    }
    let mut args = vec!["compare".to_string(), base, head];
    args.extend(compare_opts.iter().cloned());
    Ok(cli::main(&args))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn run_is_the_default_command() {
        assert_eq!(
            runner_args(&s(&["--tier", "full"]), false),
            s(&["run", "--tier", "full"])
        );
        assert_eq!(runner_args(&[], true), s(&["run", "--json"]));
        assert_eq!(runner_args(&s(&["list"]), true), s(&["list"]));
        assert_eq!(
            runner_args(&s(&["compare", "a", "b"]), false),
            s(&["compare", "a", "b"])
        );
    }

    /// A result file of the real runner: one tiny scene.
    fn result(out: &Path) -> Result<bool, String> {
        let args = s(&[
            "run",
            "--filter",
            "gallery.lfsr.interp",
            "--scale",
            "0.001",
            "--reps",
            "1",
            "--out",
            &out.display().to_string(),
        ]);
        match cli::main(&args) {
            ExitCode::SUCCESS => Ok(true),
            _ => Err("the run failed".into()),
        }
    }

    /// A side that fails a round is recorded and the comparison goes on;
    /// a side that fails every round is an error; either way the round
    /// files can be cleaned up by the caller.
    #[test]
    fn a_failed_round_does_not_stop_the_comparison() {
        let work = std::env::temp_dir().join(format!("gq-ab-test-{}", std::process::id()));
        std::fs::create_dir_all(&work).unwrap();
        let mut sides = [
            Side {
                label: "head",
                run: Box::new(|_, out: &Path| result(out)),
            },
            Side {
                label: "base",
                // Round 0 writes nothing, round 1 fails, round 2 works.
                run: Box::new(|r, out: &Path| match r {
                    0 => Ok(true),
                    1 => Err("crashed".into()),
                    _ => result(out),
                }),
            },
        ];
        let r = ab_rounds(&mut sides, 3, &work).expect("one round of base is enough");
        assert_eq!(r.files[0].len(), 3);
        assert_eq!(r.files[1].len(), 1);
        assert!(r.failures.is_empty());
        let code = compare_sides(&r.files, &work, false, Path::new("base"), &[]).expect("compares");
        assert_eq!(final_code(code, &r.failures), ExitCode::SUCCESS);

        let mut sides = [
            Side {
                label: "head",
                run: Box::new(|_, out: &Path| result(out)),
            },
            Side {
                label: "base",
                run: Box::new(|_, _: &Path| Err("old binary".into())),
            },
        ];
        let e = ab_rounds(&mut sides, 2, &work).unwrap_err();
        assert!(
            e.contains("base failed in every round") && e.contains("old binary"),
            "{e}"
        );
        std::fs::remove_dir_all(&work).unwrap();
    }

    /// A round that wrote its result but exited with a failure (a missing
    /// ROM with --require-roms) does not stop the rounds, and fails the
    /// comparison at the end.
    #[test]
    fn a_failed_check_in_a_round_fails_the_comparison() {
        let work = std::env::temp_dir().join(format!("gq-ab-check-{}", std::process::id()));
        std::fs::create_dir_all(&work).unwrap();
        let mut sides = [
            Side {
                label: "head",
                run: Box::new(|_, out: &Path| result(out)),
            },
            Side {
                label: "base",
                run: Box::new(|_, out: &Path| result(out).map(|_| false)),
            },
        ];
        let r = ab_rounds(&mut sides, 2, &work).expect("every round wrote a result");
        assert_eq!((r.files[0].len(), r.files[1].len()), (2, 2));
        assert_eq!(r.failures.len(), 2, "{:?}", r.failures);
        assert!(r.failures[0].contains("base round"));
        let code = compare_sides(&r.files, &work, false, Path::new("base"), &[]).expect("compares");
        assert_eq!(code, ExitCode::SUCCESS);
        assert_eq!(final_code(code, &r.failures), ExitCode::from(1));
        std::fs::remove_dir_all(&work).unwrap();
    }

    /// The probe reads the checkout the runs will read.
    #[test]
    fn the_probe_passes_the_root() {
        let args = probe_args(&s(&["--filter", "nes", "--root", "/some/checkout"]));
        assert_eq!(&args[..2], &s(&["bench", "list"])[..]);
        assert!(
            args.ends_with(&s(&["--root", "/some/checkout"])),
            "{args:?}"
        );
        assert!(
            !probe_args(&s(&["--filter", "nes"]))
                .iter()
                .any(|a| a == "--root")
        );
    }

    /// Options that --ab sets itself are refused, before anything runs.
    #[test]
    fn ab_refuses_out_and_label() {
        for own in ["--out", "--label"] {
            let e = ab(&s(&["--ab", "/bin/true", own, "x"]), 0, false).unwrap_err();
            assert!(e.contains("does not go with --ab"), "{e}");
        }
    }

    /// Something that is not a gatequest with the runner is named as such.
    #[test]
    fn an_older_binary_is_recognised() {
        // rustc is there wherever this is built (not `/bin/false`, which
        // Windows has not), and refuses `bench list --filter …`.
        let e = has_runner(Path::new("rustc"), &[]).unwrap_err();
        assert!(e.contains("cargo xtask perf scenes ab"), "{e}");
    }
}
