//! Performance scenes: one timed run of one circuit, described in a JSON
//! file (`docs/cli.md`, "Scenes"). The command line's `bench` reads them;
//! the catalog lives in `perf/scenes/`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Map, Value};

use super::machine::{Machine, Press, Runtime, Setup};
use crate::sim::WorkspaceDocument;

pub const FORMAT: &str = "gatequest-scene";
pub const VERSION: u64 = 1;
/// Where `bench` looks for scenes named without a path.
pub const CATALOG_DIR: &str = "perf/scenes";

/// How long a part of a scene runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Span {
    Ticks(u64),
    Frames(u64),
}

impl Span {
    pub fn ticks(self, machine: &Machine) -> Result<u64, String> {
        match self {
            Span::Ticks(n) => Ok(n),
            Span::Frames(n) => machine.frames(n),
        }
    }
}

/// When a press happens: in ticks, or in frames of a known console.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenePress {
    pub input: String,
    pub at: Span,
    /// `None`: held to the end.
    pub length: Option<Span>,
}

/// A ROM image put into a ROM part of a circuit before compiling
/// (extension `load`, docs/performance.md "Scenes"): bytes `skip ..
/// skip + length` of `file` become words `at ..` of the part labelled
/// `part` in the circuit named `circuit`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RomLoad {
    pub circuit: String,
    pub part: String,
    pub file: PathBuf,
    pub skip: usize,
    pub length: Option<usize>,
    pub at: usize,
}

/// Which runtimes a scene is timed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Runtimes {
    One(Runtime),
    Both,
}

impl Runtimes {
    pub fn list(self) -> Vec<Runtime> {
        match self {
            Runtimes::One(r) => vec![r],
            Runtimes::Both => vec![Runtime::Interp, Runtime::Jit],
        }
    }
}

/// Where a scene's workspace comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Path(PathBuf),
    Demo(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub name: String,
    pub about: String,
    pub workspace: Source,
    pub circuit: Option<String>,
    pub rom: Option<PathBuf>,
    pub inputs: Vec<(String, u64)>,
    pub press: Vec<ScenePress>,
    pub warmup: Option<Span>,
    /// `None` only for a scene of the scenes runner's own kinds (see
    /// `unsupported`).
    pub measure: Option<Span>,
    pub runtimes: Runtimes,
    pub off: Vec<String>,
    pub tags: Vec<String>,
    pub optional: bool,
    /// ROM images loaded into ROM parts (extension `load`).
    pub loads: Vec<RomLoad>,
    /// Files the scene needs (extension `needs`), besides its workspace,
    /// ROM and loads.
    pub needs: Vec<PathBuf>,
    /// `quick` (none) or `full` (extension `tier`).
    pub tier: Option<String>,
    /// Extensions of the perf scenes runner that this one does not run
    /// (docs/performance.md "Scenes"): the scene is read and skipped,
    /// naming them.
    pub unsupported: Vec<String>,
    /// The file it was read from.
    pub file: PathBuf,
}

/// Keys of the perf scenes runner's extensions (docs/performance.md
/// "Scenes"), accepted in a scene.
const EXTENSIONS: [&str; 16] = [
    "kind",
    "gen",
    "load",
    "preset",
    "pack",
    "partitions",
    "sim",
    "reps",
    "rep_ms",
    "stim",
    "halt",
    "watches",
    "cache",
    "tier",
    "needs",
    "features",
];

/// One scene timed once on one runtime.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub ticks: u64,
    pub compile: Duration,
    pub run: Duration,
    /// Ticks per second over the measured part.
    pub ticks_per_sec: f64,
    /// Of real time, for a known console.
    pub real_time: Option<f64>,
}

fn span(v: &Value, what: &str) -> Result<Span, String> {
    let Value::Object(m) = v else {
        return Err(format!(
            "\"{what}\" is {{\"ticks\": N}} or {{\"frames\": N}}"
        ));
    };
    let n = |k: &str| m.get(k).and_then(Value::as_u64);
    match (n("ticks"), n("frames"), m.len()) {
        (Some(t), None, 1) => Ok(Span::Ticks(t)),
        (None, Some(f), 1) => Ok(Span::Frames(f)),
        _ => Err(format!(
            "\"{what}\" is {{\"ticks\": N}} or {{\"frames\": N}}"
        )),
    }
}

