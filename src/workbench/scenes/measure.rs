//! The measurements: each runs one scene and returns its repetitions.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::sim::{GateKind, WorkspaceDocument};
use logi_sim::compile::{Program, compile, compile_cached};
use logi_sim::engine::{Engine, EngineEvent, LocalEngine, MemProbe, Probe, Rate, Watch};
use logi_sim::netlist::{Design, NodeId, NodeKind, mask};
use logi_sim::sim::{Sim, SimOptions};
use logi_sim::terminal::{TerminalFeeds, TerminalTarget};

use crate::workbench::scenes::model::{Ctx, options_of, sim_options_of};
use crate::workbench::scenes::spec::{Backend, Measure, Scene};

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
        let why = format!("{f} is missing (`sh perf/roms.sh` fetches the test ROMs)");
        return Err(if scene.optional {
            Fail::Skip(why)
        } else {
            Fail::Error(why)
        });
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
            std::hint::black_box(crate::sim::stats::analyze(ws));
        }),
        Measure::DesignOf => workspace_ms(ctx, scene, params, |ws| {
            std::hint::black_box(crate::sim::netlist::design_of(ws).ok());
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

/// The presses of a scene as (tick, input name, value) events, in order:
/// 1 at the press, 0 when it ends.
fn press_events(scene: &Scene) -> Vec<(u64, String, u64)> {
    use crate::workbench::scenes::spec::Span;
    let mut ev = Vec::new();
    for p in &scene.setup.presses {
        let Span::Ticks(at) = p.at else { continue };
        ev.push((at, p.input.clone(), 1));
        if let Some(Span::Ticks(len)) = p.len {
            ev.push((at + len, p.input.clone(), 0));
        }
    }
    ev.sort_by_key(|e| e.0);
    ev
}

/// The presses of a scene for a backend that runs by frames or by wall
/// time (`local`, `wave`, `engine`), which sets inputs only between its
/// runs: a press held from its tick on lands at the first boundary at or
/// after it, but a press with a release could start and end in one run,
/// with nothing simulated in between, so it is refused rather than
/// silently dropped.
fn held_presses(scene: &Scene, design: &Design) -> Result<Vec<(u64, NodeId, u64)>, Fail> {
    if let Some(p) = scene.setup.presses.iter().find(|p| p.len.is_some()) {
        return Err(Fail::Error(format!(
            "press of \"{}\" with a length: this runtime sets inputs between frames, not \
             at a tick; hold it (no length) or use the interp or jit runtime",
            p.input
        )));
    }
    press_events(scene)
        .into_iter()
        .map(|(t, name, v)| Ok((t, root_input(design, &name)?, v)))
        .collect::<Result<Vec<_>, String>>()
        .map_err(Fail::from)
}

/// Text a scene types (`type`), as (tick, terminal, bytes), in order.
fn typed_events(
    scene: &Scene,
    design: &Design,
) -> Result<Vec<(u64, TerminalTarget, Vec<u8>)>, String> {
    use crate::workbench::scenes::spec::Span;
    let root = design.root_def();
    let mut ev = Vec::new();
    for t in &scene.setup.typed {
        let Span::Ticks(at) = t.at else { continue };
        let found: Vec<_> = root
            .nodes
            .iter()
            .filter(|(id, n)| {
                matches!(n.kind, NodeKind::Terminal { .. })
                    && t.terminal
                        .as_deref()
                        .is_none_or(|want| root.names.get(*id).is_some_and(|n| n == want))
            })
            .collect();
        let (node, n) = match (found.as_slice(), &t.terminal) {
            ([one], _) => *one,
            ([], Some(name)) => return Err(format!("no root terminal \"{name}\"")),
            ([], None) => return Err("type: the root has no terminal".into()),
            (_, _) => {
                return Err("type: the root has several terminals; name one (\"terminal\")".into());
            }
        };
        let NodeKind::Terminal { rx_bits, .. } = n.kind else {
            unreachable!("filtered on terminals")
        };
        let target = TerminalTarget {
            path: Vec::new(),
            node,
            rx_bits,
        };
        ev.push((at, target, t.text.as_bytes().to_vec()));
    }
    ev.sort_by_key(|e| e.0);
    Ok(ev)
}

/// Bytes the terminals a scene types into sent, in all (`terminal_sent`,
/// for comparing backends): read from each one's count of bytes written.
fn terminal_sent(
    typed: &[(u64, TerminalTarget, Vec<u8>)],
    mut count: impl FnMut(&TerminalTarget) -> Option<u64>,
) -> f64 {
    let mut seen: Vec<&TerminalTarget> = Vec::new();
    let mut sent = 0;
    for (_, target, _) in typed {
        if !seen.contains(&target) {
            seen.push(target);
            sent += count(target).unwrap_or(0);
        }
    }
    sent as f64
}

/// The word of a terminal's memory that counts the bytes it sent.
fn tx_count_word(design: &Design, target: &TerminalTarget) -> Option<usize> {
    match design.root_def().nodes.get(target.node)?.kind {
        NodeKind::Terminal { tx_bits, rx_bits } => {
            Some(logi_sim::netlist::TerminalLayout { tx_bits, rx_bits }.tx_count())
        }
        _ => None,
    }
}

/// Typing for a runtime that runs on its own (the threaded engine): the
/// scene's presses and typed text go in as its tick count passes theirs,
/// looked at every millisecond while it runs, warm-up included. Records
/// the most ticks any of them went in late (`typed_late_ticks`).
struct Feeder {
    events: std::iter::Peekable<std::vec::IntoIter<(u64, NodeId, u64)>>,
    typed: std::iter::Peekable<std::vec::IntoIter<(u64, TerminalTarget, Vec<u8>)>>,
    late: u64,
}

impl Feeder {
    fn feed(&mut self, e: &Engine) {
        let now = e.tick_count();
        while let Some((_, node, v)) = self.events.next_if(|ev| ev.0 <= now) {
            e.set_input(node, v);
        }
        while let Some((at, target, bytes)) = self.typed.next_if(|ev| ev.0 <= now) {
            self.late = self.late.max(now - at);
            e.push_bytes(target, bytes);
        }
    }

    /// Run for `time`, feeding as it goes.
    fn run_for(&mut self, e: &Engine, time: Duration) {
        let end = Instant::now() + time;
        loop {
            self.feed(e);
            let now = Instant::now();
            if now >= end {
                return;
            }
            std::thread::sleep((end - now).min(Duration::from_millis(1)));
        }
    }
}

/// Ticks a run goes on while typed bytes wait, between moving them into
/// the terminal's queue (as the rig and the engines do after a run).
const TYPE_CHUNK: u64 = 1024;

/// Advances a `Sim`: batches, random inputs, restarts at a halt, and the
/// scene's presses and typed text at their ticks (counted from the start
/// of the sim).
struct Driver {
    stim: Option<Stim>,
    halt: Option<Halt>,
    events: Vec<(u64, usize, u64)>,
    next: usize,
    typed: Vec<(u64, TerminalTarget, Vec<u8>)>,
    next_typed: usize,
    feeds: TerminalFeeds,
    at: u64,
}

impl Driver {
    fn new(sim: &mut Sim, p: &Program, design: &Design, scene: &Scene) -> Result<Driver, String> {
        for (name, v) in &scene.setup.inputs {
            check_input(p, name)?;
            sim.set(name, *v);
        }
        let mut events = Vec::new();
        for (tick, name, v) in press_events(scene) {
            let port = check_input(p, &name)?;
            events.push((tick, port, v));
        }
        let halt = match &scene.halt {
            Some(h) => Some(Halt::measure(sim, h)?),
            None => None,
        };
        Ok(Driver {
            stim: scene.stim.then(|| Stim::new(p)),
            halt,
            events,
            next: 0,
            typed: typed_events(scene, design)?,
            next_typed: 0,
            feeds: TerminalFeeds::default(),
            at: 0,
        })
    }

    fn advance(&mut self, sim: &mut Sim, n: u64) {
        let mut left = n;
        while left > 0 {
            let mut chunk = left;
            while let Some(&(t, port, v)) = self.events.get(self.next) {
                if t <= self.at {
                    sim.set_input(port, v);
                    self.next += 1;
                } else {
                    chunk = chunk.min(t - self.at);
                    break;
                }
            }
            while let Some((t, target, bytes)) = self.typed.get(self.next_typed) {
                if *t <= self.at {
                    self.feeds.push(target.clone(), bytes, Some(sim));
                    self.next_typed += 1;
                } else {
                    chunk = chunk.min(t - self.at);
                    break;
                }
            }
            if self.feeds.active() {
                chunk = chunk.min(TYPE_CHUNK);
            }
            self.run(sim, chunk);
            if self.feeds.active() {
                self.feeds.flush(sim);
            }
            self.at += chunk;
            left -= chunk;
        }
    }

    fn run(&mut self, sim: &mut Sim, n: u64) {
        if let Some(s) = &mut self.stim {
            for _ in 0..n {
                s.tick(sim);
            }
            return;
        }
        match &mut self.halt {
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
}

/// The port index of a root input.
fn check_input(p: &Program, name: &str) -> Result<usize, String> {
    p.ports
        .inputs
        .iter()
        .position(|x| x.name.as_deref() == Some(name))
        .ok_or_else(|| format!("no root input \"{name}\""))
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
    let model = ctx.model(scene)?;
    let so = sim_options(scene)?;
    let rss0 = rss_kib();
    let t = Instant::now();
    let mut sim = Sim::with_options(Arc::clone(&program), so.clone());
    let setup_ms = ms(t.elapsed());
    let mut notes = Vec::new();
    if so.jit && !sim.jit_active() {
        notes.push("the JIT did not take over: the interpreter ran".into());
    }
    let mut driver = Driver::new(&mut sim, &program, &model.design, scene)?;
    let n = params.ticks(scene);
    // Warm up for at least one repetition: the first seconds of a JIT or
    // a plan are not what a scene measures.
    driver.advance(&mut sim, scene.warm.max(n));
    let mut samples = Vec::new();
    let mut rep_ms = Vec::new();
    for _ in 0..params.reps(scene) {
        let t = Instant::now();
        driver.advance(&mut sim, n);
        let dt = t.elapsed();
        samples.push(n as f64 / dt.as_secs_f64());
        rep_ms.push(ms(dt));
    }
    if !program.ports.outputs.is_empty() {
        std::hint::black_box(sim.output(0));
    }
    let mut extras = BTreeMap::new();
    extras.insert("setup_ms".into(), setup_ms);
    extras.insert(
        "rep_ms".into(),
        crate::workbench::scenes::stats::median_of(&rep_ms),
    );
    extras.insert("ticks_per_rep".into(), n as f64);
    extras.insert("rss_delta_kib".into(), rss_kib() - rss0);
    extras.insert("state_kib".into(), state_bytes(&sim) as f64 / 1024.0);
    if !scene.setup.typed.is_empty() {
        let typed = typed_events(scene, &model.design)?;
        let sent = terminal_sent(&typed, |t| {
            let at = logi_sim::compile::NodePath {
                instances: t.path.clone(),
                node: t.node,
            };
            let port = logi_sim::terminal::TerminalPort::new(&sim, &at, t.rx_bits)?;
            sim.mem(port.mem()).get(port.layout().tx_count()).copied()
        });
        extras.insert("terminal_sent".into(), sent);
    }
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
    let mut events = held_presses(scene, &model.design)?.into_iter().peekable();
    let mut typed = typed_events(scene, &model.design)?.into_iter().peekable();
    e.core.set_watches(root_nets(&model.design, watches));
    let origin = Instant::now();
    let clock = move || origin.elapsed();
    let mut step = |e: &mut LocalEngine, budget: Duration| {
        let end = Instant::now() + budget;
        while Instant::now() < end {
            // Presses due by now go in before the frame (one at tick 0
            // before anything runs).
            while let Some((_, node, v)) = events.next_if(|ev| ev.0 <= e.core.tick_count()) {
                e.core.set_input(node, v);
            }
            while let Some((_, target, bytes)) = typed.next_if(|ev| ev.0 <= e.core.tick_count()) {
                e.core.push_bytes(target, &bytes);
            }
            e.run_frame(Duration::from_millis(16), &clock);
        }
    };
    step(&mut e, Duration::from_millis(100 + scene.warm / 1000));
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
    let typed = typed_events(scene, &model.design)?;
    let mut feeder = Feeder {
        events: held_presses(scene, &model.design)?.into_iter().peekable(),
        typed: typed.clone().into_iter().peekable(),
        late: 0,
    };
    // The terminals typed into, read back at the end.
    e.set_mem_probes(
        typed
            .iter()
            .map(|(_, t, _)| MemProbe {
                path: t.path.clone(),
                node: t.node,
            })
            .collect(),
    );
    e.set_rate(Rate::Unlimited);
    // Warm up: the tiered code and the plans arrive while it runs.
    let warm = Duration::from_millis(scene.warm.max(500));
    feeder.run_for(&e, warm);
    let rep = params.rep_time(scene);
    let mut samples = Vec::new();
    for _ in 0..params.reps(scene) {
        e.sync();
        let t0 = e.tick_count();
        let t = Instant::now();
        feeder.run_for(&e, rep);
        e.sync();
        samples.push((e.tick_count() - t0) as f64 / t.elapsed().as_secs_f64());
    }
    let mut extras = BTreeMap::new();
    extras.insert("load_ms".into(), load_ms);
    extras.insert("spec_installed".into(), e.spec_installed() as f64);
    if !typed.is_empty() {
        extras.insert("typed_late_ticks".into(), feeder.late as f64);
        // A fresh copy of the terminals' memories, after the last batch.
        e.set_rate(Rate::Paused);
        e.sync();
        e.request_mems();
        e.sync();
        let frame = e.frame();
        let index = |t: &TerminalTarget| typed.iter().position(|(_, x, _)| x == t);
        let sent = terminal_sent(&typed, |t| {
            let mem = frame.mems.get(index(t)?)?.as_ref()?;
            mem.get(tx_count_word(&model.design, t)?).copied()
        });
        extras.insert("terminal_sent".into(), sent);
    }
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
    let mut extras = BTreeMap::new();
    program_extras(&program, &mut extras);
    let samples = time_reps(params.reps(scene), || {
        let c = sim.compile_jit().map_err(|e| format!("jit: {e:?}"))?;
        Ok(c)
    })?;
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
    extras.insert(
        "load_ms".into(),
        crate::workbench::scenes::stats::median_of(&load),
    );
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
    fn flip(doc: &mut crate::sim::CircuitDocument) -> bool {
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
        let d = crate::sim::netlist::design_of(&ws)?;
        compile_cached(&d, &opts, &mut cache, |_| {}).map_err(|e| format!("compile: {e:?}"))?;
    }
    let samples = time_reps(params.reps(scene), || {
        touch(&mut ws)?;
        let d = crate::sim::netlist::design_of(&ws)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(runtime: &str, press: serde_json::Value) -> Scene {
        let v = serde_json::json!({"name": "t.x", "workspace": "demo:full_adder",
            "runtime": runtime, "press": [press]});
        let mut s = Scene::parse(v, "t", std::path::Path::new(".")).expect("a scene");
        s.remove(0)
    }

    /// The frame-driven runtimes set inputs only between their runs: a
    /// press with a release is refused there rather than started and
    /// ended with nothing simulated in between.
    #[test]
    fn a_timed_release_is_refused_where_inputs_change_between_frames() {
        for runtime in ["local", "engine"] {
            let s = scene(
                runtime,
                serde_json::json!({"input": "A", "tick": 0, "ticks": 5}),
            );
            let mut ctx = Ctx::new(std::path::PathBuf::from("."));
            match run(&mut ctx, &s, Params::QUICK) {
                Err(Fail::Error(e)) => assert!(e.contains("with a length"), "{runtime}: {e}"),
                Err(Fail::Skip(e)) => panic!("{runtime}: skipped: {e}"),
                Ok(_) => panic!("{runtime}: a timed release was run"),
            }
        }
    }

    /// One scene typing into riscv-os's echo, on the interpreter and on
    /// the threaded engine: the terminal sends the same text back on both,
    /// and the engine puts each line in as its tick comes, warm-up
    /// included, not at the next repetition.
    #[test]
    fn typing_is_the_same_on_the_interpreter_and_the_threaded_engine() {
        let run_on = |runtime: &str| {
            let v = serde_json::json!({"name": "t.echo", "workspace": "riscv-os/workspace",
                "runtime": runtime, "warmup": {"ticks": 0}, "measure": {"ticks": 300000},
                "reps": 1, "rep_ms": 5000,
                "type": [{"tick": 0, "text": "hi\r"}, {"tick": 150000, "text": "yo\r"}]});
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
            let s = Scene::parse(v, "t", root).expect("a scene").remove(0);
            let mut ctx = Ctx::new(root.to_path_buf());
            match run(&mut ctx, &s, Params::QUICK) {
                Ok(o) => o.extras,
                Err(Fail::Error(e) | Fail::Skip(e)) => panic!("{runtime}: {e}"),
            }
        };
        let interp = run_on("interp");
        let engine = run_on("engine");
        // The banner, two lines echoed and two answers.
        assert!(interp["terminal_sent"] > 100.0, "{interp:?}");
        assert_eq!(
            interp["terminal_sent"], engine["terminal_sent"],
            "{engine:?}"
        );
        assert!(
            engine["typed_late_ticks"] < 50_000.0,
            "typed as the ticks come: {engine:?}"
        );
    }

    /// A scene's `type` reaches the terminal at its tick: an echo sends
    /// back every byte typed, after a backlog larger than its queue.
    #[test]
    fn typed_text_reaches_the_terminal() {
        let (design, node) = logi_sim::testkit::fixtures::terminal_echo(6, 4);
        let program = Arc::new(compile(&design, &Default::default()).unwrap());
        let mut sim = Sim::new(Arc::clone(&program));
        sim.set("take", 1);
        let mut s = scene("interp", serde_json::json!({"input": "A"}));
        s.setup.presses.clear();
        let text = "0123456789abcdefghijklmnopqrstuvwxyz";
        s.setup.typed = vec![crate::workbench::scenes::spec::Typed {
            at: crate::workbench::scenes::spec::Span::Ticks(10),
            text: text.into(),
            terminal: None,
        }];
        let mut d = Driver::new(&mut sim, &program, &design, &s).unwrap();
        let port = logi_sim::terminal::TerminalPort::new(
            &sim,
            &logi_sim::compile::NodePath {
                instances: Vec::new(),
                node,
            },
            4,
        )
        .unwrap();
        let sent = |sim: &Sim| sim.mem(port.mem())[port.layout().tx_count() as usize];
        d.advance(&mut sim, 10);
        assert_eq!(sent(&sim), 0);
        d.advance(&mut sim, 5000);
        assert_eq!(sent(&sim), text.len() as u64);
        let ring: Vec<u8> = sim.mem(port.mem())[..text.len()]
            .iter()
            .map(|&w| w as u8)
            .collect();
        assert_eq!(ring, text.as_bytes());
    }
}
