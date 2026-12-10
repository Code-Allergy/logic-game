//! Building what a scene measures: the design (from a workspace folder, a
//! built-in demo or a generator), the setup (ROM images), and the compiled
//! program. A [`Ctx`] shares them between scenes: the NES console is read,
//! flattened and compiled once for every scene that starts from it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::mcp::{memfile, suite};
use crate::sim::netlist::design_of;
use crate::sim::{GateKind, WorkspaceDocument};
use logi_sim::compile::{Options, PackMode, Program, compile};
use logi_sim::netlist::Design;
use logi_sim::sim::{SimOptions, SpecOptions};
use serde_json::Value;

use crate::workbench::scenes::spec::{CompileSpec, Scene, Source};
use crate::workbench::scenes::stress;

/// A scene's design, before compiling.
pub struct Model {
    /// The workspace, for sources that have one (edits and the statistics
    /// work on it).
    pub ws: Option<WorkspaceDocument>,
    pub design: Arc<Design>,
}

/// Shared state of a run: where the repository is, and what was built.
pub struct Ctx {
    pub root: PathBuf,
    models: HashMap<String, Arc<Model>>,
    programs: HashMap<String, Arc<Program>>,
}

impl Ctx {
    pub fn new(root: PathBuf) -> Self {
        Ctx {
            root,
            models: HashMap::new(),
            programs: HashMap::new(),
        }
    }

    /// The first of the scene's files that does not exist.
    pub fn missing(&self, scene: &Scene) -> Option<String> {
        scene
            .needs
            .iter()
            .find(|f| !f.exists())
            .map(|f| display_path(&self.root, f))
    }

    pub fn model(&mut self, scene: &Scene) -> Result<Arc<Model>, String> {
        let key = scene.model_key();
        if let Some(m) = self.models.get(&key) {
            return Ok(Arc::clone(m));
        }
        let m = Arc::new(build_model(scene)?);
        self.models.insert(key, Arc::clone(&m));
        Ok(m)
    }

    pub fn program(&mut self, scene: &Scene) -> Result<Arc<Program>, String> {
        let key = scene.program_key();
        if let Some(p) = self.programs.get(&key) {
            return Ok(Arc::clone(p));
        }
        let model = self.model(scene)?;
        let p = Arc::new(
            compile(&model.design, &options_of(&scene.compile)?)
                .map_err(|e| format!("compile: {e:?}"))?,
        );
        self.programs.insert(key, Arc::clone(&p));
        Ok(p)
    }
}

/// A path relative to the repository where possible, `..` folded.
fn display_path(root: &Path, p: &Path) -> String {
    let p = p.components().fold(PathBuf::new(), |mut acc, c| {
        match c {
            std::path::Component::ParentDir => {
                acc.pop();
            }
            c => acc.push(c),
        }
        acc
    });
    p.strip_prefix(root).unwrap_or(&p).display().to_string()
}

fn build_model(scene: &Scene) -> Result<Model, String> {
    let mut ws = match &scene.source {
        Source::Workspace(folder) => Some(suite::read_workspace(&scene.base.join(folder))?),
        Source::Demo(id) => {
            let catalog = crate::sim::demos::catalog().map_err(str::to_string)?;
            let demo = catalog.get(id).ok_or_else(|| format!("no demo {id}"))?;
            Some((*demo.workspace).clone())
        }
        Source::Gen { .. } => None,
    };
    if !scene.setup.load.is_empty() {
        let ws = ws.as_mut().ok_or("load needs a workspace or demo source")?;
        for l in &scene.setup.load {
            load_rom(&scene.base, ws, l)?;
        }
    }
    let design = match &ws {
        Some(ws) => design_of(ws)?,
        None => stress::design(&scene.source)?,
    };
    Ok(Model {
        ws,
        design: Arc::new(design),
    })
}