fn strings(v: &Value, what: &str) -> Result<Vec<String>, String> {
    v.as_array()
        .and_then(|a| {
            a.iter()
                .map(|s| s.as_str().map(str::to_string))
                .collect::<Option<Vec<_>>>()
        })
        .ok_or_else(|| format!("\"{what}\" is a list of strings"))
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// One scene object; `base` is the folder its paths are relative to.
pub fn parse_scene(value: &Value, base: &Path, file: &Path) -> Result<Scene, String> {
    let Value::Object(m) = value else {
        return Err("a scene is a JSON object".into());
    };
    let str_of = |k: &str| -> Result<Option<String>, String> {
        match m.get(k) {
            None => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.clone())),
            Some(_) => Err(format!("\"{k}\" is a string")),
        }
    };
    for key in m.keys() {
        let known = [
            "format",
            "version",
            "name",
            "about",
            "workspace",
            "circuit",
            "rom",
            "inputs",
            "press",
            "warmup",
            "measure",
            "runtime",
            "off",
            "tags",
            "optional",
        ];
        if !key.starts_with('_')
            && !known.contains(&key.as_str())
            && !EXTENSIONS.contains(&key.as_str())
        {
            return Err(format!("unknown key \"{key}\""));
        }
    }
    let name = str_of("name")?.ok_or("a scene needs a \"name\"")?;
    if !valid_name(&name) {
        return Err(format!(
            "scene name \"{name}\": letters, digits, '-', '_' and '.' only"
        ));
    }
    let inner = || -> Result<Scene, String> {
        // What this runner does not do, named for the skip message.
        let mut unsupported = Vec::new();
        match str_of("kind")?.as_deref() {
            None | Some("ticks") => {}
            Some(kind) => unsupported.push(format!("kind \"{kind}\"")),
        }
        match str_of("preset")?.as_deref() {
            None | Some("default") => {}
            Some(preset) => unsupported.push(format!("preset \"{preset}\"")),
        }
        for key in ["gen", "pack", "partitions", "halt", "cache"] {
            if m.get(key).is_some_and(|v| !v.is_null()) {
                unsupported.push(format!("\"{key}\""));
            }
        }
        if m.get("sim")
            .is_some_and(|v| v.as_object().is_none_or(|o| !o.is_empty()))
        {
            unsupported.push("\"sim\" options".into());
        }
        if m.get("stim").is_some_and(|v| v != &Value::Bool(false)) {
            unsupported.push("\"stim\"".into());
        }
        if m.get("watches").is_some_and(|v| v.as_u64() != Some(0)) {
            unsupported.push("\"watches\"".into());
        }
        let workspace = match str_of("workspace")? {
            Some(w) => w,
            None if m.contains_key("gen") => "demo:counter".into(),
            None => return Err("a scene needs a \"workspace\"".into()),
        };
        let workspace = match workspace.strip_prefix("demo:") {
            Some(id) => Source::Demo(id.to_string()),
            None => Source::Path(base.join(workspace)),
        };
        let inputs = match m.get("inputs") {
            None => Vec::new(),
            Some(Value::Object(i)) => i
                .iter()
                .map(|(k, v)| {
                    super::suite::number(v)
                        .map(|v| (k.clone(), v))
                        .map_err(|e| format!("inputs.{k}: {e}"))
                })
                .collect::<Result<_, _>>()?,
            Some(_) => return Err("\"inputs\" is {input: value}".into()),
        };
        let press = match m.get("press") {
            None => Vec::new(),
            Some(Value::Array(list)) => list.iter().map(press_of).collect::<Result<Vec<_>, _>>()?,
            Some(_) => return Err("\"press\" is a list".into()),
        };
        let runtimes = match str_of("runtime")?.as_deref() {
            None | Some("interp") => Runtimes::One(Runtime::Interp),
            Some("jit") => Runtimes::One(Runtime::Jit),
            Some("both") => Runtimes::Both,
            Some(r @ ("local" | "engine")) => {
                unsupported.push(format!("runtime \"{r}\""));
                Runtimes::One(Runtime::Interp)
            }
            Some(other) => {
                return Err(format!(
                    "\"runtime\" is \"interp\", \"jit\" or \"both\" (or the scenes \
                     runner's \"local\", \"engine\"), not \"{other}\""
                ));
            }
        };
        let measure = m.get("measure").map(|v| span(v, "measure")).transpose()?;
        if measure.is_none() && unsupported.is_empty() {
            return Err("a scene needs \"measure\"".into());
        }
        let loads = match m.get("load") {
            None => Vec::new(),
            Some(Value::Array(list)) => list
                .iter()
                .map(|l| load_of(l, base))
                .collect::<Result<Vec<_>, _>>()?,
            Some(_) => return Err("\"load\" is a list".into()),
        };
        let needs = m
            .get("needs")
            .map(|v| strings(v, "needs"))
            .transpose()?
            .unwrap_or_default()
            .into_iter()
            .map(|f| base.join(f))
            .collect();
        let off = match m.get("off") {
            None => Vec::new(),
            Some(v) => {
                let off = strings(v, "off")?;
                for pass in &off {
                    if !super::compiled::PASSES.contains(&pass.as_str()) {
                        return Err(format!(
                            "\"off\": no pass \"{pass}\" (passes: {:?})",
                            super::compiled::PASSES
                        ));
                    }
                }
                off
            }
        };
        Ok(Scene {
            name: name.clone(),
            about: str_of("about")?.unwrap_or_default(),
            workspace,
            circuit: str_of("circuit")?,
            rom: str_of("rom")?.map(|r| base.join(r)),
            inputs,
            press,
            warmup: m.get("warmup").map(|v| span(v, "warmup")).transpose()?,
            measure,
            runtimes,
            off,
            tags: m
                .get("tags")
                .map(|v| strings(v, "tags"))
                .transpose()?
                .unwrap_or_default(),
            optional: match m.get("optional") {
                None => false,
                Some(Value::Bool(b)) => *b,
                Some(_) => return Err("\"optional\" is true or false".into()),
            },
            loads,
            needs,
            tier: str_of("tier")?,
            unsupported,
            file: file.to_path_buf(),
        })
    };
    inner().map_err(|e| format!("scene \"{name}\": {e}"))
}

