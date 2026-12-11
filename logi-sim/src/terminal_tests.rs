use std::sync::Arc;

use super::*;
use crate::compile::{Options, compile};
use crate::netlist::{Design, NodeId};
use crate::reference::Reference;
use crate::sim::{Sim, SimOptions};

const TX_BITS: u8 = 6;
const RX_BITS: u8 = 4;

fn sim_of(d: &Design, options: SimOptions) -> Sim {
    Sim::with_options(
        Arc::new(compile(d, &Options::default()).expect("compiles")),
        options,
    )
}

fn here(node: NodeId) -> NodePath {
    NodePath {
        instances: vec![],
        node,
    }
}

fn echo() -> (Design, NodeId) {
    crate::testkit::fixtures::terminal_echo(TX_BITS, RX_BITS)
}

/// A talker: writes a counter's value every fourth tick, takes nothing.
fn talker() -> (Design, NodeId) {
    let mut d = Design::new("talker");
    let r = d.root;
    let mut b = d.builder(r);
    let one = b.one();
    let zero = b.zero(1);
    let count = b.counter(8, one, zero);
    let strobe = b.clock(4, 1, 0);
    let term = b.terminal(TX_BITS, RX_BITS, &[Some(count), Some(strobe), None]);
    (d, term)
}

fn port(sim: &Sim, term: NodeId) -> TerminalPort {
    TerminalPort::new(sim, &here(term), RX_BITS).expect("a terminal")
}

#[test]
fn what_the_circuit_writes_comes_out_in_order() {
    let (d, term) = talker();
    let mut sim = sim_of(&d, SimOptions::default());
    let p = port(&sim, term);
    let mut c = TxCursor::new(TX_BITS);
    let mut out = Vec::new();
    sim.run(41);
    let got = c.drain(sim.mem(p.mem()), &mut out);
    // Ticks 0 to 40 are committed: writes at 0, 4, ..., 40.
    assert_eq!(got, TxDrained { bytes: 11, lost: 0 });
    assert_eq!(out, (0..11).map(|k| 4 * k as u8).collect::<Vec<_>>());
    out.clear();
    sim.run(8);
    c.drain(sim.mem(p.mem()), &mut out);
    assert_eq!(out, vec![44, 48]);
}

#[test]
fn a_ring_that_went_round_says_what_was_lost() {
    let (d, term) = talker();
    let mut sim = sim_of(&d, SimOptions::default());
    let p = port(&sim, term);
    let mut c = TxCursor::new(TX_BITS);
    let mut out = Vec::new();
    // 64 bytes fit; 100 are written.
    sim.run(400);
    let got = c.drain(sim.mem(p.mem()), &mut out);
    assert_eq!(
        got,
        TxDrained {
            bytes: 64,
            lost: 36
        }
    );
    assert_eq!(out.first(), Some(&(36 * 4)));
    assert_eq!(out.len(), 64);
}

#[test]
fn bytes_put_in_come_out_one_a_tick_and_only_when_taken() {
    let (d, term) = echo();
    let mut sim = sim_of(&d, SimOptions::default());
    let p = port(&sim, term);
    sim.run(3);
    assert_eq!((sim.get("ready"), sim.get("rx")), (0, 0));
    assert_eq!(p.push(&mut sim, b"hi!"), 3);
    assert_eq!(p.queued(&sim), 3);
    // Not taken: the first byte stays.
    sim.run(5);
    assert_eq!((sim.get("ready"), sim.get("rx")), (1, u64::from(b'h')));
    sim.set("take", 1);
    let mut seen = Vec::new();
    for _ in 0..5 {
        sim.run(1);
        seen.push((sim.get("ready"), sim.get("rx")));
    }
    // The input reaches the logic on the next tick: one more `h`.
    assert_eq!(
        seen,
        vec![(1, 104), (1, 105), (1, 33), (0, 0), (0, 0)],
        "{seen:?}"
    );
    assert_eq!(p.queued(&sim), 0);
    // And it all went back out.
    let mut out = Vec::new();
    TxCursor::new(TX_BITS).drain(sim.mem(p.mem()), &mut out);
    assert_eq!(out, b"hi!");
}

