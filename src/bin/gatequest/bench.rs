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

/// `--ab B`: rounds alternate between this binary and B (A B, B A, ...),
/// each round a fresh `bench run` of each writing its result; the rounds of
/// each side are merged and compared, B as the base and this one as the
/// head, as `cargo xtask perf scenes ab` compares a revision with the
/// working tree.
fn ab(rest: &[String], at: usize, json: bool) -> Result<ExitCode, String> {
    let other = rest
        .get(at + 1)
        .ok_or("--ab takes the path of another gatequest binary")?
        .clone();
    let mut opts: Vec<String> = rest[..at].iter().chain(&rest[at + 2..]).cloned().collect();
    if opts.first().is_some_and(|c| c == "run") {
        opts.remove(0);
    }
    if let Some(c) = opts.first().filter(|c| COMMANDS.contains(&c.as_str())) {
        return Err(format!("--ab runs scenes; it does not go with \"{c}\""));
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
    let this = std::env::current_exe().map_err(|e| e.to_string())?;
    let sides = [("head", this), ("base", PathBuf::from(&other))];
    let work = std::env::temp_dir().join(format!("gatequest-ab-{}", std::process::id()));
    std::fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    let mut files: [Vec<String>; 2] = [Vec::new(), Vec::new()];
    for r in 0..rounds {
        let order = if r % 2 == 0 { [0, 1] } else { [1, 0] };
        for side in order {
            let (label, bin) = &sides[side];
            let out = work.join(format!("{label}-{r}.json"));
            eprintln!(
                "bench: round {}/{rounds}, {label} ({})",
                r + 1,
                bin.display()
            );
            let status = Command::new(bin)
                .args(["bench", "run"])
                .args(&opts)
                .args(["--label", &format!("{label}-{r}")])
                .arg("--out")
                .arg(&out)
                .stdout(Stdio::null())
                .status()
                .map_err(|e| format!("{}: {e}", bin.display()))?;
            // A failed scene does not stop the comparison; a run that
            // wrote nothing does.
            if !out.exists() {
                return Err(format!(
                    "{} bench run wrote no result (exit {status})",
                    bin.display()
                ));
            }
            files[side].push(out.display().to_string());
        }
    }
    let merged = |side: usize| -> Result<String, String> {
        let out = work.join(format!("{}.json", sides[side].0));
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
    let (head, base) = (merged(0)?, merged(1)?);
    let code = if json {
        // The two merged result files, for a script to compare itself.
        let read = |p: &str| -> Result<serde_json::Value, String> {
            let text = std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"))?;
            serde_json::from_str(&text).map_err(|e| format!("{p}: {e}"))
        };
        println!(
            "{}",
            serde_json::json!({ "base": read(&base)?, "head": read(&head)?, "base_binary": other })
        );
        ExitCode::SUCCESS
    } else {
        let mut args = vec!["compare".to_string(), base, head];
        args.extend(compare_opts);
        cli::main(&args)
    };
    let _ = std::fs::remove_dir_all(Path::new(&work));
    Ok(code)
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
}
