//! Results of a run: the JSON file, the table, and the comparison of two
//! files.
//!
//! ```json
//! { "schema": 1, "kind": "scenes", "label": "...", "rev": "...", "dirty": false,
//!   "time": 1700000000, "tier": "quick",
//!   "host": { "cpus": 4, "os": "linux", "arch": "x86_64", "model": "...", "jit": true },
//!   "scenes": { "<id>": { "status": "ok", "metric": "ticks_per_s", "unit": "ticks/s",
//!                          "better": "higher", "samples": [..], "median": 1.0,
//!                          "min": 0.9, "max": 1.1, "mad": 0.02,
//!                          "extras": { "setup_ms": 1.0 }, "wall_ms": 1500 },
//!               "<id>": { "status": "skipped", "reason": "..." } } }
//! ```

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde_json::{Map, Value, json};

use crate::scenes::measure::{Fail, MS, Metric, Outcome, TICKS_PER_S};
use crate::scenes::stats::{Summary, Verdict, compare, summarize};

/// What happened to one scene.
#[derive(Debug, Clone)]
pub enum Status {
    Ok(Outcome),
    Skipped(String),
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct SceneResult {
    pub id: String,
    pub status: Status,
    /// Wall time spent on the scene, setup and compile included.
    pub wall_ms: f64,
}

impl SceneResult {
    pub fn from_run(id: &str, r: Result<Outcome, Fail>, wall_ms: f64) -> Self {
        SceneResult {
            id: id.to_string(),
            status: match r {
                Ok(o) => Status::Ok(o),
                Err(Fail::Skip(s)) => Status::Skipped(s),
                Err(Fail::Error(e)) => Status::Failed(e),
            },
            wall_ms,
        }
    }
}

/// A whole run.
#[derive(Debug, Clone, Default)]
pub struct RunInfo {
    pub label: String,
    pub rev: String,
    pub dirty: bool,
    pub time: u64,
    pub tier: String,
    pub cpus: usize,
    pub model: String,
    pub jit: bool,
    pub scale: f64,
}

pub fn to_json(info: &RunInfo, results: &[SceneResult]) -> Value {
    let mut scenes = Map::new();
    for r in results {
        let v = match &r.status {
            Status::Ok(o) => {
                let s = summarize(&o.samples);
                let mut v = json!({
                    "status": "ok",
                    "metric": o.metric.name,
                    "unit": o.metric.unit,
                    "better": if o.metric.higher_better { "higher" } else { "lower" },
                    "samples": o.samples,
                    "median": s.median, "min": s.min, "max": s.max, "mad": s.mad,
                    "extras": o.extras,
                    "wall_ms": r.wall_ms,
                });
                if !o.notes.is_empty() {
                    v["notes"] = json!(o.notes);
                }
                v
            }
            Status::Skipped(why) => json!({"status": "skipped", "reason": why}),
            Status::Failed(why) => json!({"status": "failed", "reason": why, "wall_ms": r.wall_ms}),
        };
        scenes.insert(r.id.clone(), v);
    }
    json!({
        "schema": 1,
        "kind": "scenes",
        "label": info.label,
        "rev": info.rev,
        "dirty": info.dirty,
        "time": info.time,
        "tier": info.tier,
        "host": {
            "cpus": info.cpus,
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "model": info.model,
            "jit": info.jit,
        },
        "scale": info.scale,
        "scenes": Value::Object(scenes),
    })
}

/// One scene read back from a result file.
#[derive(Debug, Clone)]
pub struct Row {
    pub metric: Metric,
    pub samples: Vec<f64>,
    pub extras: BTreeMap<String, f64>,
}

impl Row {
    pub fn summary(&self) -> Summary {
        summarize(&self.samples)
    }
}

/// A result file: the scenes that ran, and why the others did not.
#[derive(Debug, Clone, Default)]
pub struct File {
    pub label: String,
    pub rev: String,
    pub tier: String,
    pub rows: BTreeMap<String, Row>,
    pub other: BTreeMap<String, String>,
}

fn metric_of(name: &str, unit: &str, better: &str) -> Metric {
    let leak = |s: &str| -> &'static str { Box::leak(s.to_string().into_boxed_str()) };
    match (name, better) {
        ("ticks_per_s", "higher") => TICKS_PER_S,
        ("ms", "lower") => MS,
        _ => Metric {
            name: leak(name),
            unit: leak(unit),
            higher_better: better == "higher",
        },
    }
}

pub fn parse(v: &Value) -> Result<File, String> {
    if v["kind"] != "scenes" {
        return Err("not a scenes result file".into());
    }
    let mut f = File {
        label: v["label"].as_str().unwrap_or_default().into(),
        rev: v["rev"].as_str().unwrap_or_default().into(),
        tier: v["tier"].as_str().unwrap_or_default().into(),
        ..Default::default()
    };
    let scenes = v["scenes"].as_object().ok_or("no \"scenes\"")?;
    for (id, s) in scenes {
        if s["status"] != "ok" {
            f.other.insert(
                id.clone(),
                format!(
                    "{}: {}",
                    s["status"].as_str().unwrap_or("?"),
                    s["reason"].as_str().unwrap_or("")
                ),
            );
            continue;
        }
        let samples = s["samples"]
            .as_array()
            .ok_or_else(|| format!("{id}: no samples"))?
            .iter()
            .filter_map(Value::as_f64)
            .collect();
        let extras = s["extras"]
            .as_object()
            .map(|m| {
                m.iter()
                    .filter_map(|(k, v)| v.as_f64().map(|n| (k.clone(), n)))
                    .collect()
            })
            .unwrap_or_default();
        f.rows.insert(
            id.clone(),
            Row {
                metric: metric_of(
                    s["metric"].as_str().unwrap_or("?"),
                    s["unit"].as_str().unwrap_or(""),
                    s["better"].as_str().unwrap_or("higher"),
                ),
                samples,
                extras,
            },
        );
    }
    Ok(f)
}

/// The samples of several files of the same selection, concatenated per
/// scene: the interleaved rounds of an A/B run.
pub fn merge(files: Vec<File>) -> File {
    let mut out = File::default();
    for f in files {
        if out.label.is_empty() {
            out.label = f.label;
            out.rev = f.rev;
            out.tier = f.tier;
        }
        for (id, row) in f.rows {
            match out.rows.get_mut(&id) {
                Some(have) => have.samples.extend(row.samples),
                None => {
                    out.rows.insert(id, row);
                }
            }
        }
        out.other.extend(f.other);
    }
    out
}

pub fn file_json(f: &File, info_time: u64) -> Value {
    let mut scenes = Map::new();
    for (id, r) in &f.rows {
        let s = r.summary();
        scenes.insert(
            id.clone(),
            json!({
                "status": "ok", "metric": r.metric.name, "unit": r.metric.unit,
                "better": if r.metric.higher_better { "higher" } else { "lower" },
                "samples": r.samples, "median": s.median, "min": s.min, "max": s.max,
                "mad": s.mad, "extras": r.extras,
            }),
        );
    }
    for (id, why) in &f.other {
        let (status, reason) = why.split_once(": ").unwrap_or(("skipped", why));
        scenes.insert(id.clone(), json!({"status": status, "reason": reason}));
    }
    json!({"schema": 1, "kind": "scenes", "label": f.label, "rev": f.rev,
           "dirty": false, "time": info_time, "tier": f.tier, "scenes": Value::Object(scenes)})
}

/// 12345678 → "12.3M".
pub fn si(v: f64) -> String {
    let a = v.abs();
    if a >= 1e9 {
        format!("{:.2}G", v / 1e9)
    } else if a >= 1e6 {
        format!("{:.2}M", v / 1e6)
    } else if a >= 1e4 {
        format!("{:.1}k", v / 1e3)
    } else if a >= 100.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.2}")
    }
}

