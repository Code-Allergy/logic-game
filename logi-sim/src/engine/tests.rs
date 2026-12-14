use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use super::*;
use crate::netlist::{Design, NodeKind};
use crate::sim::SpecOptions;

/// A clock that advances by `tick` on every read, plus manual jumps. Reads
/// must advance enough that a chunk of ticks looks costly; otherwise the
/// adaptive chunk size grows without bound while the budget never elapses.
struct FakeClock {
    now: Cell<Duration>,
    tick: Duration,
}

impl FakeClock {
    fn new() -> Self {
        Self {
            now: Cell::new(Duration::ZERO),
            tick: Duration::from_micros(40),
        }
    }
    fn read(&self) -> Duration {
        let t = self.now.get() + self.tick;
        self.now.set(t);
        t
    }
    fn advance(&self, d: Duration) {
        self.now.set(self.now.get() + d);
    }
}

/// Counter register `q` (8-bit) incremented by input `en`, a RAM recording
/// the count at address `q[3:0]`, and output `mem` reading it back.
/// `extra` adds unrelated logic (an edit).
fn counter_design(extra: bool) -> (Design, NodeId, NetId, NetId) {
    let mut d = Design::new("top");
    let r = d.root;
    let mut b = d.builder(r);
    let en = b.input("en", 1);
    let (reg, q) = b.state_placeholder(NodeKind::Register { w: 8 });
    let next = b.inc(q);
    b.connect(en, (reg, 0));
    b.connect(next, (reg, 1));
    let one = b.one();
    let addr = b.split(q, 0, 4);
    let mem = b.ram(addr, one, q, &[]);
    b.output("q", q);
    b.output("mem", mem);
    if extra {
        let x = b.input("x", 1);
        let nx = b.not(x);
        b.output("nx", nx);
    }
    let en_node = d.root_def().nets[en].driver.0;
    (d, en_node, q, mem)
}

fn probes(q: NetId, mem: NetId) -> Vec<Probe> {
    vec![
        Probe {
            path: vec![],
            net: q,
        },
        Probe {
            path: vec![],
            net: mem,
        },
    ]
}

// ── Core / LocalEngine (deterministic clock) ─────────────────────────────

#[test]
fn paced_rate_matches_wall_time() {
    let (d, en, q, mem) = counter_design(false);
    let clock = FakeClock::new();
    let c = || clock.read();
    let mut e = LocalEngine::new(Options::debug());
    e.load(&d, 1);
    e.core.set_input(en, 1);
    e.core.set_probes(probes(q, mem));
    e.core.set_rate(Rate::Hz(100.0));
    let mut ticks = 0;
    for _ in 0..100 {
        clock.advance(Duration::from_millis(10));
        // Resending the same rate every frame must not reset pacing.
        e.core.set_rate(Rate::Hz(100.0));
        ticks += e.run_frame(Duration::from_millis(5), &c);
    }
    // Clock reads add a little time of their own.
    assert!(
        (99..=103).contains(&ticks),
        "{ticks} ticks in 1 s at 100 Hz"
    );
    assert_eq!(e.frame().tick, ticks);
}

#[test]
fn paced_rate_drops_debt_it_cannot_pay() {
    let (d, ..) = counter_design(false);
    let clock = FakeClock::new();
    let c = || clock.read();
    let mut e = LocalEngine::new(Options::debug());
    e.load(&d, 1);
    e.core.set_rate(Rate::Hz(1000.0));
    e.run_frame(Duration::from_millis(5), &c);
    clock.advance(Duration::from_secs(10)); // a 10 s stall
    let n = e.run_frame(Duration::from_secs(1), &c);
    assert!(
        n <= 252,
        "caught up {n} ticks after a stall; at most ~0.25 s worth"
    );
    clock.advance(Duration::from_millis(100));
    let n = e.run_frame(Duration::from_secs(1), &c);
    assert!((99..=103).contains(&n), "back to normal pacing: {n}");
}

#[test]
fn a_rate_past_any_tick_count_does_not_overflow_the_pacing() {
    let (d, ..) = counter_design(false);
    let clock = FakeClock::new();
    let c = || clock.read();
    let mut e = LocalEngine::new(Options::debug());
    e.load(&d, 1);
    e.core.set_rate(Rate::Hz(1e30));
    e.run_frame(Duration::from_millis(1), &c);
    clock.advance(Duration::from_millis(10));
    // No panic, and the simulation runs (the debt is capped, not zero).
    assert!(e.run_frame(Duration::from_millis(5), &c) > 0);
}

#[test]
fn steps_run_while_paused_and_probes_read_back() {
    let (d, en, q, mem) = counter_design(false);
    let clock = FakeClock::new();
    let c = || clock.read();
    let mut e = LocalEngine::new(Options::debug());
    e.load(&d, 7);
    e.core.set_input(en, 1);
    let mut ps = probes(q, mem);
    ps.push(Probe {
        path: vec![NodeId::default()],
        net: q,
    }); // no such instance
    e.core.set_probes(ps);
    e.core.step(5);
    assert_eq!(e.run_frame(Duration::from_secs(1), &c), 5);
    assert_eq!(e.run_frame(Duration::from_secs(1), &c), 0, "paused");
    let f = e.frame();
    assert_eq!((f.revision, f.tick), (7, 5));
    // en reaches the register at tick 1's settle; 4 increments committed.
    assert_eq!(f.values[0], 4);
    assert_eq!(f.present, vec![true, true, false]);
    assert_eq!(f.values.len(), 3, "readback is exactly the probes");
}

#[test]
fn reset_returns_to_tick_zero_and_keeps_inputs_and_rate() {
    let (d, en, q, mem) = counter_design(false);
    let clock = FakeClock::new();
    let c = || clock.read();
    let mut e = LocalEngine::new(Options::debug());
    e.core.reset(); // before any load: no-op
    e.load(&d, 1);
    e.core.set_input(en, 1);
    e.core.set_probes(probes(q, mem));
    e.core.step(9);
    e.run_frame(Duration::from_secs(1), &c);
    assert_eq!((e.frame().tick, e.frame().values[0]), (9, 8));
    e.core.step(100); // queued steps are dropped by the reset
    e.core.reset();
    assert_eq!(e.core.tick_count(), 0);
    assert_eq!(e.run_frame(Duration::from_secs(1), &c), 0);
    assert_eq!((e.frame().tick, e.frame().values[0]), (0, 0));
    assert_eq!(e.core.rate(), Rate::Paused);
    // `en` is still driven: the counter runs again from 0.
    e.core.step(5);
    e.run_frame(Duration::from_secs(1), &c);
    assert_eq!((e.frame().tick, e.frame().values[0]), (5, 5));
}

