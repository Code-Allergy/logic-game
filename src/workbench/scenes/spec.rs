//! The scene format and the catalog reader.
//!
//! Scenes are the `gatequest-scene` version 1 format of `docs/cli.md`
//! (name, about, workspace, inputs, press, warmup, measure, runtime, off,
//! tags, optional), paths relative to the catalog file, plus the
//! extensions the performance catalog needs (`kind`, `preset`, `sim`,
//! `gen`, `load`, `reps`, `tier`, ...), documented in `docs/performance.md`
//! ("Scenes"). A catalog file is
//!
//! ```json
//! { "format": "gatequest-scene", "version": 1,
//!   "defaults": { "warmup": {"ticks": 200000}, "reps": 5 },
//!   "scenes": [ { "name": "gallery.cpu16.interp", "workspace": "demo:cpu16",
//!                 "measure": {"ticks": 1400000}, "runtime": "interp" } ] }
//! ```
//!
//! `defaults` is merged under every scene of the file (objects merge key by
//! key, anything else is replaced); a scene can also `"use": ["name"]` the
//! entries of the file's `presets` (merged between the defaults and the
//! scene), for setups several scenes share. Keys that start with `_` are
//! comments. An unknown key is an error, so a typo cannot silently measure
//! the wrong thing.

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

/// A length in ticks, or in frames of a known console.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Span {
    Ticks(u64),
    Frames(u64),
}

/// An input held at 1 for a while: `{"input": "p1_start", "tick": 100000, "ticks": 5000}`
/// (or `frame` / `frames`). Ticks count from the start of the warm-up.
#[derive(Debug, Clone, PartialEq)]
pub struct Press {
    pub input: String,
    pub at: Span,
    /// `None`: held to the end.
    pub len: Option<Span>,
}

/// Text typed into a terminal at a tick: `{"tick": 300000, "text": "ls\r"}`
/// (or `frame`), with `"terminal"` naming a root terminal part when there
/// are several. Ticks count from the start of the warm-up, as a press's.
#[derive(Debug, Clone, PartialEq)]
pub struct Typed {
    pub at: Span,
    pub text: String,
    pub terminal: Option<String>,
}

/// Changes to the design and the inputs before and while it is measured.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Setup {
    /// ROM images (extension `load`): `{"circuit": "cart_nrom", "part": "prg_rom", "file": "../roms/x.nes", "skip": 16, "length": 16384, "at": 0}`.
    /// The ROM is the node labelled `part` in the circuit named `circuit`
    /// (every instance of the chip gets the words); `file` is relative
    /// to the catalog file.
    pub load: Vec<Value>,
    /// Root inputs held from the start.
    pub inputs: Vec<(String, u64)>,
    pub presses: Vec<Press>,
    /// Text typed into a terminal (extension `type`).
    pub typed: Vec<Typed>,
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
    /// The scene's `name`, unique over the catalog: `group.what.variant`.
    pub id: String,
    /// The catalog file's name without the extension.
    pub group: String,
    /// The folder of the catalog file: paths in the scene start there.
    pub base: PathBuf,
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
    /// Untimed ticks before the first repetition (a repetition's worth
    /// at least).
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
    /// Files that must exist (absolute); a scene whose files are missing
    /// is skipped with the reason (failed when not `optional`).
    pub needs: Vec<PathBuf>,
    /// A missing file skips the scene (`optional`, as in `docs/cli.md`).
    pub optional: bool,
    /// Which cargo features the scene needs (`jit`).
    pub features: Vec<String>,
    pub tags: Vec<String>,
}

impl Scene {
    /// The key of the design this scene starts from (source and ROMs):
    /// scenes with the same key share it.
    pub fn model_key(&self) -> String {
        format!("{:?}|{:?}|{:?}", self.base, self.source, self.setup.load)
    }

    /// The key of the compiled program (design and compiler options).
    pub fn program_key(&self) -> String {
        format!("{}|{:?}", self.model_key(), self.compile)
    }
}

/// Ticks of a frame of a console recognised by the folder name of its
/// workspace (the CLI recognises consoles by structure).
pub fn frame_ticks(workspace: &str) -> Option<u64> {
    let p = Path::new(workspace);
    let name = p
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| *n != "workspace" && *n != "manifest.json")
        .or_else(|| {
            p.parent()
                .and_then(Path::file_name)
                .and_then(|n| n.to_str())
        })?;
    match name {
        "nes" => Some(89_342),
        "gb" => Some(70_224),
        _ => None,
    }
}

