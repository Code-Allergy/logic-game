//! The JIT backend against the interpreter (`testkit::diff::check_jit`):
//! bit-exact on every observable value, every tick.

use std::sync::Arc;

use super::{BodyRef, CHUNK, COMMIT_CHUNK, JitProgram};
use crate::compile::{Options, PackMode, compile};
use crate::netlist::Design;
use crate::sim::{Sim, SimOptions};
use crate::testkit::bitblast::bitblast;
use crate::testkit::diff::{
    check_batches, check_jit, check_jit_design, speaker_configs, standard_configs,
};
use crate::testkit::{GenConfig, fixtures, generate};

fn program(d: &Design, options: &Options) -> Arc<Program> {
    Arc::new(compile(d, options).unwrap_or_else(|e| panic!("{e:?}")))
}

use crate::compile::Program;

#[cfg_attr(test, test)]
fn every_fixture_matches_the_interpreter() {
    use fixtures::*;
    for (i, d) in [
        adder(8),
        ripple_adder(8),
        adder(64),
        ripple_adder(64),
        nested_adder16(),
        mux_tree(3, 8),
        mux_tree_bitblasted(3, 8),
        counter(8),
        counter_bitblasted(8),
        counter(64),
        counter_bitblasted(64),
        register_file(3, 16),
        register_file_ram2(4, 64, &[u64::MAX, 1]),
        fifo(4, 12),
        sr_latch_nor_delayed(),
        cpu(&MULTIPLY_PROGRAM),
        cpu(&LOOP_PROGRAM),
        bitblast(&cpu(&MULTIPLY_PROGRAM)),
        bitblast(&register_file(3, 16)),
        bitblast(&fifo(3, 8)),
    ]
    .iter()
    .enumerate()
    {
        check_jit_design(d, 300, i as u64).unwrap_or_else(|e| panic!("{}: {e}", d.root_def().name));
    }
}

/// Random designs of every shape the differential sweep uses (wide words
/// up to 64 bits, state, nested instances, screens with clears), every
/// combinational primitive.
#[cfg_attr(test, test)]
fn random_designs_match_the_interpreter() {
    let mut n = 0;
    for (c, cfg) in standard_configs().into_iter().enumerate() {
        for seed in 0..12 {
            let g = generate(&GenConfig {
                seed: seed * 7919 + c as u64,
                ..cfg.clone()
            });
            check_jit_design(&g.design, 120, seed)
                .unwrap_or_else(|e| panic!("config {c} seed {seed}: {e}"));
            n += 1;
        }
    }
    assert!(n >= 80);
}

/// Wide random words with lots of state, without simplification: every
/// instruction the generator draws reaches the JIT, at widths 1..=64.
#[cfg_attr(test, test)]
fn unsimplified_wide_designs_match_the_interpreter() {
    for seed in 0..24 {
        let g = generate(&GenConfig {
            seed,
            max_width: 64,
            nodes: 200,
            state_percent: 25,
            ..GenConfig::default()
        });
        let p = program(&g.design, &Options::unoptimized());
        check_jit(&p, 150, seed, &SimOptions::default())
            .unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        check_batches(&p, seed).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
    }
}

/// Lane-packed programs (`Pack` words with base, splat, gathers and
/// scatters).
#[cfg_attr(test, test)]
fn packed_programs_match_the_interpreter() {
    for seed in 0..10 {
        let d = generate(&GenConfig {
            seed,
            nodes: 600,
            state_percent: 10,
            ..GenConfig::gates(seed, 600, 1)
        })
        .design;
        for pack in [PackMode::All, PackMode::Auto] {
            let options = Options {
                pack,
                ..Options::unoptimized()
            };
            let p = program(&d, &options);
            check_jit(&p, 80, seed, &SimOptions::default())
                .unwrap_or_else(|e| panic!("seed {seed} {pack:?}: {e}"));
        }
    }
    // The bit-blasted CPU, packed.
    let d = bitblast(&fixtures::cpu(&fixtures::MULTIPLY_PROGRAM));
    let p = program(
        &d,
        &Options {
            pack: PackMode::All,
            ..Options::default()
        },
    );
    assert!(!p.packs.is_empty());
    check_jit(&p, 400, 1, &SimOptions::default()).unwrap();
}

