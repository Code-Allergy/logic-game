use std::sync::Arc;
use std::time::{Duration, Instant};

use super::*;
use crate::compile::{Options, compile};
use crate::engine::{EngineCore, Rate};
use crate::netlist::{Design, NodeId, NodeKind, SpeakerMode};
use crate::sim::{Sim, SimOptions};
use crate::stream::SharedRecording;

use crate::testkit::fixtures::{beeper, dac};

fn sim_of(d: &Design, options: SimOptions) -> Sim {
    Sim::with_options(
        Arc::new(compile(d, &Options::default()).expect("compiles")),
        options,
    )
}

fn cursor(sim: &Sim, spk: NodeId) -> StreamCursor {
    let mem = sim
        .mem_index(&NodePath {
            instances: vec![],
            node: spk,
        })
        .expect("the speaker's memory");
    StreamCursor::new(sim, mem)
}

fn events(msgs: &[StreamMsg]) -> Vec<(u64, u32)> {
    msgs.iter()
        .filter_map(|m| match *m {
            StreamMsg::Event { tick, value, .. } => Some((tick, value)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_beeper_logs_every_edge_at_its_tick() {
    let (d, spk) = beeper(8, 4, 8);
    let mut sim = sim_of(&d, SimOptions::default());
    let mut c = cursor(&sim, spk);
    let mut out = Vec::new();
    // A reader that looks in between sees the same events as one that
    // looks at the end.
    sim.run(21);
    let first = c.drain(&sim, 0, &mut out);
    sim.run(80);
    let second = c.drain(&sim, 0, &mut out);
    assert_eq!(first.lost + second.lost, 0);
    // High for ticks 0..4, low 4..8, and so on; the first tick is an event
    // because the speaker starts at 0 and the clock starts high.
    let want: Vec<(u64, u32)> = (0..)
        .map(|k| (k * 4, u32::from(k % 2 == 0)))
        .take_while(|&(t, _)| t <= 100)
        .collect();
    // The tick the simulation is at has not been committed yet.
    assert_eq!(sim.tick_count(), 101);
    assert_eq!(events(&out), want);
    assert_eq!((first.events + second.events) as usize, want.len());
}

#[test]
fn a_strobed_speaker_logs_every_strobe() {
    let (d, spk) = dac(8);
    let mut sim = sim_of(&d, SimOptions::default());
    let mut c = cursor(&sim, spk);
    let mut out = Vec::new();
    sim.run(40);
    c.drain(&sim, 0, &mut out);
    // The strobe is high on even ticks; the counter is at `tick mod 16`.
    let got = events(&out);
    assert_eq!(got.len(), 20);
    for (n, (tick, value)) in got.iter().enumerate() {
        assert_eq!(*tick, 2 * n as u64);
        assert_eq!(u64::from(*value), tick % 16, "{tick}");
    }
}

#[test]
fn a_full_ring_loses_the_oldest_events_and_says_so() {
    // 16 events of ring, an edge on every tick.
    let (d, spk) = beeper(2, 1, 4);
    let mut sim = sim_of(&d, SimOptions::default());
    let mut c = cursor(&sim, spk);
    let mut out = Vec::new();
    sim.run(101);
    let found = c.drain(&sim, 0, &mut out);
    // The events of ticks 0..=100 were committed (the simulation is at
    // tick 101): one on every tick. The last 16 are kept.
    assert_eq!(found.events, 16);
    assert_eq!(found.lost, 101 - 16);
    assert!(
        matches!(out[0], StreamMsg::Gap { tick: 85, .. }),
        "{:?}",
        out[0]
    );
    let ticks: Vec<u64> = events(&out).iter().map(|e| e.0).collect();
    assert_eq!(ticks, (85..101).collect::<Vec<u64>>());
    // Nothing is lost when the reader keeps up.
    let mut out = Vec::new();
    for _ in 0..30 {
        sim.run(8);
        let f = c.drain(&sim, 0, &mut out);
        assert_eq!(f.lost, 0);
    }
    assert_eq!(events(&out).len(), 8 * 30);
}

#[test]
fn the_count_wraps_without_losing_events() {
    // A 16-word ring whose count passes 2^32 would take too long; the
    // wrap of the ring index is what runs here, many times.
    let (d, spk) = beeper(2, 1, 4);
    let mut sim = sim_of(&d, SimOptions::default());
    let mut c = cursor(&sim, spk);
    let mut out = Vec::new();
    for _ in 0..50 {
        sim.run(10);
        assert_eq!(c.drain(&sim, 0, &mut out).lost, 0);
    }
    let got = events(&out);
    assert_eq!(got.len(), 500);
    for (n, (tick, value)) in got.iter().enumerate() {
        assert_eq!((*tick, *value), (n as u64, u32::from(n % 2 == 0)));
    }
}

#[test]
fn a_reset_starts_the_stream_again_from_tick_zero() {
    let (d, spk) = beeper(8, 4, 8);
    let mut sim = sim_of(&d, SimOptions::default());
    let mut c = cursor(&sim, spk);
    let mut out = Vec::new();
    sim.run(30);
    c.drain(&sim, 0, &mut out);
    sim.reset();
    c.resync(&sim);
    out.clear();
    sim.run(10);
    c.drain(&sim, 0, &mut out);
    assert_eq!(events(&out), vec![(0, 1), (4, 0), (8, 1)]);
}

/// The ring of a speaker is the same on every backend and option set: a
/// plain tick-by-tick interpreter, the fused one, and the JIT (Cranelift
/// natively, the wasm backend where this suite runs under Node).
fn rings_match_on_every_backend() {
    for (d, spk) in [beeper(8, 4, 8), beeper(5, 2, 5), dac(6), dac(4)] {
        let plain = SimOptions {
            fuse: false,
            phases: false,
            guard: false,
            jit: false,
            superstep: false,
            ..SimOptions::default()
        };
        let mut variants = vec![
            SimOptions {
                jit: false,
                ..SimOptions::default()
            },
            SimOptions {
                fuse: false,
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
        let mut want = sim_of(&d, plain);
        let mut sims: Vec<Sim> = variants.into_iter().map(|o| sim_of(&d, o)).collect();
        let mem = |s: &Sim| {
            s.mem_index(&NodePath {
                instances: vec![],
                node: spk,
            })
            .unwrap()
        };
        let mut total = 0;
        for n in [1u64, 2, 3, 7, 64, 200, 1, 333] {
            for _ in 0..n {
                want.tick();
            }
            for s in &mut sims {
                s.run(n);
            }
            total += n;
            for (k, s) in sims.iter().enumerate() {
                assert_eq!(s.tick_count(), total);
                assert_eq!(
                    s.mem(mem(s)),
                    want.mem(mem(&want)),
                    "variant {k} after {total} ticks"
                );
            }
        }
    }
}

#[test]
fn rings_match_on_every_variant_test() {
    rings_match_on_every_backend();
}

#[test]
fn the_reference_agrees_on_the_events() {
    for (d, _) in [beeper(8, 4, 8), beeper(5, 2, 4), dac(6)] {
        for seed in 0..3 {
            crate::testkit::diff::check_design(&d, seed, 200, &Options::default())
                .unwrap_or_else(|e| panic!("{e:?}"));
        }
    }
}

#[test]
fn a_design_can_have_several_speakers_in_instances() {
    // Two speakers, one inside an instance: each has its own ring.
    let mut d = Design::new("top");
    let child = d.add_definition("child");
    {
        let mut b = d.builder(child);
        let clk = b.clock(6, 3, 0);
        b.speaker(SpeakerMode::Level, 1, 6, &[Some(clk)]);
    }
    let r = d.root;
    let mut b = d.builder(r);
    let clk = b.clock(4, 2, 0);
    let a = b.speaker(SpeakerMode::Level, 1, 6, &[Some(clk)]);
    b.instance(child, &[]);
    let inst = d
        .root_def()
        .nodes
        .iter()
        .find(|(_, n)| matches!(n.kind, NodeKind::Instance(_)))
        .map(|(id, _)| id)
        .unwrap();
    let inner = d.defs[child]
        .nodes
        .keys()
        .find(|k| matches!(d.defs[child].nodes[*k].kind, NodeKind::Speaker { .. }))
        .unwrap();
    let mut core = EngineCore::new(Options::default());
    let ring = StreamRing::new(1024);
    core.set_stream_sink(Some(ring.clone()));
    core.set_stream_probes(vec![
        StreamProbe {
            path: vec![],
            node: a,
        },
        StreamProbe {
            path: vec![inst],
            node: inner,
        },
    ]);
    core.load(&d, 1);
    core.step(48);
    let start = Instant::now();
    core.run(Duration::from_millis(50), &|| start.elapsed());
    let mut per = [Vec::new(), Vec::new()];
    let mut marks = Vec::new();
    while let Some(m) = ring.pop() {
        match m {
            StreamMsg::Event {
                stream,
                tick,
                value,
            } => per[stream as usize].push((tick, value)),
            StreamMsg::Mark { tick } => marks.push(tick),
            _ => {}
        }
    }
    assert_eq!(*marks.last().unwrap(), 48);
    assert!(marks.windows(2).all(|w| w[0] <= w[1]));
    // Period 4 high 2: edges at 0, 2, 4, ...; period 6 high 3: 0, 3, 6, ...
    assert_eq!(
        per[0],
        (0..47u64)
            .map(|k| (2 * k, u32::from(k % 2 == 0)))
            .filter(|e| e.0 < 47)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        per[1],
        (0..16u64)
            .map(|k| (3 * k, u32::from(k % 2 == 0)))
            .filter(|e| e.0 < 47)
            .collect::<Vec<_>>()
    );
}

#[test]
fn the_ring_passes_messages_between_threads_in_order() {
    let ring = StreamRing::new(64);
    let producer = {
        let ring = ring.clone();
        std::thread::spawn(move || {
            let mut sent = 0u64;
            let mut tick = 0u64;
            while sent < 200_000 {
                let batch: Vec<StreamMsg> = (0..5)
                    .map(|k| StreamMsg::Event {
                        stream: 3,
                        tick: tick + k,
                        value: (tick + k) as u32 & 0xFFFF,
                    })
                    .chain([StreamMsg::Mark { tick: tick + 5 }])
                    .collect();
                // A full ring drops the batch: the next one has later
                // ticks, so order is what is checked, not completeness.
                ring.push_all(&batch);
                tick += 6;
                sent += 1;
            }
        })
    };
    let mut last = None::<u64>;
    let mut seen = 0u64;
    let deadline = Instant::now() + Duration::from_secs(20);
    while !producer.is_finished() || !ring.is_empty() {
        assert!(Instant::now() < deadline);
        match ring.pop() {
            Some(StreamMsg::Event {
                stream,
                tick,
                value,
            }) => {
                assert_eq!(stream, 3);
                assert_eq!(value, tick as u32 & 0xFFFF);
                assert!(last.is_none_or(|l| tick > l), "{last:?} then {tick}");
                last = Some(tick);
                seen += 1;
            }
            Some(StreamMsg::Mark { tick }) => assert!(last.is_none_or(|l| tick > l)),
            Some(other) => panic!("{other:?}"),
            None => std::thread::yield_now(),
        }
    }
    producer.join().unwrap();
    assert!(seen > 0);
}

#[test]
fn a_stalled_consumer_never_blocks_the_simulation() {
    // A ring of 32 records that nobody reads, and a circuit that makes
    // 100 000 events: the engine finishes at once, drops, and says so.
    let (d, spk) = beeper(2, 1, 12);
    let mut core = EngineCore::new(Options::default());
    let ring = StreamRing::new(32);
    core.set_stream_sink(Some(ring.clone()));
    core.set_stream_probes(vec![StreamProbe {
        path: vec![],
        node: spk,
    }]);
    core.load(&d, 1);
    core.set_rate(Rate::Unlimited);
    let start = Instant::now();
    let mut ran = 0;
    while ran < 100_000 {
        ran += core.run(Duration::from_millis(2), &|| start.elapsed());
        assert!(start.elapsed() < Duration::from_secs(20), "it blocked");
    }
    assert!(ring.len() <= 32);
    // What is in the ring is the oldest data, in order, untouched.
    let mut last = 0;
    while let Some(m) = ring.pop() {
        if let StreamMsg::Event { tick, .. } = m {
            assert!(tick >= last);
            last = tick;
        }
    }
    // The consumer is back: the next batch begins with the gap marker.
    core.set_rate(Rate::Paused);
    core.step(8);
    core.run(Duration::from_millis(2), &|| start.elapsed());
    assert!(matches!(ring.pop(), Some(StreamMsg::Lost { .. })));
}

#[test]
fn an_engine_without_speakers_sends_nothing_and_a_sink_alone_is_inert() {
    let (d, _) = beeper(2, 1, 6);
    let mut core = EngineCore::new(Options::default());
    let ring = StreamRing::new(64);
    core.set_stream_sink(Some(ring.clone()));
    core.load(&d, 1);
    core.step(100);
    let start = Instant::now();
    core.run(Duration::from_millis(5), &|| start.elapsed());
    assert!(ring.is_empty(), "no speaker registered: nothing is sent");
    // A paced rate is published for `Follow` clocks.
    core.set_rate(Rate::Hz(1000.0));
    assert_eq!(ring.follow_hz(), 1000.0);
    core.set_rate(Rate::Unlimited);
    assert_eq!(ring.follow_hz(), 0.0);
}

#[test]
fn a_reset_and_a_new_program_are_marked() {
    let (d, spk) = beeper(8, 4, 8);
    let mut core = EngineCore::new(Options::default());
    let ring = StreamRing::new(1024);
    core.set_stream_sink(Some(ring.clone()));
    core.set_stream_probes(vec![StreamProbe {
        path: vec![],
        node: spk,
    }]);
    core.load(&d, 1);
    let start = Instant::now();
    let clock = || start.elapsed();
    core.step(20);
    core.run(Duration::from_millis(5), &clock);
    core.reset();
    core.step(10);
    core.run(Duration::from_millis(5), &clock);
    // The same program again (an edit that changed nothing here).
    core.load(&d, 2);
    core.step(10);
    core.run(Duration::from_millis(5), &clock);
    let mut kinds = Vec::new();
    let mut after_reset = Vec::new();
    let mut resets = 0;
    while let Some(m) = ring.pop() {
        match m {
            StreamMsg::Restart { tick } => {
                kinds.push(("restart", tick));
                resets += 1;
            }
            StreamMsg::Event { tick, value, .. } if resets == 2 => after_reset.push((tick, value)),
            _ => {}
        }
    }
    // The sink was set before the first program (1: a program loaded),
    // then the reset (2), then the new program (3).
    assert_eq!(kinds.iter().filter(|k| k.1 == 0).count(), 2, "{kinds:?}");
    assert_eq!(kinds.len(), 3, "{kinds:?}");
    // After the reset the ticks start at 0 again.
    assert_eq!(after_reset.first(), Some(&(0, 1)));
}

/// A stream state reading `spk` of `d` into `ring`.
fn state_of(sim: &Sim, spk: NodeId, ring: &Arc<StreamRing>) -> StreamState {
    let mut st = StreamState::default();
    st.set_sink(Some(ring.clone()));
    st.set_probes(
        vec![StreamProbe {
            path: vec![],
            node: spk,
        }],
        Some(sim),
    );
    // The new list came with a restart; this test is about what follows.
    while ring.pop().is_some() {}
    st
}

#[test]
fn a_full_ring_drops_the_incoming_batch_and_sends_a_gap_marker_after() {
    let (d, spk) = beeper(2, 1, 8);
    let mut sim = sim_of(&d, SimOptions::default());
    // Room for two batches of three events and a mark.
    let ring = StreamRing::new(8);
    let mut st = state_of(&sim, spk, &ring);
    let batch = |sim: &mut Sim, st: &mut StreamState| {
        sim.run(3);
        st.drain(sim);
    };
    batch(&mut sim, &mut st);
    batch(&mut sim, &mut st);
    assert_eq!(ring.len(), 8);
    // The third does not fit: it is dropped whole, and what is in the
    // ring is not touched.
    batch(&mut sim, &mut st);
    assert_eq!((ring.len(), st.dropped_batches), (8, 1));
    batch(&mut sim, &mut st);
    assert_eq!((ring.len(), st.dropped_batches), (8, 2));
    let mut got = Vec::new();
    while let Some(m) = ring.pop() {
        got.push(m);
    }
    let ev = |tick: u64| StreamMsg::Event {
        stream: 0,
        tick,
        value: u32::from(tick % 2 == 0),
    };
    assert_eq!(
        got,
        vec![
            ev(0),
            ev(1),
            ev(2),
            StreamMsg::Mark { tick: 3 },
            ev(3),
            ev(4),
            ev(5),
            StreamMsg::Mark { tick: 6 },
        ]
    );
    // Room again: the gap marker is first, at the first tick that
    // follows; the dropped batches (ticks 6 to 11) are not sent later.
    batch(&mut sim, &mut st);
    let mut got = Vec::new();
    while let Some(m) = ring.pop() {
        got.push(m);
    }
    assert_eq!(
        got,
        vec![
            StreamMsg::Lost { tick: 12 },
            ev(12),
            ev(13),
            ev(14),
            StreamMsg::Mark { tick: 15 },
        ]
    );
    // One marker per gap, not one per batch.
    batch(&mut sim, &mut st);
    assert_eq!(ring.pop(), Some(ev(15)));
}

#[test]
fn a_consumer_that_reads_in_bursts_sees_whole_records_in_order_and_the_gaps_marked() {
    // The simulation runs flat out on its own thread into a small ring
    // while this thread reads in bursts with pauses: it must see only
    // whole, correct records, never out of order, with a marker for each
    // gap and the circuit not slowed by the reader.
    let (d, spk) = beeper(2, 1, 10);
    let ring = StreamRing::new(256);
    let worker = {
        let ring = ring.clone();
        std::thread::spawn(move || {
            let mut core = EngineCore::new(Options::default());
            core.set_stream_sink(Some(ring));
            core.set_stream_probes(vec![StreamProbe {
                path: vec![],
                node: spk,
            }]);
            core.load(&d, 1);
            core.set_rate(Rate::Unlimited);
            let start = Instant::now();
            while start.elapsed() < Duration::from_millis(400) {
                core.run(Duration::from_millis(2), &|| start.elapsed());
            }
            core.tick_count()
        })
    };
    let (mut events, mut marks, mut losts) = (0u64, 0u64, 0u64);
    let mut last_tick = 0u64;
    let mut after_lost = false;
    let mut round = 0u64;
    while !worker.is_finished() || !ring.is_empty() {
        for _ in 0..(round % 7) * 40 {
            let Some(m) = ring.pop() else { break };
            match m {
                StreamMsg::Event {
                    stream,
                    tick,
                    value,
                } => {
                    assert_eq!(stream, 0);
                    assert_eq!(value, u32::from(tick % 2 == 0), "a torn record at {tick}");
                    assert!(tick >= last_tick, "{tick} after {last_tick}");
                    last_tick = tick;
                    events += 1;
                    after_lost = false;
                }
                StreamMsg::Mark { tick } => {
                    assert!(tick >= last_tick);
                    last_tick = tick;
                    marks += 1;
                }
                StreamMsg::Lost { tick } => {
                    assert!(tick > last_tick, "a gap goes forward");
                    assert!(!after_lost, "one marker per gap");
                    after_lost = true;
                    last_tick = tick;
                    losts += 1;
                }
                // The program loads once, at tick 0.
                StreamMsg::Restart { tick } => assert_eq!(tick, 0),
                other => panic!("{other:?}"),
            }
        }
        round += 1;
        if round % 3 == 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    let ticks = worker.join().unwrap();
    assert!(
        ticks > 100_000,
        "the simulation was not slowed: {ticks} ticks"
    );
    assert!(events > 0 && marks > 0, "{events} events, {marks} marks");
    assert!(losts > 0, "a small ring and a slow reader lose data");
}

#[test]
fn random_designs_with_speakers_match_the_reference_under_every_pass() {
    use crate::testkit::diff;
    let mut speakers = 0;
    for (opts, name) in [
        (Options::default(), "default"),
        (Options::debug(), "debug"),
        (Options::unoptimized(), "unoptimized"),
    ] {
        let n = diff::sweep(&diff::speaker_configs(), 60, 40, &opts);
        assert_eq!(n, 120, "{name}");
    }
    for cfg in diff::speaker_configs() {
        for seed in 0..20 {
            let g = crate::testkit::generate(&crate::testkit::GenConfig {
                seed,
                ..cfg.clone()
            });
            speakers += g
                .design
                .defs
                .values()
                .flat_map(|d| d.nodes.values())
                .filter(|n| matches!(n.kind, NodeKind::Speaker { .. }))
                .count();
        }
    }
    assert!(speakers > 40, "{speakers} speakers drawn");
}

#[test]
fn a_recording_keeps_the_events_of_its_span_and_says_when_it_is_done() {
    let (d, spk) = beeper(8, 4, 8);
    let mut core = EngineCore::new(Options::default());
    core.set_stream_probes(vec![StreamProbe {
        path: vec![],
        node: spk,
    }]);
    core.load(&d, 1);
    // No sink at all: a recording alone makes the speakers read.
    let start = Instant::now();
    let clock = || start.elapsed();
    core.step(30);
    core.run(Duration::from_millis(5), &clock);
    let rec = SharedRecording::default();
    core.set_stream_recorder(Some((rec.clone(), 100)));
    core.set_rate(Rate::Unlimited);
    let mut guard = 0;
    while !rec.lock().unwrap().done {
        core.run(Duration::from_millis(2), &clock);
        guard += 1;
        assert!(guard < 10_000);
    }
    core.set_rate(Rate::Paused);
    let r = rec.lock().unwrap().clone();
    assert_eq!((r.start, r.end, r.reached), (30, 130, 130));
    assert!(!r.broken && r.lost == 0);
    // The level the speaker held at the start (it fell at tick 28), then
    // edges every four ticks, at the ticks of the span only, in order.
    let want: Vec<(u16, u64, u32)> = std::iter::once((0, 30, 0))
        .chain(
            (8..33u64)
                .map(|k| (0, k * 4, u32::from(k % 2 == 0)))
                .filter(|e| e.1 >= 30 && e.1 < 130),
        )
        .collect();
    assert_eq!(r.events, want);
    // A reset in the middle of a recording breaks it.
    let rec = SharedRecording::default();
    core.set_stream_recorder(Some((rec.clone(), 1000)));
    core.step(10);
    core.run(Duration::from_millis(2), &clock);
    core.reset();
    let r = rec.lock().unwrap().clone();
    assert!(r.broken && r.done);
}

/// A speaker's events are its changes: a recording begins with the level
/// it holds, so that one change during the recording is a change from
/// where it was (a pin high at the start that falls once is not silence).
#[test]
fn a_recording_begins_with_the_level_each_speaker_holds() {
    let mut d = Design::new("top");
    let r = d.root;
    let mut b = d.builder(r);
    // High for 100 ticks, low for 100.
    let clk = b.clock(200, 100, 0);
    let spk = b.speaker(SpeakerMode::Level, 1, 8, &[Some(clk)]);
    let mut core = EngineCore::new(Options::default());
    core.set_stream_probes(vec![StreamProbe {
        path: vec![],
        node: spk,
    }]);
    core.load(&d, 1);
    let start = Instant::now();
    let clock = || start.elapsed();
    // At 40 it is high and falls at 100 (the case that was silence); at
    // 150 it is low and rises at 200.
    for (at, held) in [(40u64, 1u32), (150, 0)] {
        core.reset();
        core.step(at);
        core.run(Duration::from_millis(5), &clock);
        assert_eq!(core.tick_count(), at);
        let rec = SharedRecording::default();
        core.set_stream_recorder(Some((rec.clone(), 120)));
        core.set_rate(Rate::Unlimited);
        while !rec.lock().unwrap().done {
            core.run(Duration::from_millis(2), &clock);
        }
        core.set_rate(Rate::Paused);
        let events = rec.lock().unwrap().events.clone();
        let change = at.next_multiple_of(100);
        assert_eq!(events, [(0, at, held), (0, change, 1 - held)]);
    }
}

/// A design of a clock, with a speaker of `ring_bits` or without.
fn with_or_without_speaker(speaker: bool, ring_bits: u8) -> (Design, Option<NodeId>) {
    let mut d = Design::new("top");
    let r = d.root;
    let mut b = d.builder(r);
    let clk = b.clock(8, 4, 0);
    let spk = speaker.then(|| b.speaker(SpeakerMode::Level, 1, ring_bits, &[Some(clk)]));
    (d, spk)
}

#[test]
fn a_speaker_made_while_the_simulation_runs_is_heard_and_recorded_from_that_moment() {
    let (before, _) = with_or_without_speaker(false, 8);
    let (after, spk) = with_or_without_speaker(true, 8);
    let spk = spk.unwrap();
    let mut core = EngineCore::new(Options::default());
    let ring = StreamRing::new(1024);
    core.set_stream_sink(Some(ring.clone()));
    core.set_stream_probes(vec![StreamProbe {
        path: vec![],
        node: spk,
    }]);
    core.load(&before, 1);
    let start = Instant::now();
    let clock = || start.elapsed();
    core.step(50);
    core.run(Duration::from_millis(5), &clock);
    assert_eq!(core.tick_count(), 50);
    // The edit adds the speaker: it counts from 0, the simulation is at 50.
    let rec = SharedRecording::default();
    core.load(&after, 2);
    core.set_stream_recorder(Some((rec.clone(), 40)));
    core.step(60);
    core.run(Duration::from_millis(5), &clock);
    let mut ticks = Vec::new();
    while let Some(m) = ring.pop() {
        if let StreamMsg::Event { tick, .. } = m {
            ticks.push(tick);
        }
    }
    assert!(!ticks.is_empty(), "the new speaker is heard");
    assert!(ticks.iter().all(|t| *t >= 50 && *t < 110), "{ticks:?}");
    // The clock is high for 4 ticks of 8: edges at multiples of 4 (the first
    // event is the speaker's step from its power-on level).
    assert_eq!(ticks[0], 50);
    assert!(ticks[1..].iter().all(|t| t % 4 == 0), "{ticks:?}");
    let r = rec.lock().unwrap().clone();
    assert!(r.done && !r.broken);
    assert!(r.events.len() >= 9 && r.events.iter().all(|e| e.1 >= 50 && e.1 < 90));
}

#[test]
fn a_recording_ends_broken_when_its_speakers_go_or_there_is_no_program() {
    let (d, spk) = with_or_without_speaker(true, 8);
    let probe = StreamProbe {
        path: vec![],
        node: spk.unwrap(),
    };
    let mut core = EngineCore::new(Options::default());
    // No program loaded yet.
    let rec = SharedRecording::default();
    core.set_stream_probes(vec![probe.clone()]);
    core.set_stream_recorder(Some((rec.clone(), 100)));
    assert!(rec.lock().unwrap().broken && rec.lock().unwrap().done);
    // The speakers are all deleted during a recording.
    core.load(&d, 1);
    let rec = SharedRecording::default();
    core.set_stream_recorder(Some((rec.clone(), 1_000_000)));
    assert!(!rec.lock().unwrap().done);
    core.set_stream_probes(Vec::new());
    assert!(rec.lock().unwrap().broken && rec.lock().unwrap().done);
}

#[test]
fn a_flat_out_run_never_outruns_a_speakers_ring() {
    // A 16-event ring and an edge every tick: a chunk of the engine's
    // (which grows without limit when unlimited) would overwrite events.
    let (d, spk) = beeper(2, 1, 4);
    let mut core = EngineCore::new(Options::default());
    let ring = StreamRing::new(1 << 16);
    core.set_stream_sink(Some(ring.clone()));
    core.set_stream_probes(vec![StreamProbe {
        path: vec![],
        node: spk,
    }]);
    core.load(&d, 1);
    core.set_rate(Rate::Unlimited);
    let start = Instant::now();
    let mut ran = 0;
    while ran < 200_000 {
        ran += core.run(Duration::from_millis(2), &|| start.elapsed());
        // Drain what is there so the hand-off ring does not fill.
        let mut last = None::<u64>;
        while let Some(m) = ring.pop() {
            match m {
                StreamMsg::Gap { lost, .. } => panic!("{lost} events lost"),
                StreamMsg::Lost { .. } => panic!("the hand-off ring overflowed"),
                StreamMsg::Event { tick, .. } => {
                    assert!(last.is_none_or(|l| tick == l + 1), "{last:?} then {tick}");
                    last = Some(tick);
                }
                _ => {}
            }
        }
    }
}

#[test]
fn a_recording_stops_short_at_its_event_cap_instead_of_growing_without_end() {
    let (d, spk) = beeper(2, 1, 12);
    let mut core = EngineCore::new(Options::default());
    core.set_stream_probes(vec![StreamProbe {
        path: vec![],
        node: spk,
    }]);
    core.load(&d, 1);
    let rec = SharedRecording::default();
    rec.lock().unwrap().max_events = 1000;
    core.set_stream_recorder(Some((rec.clone(), 10_000_000)));
    core.set_rate(Rate::Unlimited);
    let start = Instant::now();
    while !rec.lock().unwrap().done {
        core.run(Duration::from_millis(2), &|| start.elapsed());
        assert!(start.elapsed() < Duration::from_secs(20));
    }
    let r = rec.lock().unwrap().clone();
    assert!(r.truncated && !r.broken);
    assert_eq!(r.events.len(), 1000);
    // The level held at the start, then an edge a tick: it ended at the
    // tick of the first event it had no room for.
    assert_eq!(r.events[0], (0, r.start, 0));
    assert_eq!(r.end, r.start + 999);
    assert!(r.events.iter().all(|e| e.1 < r.end));
}

#[test]
fn an_event_tick_is_taken_from_the_simulations_across_the_speakers_wrap() {
    let wrap = 1u64 << 40;
    // Not wrapped: the speaker counts from where the simulation does.
    assert_eq!(expand_tick(1000, 1000, 990), 990);
    // A speaker that began counting at 0 when the simulation was at 5000.
    assert_eq!(expand_tick(5010, 10, 7), 5007);
    // The speaker's counter wrapped three ticks after an event stamped
    // 2^40 - 2, and the simulation is far past 2^40.
    assert_eq!(expand_tick(wrap + 9, 3, wrap - 2), wrap + 4);
    assert_eq!(expand_tick(3 * wrap + 9, 3, wrap - 2), 3 * wrap + 4);
}

#[test]
fn a_change_of_the_probe_list_restarts_the_streams() {
    let (d, a) = beeper(8, 4, 8);
    let mut core = EngineCore::new(Options::default());
    let ring = StreamRing::new(1024);
    core.set_stream_sink(Some(ring.clone()));
    let probe = StreamProbe {
        path: vec![],
        node: a,
    };
    core.set_stream_probes(vec![probe.clone(), probe.clone()]);
    core.load(&d, 1);
    while ring.pop().is_some() {}
    // A speaker went: stream 1 is no longer what it was.
    core.set_stream_probes(vec![probe]);
    assert!(matches!(ring.pop(), Some(StreamMsg::Restart { .. })));
}

#[test]
fn a_relay_never_joins_the_two_sides_of_a_gap() {
    use crate::stream::StreamRelay;
    let ring = StreamRing::new(64);
    let cap = ring.capacity();
    let ev = |t: u64| StreamMsg::Event {
        stream: 0,
        tick: t,
        value: (t & 1) as u32,
    };
    let mut relay = StreamRelay::default();
    // More than the ring holds, nobody reading: the front fits, the rest
    // is dropped.
    let first: Vec<StreamMsg> = (0..3 * cap as u64).map(ev).collect();
    relay.push(&ring, &first);
    assert!(relay.dropped_batches > 0);
    let mut got = Vec::new();
    while let Some(m) = ring.pop() {
        got.push(m);
    }
    assert!(!got.is_empty() && got.len() <= cap);
    assert!(got.iter().all(|m| !matches!(m, StreamMsg::Lost { .. })));
    // The reader is back: what comes next is preceded by a marker.
    let next: Vec<StreamMsg> = (1000..1010).map(ev).collect();
    relay.push(&ring, &next);
    let mut got = Vec::new();
    while let Some(m) = ring.pop() {
        got.push(m);
    }
    assert_eq!(got[0], StreamMsg::Lost { tick: 1000 });
    assert_eq!(&got[1..], &next[..]);
    // And not again.
    relay.push(&ring, &next);
    assert!(matches!(ring.pop(), Some(StreamMsg::Event { .. })));
}

#[test]
fn a_relay_that_dropped_a_restart_sends_it_in_place_of_the_marker() {
    use crate::stream::StreamRelay;
    let ring = StreamRing::new(16);
    let cap = ring.capacity();
    let mut relay = StreamRelay::default();
    // Fill the ring so the next batch is refused whole.
    let fill: Vec<StreamMsg> = (0..cap as u64)
        .map(|t| StreamMsg::Mark { tick: t })
        .collect();
    relay.push(&ring, &fill);
    relay.push(
        &ring,
        &[StreamMsg::Restart { tick: 7 }, StreamMsg::Mark { tick: 9 }],
    );
    while ring.pop().is_some() {}
    relay.push(&ring, &[StreamMsg::Mark { tick: 20 }]);
    assert_eq!(ring.pop(), Some(StreamMsg::Restart { tick: 7 }));
    assert_eq!(ring.pop(), Some(StreamMsg::Mark { tick: 20 }));
}

#[test]
fn a_recording_that_runs_out_of_room_ends_at_the_first_tick_that_did_not_fit() {
    // Two speakers: one edge a tick, one every third tick. Their events
    // come out one speaker after the other, but the cap cuts the
    // recording at one tick for both, and nothing at or after it is kept.
    let mut d = Design::new("top");
    let r = d.root;
    let mut b = d.builder(r);
    let fast = b.clock(2, 1, 0);
    let slow = b.clock(6, 3, 0);
    let a = b.speaker(SpeakerMode::Level, 1, 12, &[Some(fast)]);
    let c = b.speaker(SpeakerMode::Level, 1, 12, &[Some(slow)]);
    let mut core = EngineCore::new(Options::default());
    core.set_stream_probes(vec![
        StreamProbe {
            path: vec![],
            node: a,
        },
        StreamProbe {
            path: vec![],
            node: c,
        },
    ]);
    core.load(&d, 1);
    let rec = SharedRecording::default();
    rec.lock().unwrap().max_events = 100;
    core.set_stream_recorder(Some((rec.clone(), 1_000_000)));
    core.set_rate(Rate::Unlimited);
    let start = Instant::now();
    while !rec.lock().unwrap().done {
        core.run(Duration::from_millis(2), &|| start.elapsed());
        assert!(start.elapsed() < Duration::from_secs(20));
    }
    let r = rec.lock().unwrap().clone();
    assert!(r.truncated && !r.broken);
    assert!(
        r.events.len() <= 100 && r.events.len() > 50,
        "{}",
        r.events.len()
    );
    // Every event of both speakers before `end` is there, none after.
    assert!(r.events.iter().all(|e| e.1 < r.end));
    // The first two are the levels the speakers held at the start.
    assert_eq!(&r.events[..2], &[(0, r.start, 0), (1, r.start, 0)]);
    let count = |s: u16| r.events[2..].iter().filter(|e| e.0 == s).count() as u64;
    let span = r.end - r.start;
    assert_eq!(count(0), span, "an edge a tick");
    assert_eq!(count(1), span.div_ceil(3), "an edge every third tick");
    assert_eq!(r.reached, r.end);
}

/// A Restart that a full ring refuses is not forgotten: the next batch
/// (ticks from 0 again) begins with a `Lost`, not joined to the old
/// timeline.
#[test]
fn a_restart_refused_by_a_full_ring_is_not_dropped_silently() {
    let (d, spk) = beeper(2, 1, 8);
    let mut sim = sim_of(&d, SimOptions::default());
    let ring = StreamRing::new(8);
    let mut st = state_of(&sim, spk, &ring);
    // Two batches of three events and a mark: the ring is exactly full,
    // and both were accepted (no loss pending).
    for _ in 0..2 {
        sim.run(3);
        st.drain(&sim);
    }
    assert_eq!((ring.len(), st.dropped_batches), (8, 0));
    // A reset while the ring is full: the Restart does not fit.
    sim.reset();
    st.restart(&sim);
    // The consumer catches up, then the next batch arrives.
    while ring.pop().is_some() {}
    sim.run(3);
    st.drain(&sim);
    let first = ring.pop();
    assert!(
        matches!(
            first,
            Some(StreamMsg::Restart { .. } | StreamMsg::Lost { .. })
        ),
        "time went back to 0 with no marker: first message {first:?}"
    );
}
