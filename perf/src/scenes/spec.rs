//! The scene format: what a scene file holds and how it is read.
//!
//! A scene file (`perf/scenes/<group>.json`) is
//!
//! ```json
//! { "defaults": { "ticks": 200000, "reps": 7 },
//!   "scenes": [ { "id": "gallery/cpu16/interp", "source": {"demo": "cpu16"},
//!                 "measure": "ticks", "backend": "interp" } ] }
//! ```
//!
//! `defaults` is merged under every scene of the file (objects merge key by
//! key, anything else is replaced); a scene can also `"use": ["name"]` the
//! entries of the file's `presets` (merged between the defaults and the
//! scene), for setups several scenes share. Keys that start with `_` are comments.
//! An unknown key is an error, so a typo cannot silently measure the wrong
//! thing. `docs/performance.md` ("Scenes") documents every field.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

/// Which run includes a scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    /// In every run (`--tier quick` and `--tier full`).
    Quick,
    /// Only in the full run (long designs, long measurements).
    Full,
    /// Needs a browser (the wasm path): its own run, `--tier web`.
    Web,
}

impl Tier {
    pub fn name(self) -> &'static str {
        match self {
            Tier::Quick => "quick",
            Tier::Full => "full",
            Tier::Web => "web",
        }
    }
}

/// Where a scene's design comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// A workspace folder (holding `manifest.json`), relative to the repository.
    Workspace(String),
    /// A built-in demo or gallery item by id.
    Demo(String),
    /// A generated stress design (`stress.rs`).
    Gen {
        kind: String,
        args: Map<String, Value>,
    },
}

/// Changes to the design before it is measured.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Setup {
    /// ROM images: `{"circuit": "cart_nrom", "part": "prg_rom", "file": "nes/roms/other/nestest.nes", "skip": 16, "length": 16384}`.
    /// The ROM is the node labelled `part` in the circuit named `circuit`
    /// (every instance of the chip gets the words).
    pub load: Vec<Value>,
    /// Root inputs held from the start.
    pub inputs: Vec<(String, u64)>,
    /// Root inputs held from the warm-up on (after power-on: a reset
    /// released, a button pressed).
    pub after_warm: Vec<(String, u64)>,
}

/// Compiler options: a preset and what to switch off.
#[derive(Debug, Clone, PartialEq)]
pub struct CompileSpec {
    /// `default`, `editor` (`Options::debug`) or `unoptimized`.
    pub preset: String,
    /// Option names to turn off (`lift`, `words`, `func_match`, ...).
    pub off: Vec<String>,
    pub pack: Option<String>,
    pub partitions: Option<u8>,
}

impl Default for CompileSpec {
    fn default() -> Self {
        Self {
            preset: "default".into(),
            off: Vec::new(),
            pack: None,
            partitions: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    /// `Sim::run` on the block interpreter.
    Interp,
    /// `Sim::run` on the Cranelift JIT (feature `jit`).
    Jit,
    /// `LocalEngine`: the engine's frame loop on this thread.
    Local,
    /// The threaded `Engine` (tiered JIT when `sim.jit`, spec when asked).
    Engine,
}

/// What a scene measures. Each has one headline metric.
#[derive(Debug, Clone, PartialEq)]
pub enum Measure {
    /// Ticks per second.
    Ticks,
    /// Milliseconds to compile the design (`compile`).
    Compile,
    /// Milliseconds to compile the compiled program to native code.
    JitCompile,
    /// Milliseconds from loading a design into the threaded engine to its
    /// first published frame past tick 0 (the interpreter's start), and to
    /// the tiered code taking over.
    FirstFrame,
    /// Milliseconds from an edit to a compiled program: `design_of`
    /// plus `compile` (with `cache` the function-match cache survives
    /// between edits, the editor's incremental path).
    Edit,
    /// Ticks per second while `watches` nets are recorded as waveforms.
    Wave,
    /// Milliseconds of the circuit statistics (`sim::stats::analyze`).
    Analyze,
    /// Milliseconds of `design_of` (workspace to netlist).
    DesignOf,
}

impl Measure {
    pub fn name(&self) -> &'static str {
        match self {
            Measure::Ticks => "ticks",
            Measure::Compile => "compile",
            Measure::JitCompile => "jit_compile",
            Measure::FirstFrame => "first_frame",
            Measure::Edit => "edit",
            Measure::Wave => "wave",
            Measure::Analyze => "analyze",
            Measure::DesignOf => "design_of",
        }
    }
}

/// One scene.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub id: String,
    pub group: String,
    pub about: String,
    pub tier: Tier,
    pub source: Source,
    pub setup: Setup,
    pub compile: CompileSpec,
    /// `SimOptions` overrides, by field name.
    pub sim: Map<String, Value>,
    pub backend: Backend,
    pub measure: Measure,
    /// Ticks per repetition in the quick tier (calibrated so a repetition
    /// takes at least ~200 ms; `scenes calibrate` prints the numbers).
    pub ticks: u64,
    /// Untimed ticks before the first repetition.
    pub warm: u64,
    /// Repetitions in the quick tier (the median of these is the result).
    pub reps: usize,
    /// Wall time of one repetition of an engine scene, ms.
    pub rep_ms: u64,
    /// Random root inputs every tick (the throughput benchmarks of the
    /// simulator), instead of a free-running design.
    pub stim: bool,
    /// A root output that goes to 1 when the program ends; the run restarts.
    pub halt: Option<String>,
    /// Waveform nets for `wave`.
    pub watches: usize,
    /// `edit`: keep the function-match cache between edits.
    pub cache: bool,
    /// Files that must exist (relative to the repository); a scene whose
    /// files are missing is skipped with the reason.
    pub needs: Vec<String>,
    /// Which cargo features the scene needs (`jit`).
    pub features: Vec<String>,
    /// Quick tier: take a repetition's metric from the last N reps only.
    pub tags: Vec<String>,
}