/// A body longer than one chunk runs as several functions, with values
/// crossing chunk boundaries through the slots (and, in fused-run bodies,
/// stored because a later chunk reads them).
#[cfg_attr(test, test)]
fn bodies_longer_than_a_chunk_match_the_interpreter() {
    let d = generate(&GenConfig::dag(3, 40 * CHUNK, 16)).design;
    let p = program(&d, &Options::unoptimized());
    assert!(p.instrs.len() > 2 * CHUNK);
    check_jit(&p, 40, 3, &SimOptions::default()).unwrap();
    let d = generate(&GenConfig {
        seed: 5,
        nodes: 40 * CHUNK,
        state_percent: 20,
        ..GenConfig::default()
    })
    .design;
    let p = program(&d, &Options::unoptimized());
    assert!(p.commits.len() > COMMIT_CHUNK);
    check_jit(&p, 60, 5, &SimOptions::default()).unwrap();
    check_batches(&p, 5).unwrap();
}

/// Every runtime switch the JIT combines with: streaming off, fusion off,
/// phase variants off; and threads, where the JIT stays off and the pool
/// runs.
#[cfg_attr(test, test)]
fn runtime_options_match_the_interpreter() {
    let d = fixtures::cpu(&fixtures::MULTIPLY_PROGRAM);
    let p = program(&d, &Options::default());
    for o in [
        SimOptions::baseline(),
        SimOptions {
            fuse: false,
            ..SimOptions::default()
        },
        SimOptions {
            phases: false,
            ..SimOptions::default()
        },
    ] {
        check_jit(&p, 300, 2, &o).unwrap();
    }
    let big = generate(&GenConfig::dag(4, 20_000, 8)).design;
    let options = Options::unoptimized().for_threads(2);
    let p = program(&big, &options);
    let o = SimOptions {
        par_min: 64,
        ..SimOptions::threaded(2)
    };
    let s = Sim::with_options(
        Arc::clone(&p),
        SimOptions {
            jit: true,
            ..o.clone()
        },
    );
    if s.threads() > 1 {
        assert!(!s.jit_active(), "a pool runs the interpreter");
    }
    check_jit(&p, 10, 4, &o).unwrap();
}

/// The JIT can be compiled off the `Sim` and installed later (tiering):
/// results are the same before, during and after.
#[cfg_attr(test, test)]
fn compiled_code_can_be_installed_and_removed() {
    let d = fixtures::cpu(&fixtures::LOOP_PROGRAM);
    let p = program(&d, &Options::default());
    let mut want = Sim::new(Arc::clone(&p));
    let mut got = Sim::new(Arc::clone(&p));
    let code = Arc::new(got.compile_jit().unwrap());
    for t in 0..600 {
        match t {
            100 => assert!(got.install_jit(Some(Arc::clone(&code)))),
            400 => assert!(got.install_jit(None)),
            500 => assert!(got.install_jit(Some(Arc::clone(&code)))),
            _ => {}
        }
        assert_eq!(got.jit_active(), (100..400).contains(&t) || t >= 500);
        if t % 7 == 0 {
            want.run(5);
            got.run(5);
        } else {
            want.tick();
            got.tick();
        }
        assert_eq!(want.export_state(), got.export_state(), "tick {t}");
        for k in 0..p.ports.outputs.len() {
            assert_eq!(want.output(k), got.output(k));
        }
    }
    // Code for another program, or another run layout, is refused.
    let other = program(&d, &Options::debug());
    let mut s = Sim::new(Arc::clone(&other));
    assert!(!s.install_jit(Some(Arc::clone(&code))));
    let same = Arc::new((*p).clone());
    let mut s = Sim::new(Arc::clone(&same));
    assert!(
        !s.install_jit(Some(Arc::clone(&code))),
        "an equal program is not the same one"
    );
    assert!(!s.jit_active());
    // Compiling bodies directly: one chunk per `CHUNK` instructions (or
    // as many as `LOGI_JIT_CHUNK` says), called through an entry when
    // there are several and `SETTLE_ENTRY` says so.
    let body = BodyRef {
        blocks: &p.blocks,
        instrs: &p.instrs,
        imms: &p.imms,
        commits: &p.commits,
        guards: &[],
        used: true,
        fused_only: false,
        key: &[],
    };
    let j = JitProgram::compile(&p, &[body]).unwrap();
    assert_eq!(j.bodies.len(), 1);
    let b = j.bodies[0].as_ref().unwrap();
    let t = super::tune::get();
    let chunks = p.instrs.len().div_ceil(t.settle_chunk).max(1);
    assert_eq!(b.settle_chunks(), chunks);
    let calls = if t.settle_entry && chunks > 1 {
        1
    } else {
        chunks
    };
    assert_eq!(b.settle_calls(), calls);
    assert_eq!(b.settle.len(), calls);
    assert_eq!(
        b.commit.as_ref().unwrap().len(),
        p.commits.len().div_ceil(t.commit_chunk)
    );
}

