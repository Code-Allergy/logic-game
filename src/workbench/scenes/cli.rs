//! The scene runner's commands (docs/performance.md, "Scenes"): what
//! `gatequest bench` and the `scenes` program of the perf crate (which
//! `cargo xtask perf scenes` builds and drives) both run.
//!
//! ```text
//! scenes list      [--tier T] [--filter F]
//! scenes run       [--tier quick|full|web] [--filter F] [--scale X] [--reps N]
//!                  [--rounds N] [--out FILE] [--label L] [--rev R] [--require-roms]
//! scenes compare   BASE.json HEAD.json [--floor PCT] [--md] [--fail-on-slower]
//! scenes merge     --out FILE A.json B.json ...
//! scenes calibrate [--filter F] [--target-ms N]
//! ```
//!
//! `cargo xtask perf scenes ...` wraps the `scenes` program (builds it the
//! benchmark way, and keeps the results per commit).

use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::workbench::scenes::measure::{Fail, Params};
use crate::workbench::scenes::model::Ctx;
use crate::workbench::scenes::report::{self, RunInfo, Status};
use crate::workbench::scenes::spec::{self, Backend, Measure, Tier};
use crate::workbench::scenes::{catalog_dir, repo_root, run_scenes};

const USAGE: &str = "\
usage: scenes <command> [options]   (gatequest bench <command> [options])

  list [--tier quick|full|web] [--filter F]     the scenes
  run  [options]                                run and print the table
      --tier T          quick (default: ~2 min), full (longer, more repetitions) or web
      --filter A,B      scenes whose id contains A or B (`nes/*`: a prefix)
      --scale X         multiply every scene's ticks and repetition time
      --reps N          repetitions per scene (default: the scene's)
      --rounds N        run the selection N times, interleaved, keeping every repetition
      --out FILE        write the JSON result (default: stdout table only)
      --label L --rev R name the result (R defaults to `git rev-parse --short HEAD`)
      --require-roms    fail if a scene was skipped for a missing file
      --json            print the JSON instead of the table
  --root DIR            (any command) use that checkout's perf/scenes and workspaces
  compare BASE HEAD [--floor PCT] [--md] [--fail-on-slower]
  merge --out FILE A B ...                      concatenate the repetitions of result files
  history-line FILE [--runner TEXT]             one compact JSON line of a result, for perf/history.html
  calibrate [--filter F] [--target-ms N]        suggest `ticks` so a repetition takes N ms
";

struct Args {
    pos: Vec<String>,
    opts: Vec<(String, Option<String>)>,
}

impl Args {
    fn parse(args: &[String], flags: &[&str]) -> Result<Args, String> {
        let mut pos = Vec::new();
        let mut opts = Vec::new();
        let mut i = 0;
        while i < args.len() {
            let a = &args[i];
            if let Some(name) = a.strip_prefix("--") {
                if flags.contains(&name) {
                    opts.push((name.to_string(), None));
                } else {
                    let v = args
                        .get(i + 1)
                        .ok_or_else(|| format!("--{name} takes a value"))?;
                    opts.push((name.to_string(), Some(v.clone())));
                    i += 1;
                }
            } else {
                pos.push(a.clone());
            }
            i += 1;
        }
        Ok(Args { pos, opts })
    }
    fn get(&self, name: &str) -> Option<&str> {
        self.opts
            .iter()
            .rev()
            .find(|(k, _)| k == name)
            .and_then(|(_, v)| v.as_deref())
    }
    fn flag(&self, name: &str) -> bool {
        self.opts.iter().any(|(k, _)| k == name)
    }
    fn num<T: std::str::FromStr>(&self, name: &str) -> Result<Option<T>, String> {
        self.get(name)
            .map(|v| v.parse().map_err(|_| format!("--{name} takes a number")))
            .transpose()
    }
    fn tier(&self) -> Result<Tier, String> {
        match self.get("tier") {
            None | Some("quick") => Ok(Tier::Quick),
            Some("full") => Ok(Tier::Full),
            Some("web") => Ok(Tier::Web),
            Some(t) => Err(format!("--tier {t}: quick, full or web")),
        }
    }
    fn filter(&self) -> Vec<String> {
        self.get("filter")
            .map(|f| {
                f.split(',')
                    .filter(|x| !x.is_empty())
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// `--root DIR` (a checkout whose `perf/scenes` and workspaces to use),
/// or the checkout this binary was built in.
fn root_of(a: &Args) -> PathBuf {
    a.get("root").map_or_else(repo_root, PathBuf::from)
}

/// `list`, `run` and `calibrate` take options only: a stray word (a scene
/// name, `help`) is refused instead of silently running every scene.
fn no_positionals(a: &Args) -> Result<(), String> {
    match a.pos.first() {
        None => Ok(()),
        Some(p) => Err(format!(
            "unexpected argument \"{p}\": scenes are picked with --filter (`--filter {p}`)"
        )),
    }
}

fn git(root: &std::path::Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn cpu_model() -> String {
    std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|t| {
            t.lines()
                .find(|l| l.starts_with("model name"))
                .and_then(|l| l.split_once(':'))
                .map(|(_, v)| v.trim().to_string())
        })
        .unwrap_or_default()
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Run one command: `args` are what follows the program's name.
pub fn main(args: &[String]) -> ExitCode {
    let r = match args.first().map(String::as_str) {
        Some("list") => list(&args[1..]),
        Some("run") => run(&args[1..]),
        Some("compare") => compare(&args[1..]),
        Some("merge") => merge(&args[1..]),
        Some("calibrate") => calibrate(&args[1..]),
        Some("history-line") => history_line(&args[1..]),
        None | Some("help" | "--help" | "-h") => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Some(other) => Err(format!("unknown command \"{other}\"\n{USAGE}")),
    };
    match r {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}

fn list(args: &[String]) -> Result<ExitCode, String> {
    let a = Args::parse(args, &[])?;
    no_positionals(&a)?;
    let scenes = spec::load_dir(&catalog_dir(&root_of(&a)))?;
    let tier = a.tier()?;
    let sel = spec::select(&scenes, tier, &a.filter());
    for s in &sel {
        println!(
            "{:<44} {:<6} {:<11} {:<7} {}",
            s.id,
            s.tier.name(),
            s.measure.name(),
            format!("{:?}", s.backend).to_lowercase(),
            s.about
        );
    }
    println!("{} scenes", sel.len());
    Ok(ExitCode::SUCCESS)
}

fn run(args: &[String]) -> Result<ExitCode, String> {
    let a = Args::parse(args, &["require-roms", "json"])?;
    no_positionals(&a)?;
    let root = root_of(&a);
    let scenes = spec::load_dir(&catalog_dir(&root))?;
    let tier = a.tier()?;
    if tier == Tier::Web {
        return Err("web scenes run in a browser: `cargo xtask perf scenes web`".into());
    }
    let sel = spec::select(&scenes, tier, &a.filter());
    if sel.is_empty() {
        return Err("no scene matches".into());
    }
    let mut params = match tier {
        Tier::Quick | Tier::Web => Params::QUICK,
        Tier::Full => Params::FULL,
    };
    if let Some(s) = a.num::<f64>("scale")? {
        params.scale = s;
    }
    params.reps = a.num::<usize>("reps")?;
    let rounds = a.num::<usize>("rounds")?.unwrap_or(1).max(1);
    let ctx_root = root.clone();
    let mut ctx = Ctx::new(root);
    let start = Instant::now();
    let json = a.flag("json");
    let results = run_scenes(&mut ctx, &sel, params, rounds, |done, total, r| {
        let what = match &r.status {
            Status::Ok(o) => {
                let s = crate::workbench::scenes::stats::summarize(&o.samples);
                format!(
                    "{} {}",
                    report::fmt_value(o.metric, s.median),
                    if o.metric.unit == "ms" { "" } else { "ticks/s" }
                )
            }
            Status::Skipped(w) => format!("skipped: {w}"),
            Status::Failed(w) => format!("FAILED: {w}"),
        };
        eprintln!(
            "[{done:>3}/{total}] {:<44} {what} ({:.1}s)",
            r.id,
            r.wall_ms / 1e3
        );
    });
    let rev = a
        .get("rev")
        .map(String::from)
        .or_else(|| git(&ctx_root, &["rev-parse", "--short=10", "HEAD"]))
        .unwrap_or_default();
    let dirty = git(
        &ctx_root,
        &["status", "--porcelain", "--untracked-files=no"],
    )
    .is_some_and(|s| !s.is_empty());
    let info = RunInfo {
        label: a
            .get("label")
            .map(String::from)
            .unwrap_or_else(|| format!("{}-{rev}", tier.name())),
        rev,
        dirty,
        time: now(),
        tier: tier.name().into(),
        cpus: std::thread::available_parallelism().map_or(1, |n| n.get()),
        model: cpu_model(),
        jit: cfg!(feature = "jit"),
        scale: params.scale,
    };
    let doc = report::to_json(&info, &results);
    if let Some(out) = a.get("out") {
        let path = PathBuf::from(out);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
        std::fs::write(&path, text + "\n").map_err(|e| format!("{out}: {e}"))?;
        eprintln!("wrote {out}");
    }
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?
        );
    } else {
        print!("{}", report::table(&results));
    }
    eprintln!("total {:.1} s", start.elapsed().as_secs_f64());
    let failed = results
        .iter()
        .any(|r| matches!(r.status, Status::Failed(_)));
    let missing = a.flag("require-roms")
        && results
            .iter()
            .any(|r| matches!(&r.status, Status::Skipped(w) if w.contains("is missing")));
    Ok(if failed || missing {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

fn read(path: &str) -> Result<report::File, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let v = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
    report::parse(&v).map_err(|e| format!("{path}: {e}"))
}

fn compare(args: &[String]) -> Result<ExitCode, String> {
    let a = Args::parse(args, &["md", "fail-on-slower"])?;
    let [base, head] = <[&String; 2]>::try_from(a.pos.iter().collect::<Vec<_>>())
        .map_err(|_| "compare takes BASE and HEAD result files".to_string())?;
    let (base, head) = (read(base)?, read(head)?);
    let floor = a.num::<f64>("floor")?.unwrap_or(3.0) / 100.0;
    let d = report::diff(&base, &head, floor);
    print!("{}", report::diff_text(&base, &head, &d, a.flag("md")));
    let slower = d
        .iter()
        .any(|r| r.verdict == crate::workbench::scenes::stats::Verdict::Slower);
    Ok(if slower && a.flag("fail-on-slower") {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

fn merge(args: &[String]) -> Result<ExitCode, String> {
    let a = Args::parse(args, &[])?;
    let out = a.get("out").ok_or("merge needs --out FILE")?;
    let files = a
        .pos
        .iter()
        .map(|p| read(p))
        .collect::<Result<Vec<_>, _>>()?;
    let merged = report::merge(files);
    let doc = report::file_json(&merged, now());
    std::fs::write(
        out,
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| format!("{out}: {e}"))?;
    Ok(ExitCode::SUCCESS)
}

/// For each ticks scene: time growing probes, then print the `ticks` that
/// make one repetition take `--target-ms`.
fn calibrate(args: &[String]) -> Result<ExitCode, String> {
    let a = Args::parse(args, &[])?;
    no_positionals(&a)?;
    let root = root_of(&a);
    let scenes = spec::load_dir(&catalog_dir(&root))?;
    let target = a.num::<f64>("target-ms")?.unwrap_or(250.0);
    let sel = spec::select(&scenes, Tier::Full, &a.filter());
    let mut ctx = Ctx::new(root);
    for s in sel {
        if s.measure != Measure::Ticks || !matches!(s.backend, Backend::Interp | Backend::Jit) {
            continue;
        }
        let mut probe = s.clone();
        probe.reps = 1;
        probe.warm = 0;
        probe.ticks = 1000;
        let mut rate = 0.0;
        let mut n = 1000u64;
        let mut res = Err(Fail::Skip("not run".into()));
        for _ in 0..12 {
            probe.ticks = n;
            res = crate::workbench::scenes::measure::run(&mut ctx, &probe, Params::QUICK);
            let Ok(o) = &res else { break };
            rate = o.samples[0];
            if n as f64 / rate * 1e3 >= 100.0 {
                break;
            }
            n *= 4;
        }
        match res {
            Ok(_) => {
                let want = (rate * target / 1e3).max(1.0) as u64;
                // Round to two significant digits.
                let mag = 10u64.pow((want as f64).log10().floor().max(1.0) as u32 - 1);
                let want = (want / mag).max(1) * mag;
                println!(
                    "{:<44} ticks {:>10}   (now {:>10}; {:.0} ticks/s)",
                    s.id, want, s.ticks, rate
                );
            }
            Err(Fail::Skip(w)) => println!("{:<44} skipped: {w}", s.id),
            Err(Fail::Error(e)) => println!("{:<44} FAILED: {e}", s.id),
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// One compact JSON line of a result file for the history (`perf-data`
/// branch, `perf/history.html`): the headline metric of every scene that
/// ran as `[median, min, max]`, with the commit, the date and the runner.
fn history_line(args: &[String]) -> Result<ExitCode, String> {
    let a = Args::parse(args, &[])?;
    let path = a.pos.first().ok_or("history-line takes a result file")?;
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
    let file = report::parse(&v)?;
    let mut scenes = serde_json::Map::new();
    for (id, row) in &file.rows {
        let s = row.summary();
        let r = |x: f64| (x * 1000.0).round() / 1000.0;
        scenes.insert(
            id.clone(),
            serde_json::json!([r(s.median), r(s.min), r(s.max)]),
        );
    }
    let line = serde_json::json!({
        "rev": v["rev"], "time": v["time"], "tier": v["tier"],
        "runner": {
            "id": a.get("runner").unwrap_or(""),
            "cpus": v["host"]["cpus"], "model": v["host"]["model"],
            "os": v["host"]["os"], "arch": v["host"]["arch"], "jit": v["host"]["jit"],
        },
        "scenes": scenes,
    });
    println!("{line}");
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    /// A word where an option belongs is an error, not a run of every
    /// scene; an unknown command is an error; help is not.
    #[test]
    fn stray_words_are_refused() {
        for cmd in [run, list, calibrate] {
            let e = cmd(&s(&["nes/foo"])).unwrap_err();
            assert!(e.contains("--filter nes/foo"), "{e}");
        }
        assert!(
            run(&s(&["help"]))
                .unwrap_err()
                .contains("unexpected argument")
        );
        assert_eq!(main(&s(&["bogus"])), ExitCode::from(2));
        assert_eq!(main(&s(&["--help"])), ExitCode::SUCCESS);
        assert_eq!(main(&[]), ExitCode::SUCCESS);
    }
}