/// Put an image into the ROM `part` of the circuit named `circuit`.
fn load_rom(root: &Path, ws: &mut WorkspaceDocument, spec: &Value) -> Result<(), String> {
    let text = |k: &str| {
        spec.get(k)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("load needs \"{k}\""))
    };
    let (circuit, part, file) = (text("circuit")?, text("part")?, text("file")?);
    let find = |doc: &mut crate::sim::CircuitDocument| -> Result<bool, String> {
        if doc.name != circuit {
            return Ok(false);
        }
        for n in &mut doc.nodes {
            if n.label.as_deref() != Some(part) {
                continue;
            }
            let GateKind::Rom {
                addr_bits,
                w,
                contents,
            } = &mut n.kind
            else {
                return Err(format!("{circuit}/{part} is not a ROM"));
            };
            // The file path is the scene's; the rest of the spec is the
            // memory-file format of the MCP server.
            let mut spec = spec.clone();
            spec["file"] = Value::String(root.join(file).to_string_lossy().into_owned());
            for k in ["circuit", "part"] {
                spec.as_object_mut().map(|m| m.shift_remove(k));
            }
            let load = memfile::read(&spec, *w)?;
            memfile::place(contents, *addr_bits, &load)?;
            return Ok(true);
        }
        Ok(false)
    };
    let mut done = find(&mut ws.root)?;
    for def in ws.definitions.values_mut() {
        done |= find(std::sync::Arc::make_mut(def))?;
    }
    if done {
        Ok(())
    } else {
        Err(format!(
            "no ROM \"{part}\" in a circuit named \"{circuit}\""
        ))
    }
}

/// The compiler options of a scene.
pub fn options_of(c: &CompileSpec) -> Result<Options, String> {
    let mut o = match c.preset.as_str() {
        "default" => Options::default(),
        "editor" => Options::debug(),
        "unoptimized" => Options::unoptimized(),
        p => {
            return Err(format!(
                "compile preset \"{p}\": default, editor or unoptimized"
            ));
        }
    };
    for name in &c.off {
        match name.as_str() {
            "const_fold" => o.const_fold = false,
            "alias" => o.alias = false,
            "cse" => o.cse = false,
            "dce" => o.dce = false,
            "lift" => o.lift = false,
            "func_match" => o.func_match = false,
            "words" => o.words = false,
            "clock_phases" => o.clock_phases = false,
            "tables" => o.tables = false,
            "shifts" => o.shifts = false,
            "barrels" => o.barrels = false,
            other => return Err(format!("unknown compiler option \"{other}\"")),
        }
    }
    if let Some(p) = &c.pack {
        o.pack = match p.as_str() {
            "off" => PackMode::Off,
            "aligned" => PackMode::Aligned,
            "all" => PackMode::All,
            "auto" => PackMode::Auto,
            other => return Err(format!("pack \"{other}\": off, aligned, all or auto")),
        };
    }
    if let Some(n) = c.partitions {
        o.partitions = n;
    }
    Ok(o)
}

/// The runtime options of a scene: the defaults with its `sim` overrides
/// (`jit` is the backend's business, not read here).
pub fn sim_options_of(sim: &serde_json::Map<String, Value>) -> Result<SimOptions, String> {
    let mut o = SimOptions::default();
    for (k, v) in sim {
        let b = || {
            v.as_bool()
                .ok_or_else(|| format!("sim.{k} takes true or false"))
        };
        let n = || v.as_u64().ok_or_else(|| format!("sim.{k} takes a number"));
        match k.as_str() {
            "stream" => o.stream = b()?,
            "threads" => o.threads = n()? as usize,
            "par_min" => o.par_min = n()?,
            "fuse" => o.fuse = b()?,
            "phases" => o.phases = b()?,
            "jit" => o.jit = b()?,
            "guard" => o.guard = b()?,
            "guard_interpreter" => o.guard_interpreter = b()?,
            "guard_min" => o.guard_min = n()? as usize,
            "superstep" => o.superstep = b()?,
            "superstep_ticks" => o.superstep_ticks = n()?,
            "superstep_chunk" => o.superstep_chunk = n()? as usize,
            "known_bits" => o.known_bits = b()?,
            "spec" => {
                o.spec = match v.as_str() {
                    Some("off") | None if v.is_null() || v.as_str() == Some("off") => None,
                    Some("default") => Some(SpecOptions::default()),
                    Some("interactive") => Some(SpecOptions::interactive()),
                    _ => return Err("sim.spec: off, default or interactive".into()),
                }
            }
            other => return Err(format!("unknown sim option \"{other}\"")),
        }
    }
    Ok(o)
}