#[test]
fn a_full_queue_takes_what_fits() {
    let (d, term) = echo();
    let mut sim = sim_of(&d, SimOptions::default());
    let p = port(&sim, term);
    let many: Vec<u8> = (0..40).collect();
    assert_eq!(p.push(&mut sim, &many), 16);
    assert_eq!(p.push(&mut sim, &many), 0);
    sim.set("take", 1);
    sim.run(6);
    // Five taken (the first tick saw take = 0): five places free.
    assert_eq!(p.queued(&sim), 11);
    assert_eq!(p.push(&mut sim, &many[16..]), 5);
    sim.run(30);
    let mut out = Vec::new();
    TxCursor::new(TX_BITS).drain(sim.mem(p.mem()), &mut out);
    assert_eq!(out, (0..21).collect::<Vec<u8>>());
}

#[test]
fn a_reset_empties_both_sides() {
    let (d, term) = echo();
    let mut sim = sim_of(&d, SimOptions::default());
    let p = port(&sim, term);
    sim.set("take", 1);
    p.push(&mut sim, b"abc");
    sim.run(2);
    p.push(&mut sim, b"defgh");
    let cursor = TxCursor::at_end(TX_BITS, sim.mem(p.mem()));
    sim.reset();
    assert_eq!(p.queued(&sim), 0);
    assert!(cursor.went_back(sim.mem(p.mem())));
    sim.run(5);
    assert_eq!(sim.get("ready"), 0);
}

/// The terminal is the same on every backend and option set (the plain
/// interpreter, the fused one, the JIT where the suite has it) and on the
/// reference model, with bytes put in between runs of every length.
#[test]
fn every_backend_and_the_reference_agree() {
    let (d, term) = echo();
    let plain = SimOptions {
        fuse: false,
        phases: false,
        guard: false,
        jit: false,
        superstep: false,
        ..SimOptions::default()
    };
    let mut variants = vec![
        plain.clone(),
        SimOptions {
            jit: false,
            ..SimOptions::default()
        },
    ];
    if cfg!(feature = "jit") {
        variants.push(SimOptions {
            jit: true,
            ..SimOptions::default()
        });
    }
    let mut sims: Vec<Sim> = variants.into_iter().map(|o| sim_of(&d, o)).collect();
    let mut reference = Reference::new(&d).unwrap();
    let mut pushed = 0u64;
    let mut take = 0;
    for (round, n) in [1u64, 2, 3, 7, 64, 200, 1, 33, 5, 90]
        .into_iter()
        .enumerate()
    {
        let bytes: Vec<u8> = (0..(round * 7 % 13) as u8)
            .map(|k| b'a' + k + round as u8)
            .collect();
        let mut accepted = None;
        for s in &mut sims {
            let p = port(s, term);
            let got = p.push(s, &bytes);
            assert_eq!(*accepted.get_or_insert(got), got);
        }
        // The reference model, written the same way.
        let n_in = accepted.unwrap();
        let lay = TerminalLayout {
            tx_bits: TX_BITS,
            rx_bits: RX_BITS,
        };
        for (k, &b) in bytes[..n_in].iter().enumerate() {
            let at = lay.rx_base() + ((pushed + k as u64) & mask(RX_BITS)) as usize;
            assert!(reference.set_mem_word(&[], term, at, u64::from(b)));
        }
        pushed = (pushed + n_in as u64) & mask(32);
        assert!(reference.set_mem_word(&[], term, lay.rx_tail(), pushed));
        take ^= u64::from(round % 3 != 2);
        for s in &mut sims {
            s.set("take", take);
            s.run(n);
        }
        reference.set("take", take);
        reference.run(n).unwrap();
        let want = reference.mem(&[], term).unwrap();
        for (k, s) in sims.iter().enumerate() {
            let p = port(s, term);
            assert_eq!(s.mem(p.mem()), want, "variant {k}, round {round}");
            assert_eq!(
                (s.get("rx"), s.get("ready")),
                (reference.get("rx"), reference.get("ready")),
                "variant {k}, round {round}"
            );
        }
    }
}