/// A reset clears a screen's memory, and the memory probe's copy follows
/// at the next frame even though no write was committed since.
#[test]
fn reset_clears_screen_memory_probes() {
    use crate::netlist::ScreenMode;
    let mut d = Design::new("top");
    let r = d.root;
    let mut b = d.builder(r);
    let addr = b.input("addr", 4);
    let we = b.input("we", 1);
    let data = b.input("data", 4);
    let screen = b.screen(
        ScreenMode::Memory,
        2,
        2,
        4,
        &[Some(addr), Some(we), Some(data)],
    );
    let node = |net: NetId| d.root_def().nets[net].driver.0;
    let (addr, we, data) = (node(addr), node(we), node(data));
    let clock = FakeClock::new();
    let c = || clock.read();
    let mut e = LocalEngine::new(Options::debug());
    e.load(&d, 1);
    e.core.set_mem_probes(vec![MemProbe {
        path: Vec::new(),
        node: screen,
    }]);
    e.core.set_input(addr, 5);
    e.core.set_input(data, 9);
    e.core.set_input(we, 1);
    e.core.step(2); // the inputs are staged for a tick
    e.run_frame(Duration::from_secs(1), &c);
    let drawn = e.frame().mems[0].clone().expect("resolved");
    assert_eq!(drawn[5], 9);
    e.core.set_input(we, 0);
    e.core.reset();
    assert!(e.core.dirty());
    e.run_frame(Duration::from_secs(1), &c);
    let cleared = e.frame().mems[0].clone().expect("resolved");
    assert!(!Arc::ptr_eq(&drawn, &cleared));
    assert_eq!(&cleared[..], &[0; 16]);
}

fn ram_node(d: &Design) -> NodeId {
    d.root_def()
        .nodes
        .iter()
        .find(|(_, n)| matches!(n.kind, NodeKind::Ram { .. }))
        .unwrap()
        .0
}

/// Memory probes copy a whole memory into the frame once per frame, and
/// only when it changed (the `Arc` stays the same otherwise).
#[test]
fn mem_probes_copy_changed_memories_once_per_frame() {
    let (d, en, ..) = counter_design(false);
    let ram = ram_node(&d);
    let clock = FakeClock::new();
    let c = || clock.read();
    let mut e = LocalEngine::new(Options::debug());
    e.load(&d, 1);
    e.core.set_input(en, 1);
    e.core.set_mem_probes(vec![
        MemProbe {
            path: Vec::new(),
            node: ram,
        },
        MemProbe {
            path: vec![ram],
            node: ram,
        }, // no such instance
    ]);
    e.core.step(6);
    e.run_frame(Duration::from_secs(1), &c);
    let first = e.frame().mems[0].clone().expect("resolved");
    assert_eq!(e.frame().mems[1], None);
    // The count is written at address count: 0..=4 by now (en is staged
    // for a tick).
    assert_eq!(&first[..6], &[0, 1, 2, 3, 4, 0]);
    assert_eq!(first.len(), 16);
    // Paused: nothing changes, the frame keeps the same copy.
    e.run_frame(Duration::from_secs(1), &c);
    assert!(Arc::ptr_eq(e.frame().mems[0].as_ref().unwrap(), &first));
    e.core.step(1);
    e.run_frame(Duration::from_secs(1), &c);
    let next = e.frame().mems[0].clone().unwrap();
    assert!(!Arc::ptr_eq(&next, &first));
    assert_eq!(next[5], 5);
    // An edit keeps the probe (and the memory).
    let (d2, ..) = counter_design(true);
    e.load(&d2, 2);
    e.run_frame(Duration::from_secs(1), &c);
    assert_eq!(e.frame().mems[0].as_deref().map(|m| m[5]), Some(5));
}

/// Probes on nets that live only in a packed lane (lane slots) and a
/// threaded `Sim` read the same values as an unpacked, single-threaded
/// engine (#41).
#[test]
fn probes_read_packed_lanes_and_threads() {
    use crate::compile::PackMode;
    use crate::testkit::{GenConfig, generate};
    let d = generate(&GenConfig::gates(4, 20_000, 1)).design;
    let probes: Vec<Probe> = d
        .root_def()
        .nets
        .keys()
        .map(|net| Probe { path: vec![], net })
        .collect();
    let clock = FakeClock::new();
    let c = || clock.read();
    let mut frames = Vec::new();
    for (opts, threads) in [
        (Options::debug(), 1),
        (
            Options {
                pack: PackMode::All,
                pack_min: 1,
                ..Options::debug()
            },
            4,
        ),
    ] {
        let mut e = LocalEngine::new(opts);
        e.core.set_sim_options(crate::sim::SimOptions {
            threads,
            par_min: 64,
            pool_guard: false,
            ..Default::default()
        });
        e.load(&d, 1);
        let sim = e.core.sim().unwrap();
        if threads > 1 {
            assert!(sim.threads() > 1);
            let p = sim.program();
            assert!(p.debug.net_slots[0].values().any(|&s| s >= p.slot_count));
        }
        for (k, &port) in d.root_def().inputs.iter().enumerate() {
            e.core.set_input(port, k as u64 & 1);
        }
        e.core.set_probes(probes.clone());
        e.core.step(3);
        e.run_frame(Duration::from_secs(1), &c);
        frames.push(e.frame().values.clone());
    }
    assert_eq!(frames[0].len(), probes.len());
    assert_eq!(frames[0], frames[1]);
}

/// The engine runs its `Sim` on one thread unless configured (#41).
#[test]
fn engine_defaults_to_one_thread() {
    let (d, _, _, _) = counter_design(false);
    let mut e = LocalEngine::new(Options::debug());
    assert_eq!(e.core.sim_options().threads, 1);
    e.load(&d, 1);
    let sim = e.core.sim().unwrap();
    assert_eq!((sim.threads(), sim.phases()), (1, (0, 0)));
}

#[test]
fn unlimited_runs_until_the_budget() {
    let (d, ..) = counter_design(false);
    let clock = FakeClock::new();
    let c = || clock.read();
    let mut e = LocalEngine::new(Options::debug());
    e.load(&d, 1);
    e.core.set_rate(Rate::Unlimited);
    let n = e.run_frame(Duration::from_millis(1), &c);
    assert!(n > 0);
    assert_eq!(e.core.wait_hint(&c), Some(Duration::ZERO));
}

/// A paced rate that has caught up waits for a quantum's worth of ticks
/// before the next batch, not for the next tick (a worker woken for every
/// tick spent a whole core on a few ticks per `Sim::run`); a slow rate
/// still waits for its next tick, and debt still runs at once.
#[test]
fn a_caught_up_paced_rate_waits_for_a_quantum_of_ticks() {
    let (d, ..) = counter_design(false);
    // Reads far shorter than a quantum (every batch here is bounded by
    // its due ticks, not by its budget).
    let clock = FakeClock {
        now: Cell::new(Duration::ZERO),
        tick: Duration::from_nanos(100),
    };
    let c = || clock.read();
    let mut e = LocalEngine::new(Options::debug());
    e.load(&d, 1);
    e.core.set_rate(Rate::Hz(1e6));
    e.run_frame(Duration::from_millis(5), &c);
    clock.advance(Duration::from_millis(3));
    let n = e.run_frame(Duration::from_secs(1), &c);
    assert!((3000..=3100).contains(&n), "the debt runs at once: {n}");
    let wait = e.core.wait_hint(&c).expect("a paced rate wakes by itself");
    // The clock reads of `wait_hint` itself take a little of it.
    assert!(
        wait > PACE_QUANTUM * 3 / 4 && wait <= PACE_QUANTUM,
        "caught up at 1 MHz: waits {wait:?}, not the 1 us to the next tick"
    );
    clock.advance(PACE_QUANTUM);
    let n = e.run_frame(Duration::from_secs(1), &c);
    assert!(n >= 1000, "a quantum's worth runs as one batch: {n}");

    // 100 Hz: a tick is longer than the quantum; wait for the next one.
    e.core.set_rate(Rate::Hz(100.0));
    e.run_frame(Duration::from_secs(1), &c);
    let wait = e.core.wait_hint(&c).expect("a paced rate wakes by itself");
    assert!(
        wait > Duration::from_millis(9) && wait <= Duration::from_millis(10),
        "at 100 Hz: waits {wait:?} for the next tick"
    );
}

