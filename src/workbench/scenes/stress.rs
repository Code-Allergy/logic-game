//! Generated stress designs: the pathological shapes the catalog needs and
//! no gallery circuit has. Every design is deterministic and free-running
//! (a Weyl + xorshift generator in registers feeds it), so a scene that
//! runs `Sim::run` has real activity without driving inputs.
//!
//! | kind | args | shape |
//! |---|---|---|
//! | `chain` | `len`, `w` | `len` dependent add/xor stages of `w`-bit words, one deep combinational path |
//! | `bus` | `copies`, `w` | `copies` words, each split to bits, mixed with its neighbour bit, collected |
//! | `wide` | `words`, `w` | `words` independent `w`-bit accumulators (many parallel word ops) |
//! | `regs` | `n`, `w` | `n` registers of `w` bits on one enable |
//! | `fanout` | `n` | one toggling bit read by `n` 1-bit state elements |
//! | `rings` | `n`, `len` | `n` rings of `len` inverters (odd) broken by one delay each |
//! | `dag` | `nodes`, `w`, `seed` | testkit random word-level DAG (inputs, no state) |
//! | `gates` | `nodes`, `seed` | testkit random 1-bit gate DAG |
//! | `testkit` | `name`, ... | `cpu`, `counter`, `regfile` fixtures |

use logi_sim::netlist::{Design, NetId, NodeKind};
use logi_sim::testkit::{GenConfig, fixtures, generate};
use serde_json::{Map, Value};

use crate::workbench::scenes::spec::Source;

fn arg(args: &Map<String, Value>, key: &str, default: u64) -> u64 {
    args.get(key).and_then(Value::as_u64).unwrap_or(default)
}

type B<'a> = logi_sim::netlist::Builder<'a>;

/// `x << k` of a 64-bit word.
fn shl(b: &mut B, x: NetId, k: u8) -> NetId {
    let z = b.zero(k);
    let lo = b.split(x, 0, 64 - k);
    b.merge(&[z, lo])
}

/// `x >> k` of a 64-bit word.
fn shr(b: &mut B, x: NetId, k: u8) -> NetId {
    let hi = b.split(x, k, 64 - k);
    let z = b.zero(k);
    b.merge(&[hi, z])
}

/// A free-running 64-bit word: a Weyl step then an xorshift, one register.
fn source(b: &mut B, seed: u64) -> NetId {
    let en = b.one();
    let (reg, q) = b.state_placeholder(NodeKind::Register { w: 64 });
    let weyl = b.konst(64, 0x9E37_79B9_7F4A_7C15 ^ seed);
    let (s, _) = b.add(q, weyl, None);
    let t = shl(b, s, 13);
    let s = b.xor(s, t);
    let t = shr(b, s, 7);
    let s = b.xor(s, t);
    let t = shl(b, s, 17);
    let s = b.xor(s, t);
    b.connect(en, (reg, 0));
    b.connect(s, (reg, 1));
    q
}

/// The low `w` bits.
fn low(b: &mut B, x: NetId, w: u8) -> NetId {
    if w >= 64 { x } else { b.split(x, 0, w) }
}

pub fn design(source_spec: &Source) -> Result<Design, String> {
    let Source::Gen { kind, args } = source_spec else {
        return Err("not a generated source".into());
    };
    let n = |k: &str, d: u64| arg(args, k, d);
    match kind.as_str() {
        "chain" => Ok(chain(n("len", 2000) as usize, n("w", 32) as u8)),
        "bus" => Ok(bus(n("copies", 64) as usize, n("w", 64) as u8)),
        "wide" => Ok(wide(n("words", 512) as usize, n("w", 64) as u8)),
        "regs" => Ok(regs(n("n", 2000) as usize, n("w", 16) as u8)),
        "fanout" => Ok(fanout(n("n", 20_000) as usize)),
        "rings" => Ok(rings(n("n", 200) as usize, n("len", 9) as usize)),
        "dag" => Ok(generate(&GenConfig::dag(
            n("seed", 1),
            n("nodes", 10_000) as usize,
            n("w", 32) as u8,
        ))
        .design),
        "gates" => Ok(generate(&GenConfig::gates(
            n("seed", 1),
            n("nodes", 10_000) as usize,
            1,
        ))
        .design),
        "testkit" => match args.get("name").and_then(Value::as_str) {
            Some("cpu") => Ok(fixtures::cpu(&fixtures::LOOP_PROGRAM)),
            Some("counter") => Ok(fixtures::counter(n("w", 32) as u8)),
            Some("regfile") => Ok(fixtures::register_file(
                n("addr_bits", 5) as u8,
                n("w", 32) as u8,
            )),
            other => Err(format!(
                "testkit fixture {other:?}: cpu, counter or regfile"
            )),
        },
        other => Err(format!("unknown generator \"{other}\"")),
    }
}

/// A deep dependent chain: stage i is `x = (x + s_i) ^ (x >> 3)` with `s_i`
/// one of four live words, so nothing folds and the critical path is
/// `len` stages long.
pub fn chain(len: usize, w: u8) -> Design {
    let mut d = Design::new(format!("chain{len}x{w}"));
    let r = d.root;
    let mut b = d.builder(r);
    let words: Vec<NetId> = (0..4).map(|i| source(&mut b, i + 1)).collect();
    let words: Vec<NetId> = words.into_iter().map(|s| low(&mut b, s, w)).collect();
    let mut x = words[0];
    for i in 0..len {
        let (sum, _) = b.add(x, words[1 + i % 3], None);
        x = if i % 2 == 0 {
            b.xor(sum, words[(i + 1) % 4])
        } else {
            let m = b.inc(sum);
            b.xor(m, x)
        };
    }
    let en = b.one();
    let q = b.register(en, x);
    b.output("y", q);
    d
}