fn press_of(v: &Value) -> Result<ScenePress, String> {
    let Value::Object(m) = v else {
        return Err("a press is {input, frame, frames} or {input, tick, ticks}".into());
    };
    let input = m
        .get("input")
        .and_then(Value::as_str)
        .ok_or("a press needs an \"input\"")?
        .to_string();
    let n = |k: &str| m.get(k).and_then(Value::as_u64);
    let pick = |t: &str, f: &str| -> Result<Option<Span>, String> {
        match (n(t), n(f)) {
            (Some(x), None) => Ok(Some(Span::Ticks(x))),
            (None, Some(x)) => Ok(Some(Span::Frames(x))),
            (None, None) => Ok(None),
            _ => Err(format!("press of \"{input}\": {t} or {f}, not both")),
        }
    };
    // From tick 0 when no start is given; to the end when no length is.
    let at = pick("tick", "frame")?.unwrap_or(Span::Ticks(0));
    let length = pick("ticks", "frames")?;
    Ok(ScenePress { input, at, length })
}

fn load_of(v: &Value, base: &Path) -> Result<RomLoad, String> {
    let Value::Object(m) = v else {
        return Err("a load is {circuit, part, file, skip, length, at}".into());
    };
    for key in m.keys() {
        if !["circuit", "part", "file", "skip", "length", "at"].contains(&key.as_str()) {
            return Err(format!("load: unknown key \"{key}\""));
        }
    }
    let s = |k: &str| {
        m.get(k)
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| format!("a load needs \"{k}\""))
    };
    let n = |k: &str| -> Result<Option<usize>, String> {
        m.get(k)
            .map(|v| super::suite::number(v).map(|n| n as usize))
            .transpose()
            .map_err(|e| format!("load.{k}: {e}"))
    };
    Ok(RomLoad {
        circuit: s("circuit")?,
        part: s("part")?,
        file: base.join(s("file")?),
        skip: n("skip")?.unwrap_or(0),
        length: n("length")?,
        at: n("at")?.unwrap_or(0),
    })
}