/// An input set while paused waits for the next tick; an edit in between
/// (a program swap, which settles) must not make the logic see it sooner.
#[test]
fn an_input_set_before_an_edit_still_waits_for_the_next_tick() {
    let (d1, en, q, mem) = counter_design(false);
    let (d2, ..) = counter_design(true);
    let clock = FakeClock::new();
    let c = || clock.read();
    let run = |edit: bool| {
        let mut e = LocalEngine::new(Options::debug());
        e.load(&d1, 1);
        e.core.set_probes(probes(q, mem));
        e.core.step(3);
        e.run_frame(Duration::from_secs(1), &c);
        e.core.set_input(en, 1);
        if edit {
            e.load(&d2, 2);
        }
        let mut counts = Vec::new();
        for _ in 0..3 {
            e.core.step(1);
            e.run_frame(Duration::from_secs(1), &c);
            counts.push(e.frame().values[0]);
        }
        counts
    };
    // The register sees `en` at the commit after the tick that applies it.
    assert_eq!(run(false), [0, 1, 2]);
    assert_eq!(run(true), run(false), "an unrelated edit changes nothing");
}

#[test]
fn state_and_inputs_survive_an_edit() {
    let (d1, en, q, mem) = counter_design(false);
    let (d2, en2, q2, mem2) = counter_design(true);
    assert_eq!((en, q, mem), (en2, q2, mem2), "same ids for existing nodes");
    let clock = FakeClock::new();
    let c = || clock.read();
    let mut e = LocalEngine::new(Options::debug());
    e.load(&d1, 1);
    e.core.set_input(en, 1);
    e.core.set_probes(probes(q, mem));
    e.core.step(20);
    e.run_frame(Duration::from_secs(1), &c);
    assert_eq!(e.frame().values[0], 19);

    e.load(&d2, 2);
    assert!(matches!(
        e.drain_events()[..],
        [
            EngineEvent::Loaded { revision: 1, .. },
            EngineEvent::Loaded { revision: 2, .. }
        ]
    ));
    e.run_frame(Duration::from_secs(1), &c);
    let f = e.frame().clone();
    assert_eq!(
        (f.revision, f.tick, f.values[0]),
        (2, 20, 19),
        "register and tick kept"
    );
    // Committed writes so far are counts 0..=18 (count 19's write is still
    // pending), so address 2 holds 18 and address 3 holds 3.
    let ram = e
        .core
        .sim()
        .unwrap()
        .program()
        .state_keys
        .iter()
        .find_map(|k| match k.loc {
            crate::compile::StateLoc::Mem(m) => Some(m),
            _ => None,
        });
    let ram = ram.unwrap();
    assert_eq!(&e.core.sim().unwrap().mem(ram)[2..4], &[18, 3]);
    // en is still 1 after the swap, and the pending write (recomputed by the
    // settle after import) lands at the next commit.
    e.core.step(3);
    e.run_frame(Duration::from_secs(1), &c);
    assert_eq!(e.frame().values[0], 22);
    assert_eq!(e.core.sim().unwrap().mem(ram)[3], 19);
}

#[test]
fn compile_errors_keep_the_old_program() {
    let (d, en, q, mem) = counter_design(false);
    let clock = FakeClock::new();
    let c = || clock.read();
    let mut e = LocalEngine::new(Options::debug());
    e.load(&d, 1);
    e.core.set_input(en, 1);
    e.core.set_probes(probes(q, mem));

    let mut bad = d.clone();
    let r = bad.root;
    let mut b = bad.builder(r);
    let (n, y) = {
        let n = b.node(NodeKind::Not { w: 1 }, &[]);
        (n, b.out(n, 0))
    };
    b.connect(y, (n, 0));
    e.load(&bad, 2);
    let events = e.drain_events();
    assert!(
        matches!(&events[1], EngineEvent::CompileFailed { revision: 2, errors } if !errors.is_empty())
    );
    e.core.step(4);
    e.run_frame(Duration::from_secs(1), &c);
    assert_eq!((e.frame().revision, e.frame().values[0]), (1, 3));
}

/// JIT tiering in the core: a program starts interpreted, native code
/// for its revision swaps in (and code for another revision does not),
/// and the probed values are the same throughout.
#[cfg(feature = "jit")]
#[test]
fn jit_code_swaps_into_the_running_revision_only() {
    let (d, en, q, mem) = counter_design(false);
    let mut want = EngineCore::new(Options::debug());
    let mut core = EngineCore::new(Options::debug());
    core.set_sim_options(SimOptions::jit());
    core.jit_tiered = true;
    for c in [&mut want, &mut core] {
        c.load(&d, 1);
        c.set_input(en, 1);
        c.set_probes(probes(q, mem));
        c.step(5);
        c.run(Duration::from_secs(1), &|| Duration::ZERO);
    }
    assert!(
        !core.sim().unwrap().jit_active(),
        "tiered: starts interpreted"
    );
    let layout = Sim::with_options(
        Arc::clone(core.sim().unwrap().program()),
        SimOptions::jit().tier_layout(),
    );
    // The interpreter runs the JIT's layout, guards included.
    let native = Sim::with_options(Arc::clone(core.sim().unwrap().program()), SimOptions::jit());
    assert_eq!(core.sim().unwrap().guarded(), native.guarded());
    let code = Arc::new(layout.compile_jit().unwrap());
    assert!(!core.install_jit(2, Arc::clone(&code)), "another revision");
    assert!(core.install_jit(1, code));
    assert!(core.sim().unwrap().jit_active());
    for c in [&mut want, &mut core] {
        c.step(9);
        c.run(Duration::from_secs(1), &|| Duration::ZERO);
    }
    let (mut a, mut b) = (ProbeFrame::default(), ProbeFrame::default());
    want.publish(&mut a);
    core.publish(&mut b);
    assert_eq!((a.tick, &a.values), (b.tick, &b.values));
    assert_eq!(b.tick, 14);
}

