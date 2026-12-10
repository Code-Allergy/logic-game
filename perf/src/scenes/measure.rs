//! The measurements: each runs one scene and returns its repetitions.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gate_quest::sim::{GateKind, WorkspaceDocument};
use logi_sim::compile::{Program, compile, compile_cached};
use logi_sim::engine::{Engine, EngineEvent, LocalEngine, Probe, Rate, Watch};
use logi_sim::netlist::{Design, NodeId, NodeKind, mask};
use logi_sim::sim::{Sim, SimOptions};

use crate::scenes::model::{Ctx, options_of, sim_options_of};
use crate::scenes::spec::{Backend, Measure, Scene};

/// A headline metric.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metric {
    pub name: &'static str,
    pub unit: &'static str,
    pub higher_better: bool,
}

pub const TICKS_PER_S: Metric = Metric {
    name: "ticks_per_s",
    unit: "ticks/s",
    higher_better: true,
};
pub const MS: Metric = Metric {
    name: "ms",
    unit: "ms",
    higher_better: false,
};

/// What a scene produced.
#[derive(Debug, Clone)]
pub struct Outcome {
    pub metric: Metric,
    /// One value per repetition, in the metric's unit.
    pub samples: Vec<f64>,
    /// Other numbers (sizes, setup times) recorded with the scene.
    pub extras: BTreeMap<String, f64>,
    pub notes: Vec<String>,
}

/// Why a scene gave no outcome.
#[derive(Debug)]
pub enum Fail {
    /// Not run, on purpose: a file or a feature is missing.
    Skip(String),
    Error(String),
}

impl From<&str> for Fail {
    fn from(e: &str) -> Self {
        Fail::Error(e.to_string())
    }
}

impl From<String> for Fail {
    fn from(e: String) -> Self {
        Fail::Error(e)
    }
}

/// How hard a run measures.
#[derive(Debug, Clone, Copy)]
pub struct Params {
    /// Multiplies every scene's ticks and repetition time.
    pub scale: f64,
    /// Repetitions added to every scene's own.
    pub extra_reps: usize,
    /// Overrides every scene's repetitions when set.
    pub reps: Option<usize>,
}

impl Params {
    pub const QUICK: Params = Params {
        scale: 1.0,
        extra_reps: 0,
        reps: None,
    };
    pub const FULL: Params = Params {
        scale: 4.0,
        extra_reps: 4,
        reps: None,
    };
    fn reps(&self, scene: &Scene) -> usize {
        self.reps.unwrap_or(scene.reps + self.extra_reps).max(1)
    }
    fn ticks(&self, scene: &Scene) -> u64 {
        ((scene.ticks as f64 * self.scale) as u64).max(1)
    }
    fn rep_time(&self, scene: &Scene) -> Duration {
        Duration::from_millis(((scene.rep_ms as f64 * self.scale.sqrt()) as u64).max(20))
    }
}