/// `defaults` under `scene`: objects merge key by key, anything else is
/// replaced (as the perf scenes runner merges them).
fn merge(defaults: &Value, scene: &Value) -> Value {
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

/// The scenes in a file: one scene, or a catalog of them.
pub fn read_file(path: &Path) -> Result<Vec<Scene>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|e| format!("{}: not valid JSON: {e}", path.display()))?;
    parse_file(&value, path).map_err(|e| format!("{}: {e}", path.display()))
}

/// [`read_file`] of a parsed file.
pub fn parse_file(value: &Value, path: &Path) -> Result<Vec<Scene>, String> {
    let base = path.parent().unwrap_or(Path::new("."));
    let Value::Object(m) = value else {
        return Err("a scene file is a JSON object".into());
    };
    if m.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(format!("not a scene file (\"format\" is not \"{FORMAT}\")"));
    }
    match m.get("version").and_then(Value::as_u64) {
        Some(VERSION) => {}
        Some(v) if v > VERSION => {
            return Err(format!(
                "scene format version {v} is newer than this program reads ({VERSION})"
            ));
        }
        _ => return Err(format!("\"version\" must be {VERSION}")),
    }
    match m.get("scenes") {
        None => Ok(vec![parse_scene(value, base, path)?]),
        Some(Value::Array(list)) => {
            for key in m.keys() {
                if !key.starts_with('_')
                    && ![
                        "format", "version", "scenes", "about", "defaults", "presets",
                    ]
                    .contains(&key.as_str())
                {
                    return Err(format!("unknown key \"{key}\" in a catalog file"));
                }
            }
            let defaults = m.get("defaults").cloned().unwrap_or(Value::Null);
            let presets = m.get("presets").cloned().unwrap_or(Value::Null);
            let mut out = Vec::new();
            for entry in list {
                let mut entry: Map<String, Value> = entry
                    .as_object()
                    .cloned()
                    .ok_or("each of \"scenes\" is a scene object")?;
                entry.shift_remove("format");
                entry.shift_remove("version");
                // The defaults, then the presets it uses, then the entry.
                let mut merged = defaults.clone();
                match entry.shift_remove("use") {
                    None => {}
                    Some(Value::Array(names)) => {
                        for name in names {
                            let name = name.as_str().ok_or("\"use\" is a list of names")?;
                            let preset = presets
                                .get(name)
                                .ok_or_else(|| format!("no preset \"{name}\""))?;
                            merged = merge(&merged, preset);
                        }
                    }
                    Some(_) => return Err("\"use\" is a list of preset names".into()),
                }
                let merged = merge(&merged, &Value::Object(entry));
                out.push(parse_scene(&merged, base, path)?);
            }
            Ok(out)
        }
        Some(_) => Err("\"scenes\" is a list".into()),
    }
}

/// Every scene that `args` name: scene files, folders (every `*.json`
/// in them, recursively, in order) or names looked up in `catalog` (as
/// `<name>.json`, then as a scene name inside its files). No arguments:
/// the whole catalog. Names must be unique.
pub fn collect(args: &[String], catalog: &Path) -> Result<Vec<Scene>, String> {
    let mut scenes = Vec::new();
    if args.is_empty() {
        for file in json_files(catalog)? {
            scenes.extend(read_file(&file)?);
        }
    }
    for arg in args {
        let path = Path::new(arg);
        if path.is_dir() {
            for file in json_files(path)? {
                scenes.extend(read_file(&file)?);
            }
        } else if path.is_file() {
            scenes.extend(read_file(path)?);
        } else {
            let file = catalog.join(format!("{arg}.json"));
            if file.is_file() {
                scenes.extend(read_file(&file)?);
                continue;
            }
            let mut found = Vec::new();
            if catalog.is_dir() {
                for file in json_files(catalog)? {
                    found.extend(read_file(&file)?.into_iter().filter(|s| s.name == *arg));
                }
            }
            if found.is_empty() {
                return Err(format!(
                    "no scene \"{arg}\" (not a file or folder, nor a scene in {})",
                    catalog.display()
                ));
            }
            scenes.extend(found);
        }
    }
    let mut names: Vec<&str> = scenes.iter().map(|s| s.name.as_str()).collect();
    names.sort_unstable();
    if let Some(w) = names.windows(2).find(|w| w[0] == w[1]) {
        return Err(format!("two scenes are named \"{}\"", w[0]));
    }
    Ok(scenes)
}