/// JIT tiering keeps the JIT's layout: while a tiered program runs
/// interpreted it is guarded like the native code that will swap in
/// (guards otherwise follow `SimOptions::jit`), and that code installs.
#[cfg(feature = "jit")]
#[test]
fn jit_tiering_runs_the_guarded_layout() {
    let d = crate::testkit::fixtures::cpu(&crate::testkit::fixtures::LOOP_PROGRAM);
    let mut core = EngineCore::new(Options::debug());
    core.set_sim_options(SimOptions::jit());
    core.jit_tiered = true;
    core.load(&d, 1);
    let sim = core.sim().unwrap();
    assert!(!sim.jit_active(), "tiered: starts interpreted");
    let native = Sim::with_options(Arc::clone(sim.program()), SimOptions::jit());
    assert!(native.guarded().0 > 0, "the CPU's enables guard cones");
    assert_eq!(sim.guarded(), native.guarded());
    let layout = Sim::with_options(Arc::clone(sim.program()), SimOptions::jit().tier_layout());
    assert!(core.install_jit(1, Arc::new(layout.compile_jit().unwrap())));
    assert!(core.sim().unwrap().jit_active());
}

// ── Specialization (core, driven by hand) ───────────────────────────────

/// A microcoded machine: a 4-bit program counter addresses a ROM whose
/// word selects the ALU operation (a key computed from state), a mode
/// register loaded from input `ld` decides whether the result is
/// inverted. Probes: the accumulator and the mode. `extra` is an edit.
fn micro_design(extra: bool) -> (Design, NodeId, NodeId, NetId, NetId) {
    let mut d = Design::new("top");
    let r = d.root;
    let mut b = d.builder(r);
    let x = b.input("x", 8);
    let ld = b.input("ld", 1);
    let one = b.one();
    let zero = b.zero(1);
    let pc = b.counter(4, one, zero);
    let words: Vec<u64> = (0..16u64).map(|k| (k * 0x5b + 3) & 0xff).collect();
    let uw = b.rom(pc, 8, &words);
    let op = b.split(uw, 0, 2);
    let xm = b.split(x, 0, 2);
    let mode = b.register(ld, xm);
    let (acc_reg, acc) = b.state_placeholder(NodeKind::Register { w: 8 });
    let (sum, _) = b.add(acc, x, None);
    let xo = b.xor(acc, x);
    let an = b.and(acc, x);
    let alu = b.mux_n(op, &[sum, xo, an, acc]);
    let inv = b.eq_const(mode, 3);
    let nalu = b.not(alu);
    let next = b.mux(inv, alu, nalu);
    b.connect(one, (acc_reg, 0));
    b.connect(next, (acc_reg, 1));
    b.output("acc", acc);
    b.output("mode", mode);
    if extra {
        let y = b.input("y", 1);
        let ny = b.not(y);
        b.output("ny", ny);
    }
    let x_node = d.root_def().nets[x].driver.0;
    let ld_node = d.root_def().nets[ld].driver.0;
    (d, x_node, ld_node, acc, mode)
}

/// Options that make everything happen within a few thousand ticks.
fn quick_spec() -> SpecOptions {
    SpecOptions {
        window: 256,
        hot: 4,
        plan_window: 128,
        samples: 32,
        ..SpecOptions::default()
    }
}

/// A core running `micro_design` with these runtime options.
fn micro_core(sim_options: SimOptions, spec_driven: bool) -> (EngineCore, NodeId, NodeId) {
    let (d, x, ld, acc, mode) = micro_design(false);
    let mut core = EngineCore::new(Options::debug());
    core.drive_spec(spec_driven);
    core.set_sim_options(sim_options);
    core.load(&d, 1);
    core.set_input(x, 0x5a);
    core.set_input(ld, 1);
    core.set_probes(probes(acc, mode));
    (core, x, ld)
}

fn run_ticks(core: &mut EngineCore, n: u64) {
    core.step(n);
    core.run(Duration::from_secs(10), &|| Duration::ZERO);
}

/// Hand out and build everything the core asks for (what the compile
/// thread does), install it, and return how many builds ran.
fn build_all(core: &mut EngineCore) -> usize {
    let mut n = 0;
    loop {
        let jobs = core.spec_jobs();
        if jobs.is_empty() {
            return n;
        }
        assert!(jobs.len() <= SPEC_INFLIGHT);
        for job in jobs {
            core.install_spec(job.revision, job.build());
            n += 1;
        }
    }
}

fn same_frame(a: &mut EngineCore, b: &mut EngineCore) {
    let (mut fa, mut fb) = (ProbeFrame::default(), ProbeFrame::default());
    a.publish(&mut fa);
    b.publish(&mut fb);
    assert_eq!((fa.tick, &fa.values), (fb.tick, &fb.values));
}

/// Requests flow out of the core, bodies come back and install, and
/// every frame equals the one of a core without specialization; with the
/// engine driving the builds, the `Sim` never builds inline.
#[test]
fn spec_requests_flow_and_frames_match() {
    let spec = SimOptions {
        spec: Some(quick_spec()),
        ..SimOptions::default()
    };
    let (mut want, ..) = micro_core(SimOptions::default(), false);
    let (mut core, x, ld) = micro_core(spec.clone(), true);
    assert!(core.sim().unwrap().spec_stats().awaiting_plan);
    let mut builds = 0;
    for round in 0..40 {
        // Inputs change now and then: keys change with them.
        if round % 10 == 9 {
            for c in [&mut want, &mut core] {
                c.set_input(x, 0x11 + round);
                c.set_input(ld, 0);
            }
        }
        for c in [&mut want, &mut core] {
            run_ticks(c, 300);
        }
        assert_eq!(core.spec_inflight(), 0);
        builds += build_all(&mut core);
        same_frame(&mut want, &mut core);
    }
    let st = core.sim().unwrap().spec_stats();
    assert!(!st.awaiting_plan && st.keyed_phases > 0, "{st:?}");
    assert!(st.installed as usize >= 2 && builds > 1, "{st:?}");
    assert!(st.bodies > 0 && st.hits > 0, "{st:?}");
    assert_eq!(st.installed + st.stale + st.dropped, st.requested, "{st:?}");
}

/// Without `drive_spec` the core hands out nothing; the `Sim` builds
/// inline as before.
#[test]
fn spec_inline_without_a_driver() {
    let spec = SimOptions {
        spec: Some(quick_spec()),
        ..SimOptions::default()
    };
    let (mut core, ..) = micro_core(spec, false);
    run_ticks(&mut core, 6000);
    assert!(core.spec_jobs().is_empty());
    assert!(core.sim().unwrap().spec_stats().installed > 0);
}

/// The plan goes first, in-flight builds are capped, and the rest wait in
/// the core.
#[test]
fn spec_jobs_are_capped_and_the_plan_goes_first() {
    let spec = SimOptions {
        spec: Some(quick_spec()),
        ..SimOptions::default()
    };
    let (mut core, ..) = micro_core(spec, true);
    run_ticks(&mut core, 400);
    let first = core.spec_jobs();
    assert_eq!(first.len(), 1);
    assert!(first[0].is_plan());
    assert!(core.spec_jobs().is_empty(), "no more asked of the Sim yet");
    assert_eq!(core.spec_inflight(), 1);
    let job = first.into_iter().next().unwrap();
    assert!(core.install_spec(job.revision, job.build()));
    // Bodies: never more than SPEC_INFLIGHT out at a time.
    let mut out = Vec::new();
    for _ in 0..30 {
        run_ticks(&mut core, 300);
        out.extend(core.spec_jobs());
        assert!(core.spec_inflight() <= SPEC_INFLIGHT);
        assert!(out.len() <= SPEC_INFLIGHT);
    }
    assert!(!out.is_empty() && out.iter().all(|j| !j.is_plan()));
}