/// Interpreter and JIT agree on every root output of the fixture CPU
/// for thousands of ticks, and the CPU computes its result.
#[cfg_attr(test, test)]
fn the_fixture_cpu_runs_the_same_for_thousands_of_ticks() {
    let d = fixtures::cpu(&fixtures::LOOP_PROGRAM);
    for options in [Options::default(), Options::debug()] {
        let p = program(&d, &options);
        check_jit(&p, 5000, 9, &SimOptions::default()).unwrap();
    }
    let p = program(
        &fixtures::cpu(&fixtures::MULTIPLY_PROGRAM),
        &Options::default(),
    );
    let mut s = Sim::with_options(p, SimOptions::jit());
    assert!(s.jit_active());
    let mut ticks = 0;
    while s.get("halted") == 0 {
        s.tick();
        ticks += 1;
        assert!(ticks < 500);
    }
    assert_eq!(s.get("acc"), fixtures::MULTIPLY_RESULT);
}

/// Work counters (feature `counters`) count the same with the JIT: the
/// same blocks, instructions, commits and memory writes per settle.
#[cfg(feature = "counters")]
#[cfg_attr(test, test)]
fn counters_are_the_same_with_the_jit() {
    for d in [
        fixtures::cpu(&fixtures::MULTIPLY_PROGRAM),
        fixtures::register_file_ram2(4, 64, &[u64::MAX, 1]),
        fixtures::fifo(4, 12),
        // Clock phases and guards inside supersteps.
        clocked(&[3]),
        clocked(&[2, 4]),
        bitblast(&fixtures::cpu(&fixtures::MULTIPLY_PROGRAM)),
    ] {
        let p = program(&d, &Options::default());
        // The interpreter guarded like the JIT (`guard_interpreter`), so
        // both skip the same work.
        let mut want = Sim::with_options(
            Arc::clone(&p),
            SimOptions {
                guard_interpreter: true,
                ..SimOptions::default()
            },
        );
        let mut got = Sim::with_options(Arc::clone(&p), SimOptions::jit());
        assert!(got.jit_active());
        for k in 0..200u64 {
            if k % 50 == 0 {
                // Several supersteps in one run.
                want.run(40);
                got.run(40);
            }
            for port in 0..p.ports.inputs.len() {
                want.set_input(port, (k * 2654435761) >> 3);
                got.set_input(port, (k * 2654435761) >> 3);
            }
            if k % 5 == 0 {
                want.run(7);
                got.run(7);
            } else {
                want.tick();
                got.tick();
            }
        }
        assert_eq!(want.counters(), got.counters());
        assert!(want.counters().mem_writes > 0 || p.mems.is_empty());
    }
}

/// A body over `MAX_BODY` instructions stays interpreted (its native code
/// would be slower), while the rest of the `Sim` runs native; results are
/// the same.
#[cfg_attr(test, test)]
fn oversized_bodies_stay_interpreted() {
    let d = generate(&GenConfig::gates(6, super::MAX_BODY + 4000, 1)).design;
    let options = Options {
        pack: PackMode::Off,
        ..Options::unoptimized()
    };
    let p = program(&d, &options);
    assert!(p.instrs.len() > super::MAX_BODY);
    let s = Sim::with_options(Arc::clone(&p), SimOptions::jit());
    let code = s.jit.as_ref().expect("the JIT ran");
    assert!(code.bodies[0].is_none(), "the full body is interpreted");
    check_jit(&p, 6, 6, &SimOptions::default()).unwrap();
}

/// The JIT's `Shl` and `ShlV` against their definitions (the interpreter
/// tests in `sim/tests.rs` run the same cases).
#[cfg_attr(test, test)]
fn shift_ops_match_their_definitions() {
    crate::sim::shift_cases::shl_semantics(true);
    crate::sim::shift_cases::shlv_semantics(true);
}

/// The JIT's `Shr` and `Shl` on 64-, 32- and 12-bit operands, at the
/// masks where it shifts by rotating (`clif::shift_right`).
#[cfg_attr(test, test)]
fn slices_match_their_definitions() {
    crate::sim::shift_cases::slice_semantics(true);
}