pub fn run(ctx: &mut Ctx, scene: &Scene, params: Params) -> Result<Outcome, Fail> {
    if let Some(f) = ctx.missing(scene) {
        return Err(Fail::Skip(format!(
            "{f} is missing (see `scenes roms` in docs/performance.md)"
        )));
    }
    for f in &scene.features {
        if f == "jit" && !cfg!(feature = "jit") {
            return Err(Fail::Skip("built without the `jit` feature".into()));
        }
    }
    match scene.measure {
        Measure::Ticks => match scene.backend {
            Backend::Interp | Backend::Jit => ticks(ctx, scene, params),
            Backend::Local => engine_local(ctx, scene, params, 0),
            Backend::Engine => engine_threaded(ctx, scene, params),
        },
        Measure::Wave => engine_local(ctx, scene, params, scene.watches),
        Measure::Compile => compile_time(ctx, scene, params),
        Measure::JitCompile => jit_compile(ctx, scene, params),
        Measure::FirstFrame => first_frame(ctx, scene, params),
        Measure::Edit => edit(ctx, scene, params),
        Measure::Analyze => workspace_ms(ctx, scene, params, |ws| {
            std::hint::black_box(gate_quest::sim::stats::analyze(ws));
        }),
        Measure::DesignOf => workspace_ms(ctx, scene, params, |ws| {
            std::hint::black_box(gate_quest::sim::netlist::design_of(ws).ok());
        }),
    }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

/// Resident memory of this process, KiB (Linux; 0 elsewhere).
pub fn rss_kib() -> f64 {
    std::fs::read_to_string("/proc/self/statm")
        .ok()
        .and_then(|s| {
            s.split_whitespace()
                .nth(1)
                .and_then(|v| v.parse::<f64>().ok())
        })
        .map_or(0.0, |pages| pages * 4.0)
}

/// Sizes of a compiled program, recorded with a scene.
fn program_extras(p: &Program, extras: &mut BTreeMap<String, f64>) {
    extras.insert("instrs".into(), p.instrs.len() as f64);
    extras.insert("work".into(), p.work() as f64);
    extras.insert("slots".into(), p.slot_count as f64);
    extras.insert("depth".into(), f64::from(p.depth()));
}

/// A xorshift stream for random inputs.
struct Stim {
    widths: Vec<u8>,
    state: u64,
}

impl Stim {
    fn new(p: &Program) -> Self {
        Stim {
            widths: p.ports.inputs.iter().map(|x| x.width).collect(),
            state: 0x9E37_79B9_7F4A_7C15,
        }
    }
    fn tick(&mut self, sim: &mut Sim) {
        for (port, &w) in self.widths.iter().enumerate() {
            self.state ^= self.state << 13;
            self.state ^= self.state >> 7;
            self.state ^= self.state << 17;
            sim.set_input(port, self.state & mask(w));
        }
        sim.tick();
    }
}

/// Restarts a program that halts: ticks from reset to the halt.
struct Halt {
    len: u64,
    since: u64,
}

impl Halt {
    fn measure(sim: &mut Sim, signal: &str) -> Result<Halt, String> {
        while sim.get(signal) == 0 {
            sim.tick();
            if sim.tick_count() > 50_000_000 {
                return Err(format!("\"{signal}\" never went high"));
            }
        }
        let len = sim.tick_count().max(1);
        sim.reset();
        Ok(Halt { len, since: 0 })
    }
}

fn advance(sim: &mut Sim, n: u64, stim: &mut Option<Stim>, halt: &mut Option<Halt>) {
    if let Some(s) = stim {
        for _ in 0..n {
            s.tick(sim);
        }
        return;
    }
    match halt {
        None => sim.run(n),
        Some(h) => {
            let mut left = n;
            while left > 0 {
                let c = left.min(h.len - h.since);
                sim.run(c);
                left -= c;
                h.since += c;
                if h.since >= h.len {
                    sim.reset();
                    h.since = 0;
                }
            }
        }
    }
}

fn set_inputs(sim: &mut Sim, p: &Program, inputs: &[(String, u64)]) -> Result<(), String> {
    for (name, v) in inputs {
        if !p
            .ports
            .inputs
            .iter()
            .any(|x| x.name.as_deref() == Some(name))
        {
            return Err(format!("no root input \"{name}\""));
        }
        sim.set(name, *v);
    }
    Ok(())
}

fn sim_options(scene: &Scene) -> Result<SimOptions, String> {
    let mut o = sim_options_of(&scene.sim)?;
    match scene.backend {
        Backend::Jit => o.jit = true,
        Backend::Interp => o.jit = false,
        _ => {}
    }
    Ok(o)
}

/// `Sim::run` on the interpreter or the JIT: ticks per second.
fn ticks(ctx: &mut Ctx, scene: &Scene, params: Params) -> Result<Outcome, Fail> {
    let program = ctx.program(scene)?;
    let so = sim_options(scene)?;
    let rss0 = rss_kib();
    let t = Instant::now();
    let mut sim = Sim::with_options(Arc::clone(&program), so.clone());
    let setup_ms = ms(t.elapsed());
    let mut notes = Vec::new();
    if so.jit && !sim.jit_active() {
        notes.push("the JIT did not take over: the interpreter ran".into());
    }
    set_inputs(&mut sim, &program, &scene.setup.inputs)?;
    let mut stim = scene.stim.then(|| Stim::new(&program));
    let mut halt = match &scene.halt {
        Some(h) => Some(Halt::measure(&mut sim, h)?),
        None => None,
    };
    advance(
        &mut sim,
        (scene.warm as f64 * params.scale.min(2.0)) as u64,
        &mut stim,
        &mut halt,
    );
    set_inputs(&mut sim, &program, &scene.setup.after_warm)?;
    let n = params.ticks(scene);
    let mut samples = Vec::new();
    let mut rep_ms = Vec::new();
    for _ in 0..params.reps(scene) {
        let t = Instant::now();
        advance(&mut sim, n, &mut stim, &mut halt);
        let dt = t.elapsed();
        samples.push(n as f64 / dt.as_secs_f64());
        rep_ms.push(ms(dt));
    }
    std::hint::black_box(sim.output(0));
    let mut extras = BTreeMap::new();
    extras.insert("setup_ms".into(), setup_ms);
    extras.insert("rep_ms".into(), crate::scenes::stats::median_of(&rep_ms));
    extras.insert("ticks_per_rep".into(), n as f64);
    extras.insert("rss_delta_kib".into(), rss_kib() - rss0);
    extras.insert("state_kib".into(), state_bytes(&sim) as f64 / 1024.0);
    program_extras(&program, &mut extras);
    let (g, total) = sim.guarded();
    if total > 0 {
        extras.insert("guarded".into(), g as f64);
    }
    Ok(Outcome {
        metric: TICKS_PER_S,
        samples,
        extras,
        notes,
    })
}

/// Bytes of slots and memories one simulation holds.
fn state_bytes(sim: &Sim) -> usize {
    let p = sim.program();
    let mems: usize = (0..p.mems.len() as u32).map(|m| sim.mem(m).len() * 8).sum();
    p.slot_count as usize * 8 + mems
}

fn root_input(design: &Design, name: &str) -> Result<NodeId, String> {
    design
        .root_def()
        .find(name)
        .ok_or_else(|| format!("no root input \"{name}\""))
}

/// Output nets of root nodes: stand-ins for what a player watches.
fn root_nets(design: &Design, n: usize) -> Vec<Watch> {
    let root = design.root_def();
    let nets: Vec<_> = root
        .nodes
        .keys()
        .flat_map(|k| root.nodes[k].outputs.clone())
        .collect();
    if nets.is_empty() || n == 0 {
        return Vec::new();
    }
    let step = (nets.len() / n).max(1);
    (0..n)
        .map(|i| Watch {
            id: i as u64,
            probe: Some(Probe {
                path: vec![],
                net: nets[(i * step) % nets.len()],
            }),
        })
        .collect()
}

/// The `LocalEngine` (the frame loop on this thread), unlimited rate, with
/// `watches` waveform nets: ticks per second.
fn engine_local(
    ctx: &mut Ctx,
    scene: &Scene,
    params: Params,
    watches: usize,
) -> Result<Outcome, Fail> {
    let model = ctx.model(scene)?;
    let so = sim_options(scene)?;
    let mut e = LocalEngine::with_sim_options(options_of(&scene.compile)?, so);
    let t = Instant::now();
    e.load(&model.design, 1);
    let setup_ms = ms(t.elapsed());
    e.core.set_rate(Rate::Unlimited);
    for (name, v) in &scene.setup.inputs {
        e.core.set_input(root_input(&model.design, name)?, *v);
    }
    e.core.set_watches(root_nets(&model.design, watches));
    let origin = Instant::now();
    let clock = move || origin.elapsed();
    let step = |e: &mut LocalEngine, budget: Duration| {
        let end = Instant::now() + budget;
        while Instant::now() < end {
            e.run_frame(Duration::from_millis(16), &clock);
        }
    };
    step(&mut e, Duration::from_millis(100 + scene.warm / 1000));
    for (name, v) in &scene.setup.after_warm {
        e.core.set_input(root_input(&model.design, name)?, *v);
    }
    let rep = params.rep_time(scene);
    let mut samples = Vec::new();
    for _ in 0..params.reps(scene) {
        let t0 = e.core.tick_count();
        let t = Instant::now();
        step(&mut e, rep);
        samples.push((e.core.tick_count() - t0) as f64 / t.elapsed().as_secs_f64());
    }
    let mut extras = BTreeMap::new();
    extras.insert("setup_ms".into(), setup_ms);
    extras.insert("watches".into(), watches as f64);
    if let Some(sim) = e.core.sim() {
        program_extras(sim.program(), &mut extras);
    }
    Ok(Outcome {
        metric: TICKS_PER_S,
        samples,
        extras,
        notes: Vec::new(),
    })
}

/// The threaded `Engine`: ticks per second of its worker (tiered JIT and
/// specialization on its compile thread when the scene asks for them).
fn engine_threaded(ctx: &mut Ctx, scene: &Scene, params: Params) -> Result<Outcome, Fail> {
    let model = ctx.model(scene)?;
    let so = sim_options(scene)?;
    let e = Engine::spawn_with(options_of(&scene.compile)?, so);
    let t = Instant::now();
    e.load(Arc::clone(&model.design), 1);
    match e.wait_event(Duration::from_secs(600)) {
        Some(EngineEvent::Loaded { .. }) => {}
        other => return Err(Fail::Error(format!("the engine did not load: {other:?}"))),
    }
    let load_ms = ms(t.elapsed());
    for (name, v) in &scene.setup.inputs {
        e.set_input(root_input(&model.design, name)?, *v);
    }
    e.set_rate(Rate::Unlimited);
    // Warm up: the tiered code and the plans arrive while it runs.
    let warm = Duration::from_millis(scene.warm.max(500));
    std::thread::sleep(warm);
    for (name, v) in &scene.setup.after_warm {
        e.set_input(root_input(&model.design, name)?, *v);
    }
    let rep = params.rep_time(scene);
    let mut samples = Vec::new();
    for _ in 0..params.reps(scene) {
        e.sync();
        let t0 = e.tick_count();
        let t = Instant::now();
        std::thread::sleep(rep);
        e.sync();
        samples.push((e.tick_count() - t0) as f64 / t.elapsed().as_secs_f64());
    }
    let mut extras = BTreeMap::new();
    extras.insert("load_ms".into(), load_ms);
    extras.insert("spec_installed".into(), e.spec_installed() as f64);
    Ok(Outcome {
        metric: TICKS_PER_S,
        samples,
        extras,
        notes: Vec::new(),
    })
}

/// Time `f` `reps` times.
fn time_reps<T>(reps: usize, mut f: impl FnMut() -> Result<T, String>) -> Result<Vec<f64>, String> {
    let mut out = Vec::with_capacity(reps);
    for _ in 0..reps {
        let t = Instant::now();
        let v = f()?;
        out.push(ms(t.elapsed()));
        std::hint::black_box(v);
    }
    Ok(out)
}

fn compile_time(ctx: &mut Ctx, scene: &Scene, params: Params) -> Result<Outcome, Fail> {
    let model = ctx.model(scene)?;
    let opts = options_of(&scene.compile)?;
    let rss0 = rss_kib();
    let p = compile(&model.design, &opts).map_err(|e| format!("compile: {e:?}"))?; // warm
    let mut extras = BTreeMap::new();
    program_extras(&p, &mut extras);
    extras.insert("rss_delta_kib".into(), rss_kib() - rss0);
    drop(p);
    let samples = time_reps(params.reps(scene), || {
        compile(&model.design, &opts).map_err(|e| format!("compile: {e:?}"))
    })?;
    Ok(Outcome {
        metric: MS,
        samples,
        extras,
        notes: Vec::new(),
    })
}

#[cfg(feature = "jit")]
fn jit_compile(ctx: &mut Ctx, scene: &Scene, params: Params) -> Result<Outcome, Fail> {
    let program = ctx.program(scene)?;
    let mut so = sim_options(scene)?;
    so.jit = false;
    let sim = Sim::with_options(Arc::clone(&program), so.tier_layout());
    let mut code_bytes = 0.0;
    let mut extras = BTreeMap::new();
    program_extras(&program, &mut extras);
    let samples = time_reps(params.reps(scene), || {
        let c = sim.compile_jit().map_err(|e| format!("jit: {e:?}"))?;
        code_bytes = 0.0;
        Ok(c)
    })?;
    extras.insert("code_bytes".into(), code_bytes);
    Ok(Outcome {
        metric: MS,
        samples,
        extras,
        notes: Vec::new(),
    })
}

#[cfg(not(feature = "jit"))]
fn jit_compile(_: &mut Ctx, _: &Scene, _: Params) -> Result<Outcome, Fail> {
    Err(Fail::Skip("built without the `jit` feature".into()))
}

/// Load into a fresh threaded engine: until the program runs, and until
/// the first frame shows a tick.
fn first_frame(ctx: &mut Ctx, scene: &Scene, params: Params) -> Result<Outcome, Fail> {
    let model = ctx.model(scene)?;
    let so = sim_options(scene)?;
    let options = options_of(&scene.compile)?;
    let mut load = Vec::new();
    let mut samples = Vec::new();
    for _ in 0..params.reps(scene) {
        let e = Engine::spawn_with(options.clone(), so.clone());
        e.set_rate(Rate::Unlimited);
        let t = Instant::now();
        e.load(Arc::clone(&model.design), 1);
        match e.wait_event(Duration::from_secs(600)) {
            Some(EngineEvent::Loaded { .. }) => {}
            other => return Err(Fail::Error(format!("the engine did not load: {other:?}"))),
        }
        load.push(ms(t.elapsed()));
        while e.frame().tick == 0 {
            if t.elapsed() > Duration::from_secs(120) {
                return Err(Fail::Error("no frame within 120 s".into()));
            }
            std::thread::sleep(Duration::from_micros(200));
        }
        samples.push(ms(t.elapsed()));
    }
    let mut extras = BTreeMap::new();
    extras.insert("load_ms".into(), crate::scenes::stats::median_of(&load));
    Ok(Outcome {
        metric: MS,
        samples,
        extras,
        notes: Vec::new(),
    })
}

/// Flip the first `Const` found (the root first, then definitions by
/// name), as an edit of the design that changes the program.
fn touch(ws: &mut WorkspaceDocument) -> Result<(), String> {
    fn flip(doc: &mut gate_quest::sim::CircuitDocument) -> bool {
        for n in &mut doc.nodes {
            if let GateKind::Const { value, .. } = &mut n.kind {
                *value ^= 1;
                return true;
            }
        }
        false
    }
    if flip(&mut ws.root) {
        return Ok(());
    }
    let mut ids: Vec<_> = ws
        .definitions
        .iter()
        .map(|(id, d)| (d.name.clone(), *id))
        .collect();
    ids.sort();
    for (_, id) in ids {
        if let Some(def) = ws.definitions.get_mut(&id)
            && flip(Arc::make_mut(def))
        {
            return Ok(());
        }
    }
    Err("the workspace has no Const to edit".into())
}

/// An edit to a compiled program: `design_of` + `compile`, the editor's
/// path after a change (with `cache`, the function-match cache kept).
fn edit(ctx: &mut Ctx, scene: &Scene, params: Params) -> Result<Outcome, Fail> {
    let model = ctx.model(scene)?;
    let mut ws = model
        .ws
        .clone()
        .ok_or("an edit scene needs a workspace or demo source")?;
    let opts = options_of(&scene.compile)?;
    let mut cache = logi_sim::compile::func::MatchCache::new();
    {
        // The first compile of the session fills the cache.
        let d = gate_quest::sim::netlist::design_of(&ws)?;
        compile_cached(&d, &opts, &mut cache, |_| {}).map_err(|e| format!("compile: {e:?}"))?;
    }
    let samples = time_reps(params.reps(scene), || {
        touch(&mut ws)?;
        let d = gate_quest::sim::netlist::design_of(&ws)?;
        if scene.cache {
            compile_cached(&d, &opts, &mut cache, |_| {})
        } else {
            compile(&d, &opts)
        }
        .map_err(|e| format!("compile: {e:?}"))
    })?;
    Ok(Outcome {
        metric: MS,
        samples,
        extras: BTreeMap::new(),
        notes: Vec::new(),
    })
}

fn workspace_ms(
    ctx: &mut Ctx,
    scene: &Scene,
    params: Params,
    f: impl Fn(&WorkspaceDocument),
) -> Result<Outcome, Fail> {
    let model = ctx.model(scene)?;
    let ws = model
        .ws
        .as_ref()
        .ok_or("this scene needs a workspace or demo source")?;
    f(ws);
    let samples = time_reps(params.reps(scene), || {
        f(ws);
        Ok(())
    })?;
    Ok(Outcome {
        metric: MS,
        samples,
        extras: BTreeMap::new(),
        notes: Vec::new(),
    })
}

// A `NodeKind` is used only by the generators; keep the import honest.
#[allow(dead_code)]
fn _kind(_: NodeKind) {}