fn target(term: NodeId) -> TerminalTarget {
    TerminalTarget {
        path: vec![],
        node: term,
        rx_bits: RX_BITS,
    }
}

fn clock() -> impl Fn() -> std::time::Duration {
    let origin = std::time::Instant::now();
    move || origin.elapsed()
}

/// What the engine's terminal transmitted so far.
fn transmitted(core: &crate::engine::EngineCore, term: NodeId) -> Vec<u8> {
    let sim = core.sim().expect("loaded");
    let p = port(sim, term);
    let mut out = Vec::new();
    TxCursor::new(TX_BITS).drain(sim.mem(p.mem()), &mut out);
    out
}

/// A paste bigger than the receive queue goes in as the circuit makes
/// room, in order, and all of it comes back out.
#[test]
fn an_engine_feeds_a_paste_through_a_small_queue() {
    use crate::engine::EngineCore;
    let (d, term) = echo();
    let take = d.defs[d.root].find("take").unwrap();
    let mut core = EngineCore::new(Options::debug());
    core.load(&d, 1);
    core.set_input(take, 1);
    let paste: Vec<u8> = (0..50).map(|k| b'A' + (k % 26) as u8).collect();
    core.push_bytes(target(term), &paste);
    core.push_bytes(target(term), b"!");
    core.step(200);
    core.run(std::time::Duration::from_secs(5), &clock());
    let mut want = paste.clone();
    want.push(b'!');
    assert_eq!(transmitted(&core, term), want);
    // A reset drops what still waits: here, nothing comes out of it.
    core.set_input(take, 0);
    core.push_bytes(target(term), &paste);
    core.reset();
    core.set_input(take, 1);
    core.step(100);
    core.run(std::time::Duration::from_secs(5), &clock());
    assert_eq!(transmitted(&core, term), Vec::<u8>::new());
    assert_eq!(core.terminal_bytes_dropped(), 0);
}

/// Bytes pushed before the design arrives wait for it; a new revision of
/// the same design keeps the bytes still waiting.
#[test]
fn an_engine_keeps_bytes_across_a_load() {
    use crate::engine::EngineCore;
    let (d, term) = echo();
    let take = d.defs[d.root].find("take").unwrap();
    let mut core = EngineCore::new(Options::debug());
    core.push_bytes(target(term), b"early");
    core.load(&d, 1);
    core.set_input(take, 1);
    core.step(20);
    core.run(std::time::Duration::from_secs(5), &clock());
    assert_eq!(transmitted(&core, term), b"early");
}

/// A paste of the backlog's limit plus the queue's room, into an empty
/// terminal, loses nothing: the queue takes its part first; one byte more
/// is dropped, the last.
#[test]
fn the_queue_fills_before_the_backlog_limit_counts() {
    use crate::terminal::{BACKLOG_LIMIT, TerminalFeeds};
    let (d, term) = echo();
    let mut sim = sim_of(&d, SimOptions::default());
    let queue = 1usize << RX_BITS;
    let mut paste: Vec<u8> = (0..BACKLOG_LIMIT + queue)
        .map(|k| b'a' + (k % 26) as u8)
        .collect();
    *paste.last_mut().unwrap() = b'\r';
    let mut feeds = TerminalFeeds::default();
    feeds.push(target(term), &paste, Some(&mut sim));
    assert_eq!(feeds.dropped, 0);
    assert_eq!(port(&sim, term).queued(&sim), queue);
    // And in order: the echo sends all of it back.
    let take = sim
        .program()
        .ports
        .input_by_node(d.defs[d.root].find("take").unwrap())
        .unwrap();
    sim.set_input(take, 1);
    let mut out = Vec::new();
    let mut cursor = TxCursor::new(TX_BITS);
    while out.len() < paste.len() {
        sim.run(32);
        feeds.flush(&mut sim);
        let got = cursor.drain(sim.mem(port(&sim, term).mem()), &mut out);
        assert_eq!(got.lost, 0);
    }
    assert_eq!(out, paste);
    // One more byte than that: the last one is dropped, not the first.
    let mut sim = sim_of(&d, SimOptions::default());
    let mut feeds = TerminalFeeds::default();
    let mut more = paste.clone();
    more.push(b'!');
    feeds.push(target(term), &more, Some(&mut sim));
    assert_eq!(feeds.dropped, 1);
}