/// Master/slave registers, a latch and a RAM written on clock high, per
/// clock of `periods` (common period: their least common multiple).
fn clocked(periods: &[u32]) -> Design {
    use crate::netlist::NodeKind;
    let mut d = Design::new("top");
    let r = d.root;
    let mut b = d.builder(r);
    let x = b.input("x", 8);
    let we = b.input("we", 1);
    let mut acc = x;
    for (k, &period) in periods.iter().enumerate() {
        let clk = b.clock(period, 1.max(period / 2), k as u32 % period);
        let nclk = b.not(clk);
        let (slave, q) = b.state_placeholder(NodeKind::Register { w: 8 });
        let step = b.xor(q, acc);
        let (sum, _) = b.add(q, step, None);
        let master = b.register(nclk, sum);
        b.connect(clk, (slave, 0));
        b.connect(master, (slave, 1));
        let held = b.dlatch(clk, sum);
        let wen = b.and(we, clk);
        let addr = b.split(q, 0, 3);
        let m = b.ram(addr, wen, held, &[]);
        acc = b.xor(m, held);
        b.output(format!("q{k}"), q);
    }
    b.output("y", acc);
    d
}

/// Supersteps over every common clock period up to 8 (and none):
/// against single unfused ticks at every batch boundary, and against the
/// interpreter tick by tick, with chunks of every size and supersteps of
/// several periods.
#[cfg_attr(test, test)]
fn supersteps_match_single_ticks_over_every_common_period() {
    for (periods, l) in [
        (&[][..], 1),
        (&[2][..], 2),
        (&[3][..], 3),
        (&[4, 2][..], 4),
        (&[2, 3][..], 6),
        (&[8, 4][..], 8),
    ] {
        let d = clocked(periods);
        for options in [Options::default(), Options::debug()] {
            let p = program(&d, &options);
            let s = Sim::with_options(Arc::clone(&p), SimOptions::jit());
            let sup = s
                .jit_code()
                .and_then(|j| j.superstep())
                .expect("a superstep");
            assert_eq!(sup.info.ticks, l, "periods {periods:?}");
            check_batches(&p, l).unwrap_or_else(|e| panic!("periods {periods:?}: {e}"));
            for (ticks, chunk) in [(1, 1), (1, 3), (5, 7), (16, 64), (9, 100_000)] {
                let o = SimOptions {
                    superstep_ticks: ticks,
                    superstep_chunk: chunk,
                    guard_min: 1,
                    ..SimOptions::default()
                };
                check_jit(&p, 300, l + ticks, &o)
                    .unwrap_or_else(|e| panic!("periods {periods:?} {ticks}/{chunk}: {e}"));
            }
        }
    }
}

/// Deliberate superstep bugs (see `superstep::MUTATION`) are caught by
/// `check_batches`.
#[cfg_attr(test, test)]
fn superstep_mutations_are_caught() {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            super::MUTATION.set(0);
        }
    }
    let _reset = Reset;
    let designs = [
        clocked(&[3]),
        clocked(&[2, 4]),
        fixtures::cpu(&fixtures::LOOP_PROGRAM),
    ];
    let programs: Vec<_> = designs
        .iter()
        .map(|d| program(d, &Options::default()))
        .collect();
    for p in &programs {
        check_batches(p, 1).unwrap();
    }
    for m in 1..=4 {
        super::MUTATION.set(m);
        let caught = programs.iter().any(|p| check_batches(p, 1).is_err());
        super::MUTATION.set(0);
        assert!(caught, "mutation {m} is not caught");
    }
}