impl Scene {
    /// The key of the design this scene starts from (source and setup):
    /// scenes with the same key share it.
    pub fn model_key(&self) -> String {
        format!("{:?}|{:?}", self.source, self.setup.load)
    }

    /// The key of the compiled program (design and compiler options).
    pub fn program_key(&self) -> String {
        format!("{}|{:?}", self.model_key(), self.compile)
    }
}

/// An object whose keys are taken one by one; what is left over is an error.
struct Obj<'a> {
    map: Map<String, Value>,
    what: &'a str,
}

impl<'a> Obj<'a> {
    fn new(v: Value, what: &'a str) -> Result<Self, String> {
        match v {
            Value::Object(map) => Ok(Obj { map, what }),
            _ => Err(format!("{what}: an object is expected")),
        }
    }
    fn take(&mut self, key: &str) -> Option<Value> {
        self.map.shift_remove(key).filter(|v| !v.is_null())
    }
    fn str(&mut self, key: &str) -> Result<Option<String>, String> {
        match self.take(key) {
            None => Ok(None),
            Some(Value::String(s)) => Ok(Some(s)),
            Some(_) => Err(format!("{}: \"{key}\" takes a text", self.what)),
        }
    }
    fn num(&mut self, key: &str) -> Result<Option<u64>, String> {
        match self.take(key) {
            None => Ok(None),
            Some(v) => v
                .as_u64()
                .or_else(|| v.as_f64().filter(|f| *f >= 0.0).map(|f| f as u64))
                .map(Some)
                .ok_or_else(|| format!("{}: \"{key}\" takes a number", self.what)),
        }
    }
    fn bool(&mut self, key: &str) -> Result<Option<bool>, String> {
        match self.take(key) {
            None => Ok(None),
            Some(Value::Bool(b)) => Ok(Some(b)),
            Some(_) => Err(format!("{}: \"{key}\" takes true or false", self.what)),
        }
    }
    fn strings(&mut self, key: &str) -> Result<Vec<String>, String> {
        match self.take(key) {
            None => Ok(Vec::new()),
            Some(Value::Array(a)) => a
                .into_iter()
                .map(|v| {
                    v.as_str()
                        .map(str::to_string)
                        .ok_or_else(|| format!("{}: \"{key}\" takes texts", self.what))
                })
                .collect(),
            Some(_) => Err(format!("{}: \"{key}\" takes a list of texts", self.what)),
        }
    }
    fn finish(self) -> Result<(), String> {
        match self.map.keys().find(|k| !k.starts_with('_')) {
            Some(k) => Err(format!("{}: unknown field \"{k}\"", self.what)),
            None => Ok(()),
        }
    }
}

fn pairs(v: Option<Value>, what: &str) -> Result<Vec<(String, u64)>, String> {
    let Some(v) = v else { return Ok(Vec::new()) };
    let Value::Object(m) = v else {
        return Err(format!("{what} takes {{name: value}}"));
    };
    m.into_iter()
        .map(|(k, v)| {
            v.as_u64()
                .map(|n| (k.clone(), n))
                .ok_or_else(|| format!("{what}.{k} takes a number"))
        })
        .collect()
}

