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
    pub length: Span,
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
    pub measure: Span,
    pub runtimes: Runtimes,
    pub off: Vec<String>,
    pub tags: Vec<String>,
    pub optional: bool,
    /// The file it was read from.
    pub file: PathBuf,
}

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
        if !key.starts_with('_') && !known.contains(&key.as_str()) {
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
        let workspace = str_of("workspace")?.ok_or("a scene needs a \"workspace\"")?;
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
            Some(other) => {
                return Err(format!(
                    "\"runtime\" is \"interp\", \"jit\" or \"both\", not \"{other}\""
                ));
            }
        };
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
            measure: span(
                m.get("measure").ok_or("a scene needs \"measure\"")?,
                "measure",
            )?,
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
    let (at, length) = match (n("frame"), n("frames"), n("tick"), n("ticks")) {
        (Some(f), Some(l), None, None) => (Span::Frames(f), Span::Frames(l)),
        (None, None, Some(t), Some(l)) => (Span::Ticks(t), Span::Ticks(l)),
        _ => {
            return Err(format!(
                "press of \"{input}\": give frame and frames, or tick and ticks"
            ));
        }
    };
    Ok(ScenePress { input, at, length })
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
                    && !["format", "version", "scenes", "about"].contains(&key.as_str())
                {
                    return Err(format!("unknown key \"{key}\" in a catalog file"));
                }
            }
            let mut out = Vec::new();
            for entry in list {
                let mut entry: Map<String, Value> = entry
                    .as_object()
                    .cloned()
                    .ok_or("each of \"scenes\" is a scene object")?;
                entry.shift_remove("format");
                entry.shift_remove("version");
                out.push(parse_scene(&Value::Object(entry), base, path)?);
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

/// Why `scene` cannot run here, when that is not a failure: an optional
/// scene whose files are missing, or a runtime this build lacks.
pub fn skip_reason(scene: &Scene, runtime: Runtime) -> Option<String> {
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
        if let Some(rom) = scene.rom.as_ref().filter(|r| !r.exists()) {
            return Some(format!("{} is missing", rom.display()));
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
                    ticks: p.length.ticks(&machine)?,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        if let Some(w) = self.warmup {
            let ticks = w.ticks(&machine)?;
            machine.run(ticks, &presses)?;
        }
        let ticks = self.measure.ticks(&machine)?;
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
        assert_eq!(s.measure, Span::Ticks(500));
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
        assert_eq!(s[1].measure, Span::Ticks(20));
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
}