/// A new program revision drops the builds of the old one, however far
/// along they were, and the new program gets its own.
#[test]
fn spec_builds_of_an_old_revision_are_dropped() {
    let spec = SimOptions {
        spec: Some(quick_spec()),
        ..SimOptions::default()
    };
    let (mut core, ..) = micro_core(spec, true);
    run_ticks(&mut core, 600);
    build_all(&mut core);
    run_ticks(&mut core, 2000);
    // Hold a handful of builds back, as a slow compile thread does.
    let held = core.spec_jobs();
    assert!(!held.is_empty());
    let built: Vec<_> = held.iter().map(|j| (j.revision, j.build())).collect();
    // An edit: revision 2 replaces the program.
    let (d2, ..) = micro_design(true);
    core.load(&d2, 2);
    assert_eq!(core.spec_inflight(), 0);
    for (rev, b) in built {
        assert_eq!(rev, 1);
        assert!(!core.install_spec(rev, b), "revision 1 is gone");
    }
    assert_eq!(core.sim().unwrap().spec_stats().installed, 0);
    // Even labelled with the new revision the `Sim` refuses another
    // program's build.
    let (mut other, ..) = micro_core(
        SimOptions {
            spec: Some(quick_spec()),
            ..SimOptions::default()
        },
        true,
    );
    run_ticks(&mut other, 600);
    let jobs = other.spec_jobs();
    assert!(!jobs.is_empty());
    for j in jobs {
        assert!(!core.install_spec(2, j.build()));
    }
    assert_eq!(core.sim().unwrap().spec_stats().installed, 0);
    // The new program runs and specializes on its own.
    run_ticks(&mut core, 6000);
    build_all(&mut core);
    run_ticks(&mut core, 6000);
    assert!(core.sim().unwrap().spec_stats().installed > 0);
}

/// `reset` with builds in flight: the program is the same, so they may
/// still install, and frames equal a core without specialization from
/// tick 0 again.
#[test]
fn spec_survives_a_reset_with_builds_in_flight() {
    let spec = SimOptions {
        spec: Some(quick_spec()),
        ..SimOptions::default()
    };
    let (mut core, ..) = micro_core(spec, true);
    run_ticks(&mut core, 600);
    let jobs = core.spec_jobs();
    assert!(!jobs.is_empty());
    let built: Vec<_> = jobs.iter().map(|j| (j.revision, j.build())).collect();
    core.reset();
    for (rev, b) in built {
        core.install_spec(rev, b);
    }
    let mut want = micro_core(SimOptions::default(), false).0;
    for c in [&mut want, &mut core] {
        run_ticks(c, 600);
    }
    for _ in 0..20 {
        build_all(&mut core);
        for c in [&mut want, &mut core] {
            run_ticks(c, 300);
        }
        same_frame(&mut want, &mut core);
    }
}

/// With the JIT, a tiered program's specialization waits for its native
/// code (so that bodies get units), then `install_jit` and spec installs
/// coexist and frames stay equal to the plain interpreter.
#[cfg(feature = "jit")]
#[test]
fn spec_waits_for_native_code_then_coexists_with_it() {
    let spec = SimOptions {
        spec: Some(quick_spec()),
        ..SimOptions::jit()
    };
    let (mut want, ..) = micro_core(SimOptions::default(), false);
    let (mut core, ..) = {
        let (d, x, ld, acc, mode) = micro_design(false);
        let mut core = EngineCore::new(Options::debug());
        core.drive_spec(true);
        core.jit_tiered = true;
        core.set_sim_options(spec.clone());
        core.load(&d, 1);
        core.set_input(x, 0x5a);
        core.set_input(ld, 1);
        core.set_probes(probes(acc, mode));
        (core, x, ld)
    };
    for c in [&mut want, &mut core] {
        run_ticks(c, 3000);
    }
    assert!(core.spec_jobs().is_empty(), "native code first");
    assert_eq!(core.sim().unwrap().spec_stats().requested, 0);
    // The compile thread's layout, as in the threaded engine.
    let mut layout_options = spec.tier_layout();
    layout_options.spec.as_mut().unwrap().inline_build = false;
    let layout = Sim::with_options(Arc::clone(core.sim().unwrap().program()), layout_options);
    assert!(core.install_jit(1, Arc::new(layout.compile_jit().unwrap())));
    assert!(core.sim().unwrap().jit_active());
    for _ in 0..30 {
        build_all(&mut core);
        for c in [&mut want, &mut core] {
            run_ticks(c, 300);
        }
        same_frame(&mut want, &mut core);
    }
    let st = core.sim().unwrap().spec_stats();
    assert!(st.installed > 1 && st.hits > 0, "{st:?}");
    assert!(st.code_bytes > 0, "bodies came with native units: {st:?}");
    // Native code that never comes (a failed compile) lets bodies through.
    let (mut late, ..) = micro_core(SimOptions::default(), true);
    late.jit_tiered = true;
    let (d, ..) = micro_design(false);
    late.set_sim_options(spec);
    late.load(&d, 3);
    run_ticks(&mut late, 600);
    assert!(late.spec_jobs().is_empty());
    late.jit_given_up(2);
    assert!(late.spec_jobs().is_empty(), "another revision");
    late.jit_given_up(3);
    assert!(!late.spec_jobs().is_empty());
}

/// The `Sim` asks for the plan again after a plan window; while its
/// build is out the core hands out no second one (a plan build takes
/// seconds), and a refused or installed result frees the slot.
#[test]
fn spec_plan_is_built_once_at_a_time() {
    let spec = SimOptions {
        spec: Some(quick_spec()),
        ..SimOptions::default()
    };
    let (mut core, ..) = micro_core(spec, true);
    let mut plans = Vec::new();
    for _ in 0..40 {
        run_ticks(&mut core, 400);
        plans.extend(core.spec_jobs().into_iter().filter(SpecJob::is_plan));
    }
    assert_eq!(plans.len(), 1, "one plan in flight, not one per window");
    let job = plans.pop().unwrap();
    assert!(core.install_spec(job.revision, job.build()));
    assert_eq!(core.sim().unwrap().spec_stats().stale, 0);
    // Past a program swap the slot is free again.
    let (d2, ..) = micro_design(true);
    core.load(&d2, 2);
    let mut plans = 0;
    for _ in 0..40 {
        run_ticks(&mut core, 400);
        plans += core.spec_jobs().iter().filter(|j| j.is_plan()).count();
    }
    assert_eq!(plans, 1);
}