fn json_files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let entries = std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))?;
        for entry in entries {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "json") {
                out.push(path);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Why `scene` cannot run here, when that is not a failure: an extension
/// only the perf scenes runner runs, an optional scene whose files are
/// missing, or a runtime this build lacks.
pub fn skip_reason(scene: &Scene, runtime: Runtime) -> Option<String> {
    if !scene.unsupported.is_empty() {
        return Some(format!(
            "uses {}: run it with `cargo xtask perf scenes run`",
            scene.unsupported.join(", ")
        ));
    }
    if !runtime.available() {
        return Some(format!(
            "this build has no {} runtime (build with --features jit)",
            runtime.name()
        ));
    }
    if scene.optional {
        if let Source::Path(p) = &scene.workspace
            && !p.exists()
        {
            return Some(format!("{} is missing", p.display()));
        }
        let files = scene
            .rom
            .iter()
            .chain(scene.loads.iter().map(|l| &l.file))
            .chain(&scene.needs);
        for file in files {
            if !file.exists() {
                return Some(format!("{} is missing", file.display()));
            }
        }
    }
    None
}

impl Scene {
    /// The workspace of the scene.
    pub fn workspace(&self) -> Result<WorkspaceDocument, String> {
        match &self.workspace {
            Source::Demo(id) => super::open::demo(id),
            Source::Path(p) => super::open::path(p).map(|(_, ws)| ws),
        }
    }

    /// Load, compile, warm up and time the scene once on `runtime`.
    pub fn sample(&self, ws: &WorkspaceDocument, runtime: Runtime) -> Result<Sample, String> {
        let measure = self
            .measure
            .ok_or_else(|| format!("scene \"{}\" has no \"measure\"", self.name))?;
        let loaded;
        let ws = if self.loads.is_empty() {
            ws
        } else {
            let mut copy = ws.clone();
            for load in &self.loads {
                load_rom(&mut copy, load)?;
            }
            loaded = copy;
            &loaded
        };
        let rom = match &self.rom {
            None => None,
            Some(path) => Some((
                std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?,
                path.file_name()
                    .map_or_else(|| "rom".into(), |n| n.to_string_lossy().into_owned()),
            )),
        };
        let setup = Setup {
            circuit: self.circuit.clone(),
            rom,
            inputs: self.inputs.clone(),
            off: self.off.clone(),
            runtime,
        };
        let mut machine = Machine::build(ws, &setup)?;
        let presses = self
            .press
            .iter()
            .map(|p| {
                Ok(Press {
                    input: p.input.clone(),
                    at: p.at.ticks(&machine)?,
                    ticks: match p.length {
                        Some(l) => l.ticks(&machine)?,
                        None => u64::MAX / 2,
                    },
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        if let Some(w) = self.warmup {
            let ticks = w.ticks(&machine)?;
            machine.run(ticks, &presses)?;
        }
        let ticks = measure.ticks(&machine)?;
        let timed = machine.run(ticks, &presses)?;
        let tps = timed.ticks_per_sec();
        Ok(Sample {
            ticks,
            compile: machine.compile,
            run: timed.elapsed,
            ticks_per_sec: tps,
            real_time: machine.real_time(tps),
        })
    }
}

/// Put `load`'s bytes into its ROM part (every instance of the circuit).
fn load_rom(ws: &mut WorkspaceDocument, load: &RomLoad) -> Result<(), String> {
    let bytes = std::fs::read(&load.file).map_err(|e| format!("{}: {e}", load.file.display()))?;
    let end = match load.length {
        Some(n) => load.skip + n,
        None => bytes.len(),
    };
    let slice = bytes.get(load.skip..end).ok_or_else(|| {
        format!(
            "{}: {} bytes, not enough for {}..{end}",
            load.file.display(),
            bytes.len(),
            load.skip
        )
    })?;
    let what = format!("load into {}/{}", load.circuit, load.part);
    let place = super::batch::find_circuit(ws, Some(&load.circuit))?
        .ok_or_else(|| format!("{what}: no circuit \"{}\"", load.circuit))?;
    let doc = match place {
        super::batch::Place::Root => &mut ws.root,
        super::batch::Place::Definition(id) => {
            std::sync::Arc::make_mut(ws.definitions.get_mut(&id).expect("find_circuit found it"))
        }
    };
    let node = doc
        .nodes
        .iter_mut()
        .find(|n| n.label.as_deref() == Some(load.part.as_str()))
        .ok_or_else(|| format!("{what}: no part labelled \"{}\"", load.part))?;
    let crate::sim::GateKind::Rom {
        addr_bits,
        w,
        contents,
    } = &mut node.kind
    else {
        return Err(format!("{what}: not a ROM"));
    };
    if *w > 8 {
        return Err(format!("{what}: a {w}-bit ROM; loads are of bytes"));
    }
    let size = 1usize << *addr_bits;
    if load.at + slice.len() > size {
        return Err(format!(
            "{what}: {} bytes at {} pass the end of its {size} words",
            slice.len(),
            load.at
        ));
    }
    if contents.len() < load.at + slice.len() {
        contents.resize(load.at + slice.len(), 0);
    }
    for (i, b) in slice.iter().enumerate() {
        contents[load.at + i] = u64::from(*b);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn parse(v: Value) -> Result<Vec<Scene>, String> {
        parse_file(&v, Path::new("perf/scenes/x.json"))
    }

    #[test]
    fn a_scene_reads_with_paths_beside_its_file() {
        let s = parse(json!({
            "format": "gatequest-scene", "version": 1, "name": "nes-x",
            "workspace": "../../nes/workspace", "rom": "rom.nes",
            "inputs": {"reset": 0, "sel": "0x3"},
            "press": [{"input": "p1_start", "frame": 3, "frames": 2}],
            "warmup": {"frames": 1}, "measure": {"ticks": 500},
            "runtime": "both", "off": ["lift"], "tags": ["nes"], "optional": true,
            "_note": "comments are fine"
        }))
        .expect("parses");
        let s = &s[0];
        assert_eq!(
            s.workspace,
            Source::Path(PathBuf::from("perf/scenes/../../nes/workspace"))
        );
        assert_eq!(s.rom, Some(PathBuf::from("perf/scenes/rom.nes")));
        assert_eq!(s.inputs, vec![("reset".into(), 0), ("sel".into(), 3)]);
        assert_eq!(s.press[0].at, Span::Frames(3));
        assert_eq!(s.measure, Some(Span::Ticks(500)));
        assert_eq!(s.runtimes.list(), vec![Runtime::Interp, Runtime::Jit]);
    }

    #[test]
    fn bad_scenes_say_what_is_wrong() {
        let base = json!({"format": "gatequest-scene", "version": 1, "name": "a",
                          "workspace": "demo:counter", "measure": {"ticks": 10}});
        assert!(parse(base.clone()).is_ok());
        let with = |k: &str, v: Value| {
            let mut b = base.clone();
            b[k] = v;
            parse(b).unwrap_err()
        };
        assert!(with("version", json!(2)).contains("newer"));
        assert!(with("color", json!(1)).contains("unknown key"));
        assert!(with("measure", json!({"ticks": 1, "frames": 2})).contains("measure"));
        assert!(with("runtime", json!("gpu")).contains("runtime"));
        assert!(with("off", json!(["nope"])).contains("no pass"));
        assert!(with("name", json!("a b")).contains("letters"));
        assert!(with("format", json!("other")).contains("not a scene file"));
    }

    #[test]
    fn a_catalog_holds_several_scenes() {
        let s = parse(
            json!({"format": "gatequest-scene", "version": 1, "scenes": [
                {"name": "a", "workspace": "demo:counter", "measure": {"ticks": 10}},
                {"name": "b", "workspace": "demo:counter", "measure": {"ticks": 20}}
            ]}),
        )
        .expect("parses");
        assert_eq!(s.len(), 2);
        assert_eq!(s[1].measure, Some(Span::Ticks(20)));
    }

    #[test]
    fn a_demo_scene_samples() {
        let s = &parse(
            json!({"format": "gatequest-scene", "version": 1, "name": "c",
                              "workspace": "demo:counter", "warmup": {"ticks": 10},
                              "measure": {"ticks": 1000}}),
        )
        .expect("parses")[0];
        let ws = s.workspace().expect("the demo");
        let sample = s.sample(&ws, Runtime::Interp).expect("runs");
        assert_eq!(sample.ticks, 1000);
        assert!(sample.real_time.is_none());
        let frames = &parse(
            json!({"format": "gatequest-scene", "version": 1, "name": "f",
                                   "workspace": "demo:counter", "measure": {"frames": 1}}),
        )
        .expect("parses")[0];
        assert!(
            frames
                .sample(&ws, Runtime::Interp)
                .unwrap_err()
                .contains("frames")
        );
    }

    #[test]
    fn missing_files_skip_optional_scenes_only() {
        let mut s = parse(
            json!({"format": "gatequest-scene", "version": 1, "name": "o",
                                 "workspace": "no/such/place", "measure": {"ticks": 1},
                                 "optional": true}),
        )
        .expect("parses")
        .remove(0);
        assert!(skip_reason(&s, Runtime::Interp).is_some());
        s.optional = false;
        assert!(skip_reason(&s, Runtime::Interp).is_none());
    }

    #[test]
    fn the_perf_runners_extensions_are_read() {
        let s = parse(json!({"format": "gatequest-scene", "version": 1,
        "defaults": {"optional": true, "workspace": "../../nes/workspace",
                     "measure": {"ticks": 1000}, "warmup": {"ticks": 10}, "reps": 5},
        "presets": {"nestest": {"load": [{"circuit": "cart_nrom", "part": "prg_rom",
            "file": "../../nes/roms/other/nestest.nes", "skip": 16, "length": 16384, "at": 0}]}},
        "scenes": [
            {"name": "nes.nestest.interp", "use": ["nestest"], "tier": "full",
             "press": [{"input": "p1_start", "tick": 50}]},
            {"name": "nes.compile", "kind": "compile", "reps": 3},
            {"name": "nes.engine", "runtime": "engine", "sim": {"jit": true}, "rep_ms": 300},
            {"name": "stress.chain", "gen": {"shape": "chain"},
             "measure": {"ticks": 10}},
            {"name": "nes.jit-noguard", "sim": {"guard": false}, "runtime": "jit"}
        ]}))
        .expect("parses");
        let nestest = &s[0];
        assert_eq!(nestest.loads.len(), 1);
        assert_eq!(nestest.loads[0].skip, 16);
        assert_eq!(nestest.tier.as_deref(), Some("full"));
        assert_eq!(nestest.press[0].length, None);
        assert_eq!(nestest.measure, Some(Span::Ticks(1000)));
        assert!(nestest.unsupported.is_empty());
        for other in &s[1..] {
            let why = skip_reason(other, Runtime::Interp).expect("skipped");
            assert!(why.contains("perf scenes run"), "{}: {why}", other.name);
        }
        assert!(s[1].unsupported[0].contains("compile"));
        assert!(s[2].unsupported.iter().any(|u| u.contains("engine")));
    }

    #[test]
    fn a_load_fills_a_rom_part() {
        let mut ws = crate::editor::workspace::parse_workspace_text(
            "nes",
            include_str!("../../nes/workspace/manifest.json"),
        )
        .expect("parses");
        let dir = std::env::temp_dir().join(format!("gq-scene-load-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("rom.bin");
        std::fs::write(&file, [9u8, 1, 2, 3, 4]).unwrap();
        let load = RomLoad {
            circuit: "cart_nrom".into(),
            part: "prg_rom".into(),
            file,
            skip: 1,
            length: Some(3),
            at: 5,
        };
        load_rom(&mut ws, &load).expect("loads");
        let place = super::super::batch::find_circuit(&ws, Some("cart_nrom"))
            .unwrap()
            .unwrap();
        let doc = super::super::batch::circuit_at(&ws, place);
        let rom = doc
            .nodes
            .iter()
            .find(|n| n.label.as_deref() == Some("prg_rom"))
            .unwrap();
        let crate::sim::GateKind::Rom { contents, .. } = &rom.kind else {
            panic!("a ROM")
        };
        assert_eq!(&contents[5..8], &[1, 2, 3]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