pub fn fmt_value(m: Metric, v: f64) -> String {
    match m.unit {
        "ms" if v >= 1000.0 => format!("{:.2} s", v / 1e3),
        "ms" if v >= 10.0 => format!("{v:.0} ms"),
        "ms" => format!("{v:.2} ms"),
        _ => si(v),
    }
}

/// The table of one run.
pub fn table(results: &[SceneResult]) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{:<44} {:>12} {:>9} {:>20} {:>8}",
        "scene", "median", "noise", "min .. max", "wall"
    );
    for r in results {
        match &r.status {
            Status::Ok(o) => {
                let s = summarize(&o.samples);
                let _ = writeln!(
                    out,
                    "{:<44} {:>12} {:>8.1}% {:>20} {:>7.1}s",
                    r.id,
                    format!(
                        "{} {}",
                        fmt_value(o.metric, s.median),
                        unit_suffix(o.metric)
                    ),
                    s.half_range() * 100.0,
                    format!(
                        "{} .. {}",
                        fmt_value(o.metric, s.min),
                        fmt_value(o.metric, s.max)
                    ),
                    r.wall_ms / 1e3
                );
                for n in &o.notes {
                    let _ = writeln!(out, "    note: {n}");
                }
            }
            Status::Skipped(why) => {
                let _ = writeln!(out, "{:<44} skipped: {why}", r.id);
            }
            Status::Failed(why) => {
                let _ = writeln!(out, "{:<44} FAILED: {why}", r.id);
            }
        }
    }
    let total: f64 = results.iter().map(|r| r.wall_ms).sum();
    let _ = writeln!(out, "\n{} scenes, {:.1} s", results.len(), total / 1e3);
    out
}