fn span(v: &Value, what: &str, frame: Option<u64>) -> Result<u64, String> {
    let Some(o) = v.as_object() else {
        return Err(format!(
            "{what} takes {{\"ticks\": N}} or {{\"frames\": N}}"
        ));
    };
    if let Some(t) = o.get("ticks").and_then(Value::as_u64) {
        return Ok(t);
    }
    match (o.get("frames").and_then(Value::as_u64), frame) {
        (Some(f), Some(ft)) => Ok(f * ft),
        (Some(_), None) => Err(format!(
            "{what}: frames need a known console (nes, gb); use ticks"
        )),
        _ => Err(format!(
            "{what} takes {{\"ticks\": N}} or {{\"frames\": N}}"
        )),
    }
}

impl Scene {
    pub fn parse(value: Value, group: &str, base: &Path) -> Result<Vec<Scene>, String> {
        let id = value
            .get("name")
            .and_then(Value::as_str)
            .ok_or("a scene has no \"name\"")?
            .to_string();
        if !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            return Err(format!(
                "scene \"{id}\": a name has letters, digits, - _ and ."
            ));
        }
        let what = format!("scene {id}");
        let mut o = Obj::new(value, &what)?;
        o.take("name");
        for unsupported in ["rom", "circuit"] {
            if o.take(unsupported).is_some() {
                return Err(format!(
                    "{what}: \"{unsupported}\" is not supported by the scene runner (use \"load\" to put a ROM into a part)"
                ));
            }
        }
        let about = o.str("about")?.unwrap_or_default();
        let tier = match o.str("tier")?.as_deref() {
            None | Some("quick") => Tier::Quick,
            Some("full") => Tier::Full,
            Some("web") => Tier::Web,
            Some(t) => return Err(format!("{what}: tier \"{t}\" is quick, full or web")),
        };
        let workspace = o.str("workspace")?;
        let source = match (workspace.as_deref(), o.take("gen")) {
            (Some(w), None) => match w.strip_prefix("demo:") {
                Some(d) => Source::Demo(d.to_string()),
                None => Source::Workspace(w.to_string()),
            },
            (None, Some(Value::Object(mut g))) => {
                let kind = g
                    .shift_remove("kind")
                    .and_then(|k| k.as_str().map(String::from))
                    .ok_or(format!("{what}: gen needs a \"kind\""))?;
                Source::Gen { kind, args: g }
            }
            (None, None) => {
                return Err(format!(
                    "{what}: needs a \"workspace\" (a path, or demo:<id>) or a \"gen\""
                ));
            }
            _ => {
                return Err(format!(
                    "{what}: \"workspace\" and \"gen\" exclude each other"
                ));
            }
        };
        let frame = workspace.as_deref().and_then(frame_ticks);
        let mut needs: Vec<PathBuf> = o.strings("needs")?.iter().map(|f| base.join(f)).collect();
        if let Source::Workspace(w) = &source {
            needs.push(base.join(w));
        }
        let load = match o.take("load") {
            None => Vec::new(),
            Some(Value::Array(a)) => a,
            Some(_) => return Err(format!("{what}: \"load\" takes a list")),
        };
        for l in &load {
            if let Some(f) = l.get("file").and_then(Value::as_str) {
                needs.push(base.join(f));
            }
        }
        let mut presses = Vec::new();
        if let Some(v) = o.take("press") {
            let Value::Array(list) = v else {
                return Err(format!("{what}: \"press\" takes a list"));
            };
            for p in list {
                let mut p = Obj::new(p, &what)?;
                let input = p
                    .str("input")?
                    .ok_or(format!("{what}: a press needs an \"input\""))?;
                let pick = |p: &mut Obj, t: &str, f: &str| -> Result<Option<Span>, String> {
                    Ok(match (p.num(t)?, p.num(f)?) {
                        (Some(n), None) => Some(Span::Ticks(n)),
                        (None, Some(n)) => Some(Span::Frames(n)),
                        (None, None) => None,
                        _ => return Err(format!("{what}: a press gives {t} or {f}, not both")),
                    })
                };
                let at = pick(&mut p, "tick", "frame")?.unwrap_or(Span::Ticks(0));
                let len = pick(&mut p, "ticks", "frames")?;
                p.finish()?;
                presses.push(Press { input, at, len });
            }
        }
        let mut typed = Vec::new();
        if let Some(v) = o.take("type") {
            let Value::Array(list) = v else {
                return Err(format!("{what}: \"type\" takes a list"));
            };
            for t in list {
                let mut t = Obj::new(t, &what)?;
                let text = t
                    .str("text")?
                    .ok_or(format!("{what}: a type needs a \"text\""))?;
                let at = match (t.num("tick")?, t.num("frame")?) {
                    (Some(n), None) => Span::Ticks(n),
                    (None, Some(n)) => Span::Frames(n),
                    (None, None) => Span::Ticks(0),
                    _ => return Err(format!("{what}: a type gives tick or frame, not both")),
                };
                let terminal = t.str("terminal")?;
                t.finish()?;
                typed.push(Typed { at, text, terminal });
            }
        }
        // (Presses in frames are resolved with the frame length of the
        // scene's console now, so the runner only sees ticks.)
        let resolve = |s: Span| -> Result<u64, String> {
            match (s, frame) {
                (Span::Ticks(t), _) => Ok(t),
                (Span::Frames(f), Some(ft)) => Ok(f * ft),
                (Span::Frames(_), None) => Err(format!(
                    "{what}: frames need a known console (nes, gb); use ticks"
                )),
            }
        };
        let presses = presses
            .into_iter()
            .map(|p| {
                Ok(Press {
                    input: p.input,
                    at: Span::Ticks(resolve(p.at)?),
                    len: p.len.map(|l| resolve(l).map(Span::Ticks)).transpose()?,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let typed = typed
            .into_iter()
            .map(|t| {
                Ok(Typed {
                    at: Span::Ticks(resolve(t.at)?),
                    ..t
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let setup = Setup {
            load,
            inputs: pairs(o.take("inputs"), "inputs")?,
            presses,
            typed,
        };
        let preset = o.str("preset")?.unwrap_or_else(|| "default".into());
        let compile = CompileSpec {
            preset,
            off: o.strings("off")?,
            pack: o.str("pack")?,
            partitions: o.num("partitions")?.map(|n| n as u8),
        };
        let sim = match o.take("sim") {
            None => Map::new(),
            Some(Value::Object(m)) => m,
            Some(_) => return Err(format!("{what}: \"sim\" takes an object")),
        };
        let runtime = o.str("runtime")?;
        let kind = o.str("kind")?;
        let measure = match kind.as_deref() {
            None | Some("ticks") => Measure::Ticks,
            Some("compile") => Measure::Compile,
            Some("jit_compile") => Measure::JitCompile,
            Some("first_frame") => Measure::FirstFrame,
            Some("edit") => Measure::Edit,
            Some("wave") => Measure::Wave,
            Some("analyze") => Measure::Analyze,
            Some("design_of") => Measure::DesignOf,
            Some(m) => return Err(format!("{what}: unknown kind \"{m}\"")),
        };
        let (ticks, warm) = {
            let ticks = match o.take("measure") {
                Some(v) => span(&v, &format!("{what}: measure"), frame)?,
                None => 100_000,
            };
            let warm = match o.take("warmup") {
                Some(v) => span(&v, &format!("{what}: warmup"), frame)?,
                None => 0,
            };
            (ticks, warm)
        };
        let reps = o.num("reps")?.unwrap_or(5) as usize;
        let rep_ms = o.num("rep_ms")?.unwrap_or(250);
        let stim = o.bool("stim")?.unwrap_or(false);
        let halt = o.str("halt")?;
        let watches = o.num("watches")?.unwrap_or(16) as usize;
        let cache = o.bool("cache")?.unwrap_or(false);
        let optional = o.bool("optional")?.unwrap_or(false);
        let tags = o.strings("tags")?;
        let mut features = o.strings("features")?;
        o.finish()?;
        let backends: Vec<(Backend, String)> = match runtime.as_deref() {
            None | Some("interp") => vec![(Backend::Interp, id.clone())],
            Some("jit") => vec![(Backend::Jit, id.clone())],
            Some("local") => vec![(Backend::Local, id.clone())],
            Some("engine") => vec![(Backend::Engine, id.clone())],
            Some("both") => vec![
                (Backend::Interp, format!("{id}@interp")),
                (Backend::Jit, format!("{id}@jit")),
            ],
            Some(r) => {
                return Err(format!(
                    "{what}: runtime \"{r}\" is interp, jit, both, local or engine"
                ));
            }
        };
        if sim.get("jit").and_then(Value::as_bool) == Some(true) || measure == Measure::JitCompile {
            features.push("jit".into());
        }
        let mut out = Vec::new();
        for (backend, name) in backends {
            let mut f = features.clone();
            if backend == Backend::Jit {
                f.push("jit".into());
            }
            f.sort();
            f.dedup();
            out.push(Scene {
                id: name,
                group: group.to_string(),
                base: base.to_path_buf(),
                about: about.clone(),
                tier,
                source: source.clone(),
                setup: setup.clone(),
                compile: compile.clone(),
                sim: sim.clone(),
                backend,
                measure: measure.clone(),
                ticks,
                warm,
                reps,
                rep_ms,
                stim,
                halt: halt.clone(),
                watches,
                cache,
                needs: needs.clone(),
                optional,
                features: f,
                tags: tags.clone(),
            });
        }
        Ok(out)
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
        if doc.get("format").and_then(Value::as_str) != Some("gatequest-scene")
            || doc.get("version").and_then(Value::as_u64) != Some(1)
        {
            return Err(format!(
                "{}: not a gatequest-scene version 1 catalog (\"format\" / \"version\")",
                f.display()
            ));
        }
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
            let base = f.parent().unwrap_or(Path::new(".")).to_path_buf();
            let parsed =
                Scene::parse(merged, &group, &base).map_err(|e| format!("{}: {e}", f.display()))?;
            for scene in parsed {
                if !scene.id.starts_with(&format!("{group}.")) {
                    return Err(format!(
                        "{}: scene name \"{}\" must start with \"{group}.\"",
                        f.display(),
                        scene.id
                    ));
                }
                if !seen.insert(scene.id.clone()) {
                    return Err(format!(
                        "{}: duplicate scene name \"{}\"",
                        f.display(),
                        scene.id
                    ));
                }
                scenes.push(scene);
            }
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

    fn parse(v: Value) -> Result<Vec<Scene>, String> {
        Scene::parse(v, "g", Path::new("/repo/perf/scenes"))
    }

    #[test]
    fn defaults_merge_under_scenes() {
        let d = json!({"measure": {"ticks": 5}, "sim": {"guard": true, "fuse": true}});
        let s = json!({"name": "g.x", "workspace": "demo:cpu16", "sim": {"guard": false}});
        let scene = parse(merge(&d, &s)).unwrap().remove(0);
        assert_eq!(scene.ticks, 5);
        assert_eq!(scene.sim["guard"], json!(false));
        assert_eq!(scene.sim["fuse"], json!(true));
        assert_eq!(scene.source, Source::Demo("cpu16".into()));
    }

    #[test]
    fn unknown_fields_are_errors() {
        let s = json!({"name": "g.x", "workspace": "demo:a", "tikcs": 5});
        assert!(parse(s).unwrap_err().contains("tikcs"));
        let s = json!({"name": "g.x", "workspace": "demo:a", "rom": "x.nes"});
        assert!(parse(s).unwrap_err().contains("rom"));
    }

    #[test]
    fn runtime_both_makes_two_scenes() {
        let s = json!({"name": "g.x", "workspace": "demo:a", "runtime": "both"});
        let v = parse(s).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].id, "g.x@interp");
        assert_eq!(v[1].backend, Backend::Jit);
        assert_eq!(v[1].features, vec!["jit".to_string()]);
    }

    #[test]
    fn frames_need_a_console() {
        let nes =
            json!({"name": "g.x", "workspace": "../../nes/workspace", "measure": {"frames": 2}});
        assert_eq!(parse(nes).unwrap()[0].ticks, 2 * 89_342);
        let other = json!({"name": "g.x", "workspace": "demo:cpu16", "measure": {"frames": 2}});
        assert!(parse(other).is_err());
    }

    #[test]
    fn presses_resolve_to_ticks() {
        let s = json!({"name": "g.x", "workspace": "../../gb/workspace",
            "press": [{"input": "start", "frame": 1, "frames": 2}]});
        let p = &parse(s).unwrap()[0].setup.presses[0];
        assert_eq!(p.at, Span::Ticks(70_224));
        assert_eq!(p.len, Some(Span::Ticks(2 * 70_224)));
    }

    #[test]
    fn typing_resolves_to_ticks() {
        let s = json!({"name": "g.x", "workspace": "../../gb/workspace",
            "type": [{"frame": 2, "text": "ls\r"}, {"tick": 5, "text": "x", "terminal": "tty"}]});
        let t = &parse(s).unwrap()[0].setup.typed;
        assert_eq!(t[0].at, Span::Ticks(2 * 70_224));
        assert_eq!(t[0].text, "ls\r");
        assert_eq!(t[1].terminal.as_deref(), Some("tty"));
        let s = json!({"name": "g.x", "workspace": "demo:a", "type": [{"text": "x", "tik": 1}]});
        assert!(parse(s).unwrap_err().contains("tik"));
    }

    #[test]
    fn filters() {
        assert!(matches_filter("nes.nestest.jit", "nestest"));
        assert!(matches_filter("nes.nestest.jit", "nes.*"));
        assert!(!matches_filter("gb.x", "nes.*"));
    }
}
