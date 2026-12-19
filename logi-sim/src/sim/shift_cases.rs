//! Shift-op cases (issue #117) shared by the interpreter's tests
//! (`sim/tests.rs`) and the JIT's (`jit/tests.rs`, which also run on wasm
//! with the feature `selftest`).

use std::sync::Arc;

use super::{Sim, SimOptions};
use crate::compile::{Op, Options, Program, compile};
use crate::netlist::Design;

/// A program of one instruction `y = op(a, b)` over two 64-bit inputs: a
/// compiled `a & b` with its op, literal fields and immediate replaced.
/// For `Op::Shl`, `b` and `c` are the literal shifts (the `b` input is
/// unused); for `Op::ShlV`, `b` is the amount input.
pub(crate) fn shift_program(op: Op, b: u32, c: u32, imm: u64) -> Arc<Program> {
    static BASE: std::sync::OnceLock<Program> = std::sync::OnceLock::new();
    let p = BASE.get_or_init(|| and_program(64)).clone();
    with_op(p, op, b, c, imm)
}

/// [`shift_program`] over two `width`-bit inputs (a 32-bit or narrower
/// operand is a narrow slot in native code). For `Op::Shr`, `b` is the
/// literal shift.
pub(crate) fn shift_program_of(op: Op, b: u32, c: u32, imm: u64, width: u8) -> Arc<Program> {
    with_op(and_program(width), op, b, c, imm)
}

/// A compiled `a & b` over two `width`-bit inputs.
fn and_program(width: u8) -> Program {
    let mut d = Design::new("top");
    let r = d.root;
    let mut bb = d.builder(r);
    let x = bb.input("a", width);
    let y = bb.input("b", width);
    let z = bb.and(x, y);
    bb.output("y", z);
    compile(&d, &Options::default()).unwrap()
}

fn with_op(mut p: Program, op: Op, b: u32, c: u32, imm: u64) -> Arc<Program> {
    assert_eq!(p.instrs.len(), 1);
    assert_eq!(p.blocks.len(), 1);
    p.blocks[0].op = op;
    p.imms[0] = imm;
    if op == Op::Shl || op == Op::Shr {
        p.instrs[0].b = b;
    }
    if op == Op::Shl {
        p.instrs[0].c = c;
    }
    Arc::new(p)
}

/// `Op::Shl`: `((a >> c) << b) & imm`.
pub(crate) fn shl_model(a: u64, b: u32, c: u32, imm: u64) -> u64 {
    ((a >> c) << b) & imm
}

/// `Op::ShlV`: `(a << (b & 63)) & imm`, written without the mask: a shift
/// by `b mod 64`.
pub(crate) fn shlv_model(a: u64, b: u64, imm: u64) -> u64 {
    a.checked_shl((b % 64) as u32).unwrap_or(0) & imm
}

/// The runtimes a shift op runs under: streamed and plain blocks, and (in
/// the JIT tests) native code.
pub(crate) fn shift_sims(p: &Arc<Program>, jit: bool) -> Vec<Sim> {
    let mut out = vec![
        Sim::with_options(Arc::clone(p), SimOptions::default()),
        Sim::with_options(Arc::clone(p), SimOptions::baseline()),
    ];
    if jit {
        let s = Sim::with_options(
            Arc::clone(p),
            SimOptions {
                jit: true,
                ..SimOptions::default()
            },
        );
        assert!(s.jit_active(), "the JIT compiled the shift");
        out = vec![s];
    }
    out
}

/// Every runtime of `p` on inputs `(a, b)` gives `want`.
pub(crate) fn check_shift(sims: &mut [Sim], a: u64, b: u64, want: u64, what: &str) {
    for (k, s) in sims.iter_mut().enumerate() {
        s.set_input(0, a);
        s.set_input(1, b);
        s.tick();
        assert_eq!(s.output(0), want, "{what}: a {a:#x} b {b:#x} (runtime {k})");
    }
}

/// Literal shifts and masks for the shift tests: every small value, the
/// top of the range, and run masks at every offset.
pub(crate) fn shift_cases(rng: &mut crate::testkit::rng::Rng, all: bool) -> Vec<(u32, u32, u64)> {
    let shifts: Vec<u32> = if all {
        (0..64).collect()
    } else {
        vec![0, 1, 2, 3, 7, 8, 15, 31, 32, 33, 62, 63]
    };
    let mut out = Vec::new();
    for &b in &shifts {
        for &c in &shifts {
            let w = 1 + rng.below(64) as u8;
            for imm in [
                u64::MAX,
                crate::netlist::mask(w),
                crate::netlist::mask(w) & (u64::MAX << b),
                rng.next_u64(),
            ] {
                out.push((b, c, imm));
            }
        }
    }
    out
}