/// Early copies (`superstep::early_copies`) never go between two items
/// of one guarded range: that would split the range, which then tests
/// its guard twice and stores what crosses the split. Exact either way,
/// so `check_batches` cannot see it; this checks the stream itself (with
/// mutation 6, which allows it, it must find a split).
#[cfg_attr(test, test)]
fn early_copies_never_split_a_guarded_range() {
    use super::superstep::{MUTATION, SItem, stream};
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            MUTATION.set(0);
        }
    }
    let _reset = Reset;
    // A register `a` loading an input, and a register `b` that loads a
    // chain of operations on `a` and itself when the input `en` is 1: the
    // chain is a guarded range, and `a` is last read early inside it.
    let mut d = Design::new("split");
    let r = d.root;
    let mut bb = d.builder(r);
    let en = bb.input("en", 1);
    let one = bb.one();
    let (ra, a) = bb.state_placeholder(crate::netlist::NodeKind::Register { w: 8 });
    let (rb, b) = bb.state_placeholder(crate::netlist::NodeKind::Register { w: 8 });
    let din = bb.input("din", 8);
    bb.connect(one, (ra, 0));
    bb.connect(din, (ra, 1));
    let mut x = bb.xor(a, b);
    for k in 1..8u64 {
        let c = bb.konst(8, k * 37);
        x = if k % 2 == 0 {
            bb.xor(x, c)
        } else {
            bb.add(x, c, None).0
        };
        x = bb.xor(x, b);
    }
    let bn = bb.mux(en, b, x);
    bb.connect(one, (rb, 0));
    bb.connect(bn, (rb, 1));
    bb.output("b", b);
    let p = program(&d, &Options::default());
    for (m, splits) in [(0, false), (6, true)] {
        MUTATION.set(m);
        let s = Sim::with_options(
            Arc::clone(&p),
            SimOptions {
                guard_min: 1,
                // Two ticks: the first settle's commits follow it.
                superstep_ticks: 2,
                ..SimOptions::jit()
            },
        );
        let bodies = s.body_refs();
        let (parts, live_end) = s.super_parts(&bodies).expect("a superstep");
        let sup = super::SuperRef {
            parts: &parts,
            ticks: parts.len() as u64 / 2,
            live_end: &live_end,
            chunk: usize::MAX,
        };
        let st = stream(&p, &bodies, &sup);
        let flat = st.chunks.concat();
        let split = flat
            .windows(3)
            .any(|w| matches!(w[1].0, SItem::Commit { .. }) && w[0].1 != 0 && w[0].1 == w[2].1);
        let commits = flat
            .iter()
            .filter(|x| matches!(x.0, SItem::Commit { .. }))
            .count();
        assert!(
            commits > 0 && !st.regions.is_empty(),
            "a test with commits and guards: {commits} commits, {} regions, parts {parts:?}",
            st.regions.len()
        );
        assert_eq!(split, splits, "mutation {m}");
        check_batches(&p, 1).unwrap_or_else(|e| panic!("mutation {m}: {e}"));
    }
}