/// `defaults` under `scene`: objects merge, anything else is replaced.
pub fn merge(defaults: &Value, scene: &Value) -> Value {
    match (defaults, scene) {
        (Value::Object(d), Value::Object(s)) => {
            let mut out = d.clone();
            for (k, v) in s {
                let merged = match d.get(k) {
                    Some(base) => merge(base, v),
                    None => v.clone(),
                };
                out.insert(k.clone(), merged);
            }
            Value::Object(out)
        }
        (_, s) => s.clone(),
    }
}

impl Scene {
    pub fn parse(value: Value, group: &str) -> Result<Scene, String> {
        let id = value
            .get("id")
            .and_then(Value::as_str)
            .ok_or("a scene has no \"id\"")?
            .to_string();
        let what = format!("scene {id}");
        let mut o = Obj::new(value, &what)?;
        o.take("id");
        let about = o.str("about")?.unwrap_or_default();
        let tier = match o.str("tier")?.as_deref() {
            None | Some("quick") => Tier::Quick,
            Some("full") => Tier::Full,
            Some("web") => Tier::Web,
            Some(t) => return Err(format!("{what}: tier \"{t}\" is quick, full or web")),
        };
        let source = {
            let mut s = Obj::new(
                o.take("source").ok_or(format!("{what}: no \"source\""))?,
                &what,
            )?;
            let src = if let Some(w) = s.str("workspace")? {
                Source::Workspace(w)
            } else if let Some(d) = s.str("demo")? {
                Source::Demo(d)
            } else if let Some(k) = s.str("gen")? {
                let args = match s.take("args") {
                    Some(Value::Object(m)) => m,
                    None => Map::new(),
                    Some(_) => return Err(format!("{what}: source.args takes an object")),
                };
                Source::Gen { kind: k, args }
            } else {
                return Err(format!("{what}: source needs workspace, demo or gen"));
            };
            s.finish()?;
            src
        };
        let mut needs = o.strings("needs")?;
        let setup = match o.take("setup") {
            None => Setup::default(),
            Some(v) => {
                let mut s = Obj::new(v, &what)?;
                let load = match s.take("load") {
                    None => Vec::new(),
                    Some(Value::Array(a)) => a,
                    Some(_) => return Err(format!("{what}: setup.load takes a list")),
                };
                for l in &load {
                    if let Some(f) = l.get("file").and_then(Value::as_str) {
                        needs.push(f.to_string());
                    }
                }
                let setup = Setup {
                    load,
                    inputs: pairs(s.take("inputs"), "setup.inputs")?,
                    after_warm: pairs(s.take("after_warm"), "setup.after_warm")?,
                };
                s.finish()?;
                setup
            }
        };
        let compile = match o.take("compile") {
            None => CompileSpec::default(),
            Some(Value::String(p)) => CompileSpec {
                preset: p,
                ..Default::default()
            },
            Some(v) => {
                let mut c = Obj::new(v, &what)?;
                let spec = CompileSpec {
                    preset: c.str("preset")?.unwrap_or_else(|| "default".into()),
                    off: c.strings("off")?,
                    pack: c.str("pack")?,
                    partitions: c.num("partitions")?.map(|n| n as u8),
                };
                c.finish()?;
                spec
            }
        };
        let sim = match o.take("sim") {
            None => Map::new(),
            Some(Value::Object(m)) => m,
            Some(_) => return Err(format!("{what}: \"sim\" takes an object")),
        };
        let backend = match o.str("backend")?.as_deref() {
            None | Some("interp") => Backend::Interp,
            Some("jit") => Backend::Jit,
            Some("local") => Backend::Local,
            Some("engine") => Backend::Engine,
            Some(b) => {
                return Err(format!(
                    "{what}: backend \"{b}\" is interp, jit, local or engine"
                ));
            }
        };
        let measure = match o.str("measure")?.as_deref() {
            None | Some("ticks") => Measure::Ticks,
            Some("compile") => Measure::Compile,
            Some("jit_compile") => Measure::JitCompile,
            Some("first_frame") => Measure::FirstFrame,
            Some("edit") => Measure::Edit,
            Some("wave") => Measure::Wave,
            Some("analyze") => Measure::Analyze,
            Some("design_of") => Measure::DesignOf,
            Some(m) => return Err(format!("{what}: unknown measure \"{m}\"")),
        };
        let mut features = o.strings("features")?;
        if backend == Backend::Jit || measure == Measure::JitCompile {
            features.push("jit".into());
        }
        if sim.get("jit").and_then(Value::as_bool) == Some(true) {
            features.push("jit".into());
        }
        features.sort();
        features.dedup();
        let scene = Scene {
            group: group.to_string(),
            about,
            tier,
            source,
            setup,
            compile,
            sim,
            backend,
            measure,
            ticks: o.num("ticks")?.unwrap_or(100_000),
            warm: o.num("warm")?.unwrap_or(0),
            reps: o.num("reps")?.unwrap_or(7) as usize,
            rep_ms: o.num("rep_ms")?.unwrap_or(250),
            stim: o.bool("stim")?.unwrap_or(false),
            halt: o.str("halt")?,
            watches: o.num("watches")?.unwrap_or(16) as usize,
            cache: o.bool("cache")?.unwrap_or(false),
            needs: {
                needs.sort();
                needs.dedup();
                needs
            },
            features,
            tags: o.strings("tags")?,
            id,
        };
        o.finish()?;
        Ok(scene)
    }
}