pub(crate) fn shl_semantics(jit: bool) {
    let mut rng = crate::testkit::rng::Rng::new(117);
    for (b, c, imm) in shift_cases(&mut rng, !jit) {
        let p = shift_program(Op::Shl, b, c, imm);
        let mut sims = shift_sims(&p, jit);
        let what = format!("Shl b {b} c {c} imm {imm:#x}");
        // Every 8-bit operand (small widths exhaustively), then random
        // 64-bit words.
        let small: Vec<u64> = if jit || (b < 9 && c < 9) {
            (0..256).collect()
        } else {
            vec![0, 1, 0x80, 0xff]
        };
        for a in small {
            check_shift(&mut sims, a, 0, shl_model(a, b, c, imm), &what);
        }
        for _ in 0..8 {
            let a = rng.next_u64();
            check_shift(&mut sims, a, rng.next_u64(), shl_model(a, b, c, imm), &what);
        }
    }
}

/// `Op::Shr`: `(a >> b) & imm`.
pub(crate) fn shr_model(a: u64, b: u32, imm: u64) -> u64 {
    (a >> b) & imm
}

/// `Shr` and `Shl` on 64-bit and 32-bit operands, with masks that end at,
/// below and past the bits a rotation would wrap around (native code
/// shifts by rotating when the mask clears those bits).
pub(crate) fn slice_semantics(jit: bool) {
    let mut rng = crate::testkit::rng::Rng::new(119);
    for width in [64u8, 32, 12] {
        let wmask = crate::netlist::mask(width);
        let mut cases: Vec<(u32, u32, u64)> = shift_cases(&mut rng, !jit)
            .into_iter()
            .filter(|&(b, c, _)| u32::from(width) > b.max(c))
            .collect();
        // Masks right below and right at the wrap boundary of a 32- and a
        // 64-bit rotation by `s`.
        for s in [1u32, 4, 8, 16, 31] {
            if s >= u32::from(width) {
                continue;
            }
            for top in [32 - s, 32 - s + 1, 64 - s, 64 - s + 1] {
                let m = crate::netlist::mask(top.min(64) as u8);
                cases.push((s, s, m));
                cases.push((s, 0, m));
                cases.push((0, s, m));
            }
        }
        for (b, c, imm) in cases {
            for op in [Op::Shr, Op::Shl] {
                let imm = imm & if op == Op::Shr { wmask } else { u64::MAX };
                let p = shift_program_of(op, b, c, imm, width);
                let mut sims = shift_sims(&p, jit);
                let what = format!("{op:?} width {width} b {b} c {c} imm {imm:#x}");
                let model = |a: u64| match op {
                    Op::Shr => shr_model(a, b, imm),
                    _ => shl_model(a, b, c, imm),
                };
                for a in [0, 1, wmask, wmask >> 1, wmask ^ 1] {
                    check_shift(&mut sims, a, 0, model(a), &what);
                }
                for _ in 0..8 {
                    let a = rng.next_u64() & wmask;
                    check_shift(&mut sims, a, rng.next_u64() & wmask, model(a), &what);
                }
            }
        }
    }
}

pub(crate) fn shlv_semantics(jit: bool) {
    let mut rng = crate::testkit::rng::Rng::new(118);
    for imm in [u64::MAX, 0xff, 0xffff, 0xff00, 1, rng.next_u64()] {
        let p = shift_program(Op::ShlV, 0, 0, imm);
        let mut sims = shift_sims(&p, jit);
        let what = format!("ShlV imm {imm:#x}");
        // Small operands and every amount up to past 128 (the amount is
        // taken modulo 64), exhaustively.
        for a in 0..64u64 {
            for b in 0..140u64 {
                check_shift(&mut sims, a, b, shlv_model(a, b, imm), &what);
            }
        }
        for _ in 0..2000 {
            let (a, b) = (rng.next_u64(), rng.next_u64());
            let b = if rng.coin() { b % 70 } else { b };
            check_shift(&mut sims, a, b, shlv_model(a, b, imm), &what);
        }
    }
}