fn unit_suffix(m: Metric) -> &'static str {
    if m.unit == "ms" { "" } else { "t/s" }
}

/// One line of a comparison.
#[derive(Debug, Clone)]
pub struct Diff {
    pub id: String,
    pub metric: Metric,
    pub base: Summary,
    pub head: Summary,
    pub gain: f64,
    pub band: f64,
    pub verdict: Verdict,
}

/// The scenes in both files, compared.
pub fn diff(base: &File, head: &File, floor: f64) -> Vec<Diff> {
    let mut out = Vec::new();
    for (id, h) in &head.rows {
        let Some(b) = base.rows.get(id) else { continue };
        if b.metric.name != h.metric.name {
            continue;
        }
        let (bs, hs) = (b.summary(), h.summary());
        let c = compare(&bs, &hs, h.metric.higher_better, floor);
        out.push(Diff {
            id: id.clone(),
            metric: h.metric,
            base: bs,
            head: hs,
            gain: c.gain,
            band: c.band,
            verdict: c.verdict,
        });
    }
    out
}

/// The comparison as text (`markdown`: a table for a PR comment, with the
/// changes first).
pub fn diff_text(base: &File, head: &File, d: &[Diff], markdown: bool) -> String {
    let mut out = String::new();
    let mut rows: Vec<&Diff> = d.iter().collect();
    rows.sort_by(|a, b| {
        let rank = |x: &Diff| match x.verdict {
            Verdict::Slower => 0,
            Verdict::Faster => 1,
            Verdict::Same => 2,
        };
        rank(a)
            .cmp(&rank(b))
            .then(a.gain.total_cmp(&b.gain))
            .then(a.id.cmp(&b.id))
    });
    let name = |v: Verdict| match v {
        Verdict::Slower => "SLOWER",
        Verdict::Faster => "faster",
        Verdict::Same => "~",
    };
    if markdown {
        let _ = writeln!(
            out,
            "| scene | base | head | change | noise band | |\n|---|---:|---:|---:|---:|---|"
        );
    } else {
        let _ = writeln!(
            out,
            "{:<44} {:>12} {:>12} {:>9} {:>8}",
            "scene", "base", "head", "change", "band"
        );
    }
    for r in &rows {
        let (b, h) = (
            fmt_value(r.metric, r.base.median),
            fmt_value(r.metric, r.head.median),
        );
        if markdown {
            let _ = writeln!(
                out,
                "| `{}` | {b} | {h} | {:+.1}% | ±{:.1}% | {} |",
                r.id,
                r.gain * 100.0,
                r.band * 100.0,
                name(r.verdict)
            );
        } else {
            let _ = writeln!(
                out,
                "{:<44} {:>12} {:>12} {:>+8.1}% {:>7.1}% {}",
                r.id,
                b,
                h,
                r.gain * 100.0,
                r.band * 100.0,
                name(r.verdict)
            );
        }
    }
    let slower = d.iter().filter(|r| r.verdict == Verdict::Slower).count();
    let faster = d.iter().filter(|r| r.verdict == Verdict::Faster).count();
    let _ = writeln!(
        out,
        "\n{} scenes compared ({} base {}, head {}): {slower} slower, {faster} faster, {} within noise",
        d.len(),
        if markdown { "" } else { "" },
        if base.rev.is_empty() {
            &base.label
        } else {
            &base.rev
        },
        if head.rev.is_empty() {
            &head.label
        } else {
            &head.rev
        },
        d.len() - slower - faster
    );
    let only_base: Vec<_> = base
        .rows
        .keys()
        .filter(|k| !head.rows.contains_key(*k))
        .collect();
    let only_head: Vec<_> = head
        .rows
        .keys()
        .filter(|k| !base.rows.contains_key(*k))
        .collect();
    if !only_base.is_empty() {
        let _ = writeln!(out, "only in base: {}", join(&only_base));
    }
    if !only_head.is_empty() {
        let _ = writeln!(out, "only in head (new scenes): {}", join(&only_head));
    }
    out
}

fn join(v: &[&String]) -> String {
    v.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
}