/// Every scene of the files in `dir` (`*.json`, sorted by name), checked:
/// ids are unique and start with the file's group.
pub fn load_dir(dir: &Path) -> Result<Vec<Scene>, String> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    let mut scenes = Vec::new();
    let mut seen = BTreeSet::new();
    for f in files {
        let group = f
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let text = std::fs::read_to_string(&f).map_err(|e| format!("{}: {e}", f.display()))?;
        let doc: Value =
            serde_json::from_str(&text).map_err(|e| format!("{}: not JSON: {e}", f.display()))?;
        let defaults = doc.get("defaults").cloned().unwrap_or(Value::Null);
        let list = doc
            .get("scenes")
            .and_then(Value::as_array)
            .ok_or_else(|| format!("{}: no \"scenes\" list", f.display()))?;
        let presets = doc.get("presets").cloned().unwrap_or(Value::Null);
        for s in list {
            // defaults, then the presets the scene `use`s, then the scene.
            let mut merged = defaults.clone();
            if let Some(Value::Array(names)) = s.get("use") {
                for n in names {
                    let name = n.as_str().unwrap_or_default();
                    let preset = presets
                        .get(name)
                        .ok_or_else(|| format!("{}: no preset \"{name}\"", f.display()))?;
                    merged = merge(&merged, preset);
                }
            }
            let mut s = s.clone();
            if let Some(o) = s.as_object_mut() {
                o.shift_remove("use");
            }
            let merged = merge(&merged, &s);
            let scene =
                Scene::parse(merged, &group).map_err(|e| format!("{}: {e}", f.display()))?;
            if !scene.id.starts_with(&format!("{group}/")) {
                return Err(format!(
                    "{}: scene id \"{}\" must start with \"{group}/\"",
                    f.display(),
                    scene.id
                ));
            }
            if !seen.insert(scene.id.clone()) {
                return Err(format!(
                    "{}: duplicate scene id \"{}\"",
                    f.display(),
                    scene.id
                ));
            }
            scenes.push(scene);
        }
    }
    Ok(scenes)
}

/// Scenes matching `filter` (a comma separated list of substrings or
/// `prefix*` patterns; empty: all) and `tier`: a quick run takes the
/// quick scenes, a full run the quick and the full ones.
pub fn select<'a>(scenes: &'a [Scene], tier: Tier, filter: &[String]) -> Vec<&'a Scene> {
    scenes
        .iter()
        .filter(|s| match tier {
            Tier::Quick => s.tier == Tier::Quick,
            Tier::Full => s.tier != Tier::Web,
            Tier::Web => s.tier == Tier::Web,
        })
        .filter(|s| filter.is_empty() || filter.iter().any(|f| matches_filter(&s.id, f)))
        .collect()
}

fn matches_filter(id: &str, f: &str) -> bool {
    match f.strip_suffix('*') {
        Some(prefix) => id.starts_with(prefix),
        None => id.contains(f),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn defaults_merge_under_scenes() {
        let d = json!({"ticks": 5, "sim": {"guard": true, "fuse": true}});
        let s = json!({"id": "g/x", "source": {"demo": "cpu16"}, "sim": {"guard": false}});
        let scene = Scene::parse(merge(&d, &s), "g").unwrap();
        assert_eq!(scene.ticks, 5);
        assert_eq!(scene.sim["guard"], json!(false));
        assert_eq!(scene.sim["fuse"], json!(true));
    }

    #[test]
    fn unknown_fields_are_errors() {
        let s = json!({"id": "g/x", "source": {"demo": "a"}, "tikcs": 5});
        assert!(Scene::parse(s, "g").unwrap_err().contains("tikcs"));
        let s = json!({"id": "g/x", "source": {"demo": "a", "foo": 1}});
        assert!(Scene::parse(s, "g").is_err());
    }

    #[test]
    fn filters() {
        assert!(matches_filter("nes/nestest/jit", "nestest"));
        assert!(matches_filter("nes/nestest/jit", "nes/*"));
        assert!(!matches_filter("gb/x", "nes/*"));
    }
}