/// A program swap while the first plan is still building: the old plan
/// is dropped by revision, and the new program gets a plan of its own (the
/// in-flight flag does not outlive its program).
#[test]
fn a_swap_before_the_plan_returns_frees_the_plan_slot() {
    let spec = SimOptions {
        spec: Some(quick_spec()),
        ..SimOptions::default()
    };
    let (mut core, ..) = micro_core(spec, true);
    let mut old = Vec::new();
    for _ in 0..40 {
        run_ticks(&mut core, 400);
        old.extend(core.spec_jobs().into_iter().filter(SpecJob::is_plan));
    }
    assert_eq!(old.len(), 1, "the first plan is in flight");
    let (d2, ..) = micro_design(true);
    core.load(&d2, 2);
    // The old plan comes back after the swap: refused, for another revision.
    let job = old.pop().unwrap();
    assert!(!core.install_spec(job.revision, job.build()));
    let mut plans = Vec::new();
    for _ in 0..40 {
        run_ticks(&mut core, 400);
        plans.extend(core.spec_jobs().into_iter().filter(SpecJob::is_plan));
    }
    assert_eq!(plans.len(), 1, "the new program asks for its plan");
    let job = plans.pop().unwrap();
    assert_eq!(job.revision, 2);
    assert!(core.install_spec(job.revision, job.build()));
}

/// Bodies of a tiered program built after its native code failed to
/// arrive carry no units (they would never run and would count against
/// the code budget).
#[cfg(feature = "jit")]
#[test]
fn spec_without_native_code_builds_no_units() {
    let spec = SimOptions {
        spec: Some(quick_spec()),
        ..SimOptions::jit()
    };
    let (d, x, ld, acc, mode) = micro_design(false);
    let mut core = EngineCore::new(Options::debug());
    core.drive_spec(true);
    core.jit_tiered = true;
    core.set_sim_options(spec);
    core.load(&d, 1);
    core.set_input(x, 0x5a);
    core.set_input(ld, 1);
    core.set_probes(probes(acc, mode));
    core.jit_given_up(1);
    let mut bytes = 0;
    for _ in 0..40 {
        run_ticks(&mut core, 300);
        for job in core.spec_jobs() {
            let b = job.build();
            bytes += b.code_bytes();
            core.install_spec(job.revision, b);
        }
    }
    assert!(core.sim().unwrap().spec_stats().installed > 1);
    assert_eq!(bytes, 0, "units built for a program that runs none");
    assert_eq!(core.sim().unwrap().spec_stats().code_bytes, 0);
}

// ── Threaded engine ──────────────────────────────────────────────────────

#[cfg(not(target_arch = "wasm32"))]
mod threaded {
    use super::*;

    fn loaded(design: &Design) -> Engine {
        let e = Engine::spawn(Options::debug());
        e.load(Arc::new(design.clone()), 1);
        match e.wait_event(Duration::from_secs(5)) {
            Some(EngineEvent::Loaded { revision: 1, .. }) => {}
            other => panic!("expected Loaded, got {other:?}"),
        }
        e
    }

    #[test]
    fn steps_probes_and_sync() {
        let (d, en, q, mem) = counter_design(false);
        let e = loaded(&d);
        e.set_input(en, 1);
        e.set_probes(probes(q, mem));
        e.step(10);
        e.sync();
        let f = e.frame();
        assert_eq!((f.tick, f.values[0], f.revision), (10, 9, 1));
        assert_eq!(e.tick_count(), 10);
    }

    #[test]
    fn reset_on_the_worker() {
        let (d, en, q, mem) = counter_design(false);
        let e = loaded(&d);
        e.set_input(en, 1);
        e.set_probes(probes(q, mem));
        e.step(10);
        e.reset();
        e.sync();
        assert_eq!((e.tick_count(), e.frame().values[0]), (0, 0));
        e.step(3);
        e.sync();
        assert_eq!((e.tick_count(), e.frame().values[0]), (3, 3));
    }

    #[test]
    fn mem_probes_on_the_worker() {
        let (d, en, ..) = counter_design(false);
        let e = loaded(&d);
        e.set_input(en, 1);
        e.set_mem_probes(vec![MemProbe {
            path: Vec::new(),
            node: ram_node(&d),
        }]);
        e.step(4);
        e.sync();
        let m = e.frame().mems[0].clone().unwrap();
        assert_eq!(&m[..4], &[0, 1, 2, 0]);
        // A request while paused still gets an answer.
        e.step(1);
        e.sync();
        e.request_mems();
        e.sync();
        assert_eq!(e.frame().mems[0].as_ref().unwrap()[3], 3);
    }

    /// The worker paces a rate by its clock, and resending the same rate
    /// (as the old app did every frame) does not reset the pacing. The
    /// clock is driven by hand: on the wall clock this raced the other
    /// tests for the CPU and needed a wide tolerance.
    #[test]
    fn paced_rate_on_the_worker_clock() {
        let (d, ..) = counter_design(false);
        let now = Arc::new(AtomicU64::new(0));
        let read = Arc::clone(&now);
        let clock = Arc::new(move || Duration::from_nanos(read.load(Ordering::SeqCst)));
        let e = Engine::spawn_with_clock(Options::debug(), SimOptions::default(), clock);
        e.load(Arc::new(d), 1);
        assert!(matches!(
            e.wait_event(Duration::from_secs(5)),
            Some(EngineEvent::Loaded { revision: 1, .. })
        ));
        // Binary fractions, so the due tick counts are exact.
        e.set_rate(Rate::Hz(256.0));
        e.sync();
        assert_eq!(e.tick_count(), 0, "no time has passed");
        let frame = Duration::from_nanos(7_812_500); // 1/128 s
        for i in 1..=50u64 {
            now.fetch_add(frame.as_nanos() as u64, Ordering::SeqCst);
            for _ in 0..4 {
                e.set_rate(Rate::Hz(256.0));
            }
            e.sync();
            assert_eq!(
                e.tick_count(),
                2 * i,
                "after {i} frames of 1/128 s at 256 Hz"
            );
        }
        // Without time passing, waiting adds no ticks.
        std::thread::sleep(Duration::from_millis(20));
        e.sync();
        assert_eq!(e.tick_count(), 100);
    }

    /// The threaded engine with the JIT (tiered on the compile thread)
    /// shows the same frames as without, across an edit.
    #[test]
    fn jit_tiering_shows_the_same_frames() {
        let (d1, en, q, mem) = counter_design(false);
        let (d2, ..) = counter_design(true);
        let engines = [
            Engine::spawn(Options::debug()),
            Engine::spawn_with(Options::debug(), SimOptions::jit()),
        ];
        for e in &engines {
            e.load(Arc::new(d1.clone()), 1);
            assert!(matches!(
                e.wait_event(Duration::from_secs(5)),
                Some(EngineEvent::Loaded { revision: 1, .. })
            ));
            e.set_input(en, 1);
            e.set_probes(probes(q, mem));
            e.step(12);
            e.sync();
            e.load(Arc::new(d2.clone()), 2);
            assert!(matches!(
                e.wait_event(Duration::from_secs(5)),
                Some(EngineEvent::Loaded { revision: 2, .. })
            ));
        }
        for n in [1, 30, 7] {
            for e in &engines {
                e.step(n);
                e.sync();
            }
            let (a, b) = (engines[0].frame(), engines[1].frame());
            assert_eq!(
                (a.revision, a.tick, &a.values),
                (b.revision, b.tick, &b.values)
            );
        }
    }