/// `copies` 64-bit words split into bits, each bit xor its neighbour, and
/// collected again: the bus expand / collect shapes of RTL code.
pub fn bus(copies: usize, w: u8) -> Design {
    let mut d = Design::new(format!("bus{copies}x{w}"));
    let r = d.root;
    let mut b = d.builder(r);
    let src = source(&mut b, 7);
    let en = b.one();
    let mut acc: Option<NetId> = None;
    for i in 0..copies {
        let k = b.konst(64, 0x0123_4567_89AB_CDEF_u64.rotate_left(i as u32));
        let x = b.xor(src, k);
        let x = low(&mut b, x, w);
        let bits = b.bus_expand(x);
        let mixed: Vec<NetId> = (0..bits.len())
            .map(|j| b.xor(bits[j], bits[(j + 1) % bits.len()]))
            .collect();
        let y = b.bus_collect(&mixed);
        let q = b.register(en, y);
        let q64 = b.zext(q, 64);
        acc = Some(match acc {
            None => q64,
            Some(a) => b.xor(a, q64),
        });
    }
    b.output("y", acc.expect("copies"));
    d
}

/// `words` independent accumulators: `acc += src ^ k_i`, one word op
/// each, many in parallel.
pub fn wide(words: usize, w: u8) -> Design {
    let mut d = Design::new(format!("wide{words}x{w}"));
    let r = d.root;
    let mut b = d.builder(r);
    let src = source(&mut b, 3);
    let src = low(&mut b, src, w);
    let en = b.one();
    let mut out: Option<NetId> = None;
    for i in 0..words {
        let (reg, q) = b.state_placeholder(NodeKind::Register { w });
        let k = b.konst(w, 0x5555_5555_5555_5555_u64.rotate_left(i as u32));
        let x = b.xor(src, k);
        let (sum, _) = b.add(q, x, None);
        b.connect(en, (reg, 0));
        b.connect(sum, (reg, 1));
        out = Some(match out {
            None => q,
            Some(a) => b.xor(a, q),
        });
    }
    b.output("y", out.expect("words"));
    d
}

/// `n` registers behind one enable (a counter bit: on every 8th tick),
/// each `r_i += src + i`: the enable guards a large cone.
pub fn regs(n: usize, w: u8) -> Design {
    let mut d = Design::new(format!("regs{n}x{w}"));
    let r = d.root;
    let mut b = d.builder(r);
    let src = source(&mut b, 5);
    let src = low(&mut b, src, w);
    let one = b.one();
    let zero = b.zero(1);
    let count = b.counter(8, one, zero);
    let lo3 = b.split(count, 0, 3);
    let enable = b.eq_const(lo3, 0);
    let mut out: Option<NetId> = None;
    for i in 0..n {
        let (reg, q) = b.state_placeholder(NodeKind::Register { w });
        let k = b.konst(w, i as u64 + 1);
        let (x, _) = b.add(src, k, None);
        let (sum, _) = b.add(q, x, None);
        b.connect(enable, (reg, 0));
        b.connect(sum, (reg, 1));
        out = Some(match out {
            None => q,
            Some(a) => b.xor(a, q),
        });
    }
    b.output("y", out.expect("n"));
    d
}

/// One bit toggling every tick read by `n` 1-bit registers (`q_i ^= src`),
/// and an xor-reduction of them.
pub fn fanout(n: usize) -> Design {
    let mut d = Design::new(format!("fanout{n}"));
    let r = d.root;
    let mut b = d.builder(r);
    let one = b.one();
    let (reg, q) = b.state_placeholder(NodeKind::Register { w: 1 });
    let nq = b.not(q);
    b.connect(one, (reg, 0));
    b.connect(nq, (reg, 1));
    let mut qs = Vec::with_capacity(n);
    for _ in 0..n {
        let (r_i, q_i) = b.state_placeholder(NodeKind::Register { w: 1 });
        let next = b.xor(q_i, q);
        b.connect(one, (r_i, 0));
        b.connect(next, (r_i, 1));
        qs.push(q_i);
    }
    let word = b.xor_n(&qs);
    b.output("y", word);
    d
}

/// `n` rings of `len` (odd) inverters with a delay in each, so they
/// compile and oscillate; their outputs are xor-ed into one.
pub fn rings(n: usize, len: usize) -> Design {
    assert!(len % 2 == 1, "rings: len must be odd");
    let mut d = Design::new(format!("rings{n}x{len}"));
    let r = d.root;
    let mut b = d.builder(r);
    let mut outs = Vec::with_capacity(n);
    for _ in 0..n {
        let first = b.node(NodeKind::Not { w: 1 }, &[]);
        let mut prev = b.out(first, 0);
        for i in 1..len {
            let id = b.node(NodeKind::Not { w: 1 }, &[Some(prev)]);
            prev = b.out(id, 0);
            if i == len / 2 {
                prev = b.delay(prev);
            }
        }
        b.connect(prev, (first, 0));
        outs.push(prev);
    }
    let y = b.xor_n(&outs);
    b.output("y", y);
    d
}
