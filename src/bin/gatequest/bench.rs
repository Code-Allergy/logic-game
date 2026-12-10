//! `bench`: time scenes (`docs/cli.md`, "Scenes"), alone or against
//! another `gatequest` binary.
//!
//! Without `--ab` every round of a scene is a fresh simulation in this
//! process. With `--ab B` every round of a scene is a fresh process of
//! each binary (`gatequest bench-sample <file> <scene> <runtime>`), in the
//! order A B, B A, A B, ..., so that drift (heat, other load) falls on
//! both alike.

use std::path::Path;
use std::process::{Command, ExitCode};

use gate_quest::workbench::machine::Runtime;
use gate_quest::workbench::scene::{self, Sample, Scene};
use serde_json::{Value, json};

use crate::args;
use crate::commands::{Output, rate};

/// Samples of one scene on one runtime, for one binary.
#[derive(Debug, Default, Clone)]
struct Series {
    compile_ms: Vec<f64>,
    tps: Vec<f64>,
    real_time: Option<f64>,
    ticks: u64,
    skipped: Option<String>,
    error: Option<String>,
}

/// Median, min and max.
fn spread(v: &[f64]) -> Option<(f64, f64, f64)> {
    if v.is_empty() {
        return None;
    }
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    let n = s.len();
    let median = if n % 2 == 1 {
        s[n / 2]
    } else {
        (s[n / 2 - 1] + s[n / 2]) / 2.0
    };
    Some((median, s[0], s[n - 1]))
}

fn stat_json(v: &[f64]) -> Value {
    match spread(v) {
        Some((median, min, max)) => {
            json!({ "median": median, "min": min, "max": max, "samples": v })
        }
        None => Value::Null,
    }
}

impl Series {
    fn push(&mut self, sample: &Sample) {
        self.compile_ms.push(sample.compile.as_secs_f64() * 1e3);
        self.tps.push(sample.ticks_per_sec);
        self.ticks = sample.ticks;
        // The rate is the console's; the fraction is the median's.
        if let Some(rt) = sample.real_time {
            let rate = sample.ticks_per_sec / rt;
            self.real_time = spread(&self.tps).map(|(m, _, _)| m / rate);
        }
    }

    fn json(&self, scene: &str, runtime: Runtime) -> Value {
        json!({
            "scene": scene,
            "runtime": runtime.name(),
            "ticks": self.ticks,
            "compile_ms": stat_json(&self.compile_ms),
            "ticks_per_sec": stat_json(&self.tps),
            "real_time": self.real_time,
            "skipped": self.skipped,
            "error": self.error,
            "samples": self.tps.len(),
        })
    }

    /// `compile 412 ms (395..430)   2.81 Mticks/s (2.77..2.84)   52.3% real time`
    fn text(&self, rounds: u64) -> String {
        let n = self.tps.len();
        if let Some(s) = &self.skipped {
            return format!("skipped: {s}");
        }
        if let Some(e) = &self.error {
            return if n == 0 {
                format!("error: {e}")
            } else {
                format!("error after {n} sample(s): {e}")
            };
        }
        let (Some(c), Some(t)) = (spread(&self.compile_ms), spread(&self.tps)) else {
            return "no samples".into();
        };
        let mut out = format!(
            "compile {:.0} ms ({:.0}..{:.0})   {} ({}..{})",
            c.0,
            c.1,
            c.2,
            rate(t.0),
            short(t.1),
            short(t.2)
        );
        if let Some(rt) = self.real_time {
            out.push_str(&format!("   {:.1}% real time", rt * 100.0));
        }
        if (n as u64) < rounds {
            out.push_str(&format!("   ({n} of {rounds} samples)"));
        }
        out
    }
}

/// A rate without its unit, in the unit `rate` would pick for it.
fn short(tps: f64) -> String {
    if tps >= 1e6 {
        format!("{:.2}", tps / 1e6)
    } else if tps >= 1e3 {
        format!("{:.1}", tps / 1e3)
    } else {
        format!("{tps:.0}")
    }
}

/// One sample in this process.
fn sample_here(scene: &Scene, runtime: Runtime) -> Result<Result<Sample, String>, String> {
    if let Some(reason) = scene::skip_reason(scene, runtime) {
        return Err(reason);
    }
    Ok(scene.workspace().and_then(|ws| scene.sample(&ws, runtime)))
}

/// What `bench-sample` prints for one sample.
fn sample_json(r: &Result<Result<Sample, String>, String>) -> Value {
    match r {
        Err(skipped) => json!({ "skipped": skipped }),
        Ok(Err(e)) => json!({ "error": e }),
        Ok(Ok(s)) => json!({
            "ticks": s.ticks,
            "compile_ms": s.compile.as_secs_f64() * 1e3,
            "run_ms": s.run.as_secs_f64() * 1e3,
            "ticks_per_sec": s.ticks_per_sec,
            "real_time": s.real_time,
        }),
    }
}