    /// The threaded engine with adaptive specialization (the compile thread
    /// builds, the worker installs between batches) shows the same frames
    /// as without, across an edit, with and without the JIT; bodies do
    /// arrive.
    #[test]
    fn spec_builds_off_thread_show_the_same_frames() {
        let (d1, x, ld, acc, mode) = micro_design(false);
        let (d2, ..) = micro_design(true);
        let mut variants = vec![SimOptions::default()];
        #[cfg(feature = "jit")]
        variants.push(SimOptions::jit());
        for base in variants {
            let spec = SimOptions {
                spec: Some(quick_spec()),
                ..base.clone()
            };
            let engines = [
                Engine::spawn_with(Options::debug(), base),
                Engine::spawn_with(Options::debug(), spec),
            ];
            for e in &engines {
                e.load(Arc::new(d1.clone()), 1);
                assert!(matches!(
                    e.wait_event(Duration::from_secs(5)),
                    Some(EngineEvent::Loaded { revision: 1, .. })
                ));
                e.set_input(x, 0x5a);
                e.set_input(ld, 1);
                e.set_probes(probes(acc, mode));
            }
            let mut seen = 0;
            let t0 = Instant::now();
            // Until the bodies have come (and a while after), in steps.
            let mut rounds = 0;
            while (seen < 3 || rounds < 40) && t0.elapsed() < Duration::from_secs(60) {
                rounds += 1;
                for e in &engines {
                    e.step(1000);
                    e.sync();
                }
                std::thread::sleep(Duration::from_millis(5));
                let (a, b) = (engines[0].frame(), engines[1].frame());
                assert_eq!(
                    (a.revision, a.tick, &a.values),
                    (b.revision, b.tick, &b.values)
                );
                seen = engines[1].spec_installed();
            }
            assert!(seen >= 3, "bodies installed on the worker: {seen}");
            assert_eq!(engines[0].spec_installed(), 0);
            // An edit drops the old program's builds; the new one starts over.
            for e in &engines {
                e.load(Arc::new(d2.clone()), 2);
                assert!(matches!(
                    e.wait_event(Duration::from_secs(5)),
                    Some(EngineEvent::Loaded { revision: 2, .. })
                ));
            }
            for n in [1, 300, 4000, 5000] {
                for e in &engines {
                    e.step(n);
                    e.sync();
                }
                let (a, b) = (engines[0].frame(), engines[1].frame());
                assert_eq!(
                    (a.revision, a.tick, &a.values),
                    (b.revision, b.tick, &b.values)
                );
            }
        }
    }

    /// The compile thread keeps only the newest plan of its backlog, and
    /// reads a gone worker as the end (not as an empty queue).
    #[test]
    fn compile_thread_backlog_and_disconnect() {
        use super::super::threaded::{Job, enqueue, poll};
        use std::collections::VecDeque;
        use std::sync::mpsc::channel;
        let spec = SimOptions {
            spec: Some(quick_spec()),
            ..SimOptions::default()
        };
        let mut backlog = VecDeque::new();
        let mut programs = Vec::new();
        for _ in 0..3 {
            let (mut core, ..) = micro_core(spec.clone(), true);
            run_ticks(&mut core, 600);
            let plan = core.spec_jobs().pop().expect("a plan");
            assert!(plan.is_plan());
            programs.push(Arc::clone(&plan.program));
            enqueue(&mut backlog, plan);
        }
        assert_eq!(backlog.len(), 1);
        assert!(Arc::ptr_eq(&backlog[0].program, &programs[2]), "newest");

        let (tx, rx) = channel::<Job>();
        assert!(matches!(poll(&rx), Ok(None)));
        drop(tx);
        assert!(poll(&rx).is_err(), "worker gone");
    }

    #[test]
    fn edits_compile_off_thread_and_keep_state() {
        let (d1, en, q, mem) = counter_design(false);
        let (d2, ..) = counter_design(true);
        let e = loaded(&d1);
        e.set_input(en, 1);
        e.set_probes(probes(q, mem));
        e.step(12);
        e.sync();
        e.load(Arc::new(d2), 2);
        assert!(matches!(
            e.wait_event(Duration::from_secs(5)),
            Some(EngineEvent::Loaded { revision: 2, .. })
        ));
        e.step(1);
        e.sync();
        let f = e.frame();
        assert_eq!((f.revision, f.tick, f.values[0]), (2, 13, 12));
    }

    #[test]
    fn compile_failure_is_an_event_and_ticking_continues() {
        let (d, en, q, mem) = counter_design(false);
        let e = loaded(&d);
        e.set_input(en, 1);
        e.set_probes(probes(q, mem));
        let mut bad = d.clone();
        let r = bad.root;
        let mut b = bad.builder(r);
        let n = b.node(NodeKind::Not { w: 1 }, &[]);
        let y = b.out(n, 0);
        b.connect(y, (n, 0));
        e.load(Arc::new(bad), 2);
        assert!(matches!(
            e.wait_event(Duration::from_secs(5)),
            Some(EngineEvent::CompileFailed { revision: 2, .. })
        ));
        e.step(5);
        e.sync();
        assert_eq!((e.revision(), e.frame().values[0]), (1, 4));
    }

    /// Unlimited-rate throughput vs calling `Sim::run` directly (acceptance:
    /// within 5%). Timing-sensitive, so ignored by default:
    /// `cargo test -p logi-sim --release --lib -- --ignored engine_throughput --nocapture`.
    #[test]
    #[ignore]
    fn engine_throughput() {
        use crate::testkit::{GenConfig, generate};
        let d = generate(&GenConfig::gates(1, 20_000, 1)).design;
        let p = Arc::new(crate::compile::compile(&d, &Options::debug()).unwrap());
        let mut sim = crate::sim::Sim::new(Arc::clone(&p));
        let t = Instant::now();
        let mut direct = 0u64;
        while t.elapsed() < Duration::from_secs(2) {
            sim.run(256);
            direct += 256;
        }
        let direct_rate = direct as f64 / t.elapsed().as_secs_f64();

        let e = loaded(&d);
        e.set_rate(Rate::Unlimited);
        e.sync();
        let (t0, n0) = (Instant::now(), e.tick_count());
        std::thread::sleep(Duration::from_secs(2));
        e.sync();
        let engine_rate = (e.tick_count() - n0) as f64 / t0.elapsed().as_secs_f64();
        let ratio = engine_rate / direct_rate;
        eprintln!(
            "direct {direct_rate:.0} ticks/s, engine {engine_rate:.0} ticks/s, ratio {ratio:.3}"
        );
        assert!(ratio > 0.95, "engine overhead too high: {ratio:.3}");
    }
}

// ── Waveform recording ───────────────────────────────────────────────────

fn watch(id: u64, net: NetId) -> Watch {
    Watch {
        id,
        probe: Some(Probe { path: vec![], net }),
    }
}

fn counting_engine() -> (LocalEngine, NetId, NetId) {
    let (d, en, q, mem) = counter_design(false);
    let mut e = LocalEngine::new(Options::debug());
    e.load(&d, 1);
    e.core.set_input(en, 1);
    (e, q, mem)
}