/// The depth-first order of a superstep's settles (`superstep::schedule`)
/// is a valid order of each settle: the same items, every guarded range
/// in one piece, and every slot a settle writes written before any of its
/// items reads it (a range reads its conditions where it starts). Checked
/// on the stream itself, for designs with guards; with mutation 7, which
/// ignores the conditions and visits operands last to first, it must
/// find a range before its condition.
#[cfg_attr(test, test)]
fn scheduled_settles_keep_every_read_after_its_write() {
    use super::superstep::{MUTATION, SItem, accesses, settle_items};
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            MUTATION.set(0);
        }
    }
    let _reset = Reset;
    // A body's items in its own order.
    let settle_items_unscheduled = |bodies: &[super::BodyRef<'_>], body: usize| {
        super::chunks(&bodies[body])
            .into_iter()
            .flatten()
            .map(|(item, seg)| {
                let it = SItem::Settle {
                    body: body as u32,
                    item,
                    offset: 0,
                };
                (it, seg)
            })
            .collect::<Vec<_>>()
    };
    // A register that loads a short chain on itself when a condition, a
    // longer chain on the input and the state, holds.
    let mut d = Design::new("late_condition");
    let r = d.root;
    let mut bb = d.builder(r);
    let one = bb.one();
    let x = bb.input("x", 8);
    let (ra, a) = bb.state_placeholder(crate::netlist::NodeKind::Register { w: 8 });
    let mut c = bb.xor(x, a);
    for k in 1..12u64 {
        let m = bb.konst(8, k * 29 + 3);
        c = if k % 2 == 0 {
            bb.xor(c, m)
        } else {
            bb.add(c, m, None).0
        };
    }
    let en = bb.split(c, 0, 1);
    let mut y = a;
    for k in 1..4u64 {
        let m = bb.konst(8, k * 53 + 1);
        y = bb.add(y, m, None).0;
        y = bb.xor(y, x);
    }
    let an = bb.mux(en, a, y);
    bb.connect(one, (ra, 0));
    bb.connect(an, (ra, 1));
    bb.output("a", a);
    let designs = [d, clocked(&[2, 3]), fixtures::cpu(&fixtures::LOOP_PROGRAM)];
    let programs: Vec<_> = designs
        .iter()
        .flat_map(|d| [Options::default(), Options::debug()].map(|o| program(d, &o)))
        .collect();
    // The first violation in the settles of `p`'s superstep, if any.
    let violation = |p: &Arc<Program>| -> Option<String> {
        let s = Sim::with_options(
            Arc::clone(p),
            SimOptions {
                guard_min: 1,
                superstep_ticks: 2,
                ..SimOptions::jit()
            },
        );
        let bodies = s.body_refs();
        let (parts, _) = s.super_parts(&bodies).expect("a superstep");
        for part in parts {
            let super::Part::Settle { body, offset } = part else {
                continue;
            };
            let b = &bodies[body];
            let original = settle_items_unscheduled(&bodies, body);
            let items = settle_items(p, &bodies, body, offset, 0);
            let key = |x: &(SItem, u32)| match x.0 {
                SItem::Settle { item, .. } => (format!("{item:?}"), x.1),
                SItem::Commit { .. } => unreachable!("no commits in a settle"),
            };
            let mut a: Vec<_> = original.iter().map(key).collect();
            let mut z: Vec<_> = items.iter().map(key).collect();
            a.sort();
            z.sort();
            if a != z {
                return Some(format!("body {body}: not the same items"));
            }
            let mut writer: std::collections::HashMap<u32, usize> = Default::default();
            for (j, &(it, _)) in items.iter().enumerate() {
                accesses(
                    p,
                    &bodies,
                    it,
                    |_| {},
                    |s| {
                        writer.insert(s, j);
                    },
                );
            }
            let mut done = std::collections::HashSet::new();
            let mut prev = 0;
            for (j, &(it, seg)) in items.iter().enumerate() {
                let mut reads = Vec::new();
                if seg != prev && seg != 0 {
                    if !done.insert(seg) {
                        return Some(format!("body {body}: range {seg} in two pieces"));
                    }
                    reads.extend(b.guards[seg as usize - 1].slots());
                }
                prev = seg;
                accesses(p, &bodies, it, |s| reads.push(s), |_| {});
                if let Some(s) = reads
                    .into_iter()
                    .find(|s| writer.get(s).is_some_and(|&w| w > j))
                {
                    return Some(format!("body {body}: slot {s} read at {j}, written later"));
                }
            }
        }
        None
    };
    for p in &programs {
        if let Some(e) = violation(p) {
            panic!("{e}");
        }
    }
    MUTATION.set(7);
    assert!(
        programs.iter().any(|p| violation(p).is_some()),
        "mutation 7 is not caught"
    );
}

/// `Shl` and `ShlV` inside supersteps: a barrel shifter and a shifted
/// register on a period-3 clock (master/slave registers), against single
/// unfused ticks and the interpreter.
#[cfg_attr(test, test)]
fn shift_ops_run_in_supersteps() {
    use crate::compile::Op;
    use crate::netlist::NodeKind;
    let mut d = Design::new("top");
    let r = d.root;
    let mut b = d.builder(r);
    let clk = b.clock(3, 1, 0);
    let nclk = b.not(clk);
    let x = b.input("x", 16);
    let v = b.input("v", 5);
    // `x << v[0..4]` as four mux stages of `{y[15-k:0], k'b0}`.
    let mut y = x;
    for i in 0..4u8 {
        let k = 1u8 << i;
        let lo = b.zero(k);
        let hi = b.split(y, 0, 16 - k);
        let t = b.merge(&[lo, hi]);
        let s = b.bit(v, i);
        y = b.mux(s, y, t);
    }
    // A register shifted up by one each period, mixed with the barrel.
    let (slave, q) = b.state_placeholder(NodeKind::Register { w: 16 });
    let lo = b.zero(1);
    let hi = b.split(q, 0, 15);
    let shifted = b.merge(&[lo, hi]);
    let next = b.xor(shifted, y);
    let master = b.register(nclk, next);
    b.connect(clk, (slave, 0));
    b.connect(master, (slave, 1));
    b.output("q", q);
    b.output("y", y);
    for options in [Options::default(), Options::debug()] {
        let p = program(&d, &options);
        for op in [Op::Shl, Op::ShlV] {
            assert!(
                p.blocks.iter().any(|b| b.op == op),
                "{op:?}: {:?}",
                p.blocks
            );
        }
        let s = Sim::with_options(Arc::clone(&p), SimOptions::jit());
        let sup = s
            .jit_code()
            .and_then(|j| j.superstep())
            .expect("a superstep");
        assert_eq!(sup.info.ticks, 3);
        check_batches(&p, 3).unwrap();
        for (ticks, chunk) in [(1, 1), (1, 3), (5, 7), (16, 64)] {
            let o = SimOptions {
                superstep_ticks: ticks,
                superstep_chunk: chunk,
                guard_min: 1,
                ..SimOptions::default()
            };
            check_jit(&p, 300, 3 + ticks, &o).unwrap_or_else(|e| panic!("{ticks}/{chunk}: {e}"));
        }
    }
}