/// `gatequest bench-sample <scene file> <scene name> <interp|jit>`: one
/// sample as JSON, for another binary's `bench --ab`.
pub fn sample_main(rest: &[String]) -> ExitCode {
    let [file, name, runtime] = rest else {
        eprintln!("usage: gatequest bench-sample <scene file> <scene name> <interp|jit>");
        return ExitCode::from(2);
    };
    let runtime = match runtime.as_str() {
        "interp" => Runtime::Interp,
        "jit" => Runtime::Jit,
        other => {
            eprintln!("bench-sample: runtime is interp or jit, not {other}");
            return ExitCode::from(2);
        }
    };
    let found = scene::read_file(Path::new(file)).and_then(|s| {
        s.into_iter()
            .find(|s| s.name == *name)
            .ok_or_else(|| format!("{file}: no scene \"{name}\""))
    });
    let out = match found {
        Ok(scene) => sample_json(&sample_here(&scene, runtime)),
        Err(e) => json!({ "error": e }),
    };
    println!("{out}");
    ExitCode::SUCCESS
}

/// One sample from a fresh process of `binary`.
fn sample_from(
    binary: &str,
    scene: &Scene,
    runtime: Runtime,
) -> Result<Sample, Result<String, String>> {
    let out = Command::new(binary)
        .arg("bench-sample")
        .arg(&scene.file)
        .arg(&scene.name)
        .arg(runtime.name())
        .output()
        .map_err(|e| Err(format!("{binary}: {e}")))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let v: Value = serde_json::from_str(text.trim()).map_err(|_| {
        Err(format!(
            "{binary} bench-sample said: {}{}",
            text.trim(),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    })?;
    if let Some(s) = v.get("skipped").and_then(Value::as_str) {
        return Err(Ok(s.to_string()));
    }
    if let Some(e) = v.get("error").and_then(Value::as_str) {
        return Err(Err(e.to_string()));
    }
    let f = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    Ok(Sample {
        ticks: v.get("ticks").and_then(Value::as_u64).unwrap_or(0),
        compile: std::time::Duration::from_secs_f64(f("compile_ms") / 1e3),
        run: std::time::Duration::from_secs_f64(f("run_ms") / 1e3),
        ticks_per_sec: f("ticks_per_sec"),
        real_time: v.get("real_time").and_then(Value::as_f64),
    })
}

/// One sample, or why there is none: `Err(Ok(reason))` skipped,
/// `Err(Err(message))` failed.
type Outcome = Result<Sample, Result<String, String>>;

fn record(series: &mut Series, r: Outcome) {
    match r {
        Ok(s) => series.push(&s),
        Err(Ok(skipped)) => series.skipped = Some(skipped),
        Err(Err(e)) => series.error = Some(e),
    }
}

impl Series {
    /// No more samples will come: it was skipped or failed.
    fn done(&self) -> bool {
        self.skipped.is_some() || self.error.is_some()
    }
}

/// Up to `rounds` samples of A and, with `b`, of B, alternating the order
/// each round (A B, B A, ...). A side that is skipped or fails stops; the
/// other goes on, so what one side does never cuts the other's samples.
/// `tick` is called after each round.
fn sample_rounds(
    rounds: u64,
    mut a: impl FnMut() -> Outcome,
    mut b: Option<&mut dyn FnMut() -> Outcome>,
    mut tick: impl FnMut(),
) -> (Series, Series) {
    let (mut sa, mut sb) = (Series::default(), Series::default());
    for round in 0..rounds {
        let b_left = b.is_some() && !sb.done();
        if sa.done() && !b_left {
            break;
        }
        let order = if round % 2 == 0 {
            [false, true]
        } else {
            [true, false]
        };
        for is_b in order {
            match (is_b, b.as_mut()) {
                (false, _) if !sa.done() => record(&mut sa, a()),
                (true, Some(b)) if !sb.done() => record(&mut sb, b()),
                _ => {}
            }
        }
        tick();
    }
    (sa, sb)
}

pub fn bench(rest: &[String], json_out: bool) -> Result<Output, String> {
    let a = args::parse(rest, &["ab", "rounds", "tag", "catalog", "tier"], &[])?;
    let rounds = a.number("rounds")?.unwrap_or(5).max(1);
    let catalog = a
        .value("catalog")
        .map_or_else(|| Path::new(scene::CATALOG_DIR).to_path_buf(), Into::into);
    let mut scenes = scene::collect(&a.positional, &catalog)?;
    let tags = a.list("tag");
    if !tags.is_empty() {
        scenes.retain(|s| s.tags.iter().any(|t| tags.contains(t)));
    }
    match a.value("tier") {
        None | Some("full") => {}
        // The quick tier: every scene not marked "full".
        Some("quick") => scenes.retain(|s| s.tier.as_deref() != Some("full")),
        Some(other) => return Err(format!("--tier is quick or full, not \"{other}\"")),
    }
    if scenes.is_empty() {
        return Err("no scenes to run".into());
    }
    let this = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .display()
        .to_string();
    let other = a.value("ab").map(str::to_string);
    let mut human = String::new();
    let mut rows_a = Vec::new();
    let mut rows_b = Vec::new();
    let mut ok = true;
    for scene in &scenes {
        for runtime in scene.runtimes.list() {
            let label = if scene.runtimes.list().len() > 1 {
                format!("{}@{}", scene.name, runtime.name())
            } else {
                scene.name.clone()
            };
            let here = || match sample_here(scene, runtime) {
                Err(skipped) => Err(Ok(skipped)),
                Ok(r) => r.map_err(Err),
            };
            let progress = || {
                if !json_out {
                    eprint!(".");
                }
            };
            let (sa, sb) = match &other {
                None => sample_rounds(rounds, here, None, progress),
                Some(b) => {
                    let mut from_b = || sample_from(b, scene, runtime);
                    sample_rounds(
                        rounds,
                        || sample_from(&this, scene, runtime),
                        Some(&mut from_b),
                        progress,
                    )
                }
            };
            if !json_out {
                // Clear the progress dots.
                eprint!("\r{:width$}\r", "", width = rounds as usize * 2);
            }
            ok &= sa.error.is_none() && sb.error.is_none();
            human.push_str(&format!("{label:<28} {}\n", sa.text(rounds)));
            if other.is_some() {
                human.push_str(&format!("{:<28} {}\n", "  B", sb.text(rounds)));
                if let (Some(x), Some(y)) = (spread(&sa.tps), spread(&sb.tps)) {
                    human.push_str(&format!("{:<28} B/A {:.3}x\n", "", y.0 / x.0));
                }
            }
            rows_a.push(sa.json(&scene.name, runtime));
            rows_b.push(sb.json(&scene.name, runtime));
        }
    }
    Ok(Output {
        human,
        json: json!({
            "format": "gatequest-bench",
            "version": 1,
            "rounds": rounds,
            "results": rows_a,
            "ab": other.map(|b| json!({ "binary": b, "results": rows_b })),
        }),
        ok,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(tps: f64) -> Sample {
        Sample {
            ticks: 100,
            compile: std::time::Duration::from_millis(1),
            run: std::time::Duration::from_millis(1),
            ticks_per_sec: tps,
            real_time: None,
        }
    }

    /// A side that is skipped does not stop the other: every round still
    /// samples it, whichever side is A.
    #[test]
    fn a_skipped_side_leaves_the_other_its_rounds() {
        let skip = || -> Outcome { Err(Ok("no JIT".into())) };
        let mut ok_b = || -> Outcome { Ok(sample(2.0)) };
        let (a, b) = sample_rounds(5, skip, Some(&mut ok_b), || {});
        assert_eq!(a.skipped.as_deref(), Some("no JIT"));
        assert!(a.tps.is_empty());
        assert_eq!(b.tps.len(), 5);
        let mut skip_b = || -> Outcome { Err(Ok("no JIT".into())) };
        let (a, b) = sample_rounds(5, || Ok(sample(1.0)), Some(&mut skip_b), || {});
        assert_eq!(a.tps.len(), 5);
        assert!(b.skipped.is_some());
        // A side that fails after two samples keeps them and says so.
        let mut calls = 0;
        let failing = || -> Outcome {
            calls += 1;
            if calls > 2 {
                Err(Err("crashed".into()))
            } else {
                Ok(sample(1.0))
            }
        };
        let mut ok_b = || -> Outcome { Ok(sample(2.0)) };
        let (a, b) = sample_rounds(4, failing, Some(&mut ok_b), || {});
        assert_eq!(a.tps.len(), 2);
        assert!(
            a.text(4).contains("error after 2 sample(s)"),
            "{}",
            a.text(4)
        );
        assert_eq!(b.tps.len(), 4);
        // Alone, rounds stop once A is done.
        let mut rounds = 0;
        let (a, _) = sample_rounds(5, skip, None, || rounds += 1);
        assert!(a.skipped.is_some());
        assert_eq!(rounds, 1);
    }

    #[test]
    fn spread_is_median_min_max() {
        assert_eq!(spread(&[3.0, 1.0, 2.0]), Some((2.0, 1.0, 3.0)));
        assert_eq!(spread(&[4.0, 1.0, 2.0, 3.0]), Some((2.5, 1.0, 4.0)));
        assert_eq!(spread(&[]), None);
    }
}