fn step_frame(e: &mut LocalEngine, n: u64) {
    let clock = FakeClock::new();
    let c = || clock.read();
    e.core.step(n);
    e.run_frame(Duration::from_secs(10), &c);
}

#[test]
fn only_watched_nets_record_their_changes() {
    let (mut e, q, _mem) = counting_engine();
    e.core.set_watches(vec![watch(7, q)]);
    step_frame(&mut e, 6);
    let waves = Arc::clone(&e.frame().waves);
    assert_eq!(waves.tick, 6);
    assert_eq!(
        waves.signals.len(),
        1,
        "the unwatched RAM net is not traced"
    );
    assert!(waves.signal(999).is_none());
    let s = waves.signal(7).expect("watched");
    // The count changes at every tick from tick 2 on (en lands at tick 1).
    let ticks: Vec<u64> = s.changes.iter().map(|c| c.tick).collect();
    assert_eq!(ticks, vec![0, 2, 3, 4, 5, 6]);
    let values: Vec<u64> = s.changes.iter().map(|c| c.value).collect();
    assert_eq!(values, vec![0, 1, 2, 3, 4, 5]);
    assert_eq!(s.value_at(3), Some(2));
    assert_eq!(s.value_at(1), Some(0));
}

#[test]
fn nothing_is_recorded_when_nothing_is_watched() {
    let (mut e, q, mem) = counting_engine();
    e.core.set_probes(probes(q, mem));
    step_frame(&mut e, 50);
    assert!(e.frame().waves.signals.is_empty());
    assert_eq!(e.frame().waves.tick, 0);
    assert!(!e.core.waves.active());
    // Watching later records from that tick on, not the past.
    e.core.set_watches(vec![watch(1, q)]);
    step_frame(&mut e, 2);
    let s = Arc::clone(&e.frame().waves);
    let ticks: Vec<u64> = s.signals[0].changes.iter().map(|c| c.tick).collect();
    assert_eq!(ticks, vec![50, 51, 52]);
    // Removing the watches empties the trace and stops recording.
    e.core.set_watches(vec![]);
    step_frame(&mut e, 2);
    assert!(e.frame().waves.signals.is_empty());
}

#[test]
fn the_ring_keeps_the_newest_changes() {
    let mut r = WaveRecorder::with_capacity(4);
    r.set_watches(vec![Watch {
        id: 3,
        probe: Some(Probe {
            path: vec![],
            net: NetId::default(),
        }),
    }]);
    r.resolve(|_| Some(0));
    for t in 0..100u64 {
        r.sample(t, |_| t);
    }
    let snap = r.snapshot();
    let c = &snap.signals[0].changes;
    assert_eq!(c.len(), 4, "bounded");
    assert_eq!(c.first().map(|c| c.tick), Some(96));
    assert_eq!(c.last().map(|c| c.tick), Some(99));
    assert_eq!(snap.signals[0].value_at(95), None, "older than the ring");
    // An unchanged value records nothing and a clean snapshot is not stale.
    r.sample(100, |_| 99);
    assert_eq!(r.snapshot().signals[0].changes.len(), 4);
    assert!(!r.stale());
}

#[test]
fn a_reset_clears_the_trace_and_an_edit_keeps_it() {
    let (mut e, q, _) = counting_engine();
    e.core.set_watches(vec![watch(1, q)]);
    step_frame(&mut e, 5);
    let before = e.frame().waves.signals[0].changes.len();
    // An edit swaps the program but keeps the history.
    let (d2, _, _, _) = counter_design(true);
    e.load(&d2, 2);
    step_frame(&mut e, 1);
    assert!(e.frame().waves.signals[0].changes.len() > before);
    e.core.reset();
    let clock = FakeClock::new();
    e.run_frame(Duration::from_secs(1), &|| clock.read());
    let s = &e.frame().waves.signals[0];
    assert_eq!(s.changes.len(), 1);
    assert_eq!((s.changes[0].tick, s.changes[0].value), (0, 0));
}

// ── Observed runs: cone-limited fused ticks read the same values ─────────

/// Every root net of `design`, as slots.
fn root_slots(program: &crate::compile::Program, design: &Design) -> Vec<u32> {
    let root = design.root_def();
    root.nets
        .keys()
        .filter_map(|n| program.debug.slot(&[], n))
        .collect()
}

#[test]
fn observed_ticks_read_what_single_ticks_read() {
    use crate::compile::compile;
    use crate::sim::Sim;
    for extra in [false, true] {
        let (d, en, _, _) = counter_design(extra);
        let program = Arc::new(compile(&d, &Options::debug()).expect("compiles"));
        let slots = root_slots(&program, &d);
        let port = program.ports.input_by_node(en).expect("en");
        let mut reference = Sim::new(Arc::clone(&program));
        let mut fast = Sim::new(Arc::clone(&program));
        reference.set_input(port, 1);
        fast.set_input(port, 1);
        let mut want: Vec<Vec<u64>> = Vec::new();
        let mut got: Vec<Vec<u64>> = Vec::new();
        for batch in [1u64, 2, 7, 40, 3] {
            for _ in 0..batch {
                reference.run(1);
                want.push(slots.iter().map(|&s| reference.read(s)).collect());
            }
            fast.run_observed(batch, &slots, |s| {
                got.push(slots.iter().map(|&k| s.read(k)).collect());
            });
        }
        assert_eq!(got.len(), want.len());
        assert_eq!(got, want, "extra={extra}");
        assert_eq!(fast.tick_count(), reference.tick_count());
        // The ticks after an observed run are the same as after a plain one.
        reference.run(9);
        fast.run(9);
        assert_eq!(
            slots.iter().map(|&s| fast.read(s)).collect::<Vec<_>>(),
            slots.iter().map(|&s| reference.read(s)).collect::<Vec<_>>()
        );
    }
}

#[test]
fn observed_ticks_follow_clocks_and_a_changing_watch_list() {
    use crate::compile::compile;
    use crate::sim::Sim;
    let mut d = Design::new("top");
    let r = d.root;
    let mut b = d.builder(r);
    let clk = b.clock(4, 2, 0);
    let (reg, q) = b.state_placeholder(NodeKind::Register { w: 8 });
    let one = b.one();
    let next = b.inc(q);
    b.connect(one, (reg, 0));
    b.connect(next, (reg, 1));
    let nclk = b.not(clk);
    let both = b.and(clk, nclk);
    b.output("q", q);
    b.output("both", both);
    let program = Arc::new(compile(&d, &Options::debug()).expect("compiles"));
    let all = root_slots(&program, &d);
    let mut reference = Sim::new(Arc::clone(&program));
    let mut fast = Sim::new(Arc::clone(&program));
    for (i, roots) in [all.clone(), all[..1].to_vec(), all.clone()]
        .iter()
        .enumerate()
    {
        let mut want = Vec::new();
        let mut got = Vec::new();
        for _ in 0..50 {
            reference.run(1);
            want.push(roots.iter().map(|&s| reference.read(s)).collect::<Vec<_>>());
        }
        fast.run_observed(50, roots, |s| {
            got.push(roots.iter().map(|&k| s.read(k)).collect::<Vec<_>>());
        });
        assert_eq!(got, want, "list {i}");
    }
}