/// Frames say how often the simulation started again: a reset, or a
/// program loaded with no state to carry; not an edit that keeps state.
#[test]
fn frames_count_restarts() {
    use crate::engine::{EngineCore, ProbeFrame};
    let (d, _) = echo();
    let mut core = EngineCore::new(Options::debug());
    let mut frame = ProbeFrame::default();
    let mut restarts = |core: &mut EngineCore| {
        core.publish(&mut frame);
        frame.restarts
    };
    core.load(&d, 1);
    assert_eq!(restarts(&mut core), 1);
    core.step(10);
    core.run(std::time::Duration::from_secs(5), &clock());
    core.load(&d, 2);
    assert_eq!(restarts(&mut core), 1, "an edit keeps the run");
    core.reset();
    assert_eq!(restarts(&mut core), 2);
}

/// Bytes waiting for a terminal that a new program no longer has are
/// dropped (counted), so nothing keeps the feeds busy.
#[test]
fn bytes_for_a_removed_terminal_are_dropped() {
    let (d, term) = echo();
    // A design with no terminal at all.
    let mut other = Design::new("plain");
    let r = other.root;
    let mut b = other.builder(r);
    let a = b.input("a", 1);
    b.output("y", a);
    let mut feeds = crate::terminal::TerminalFeeds::default();
    let mut sim = sim_of(&d, SimOptions::default());
    // The queue holds 16: the rest waits.
    feeds.push(target(term), &[b'x'; 40], Some(&mut sim));
    assert!(feeds.active());
    // No program yet: still waiting, but nothing can move it.
    feeds.resolve(None);
    assert!(!feeds.active());
    assert_eq!(feeds.dropped, 0);
    feeds.resolve(Some(&sim));
    assert!(feeds.active());
    // A program without that terminal: dropped.
    let other_sim = sim_of(&other, SimOptions::default());
    feeds.resolve(Some(&other_sim));
    assert!(!feeds.active());
    assert_eq!(feeds.dropped, 40 - 16);
    feeds.resolve(Some(&sim));
    assert!(!feeds.active(), "gone for good");
}

/// The threaded engine: bytes sent from another thread come back out.
#[test]
fn a_threaded_engine_takes_bytes() {
    use crate::engine::{Engine, MemProbe, Rate};
    let (d, term) = echo();
    let take = d.defs[d.root].find("take").unwrap();
    let engine = Engine::spawn(Options::debug());
    engine.set_mem_probes(vec![MemProbe {
        path: vec![],
        node: term,
    }]);
    engine.load(Arc::new(d), 1);
    engine.set_input(take, 1);
    engine.push_bytes(target(term), b"over the thread".to_vec());
    engine.set_rate(Rate::Unlimited);
    let want = b"over the thread".to_vec();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        engine.request_mems();
        engine.sync();
        let mut got = Vec::new();
        if let Some(Some(words)) = engine.frame().mems.first() {
            TxCursor::new(TX_BITS).drain(words, &mut got);
        }
        if got == want {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "got {got:?}");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}