/// One instruction of every op over narrow inputs (the native code
/// computes values that fit 32 bits in 32-bit operations), with literal
/// fields and immediates around the 32-bit boundary: native code and the
/// interpreter agree on the result for random inputs of the inputs'
/// widths.
#[cfg_attr(test, test)]
fn narrow_ops_match_the_interpreter() {
    use crate::compile::Op;
    use crate::netlist::mask;
    use crate::testkit::rng::Rng;
    // `y = a & b` over 64-bit inputs `a`, `b`, `c`; the instruction is
    // then replaced, and the inputs' widths narrowed.
    let mut d = Design::new("top");
    let r = d.root;
    let mut bb = d.builder(r);
    let x = bb.input("a", 64);
    let y = bb.input("b", 64);
    let _ = bb.input("c", 64);
    let z = bb.and(x, y);
    bb.output("y", z);
    let base = compile(&d, &Options::default()).unwrap();
    assert_eq!(base.instrs.len(), 1);
    let ports: Vec<u32> = base.ports.inputs.iter().map(|q| q.slot).collect();
    let dst = base.instrs[0].dst;
    let mut rng = Rng::new(32);
    let widths = [1u8, 2, 5, 8, 16, 31, 32, 33, 40, 64];
    let shifts = [0u32, 1, 3, 7, 8, 24, 30, 31, 32, 33, 40, 63];
    use Op::*;
    let ops = [
        Copy, Not, And, Or, Xor, Nand, Nor, Xnor, Mux, Switch, AddSum, AddCarry, Eq, LtU, ReduceOr,
        ReduceAnd, ReduceXor, Shr, Concat, Sext, SrNext, Shl, ShlV,
    ];
    for &op in &ops {
        for _ in 0..40 {
            let w = [0, 1, 2].map(|_| widths[rng.below(widths.len())]);
            let mut p = base.clone();
            for (q, &w) in p.ports.inputs.iter_mut().zip(&w) {
                q.width = w;
            }
            p.blocks[0].op = op;
            let i = &mut p.instrs[0];
            (i.a, i.b, i.c) = (ports[0], ports[1], ports[2]);
            let mut sh = || shifts[rng.below(shifts.len())];
            let (sb, sc) = (sh(), sh());
            let wo = widths[rng.below(widths.len())];
            let imm = match rng.below(4) {
                0 => mask(wo),
                1 => mask(wo) << sb.min(63),
                2 => u64::MAX,
                _ => rng.next_u64(),
            };
            match op {
                Shr => i.b = sb,
                Concat => i.c = sc,
                Shl => (i.b, i.c) = (sb, sc),
                Sext => i.b = 1 + rng.below(usize::from(w[0])) as u32,
                _ => {}
            }
            p.imms[0] = match op {
                AddCarry => u64::from(wo),
                _ => imm,
            };
            let p = Arc::new(p);
            let mut sims = [
                Sim::with_options(Arc::clone(&p), SimOptions::default()),
                Sim::with_options(Arc::clone(&p), SimOptions::jit()),
            ];
            assert!(sims[1].jit_active(), "the JIT compiled {op:?}");
            let what = format!("{op:?} widths {w:?} {:?} imm {:#x}", p.instrs[0], p.imms[0]);
            for k in 0..64 {
                let v = [0, 1, 2].map(|j| match k {
                    0 => 0,
                    1 => mask(w[j]),
                    2 => 1 << (w[j] - 1),
                    _ => rng.next_u64() & mask(w[j]),
                });
                let out: Vec<u64> = sims
                    .iter_mut()
                    .map(|s| {
                        for (j, &v) in v.iter().enumerate() {
                            s.set_input(j, v);
                        }
                        s.tick();
                        s.read(dst)
                    })
                    .collect();
                assert_eq!(out[1], out[0], "{what}: inputs {v:#x?}");
            }
        }
    }
}

/// A speaker's ring and counters are state like any other: the JIT (and
/// the fused, phased and superstepped runs of `check_batches`) leave the
/// same events in its memory as the interpreter, and so does the reference.
#[cfg_attr(test, test)]
fn speaker_rings_match_the_interpreter() {
    use fixtures::{beeper, dac};
    for (i, (d, _)) in [
        beeper(8, 4, 8),
        beeper(5, 2, 5),
        beeper(3, 1, 4),
        dac(6),
        dac(4),
    ]
    .iter()
    .enumerate()
    {
        check_jit_design(d, 400, i as u64).unwrap_or_else(|e| panic!("{}: {e}", d.root_def().name));
    }
}

/// Random designs with speakers (small rings that overflow, level and
/// strobe, in instances): the JIT, the fused and superstepped runs and
/// the interpreter leave the same rings.
#[cfg_attr(test, test)]
fn random_designs_with_speakers_match_the_interpreter() {
    let mut n = 0;
    for (c, cfg) in speaker_configs().into_iter().enumerate() {
        for seed in 0..10 {
            let g = generate(&GenConfig {
                seed: seed * 104_729 + c as u64,
                ..cfg.clone()
            });
            check_jit_design(&g.design, 150, seed)
                .unwrap_or_else(|e| panic!("config {c} seed {seed}: {e}"));
            n += 1;
        }
    }
    assert_eq!(n, 20);
}

/// The tests of this module, for a runner without `cargo test` (wasm32,
/// feature `selftest`; see `examples/wasm_selftest.rs`).
#[cfg(any(test, feature = "selftest"))]
pub fn all() -> Vec<(&'static str, fn())> {
    #[allow(unused_mut)]
    let mut v: Vec<(&'static str, fn())> = vec![
        (
            "every_fixture_matches_the_interpreter",
            every_fixture_matches_the_interpreter,
        ),
        (
            "random_designs_match_the_interpreter",
            random_designs_match_the_interpreter,
        ),
        (
            "unsimplified_wide_designs_match_the_interpreter",
            unsimplified_wide_designs_match_the_interpreter,
        ),
        (
            "packed_programs_match_the_interpreter",
            packed_programs_match_the_interpreter,
        ),
        (
            "bodies_longer_than_a_chunk_match_the_interpreter",
            bodies_longer_than_a_chunk_match_the_interpreter,
        ),
        (
            "runtime_options_match_the_interpreter",
            runtime_options_match_the_interpreter,
        ),
        (
            "compiled_code_can_be_installed_and_removed",
            compiled_code_can_be_installed_and_removed,
        ),
        (
            "the_fixture_cpu_runs_the_same_for_thousands_of_ticks",
            the_fixture_cpu_runs_the_same_for_thousands_of_ticks,
        ),
        (
            "oversized_bodies_stay_interpreted",
            oversized_bodies_stay_interpreted,
        ),
        (
            "shift_ops_match_their_definitions",
            shift_ops_match_their_definitions,
        ),
        (
            "slices_match_their_definitions",
            slices_match_their_definitions,
        ),
        (
            "early_copies_never_split_a_guarded_range",
            early_copies_never_split_a_guarded_range,
        ),
        (
            "supersteps_match_single_ticks_over_every_common_period",
            supersteps_match_single_ticks_over_every_common_period,
        ),
        (
            "superstep_mutations_are_caught",
            superstep_mutations_are_caught,
        ),
        (
            "scheduled_settles_keep_every_read_after_its_write",
            scheduled_settles_keep_every_read_after_its_write,
        ),
        ("shift_ops_run_in_supersteps", shift_ops_run_in_supersteps),
        (
            "narrow_ops_match_the_interpreter",
            narrow_ops_match_the_interpreter,
        ),
        (
            "speaker_rings_match_the_interpreter",
            speaker_rings_match_the_interpreter,
        ),
        (
            "random_designs_with_speakers_match_the_interpreter",
            random_designs_with_speakers_match_the_interpreter,
        ),
    ];
    #[cfg(feature = "counters")]
    v.push((
        "counters_are_the_same_with_the_jit",
        counters_are_the_same_with_the_jit,
    ));
    v
}

/// Every test of this file is in [`all`].
#[test]
fn all_lists_every_test() {
    crate::testkit::selftest::check_list(include_str!("tests.rs"), &all());
}
