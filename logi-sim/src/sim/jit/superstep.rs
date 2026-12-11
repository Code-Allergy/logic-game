//! Supersteps (issue #117): the ticks of whole clock periods of a fused
//! `Sim::run` as one stream of native code.
//!
//! Between two ticks of one `Sim::run`, nothing observes the slots (see
//! `Sim::run`), so the commits and fused settles of `L` consecutive ticks
//! (`L` the clock-phase period, or a multiple of it) can run as one
//! straight line: commits of phase 0, the settle of phase 1, its commits,
//! ..., the settle of phase 0. They are concatenated into one item stream
//! (`stream`), cut into chunk functions (`build_chunk`) and called in
//! order by one entry, `fn(slots, mems, tick, mem_writes, skips)`
//! ([`SuperFn`]), which `Sim::run` calls once per superstep. The chunks
//! use a calling convention without callee-saved registers, so a call
//! costs no register saves; the entry keeps nothing live across them.
//!
//! Across the whole stream (not per body, as the plain settle chunks do):
//!
//! - **Forwarding.** Within a chunk every value stays in an SSA value,
//!   commits included: a register's state after its commit is the value
//!   of its next slot, read by the next settle without a store and a load.
//! - **Dead stores.** A slot write is stored only if a read of that value
//!   loads it from memory: a read in a later chunk, a read after the end
//!   of the guarded range that wrote it, or a read after the superstep
//!   (`live_end`: every state slot, and what the commits that run first
//!   after it read, those of its last settle; see `Sim::super_parts`). A
//!   state slot rewritten by the next tick's commit with no load in
//!   between is never stored; a value nothing reads at all is not even
//!   computed.
//! - **Early copies.** A settle followed by its own commits has each
//!   `Commit::Copy` placed inside it, after the last write of the copy's
//!   `next` and the last read of its state (`early_copies`), where `next`
//!   is usually still in a register.
//! - **Depth-first settles.** Each settle runs in depth-first order from
//!   the items nothing in it reads (`schedule`), not in its body's rank
//!   order, so that a value is mostly read while it is still in a
//!   register: fewer values cross a chunk and are stored and loaded back.
//!
//! # Guards
//!
//! A guarded range of a body is a branch, as in a plain settle chunk, and
//! one range of each tick is a separate region (the same guard in two
//! ticks never merges). A write inside a range may not happen, so it does
//! not end the previous value's life, and the previous value is stored (a
//! conservative rule that only matters when the same slot is written by
//! different phases). When a range ends, its writes leave the SSA cache,
//! so later reads load them (and they were stored).
//!
//! With the `counters` feature, a range that is skipped increments
//! `skips[g]` for its body's guard (`JitSuper::skip_base`), so that
//! `Sim::run` can count what did not run.
//!
//! This module holds what both backends share: the stream and the store
//! plan. The chunks are built by the backend (`clif/superstep.rs`,
//! `wasm/superstep.rs`).

use super::{BodyRef, Item};
use crate::compile::{Commit, Program};

// Deliberate bugs for the tests to catch (0: none): 1, the stores after
// the superstep are dropped; 2, a superstep starts at any phase
// (`Sim::run`); 3, values read by a later chunk are not stored; 4, a
// copy placed early ignores the reads of its state (`early_copies`); 6,
// it may go inside a guarded range (exact, but the range is split: see
// `early_copies_never_split_a_guarded_range`); 7, the depth-first order
// (`schedule`) ignores what a guarded range's conditions read, and takes
// a unit's operands last to first (see
// `scheduled_settles_keep_every_read_after_its_write`).
#[cfg(any(test, feature = "selftest"))]
thread_local! {
    pub(crate) static MUTATION: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

/// One part of a superstep, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// The commits of body `body` (an index into the bodies compiled).
    Commit { body: usize },
    /// The settle of body `body` at tick `tick + offset` (`tick` is the
    /// superstep function's argument).
    Settle { body: usize, offset: u64 },
}

/// A superstep to compile (see the module documentation).
pub struct SuperRef<'a> {
    pub parts: &'a [Part],
    /// Ticks the superstep advances.
    pub ticks: u64,
    /// Slots read after the superstep before anything writes them, all
    /// stored when it ends: every state slot, and what the commits that
    /// run first after it read (its last settle's; `Sim::super_parts`
    /// also adds any commit read of another body that its own settle does
    /// not write). Other slots may be left unstored.
    pub live_end: &'a [u32],
    /// Items (instructions, packed words, commits) per chunk function.
    pub chunk: usize,
}

/// A superstep: `(slots, mems, tick, mem_writes, skips)`.
pub type SuperFn = unsafe extern "C" fn(*mut u64, *const *mut u64, u64, *mut u64, *mut u64);

/// A compiled superstep: one entry that calls its chunks in order.
pub struct JitSuper {
    pub(crate) entry: SuperFn,
    pub info: SuperInfo,
}

/// What a superstep is made of.
#[derive(Debug, Clone, Default)]
pub struct SuperInfo {
    /// Ticks one call advances.
    pub ticks: u64,
    /// Chunk functions the entry calls.
    pub chunks: usize,
    /// Per body (as `Sim`'s run numbers): the index of its first guard in
    /// `skips` (feature `counters`).
    pub skip_base: Vec<usize>,
    /// Guards over every body (the length of `skips`).
    pub skip_len: usize,
    /// Items in the stream (instructions, packed words and commits), and
    /// items left out because nothing reads their value.
    pub items: usize,
    pub dead: usize,
    /// Slot writes in the stream, and those stored to memory.
    pub writes: usize,
    pub stores: usize,
    /// Bytes of native code (chunks and entry).
    pub code_bytes: usize,
}

/// One item of the stream.
#[derive(Clone, Copy)]
pub(super) enum SItem {
    Settle { body: u32, item: Item, offset: u64 },
    Commit { body: u32, k: u32 },
}

/// The stream, cut into chunks: per chunk, its items with their region
/// (0: none; `k + 1`: `regions[k]`, a `(body, guard)`).
pub(super) struct Stream {
    pub chunks: Vec<Vec<(SItem, u32)>>,
    pub regions: Vec<(u32, u32)>,
}

pub(super) fn stream(p: &Program, bodies: &[BodyRef<'_>], s: &SuperRef<'_>) -> Stream {
    let mut flat: Vec<(SItem, u32)> = Vec::new();
    let mut regions = Vec::new();
    for (pi, part) in s.parts.iter().enumerate() {
        match *part {
            Part::Commit { body } => {
                // After the settle of the same body in this stream, its
                // copies were placed in that settle (`early_copies`).
                let placed = early(s.parts, pi);
                for (k, c) in bodies[body].commits.iter().enumerate() {
                    if placed && matches!(c, Commit::Copy { .. }) {
                        continue;
                    }
                    flat.push((
                        SItem::Commit {
                            body: body as u32,
                            k: k as u32,
                        },
                        0,
                    ));
                }
            }
            Part::Settle { body, offset } => {
                let base = regions.len() as u32;
                let b = &bodies[body];
                regions.extend((0..b.guards.len()).map(|g| (body as u32, g as u32)));
                let items = settle_items(p, bodies, body, offset, base);
                if early(s.parts, pi + 1) {
                    early_copies(p, bodies, body, base, items, &mut flat);
                } else {
                    flat.extend(items);
                }
            }
        }
    }
    let chunks = flat.chunks(s.chunk.max(1)).map(<[_]>::to_vec).collect();
    Stream { chunks, regions }
}

/// The items of a settle of `body` at `offset` in the stream, in the
/// order they run (`schedule`, unless `tune` turns it off), with their
/// region (`base`: the stream's region number of the body's first guard).
pub(super) fn settle_items(
    p: &Program,
    bodies: &[BodyRef<'_>],
    body: usize,
    offset: u64,
    base: u32,
) -> Vec<(SItem, u32)> {
    let items: Vec<(SItem, u32)> = super::chunks(&bodies[body])
        .into_iter()
        .flatten()
        .map(|(item, seg)| {
            let seg = if seg == 0 { 0 } else { base + seg };
            let it = SItem::Settle {
                body: body as u32,
                item,
                offset,
            };
            (it, seg)
        })
        .collect();
    if super::tune::get().schedule {
        schedule(p, bodies, body, base, items)
    } else {
        items
    }
}

/// The settle `items` of `body` reordered so that a value is read soon
/// after it is computed: depth first from the items nothing in the settle
/// reads, each item after the items it reads (and before any that
/// rewrites what it reads). A body runs rank by rank, every item of a rank
/// before any of the next, which puts most readers far from their
/// operands: in native code such a value outlives the registers and its
/// chunk function, and is stored and loaded again. In depth-first order
/// most values are read while still in a register.
///
/// A guarded range moves as a whole, its items in their order, after
/// whatever its conditions read. Items in a settle are pure functions of
/// slots (memories are written only by commits), so any order that keeps
/// every slot's reads and writes in their order computes the same values.
/// (`base`: the stream's region number of the body's first guard.)
fn schedule(
    p: &Program,
    bodies: &[BodyRef<'_>],
    body: usize,
    base: u32,
    items: Vec<(SItem, u32)>,
) -> Vec<(SItem, u32)> {
    let b = &bodies[body];
    // Units: a guarded range (a run of one segment), or one item.
    let mut units: Vec<std::ops::Range<usize>> = Vec::new();
    for (k, &(_, seg)) in items.iter().enumerate() {
        match units.last_mut() {
            Some(u) if seg != 0 && items[u.start].1 == seg => u.end = k + 1,
            _ => units.push(k..k + 1),
        }
    }
    let mut seen = foldhash::HashSet::default();
    for u in &units {
        let seg = items[u.start].1;
        if seg != 0 && !seen.insert(seg) {
            // A range in two pieces: keep the order (never seen so far).
            return items;
        }
    }
    let n = units.len();
    // Per unit, the units it must follow.
    let mut deps: Vec<Vec<u32>> = vec![Vec::new(); n];
    let mut writer: foldhash::HashMap<u32, u32> = Default::default();
    let mut readers: foldhash::HashMap<u32, Vec<u32>> = Default::default();
    let (mut rs, mut ws) = (Vec::new(), Vec::new());
    for (u, range) in units.iter().enumerate() {
        let u = u as u32;
        rs.clear();
        ws.clear();
        let seg = items[range.start].1;
        #[cfg(any(test, feature = "selftest"))]
        let seg = if MUTATION.get() == 7 { 0 } else { seg };
        if seg != 0 {
            rs.extend(b.guards[(seg - base - 1) as usize].slots());
        }
        for &(item, _) in &items[range.clone()] {
            accesses(p, bodies, item, |s| rs.push(s), |s| ws.push(s));
        }
        let d = &mut deps[u as usize];
        for &s in &rs {
            if let Some(&w) = writer.get(&s)
                && w != u
            {
                d.push(w);
            }
            readers.entry(s).or_default().push(u);
        }
        for &s in &ws {
            if let Some(&w) = writer.get(&s)
                && w != u
            {
                d.push(w);
            }
            if let Some(r) = readers.get_mut(&s) {
                d.extend(r.iter().copied().filter(|&x| x != u));
                r.clear();
            }
            writer.insert(s, u);
        }
        d.sort_unstable();
        d.dedup();
        #[cfg(any(test, feature = "selftest"))]
        if MUTATION.get() == 7 {
            d.reverse();
        }
    }
    let mut read = vec![false; n];
    for d in &deps {
        for &x in d {
            read[x as usize] = true;
        }
    }
    // Post-order from the units nothing reads, in their order.
    let mut done = vec![false; n];
    let mut order: Vec<u32> = Vec::with_capacity(n);
    let mut stack: Vec<(u32, usize)> = Vec::new();
    for root in (0..n as u32).filter(|&u| !read[u as usize]) {
        if done[root as usize] {
            continue;
        }
        done[root as usize] = true;
        stack.push((root, 0));
        while let Some(&mut (u, ref mut i)) = stack.last_mut() {
            if let Some(&d) = deps[u as usize].get(*i) {
                *i += 1;
                if !done[d as usize] {
                    done[d as usize] = true;
                    stack.push((d, 0));
                }
            } else {
                order.push(u);
                stack.pop();
            }
        }
    }
    debug_assert_eq!(order.len(), n);
    order
        .into_iter()
        .flat_map(|u| items[units[u as usize].clone()].iter().copied())
        .collect()
}

/// Whether part `pi` commits the body the part before it settles: its
/// `Commit::Copy`s then go into that settle (`early_copies`).
fn early(parts: &[Part], pi: usize) -> bool {
    match (pi.checked_sub(1).map(|k| parts[k]), parts.get(pi)) {
        (Some(Part::Settle { body: a, .. }), Some(&Part::Commit { body: b })) => a == b,
        _ => false,
    }
}

/// Push the settle `items` of `body` onto `out`, with each of the body's
/// `Commit::Copy`s placed as early as it can go: after the last item
/// that writes its `next` slot and the last that reads its state (a
/// guarded range reads its conditions where it starts), and never inside
/// a guarded range. Within the settle nothing reads the state after that
/// point and nothing writes `next`, so the copy gives what the commit
/// after the settle would; and it then finds `next` in a register in the
/// same chunk more often than not, rather than stored and loaded back.
/// Commits read only slots no commit writes, so their order among
/// themselves does not matter.
fn early_copies(
    p: &Program,
    bodies: &[BodyRef<'_>],
    body: usize,
    base: u32,
    items: Vec<(SItem, u32)>,
    out: &mut Vec<(SItem, u32)>,
) {
    let b = &bodies[body];
    // Per slot: one past the last item that reads (`.0`) or writes (`.1`) it.
    let mut last: foldhash::HashMap<u32, (usize, usize)> = Default::default();
    let (mut rs, mut ws) = (Vec::new(), Vec::new());
    for (k, &(item, _)) in items.iter().enumerate() {
        rs.clear();
        ws.clear();
        accesses(p, bodies, item, |s| rs.push(s), |s| ws.push(s));
        for &s in &rs {
            last.entry(s).or_default().0 = k + 1;
        }
        for &s in &ws {
            last.entry(s).or_default().1 = k + 1;
        }
    }
    // Guard conditions: read where their range starts (segment
    // `base + g + 1` is `b.guards[g]`).
    // (A guard's conditions are the selects of the muxes that read its
    // range, which come after it, so this never moves a copy further
    // than those reads do; it is kept so as not to depend on that.)
    let mut regions_seen = foldhash::HashSet::default();
    for (k, &(_, seg)) in items.iter().enumerate() {
        if seg != 0 && regions_seen.insert(seg) {
            let g = (seg - base - 1) as usize;
            for s in b.guards[g].slots() {
                let e = last.entry(s).or_default();
                e.0 = e.0.max(k + 1);
            }
        }
    }
    // The positions where a commit can go: between two items not in one
    // guarded range.
    #[cfg(any(test, feature = "selftest"))]
    let anywhere = MUTATION.get() == 6;
    #[cfg(not(any(test, feature = "selftest")))]
    let anywhere = false;
    let ok = |at: usize| {
        anywhere
            || at == 0
            || at == items.len()
            || items[at - 1].1 == 0
            || items[at - 1].1 != items[at].1
    };
    let mut at: Vec<(usize, u32)> = Vec::new();
    for (k, c) in b.commits.iter().enumerate() {
        if let Commit::Copy { state, next } = *c {
            let r = last.get(&state).map_or(0, |e| e.0);
            #[cfg(any(test, feature = "selftest"))]
            let r = if MUTATION.get() == 4 { 0 } else { r };
            let w = last.get(&next).map_or(0, |e| e.1);
            let mut pos = r.max(w);
            while !ok(pos) {
                pos += 1;
            }
            at.push((pos, k as u32));
        }
    }
    at.sort_by_key(|&(pos, _)| pos);
    let mut j = 0;
    for (k, x) in items.into_iter().enumerate() {
        while j < at.len() && at[j].0 == k {
            out.push((
                SItem::Commit {
                    body: body as u32,
                    k: at[j].1,
                },
                0,
            ));
            j += 1;
        }
        out.push(x);
    }
    for &(_, k) in &at[j..] {
        out.push((
            SItem::Commit {
                body: body as u32,
                k,
            },
            0,
        ));
    }
}

/// Call `r` with every slot `item` reads and `w` with every slot it writes
/// (instructions: one, packed words: their word and scatters, copies: the
/// state).
pub(super) fn accesses(
    p: &Program,
    bodies: &[BodyRef<'_>],
    item: SItem,
    mut r: impl FnMut(u32),
    mut w: impl FnMut(u32),
) {
    match item {
        SItem::Settle { body, item, .. } => {
            let b = &bodies[body as usize];
            item.reads(p, b, &mut r);
            match item {
                Item::Instr { k, .. } => w(b.instrs[k as usize].dst),
                Item::Pack { k, .. } => {
                    let pk = &p.packs[k as usize];
                    w(pk.dst);
                    let s0 = pk.scatter_start as usize;
                    for x in &p.scatters[s0..s0 + pk.scatter_len as usize] {
                        w(x.slot);
                    }
                }
            }
        }
        SItem::Commit { body, k } => {
            let c = bodies[body as usize].commits[k as usize];
            match c {
                Commit::Copy { state, next } => {
                    r(next);
                    w(state);
                }
                _ => c.reads().into_iter().for_each(r),
            }
        }
    }
}

const NONE: u32 = u32::MAX;

/// Which writes of the stream are stored, in stream order (one entry per
/// written slot, as `accesses` lists them), and which are read at all.
pub(super) struct Plan {
    pub store: Vec<bool>,
    pub used: Vec<bool>,
}

/// Decide the stores (see the module documentation). Walks the stream in
/// the order the code generator does, tracking per slot its last write:
/// `(write, chunk, region instance)`.
pub(super) fn plan(p: &Program, bodies: &[BodyRef<'_>], st: &Stream, live_end: &[u32]) -> Plan {
    let n = p.slot_count as usize;
    // Per slot: its last write `(write, chunk, region instance)`.
    let mut last = vec![(NONE, NONE, NONE); n];
    let mut store = Vec::new();
    let mut used = Vec::new();
    let mut instance = 0u32;
    struct At {
        chunk: u32,
        region: u32,
    }
    let read =
        |last: &[(u32, u32, u32)], store: &mut Vec<bool>, used: &mut Vec<bool>, s: u32, at: &At| {
            let (w, c, r) = last[s as usize];
            if w != NONE {
                used[w as usize] = true;
                let other_chunk = c != at.chunk;
                #[cfg(any(test, feature = "selftest"))]
                let other_chunk = other_chunk && MUTATION.get() != 3;
                if other_chunk || (r != 0 && r != at.region) {
                    store[w as usize] = true;
                }
            }
        };
    for (ci, ch) in st.chunks.iter().enumerate() {
        let mut cur = 0u32;
        let mut at = At {
            chunk: ci as u32,
            region: 0,
        };
        for &(item, seg) in ch {
            if seg != cur {
                at.region = 0;
                if seg > 0 {
                    instance += 1;
                    let (body, g) = st.regions[seg as usize - 1];
                    for s in bodies[body as usize].guards[g as usize].slots() {
                        read(&last, &mut store, &mut used, s, &at);
                    }
                    at.region = instance;
                }
                cur = seg;
            }
            let mut writes = smallvec::SmallVec::<[u32; 4]>::new();
            accesses(
                p,
                bodies,
                item,
                |s| read(&last, &mut store, &mut used, s, &at),
                |s| writes.push(s),
            );
            for s in writes {
                let prev = last[s as usize].0;
                if at.region != 0 && prev != NONE {
                    // The write may not happen: the previous value lives on.
                    store[prev as usize] = true;
                    used[prev as usize] = true;
                }
                last[s as usize] = (store.len() as u32, at.chunk, at.region);
                store.push(false);
                used.push(false);
            }
        }
    }
    #[cfg(any(test, feature = "selftest"))]
    let live_end = if MUTATION.get() == 1 { &[] } else { live_end };
    for &s in live_end {
        let w = last[s as usize].0;
        if w != NONE {
            store[w as usize] = true;
            used[w as usize] = true;
        }
    }
    Plan { store, used }
}

/// Profiling aid (`LOGI_JIT_RUN_STATS`, see `tune.rs`): prints to stderr
/// how the live instructions of a superstep's stream group into runs of
/// one op of one block (instructions that never read each other), by op,
/// width, guarded or not and run length; where the operands of runs of 2
/// or more come from (memory or a register, contiguous slots or not); and
/// an upper bound of what a slot layout could make vector operations of:
/// runs whose literal fields agree and whose every operand vector is a
/// splat, contiguous, aligned with one earlier run's results, or read
/// only from slots no settle writes; and per bit slice (`Shr`), whether
/// it is stored and which ops read it. Measured to decide whether SIMD
/// code generation would pay (it would not, on the NES and Game Boy:
/// docs/performance.md).
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn run_stats(p: &Program, bodies: &[BodyRef<'_>], st: &Stream, pl: &Plan, ticks: u64) {
    use crate::compile::Op;
    use std::collections::BTreeMap;
    let bits = super::bits::SlotBits::of(p);
    let wclass = |s: u32| -> u32 {
        let w = 64 - bits.bits(s).leading_zeros();
        match w {
            0..=1 => 1,
            2..=8 => 8,
            9..=16 => 16,
            17..=32 => 32,
            _ => 64,
        }
    };
    // block index of instruction k, per body
    let block_of: Vec<Vec<u32>> = bodies
        .iter()
        .map(|b| {
            let mut v = vec![u32::MAX; b.instrs.len()];
            for (bi, bl) in b.blocks.iter().enumerate() {
                if !bl.packed {
                    for k in bl.start..bl.start + bl.len {
                        v[k as usize] = bi as u32;
                    }
                }
            }
            v
        })
        .collect();
    // One live instruction of the stream.
    #[derive(Clone)]
    struct L {
        op: Op,
        w: u32,
        guarded: bool,
        key: (u32, u32, u32, u32), // chunk, seg, body, block
        dst: u32,
        ops: [u32; 3],
        // operand loaded from memory (not written earlier in this chunk)
        mem: [bool; 3],
        stored: bool,
        // literal fields (slot fields as u32::MAX) and imm
        lits: [u32; 3],
        imm: u64,
    }
    let mut lives: Vec<L> = Vec::new();
    let (mut n_items, mut n_dead, mut n_commit, mut n_pack) = (0usize, 0usize, 0usize, 0usize);
    let mut wi = 0usize;
    for (ci, ch) in st.chunks.iter().enumerate() {
        let mut written: foldhash::HashSet<u32> = Default::default();
        let mut cur = 0;
        for &(item, seg) in ch {
            if seg != cur {
                // leaving a region drops its writes from the cache
                written.clear();
                cur = seg;
            }
            let mut ws = smallvec::SmallVec::<[u32; 4]>::new();
            accesses(p, bodies, item, |_| {}, |s| ws.push(s));
            let w0 = wi;
            wi += ws.len();
            match item {
                SItem::Commit { .. } => {
                    n_commit += 1;
                    for s in ws {
                        written.insert(s);
                    }
                }
                SItem::Settle { body, item, .. } => {
                    n_items += 1;
                    match item {
                        Item::Pack { .. } => n_pack += 1,
                        Item::Instr { op, k } => {
                            if !pl.used[w0] {
                                n_dead += 1;
                                continue;
                            }
                            let b = &bodies[body as usize];
                            let i = b.instrs[k as usize];
                            let (sa, sb, sc) = op.slot_operands();
                            let o = [
                                if sa { i.a } else { u32::MAX },
                                if sb { i.b } else { u32::MAX },
                                if sc { i.c } else { u32::MAX },
                            ];
                            let mem = o.map(|s| s != u32::MAX && !written.contains(&s));
                            lives.push(L {
                                op,
                                w: wclass(i.dst),
                                guarded: seg != 0,
                                key: (ci as u32, seg, body, block_of[body as usize][k as usize]),
                                dst: i.dst,
                                ops: o,
                                mem,
                                stored: pl.store[w0],
                                lits: [
                                    if sa { u32::MAX } else { i.a },
                                    if sb { u32::MAX } else { i.b },
                                    if sc { u32::MAX } else { i.c },
                                ],
                                imm: b.imms.get(k as usize).copied().unwrap_or(0),
                            });
                            written.insert(i.dst);
                        }
                    }
                }
            }
        }
    }
    // runs: maximal consecutive lives with the same key
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut s = 0;
    for k in 1..=lives.len() {
        if k == lives.len() || lives[k].key != lives[s].key {
            runs.push((s, k));
            s = k;
        }
    }
    // Layout upper bound: per run >= 2, whether each operand vector is a
    // splat, already contiguous, aligned lane for lane with one earlier
    // run's results, or read only from slots no settle writes (state,
    // inputs, constants: free to lay out); and literal fields equal.
    {
        let mut producer: foldhash::HashMap<u32, (usize, usize)> = Default::default();
        let written_any: foldhash::HashSet<u32> = lives.iter().map(|l| l.dst).collect();
        let mut cls: BTreeMap<&str, usize> = BTreeMap::new();
        let mut vec_ok = [0usize; 2];
        let mut vec_ok_ops: BTreeMap<String, usize> = BTreeMap::new();
        for (ri, &(a, b)) in runs.iter().enumerate() {
            let len = b - a;
            if len >= 2 {
                let mut ok = lives[a..b]
                    .iter()
                    .all(|l| l.lits == lives[a].lits && l.imm == lives[a].imm);
                if !ok {
                    *cls.entry("literal fields differ").or_default() += len;
                }
                for x in 0..3 {
                    if lives[a].ops[x] == u32::MAX {
                        continue;
                    }
                    let v: Vec<u32> = lives[a..b].iter().map(|l| l.ops[x]).collect();
                    let c = if v.iter().all(|&s| s == v[0]) {
                        "splat"
                    } else if v.windows(2).all(|w| w[1] == w[0] + 1) {
                        "contig"
                    } else if v.iter().all(|s| !written_any.contains(s)) {
                        "free (not written by the settle)"
                    } else {
                        let pr: Vec<Option<(usize, usize)>> =
                            v.iter().map(|s| producer.get(s).copied()).collect();
                        if pr.iter().all(|q| q.is_some())
                            && pr.iter().all(|q| q.unwrap().0 == pr[0].unwrap().0)
                            && pr
                                .windows(2)
                                .all(|w| w[1].unwrap().1 == w[0].unwrap().1 + 1)
                        {
                            "aligned with one producer run"
                        } else {
                            ok = false;
                            "scattered"
                        }
                    };
                    *cls.entry(c).or_default() += len;
                }
                let g = usize::from(lives[a].guarded);
                if ok {
                    vec_ok[g] += len;
                    *vec_ok_ops
                        .entry(format!(
                            "{:?}{}",
                            lives[a].op,
                            if g == 1 { " (g)" } else { "" }
                        ))
                        .or_default() += len;
                }
            }
            for (j, l) in lives[a..b].iter().enumerate() {
                producer.insert(l.dst, (ri, j));
            }
        }
        eprintln!("  layout bound, operand vectors of runs >=2 (lanes): {cls:?}");
        eprintln!(
            "  runs >=2 with every operand vectorizable by layout: {} unguarded, {} guarded instrs (literal fields and masks equal); {vec_ok_ops:?}",
            vec_ok[0], vec_ok[1]
        );
    }
    // Commits: whether a Copy's `next` is in a register (written earlier
    // in the same chunk and region-free) or loaded, and whether its state
    // write is stored.
    {
        let mut wi = 0usize;
        let (mut copies, mut fwd, mut loaded, mut st_stored) = (0, 0, 0, 0);
        let mut first_chunk = 0;
        for (ci, ch) in st.chunks.iter().enumerate() {
            let mut written: foldhash::HashSet<u32> = Default::default();
            let mut cur = 0;
            for &(item, seg) in ch {
                if seg != cur {
                    written.clear();
                    cur = seg;
                }
                let mut ws = smallvec::SmallVec::<[u32; 4]>::new();
                accesses(p, bodies, item, |_| {}, |s| ws.push(s));
                if let SItem::Commit { body, k } = item
                    && let Commit::Copy { next, .. } = bodies[body as usize].commits[k as usize]
                {
                    copies += 1;
                    if written.contains(&next) {
                        fwd += 1;
                    } else {
                        loaded += 1;
                        first_chunk += usize::from(ci == 0);
                    }
                    st_stored += usize::from(pl.store[wi]);
                }
                if let SItem::Settle {
                    item: Item::Instr { .. },
                    ..
                } = item
                    && !pl.used[wi]
                {
                    wi += ws.len();
                    continue;
                }
                wi += ws.len();
                for s in ws {
                    written.insert(s);
                }
            }
        }
        eprintln!(
            "  commit copies: {copies}: next in a register {fwd}, loaded {loaded} ({first_chunk} in the first chunk); state stored {st_stored}"
        );
    }
    // Bit slices (`Shr`): who reads them, and whether they are stored.
    {
        let mut last: foldhash::HashMap<u32, usize> = Default::default();
        // per live instr: (op, operand position) of each in-stream reader
        let mut readers: Vec<Vec<(Op, usize, bool)>> = vec![Vec::new(); lives.len()];
        for (k, l) in lives.iter().enumerate() {
            for x in 0..3 {
                if l.ops[x] != u32::MAX
                    && let Some(&w) = last.get(&l.ops[x])
                {
                    readers[w].push((l.op, x, l.key.0 == lives[w].key.0));
                }
            }
            last.insert(l.dst, k);
        }
        for guarded in [false, true] {
            let mut by: BTreeMap<String, usize> = BTreeMap::new();
            let (mut n, mut stored, mut one_reader, mut fold_all, mut w1) = (0, 0, 0, 0, 0);
            let mut srcs: foldhash::HashMap<(u32, u32), usize> = Default::default();
            for (k, l) in lives.iter().enumerate() {
                if l.op != Op::Shr || l.guarded != guarded {
                    continue;
                }
                n += 1;
                *srcs.entry((l.key.0, l.ops[0])).or_default() += 1;
                let is1 = l.imm == 1;
                w1 += usize::from(is1);
                stored += usize::from(l.stored);
                one_reader += usize::from(readers[k].len() == 1);
                // every reader uses it as a condition (Mux/Switch select) or
                // a 1-bit logic operand
                if is1
                    && !l.stored
                    && !readers[k].is_empty()
                    && readers[k]
                        .iter()
                        .all(|&(op, x, same)| same && matches!((op, x), (Op::Mux | Op::Switch, 0)))
                {
                    fold_all += 1;
                }
                for &(op, x, _) in &readers[k] {
                    *by.entry(format!("{op:?}.{}", ["a", "b", "c"][x]))
                        .or_default() += 1;
                }
                if readers[k].is_empty() {
                    *by.entry("(no reader in the stream)".into()).or_default() += 1;
                }
            }
            let mut v: Vec<_> = by.into_iter().collect();
            v.sort_by_key(|(_, c)| std::cmp::Reverse(*c));
            let words = srcs.len();
            eprintln!(
                "  Shr {}: {n} ({w1} one bit), {stored} stored, {one_reader} with one reader, {fold_all} 1-bit unstored read only as a select in the same chunk; {words} (chunk, source) pairs; readers {v:?}",
                if guarded { "guarded" } else { "unguarded" }
            );
        }
    }
    eprintln!(
        "SIMD stats: superstep of {ticks} ticks, {} chunks: {n_items} settle items ({n_pack} packed, {n_dead} dead), {n_commit} commits, {} live instrs ({} unguarded)",
        st.chunks.len(),
        lives.len(),
        lives.iter().filter(|l| !l.guarded).count()
    );
    for guarded in [false, true] {
        // (op, w) -> [all, >=2, >=4, >=8]
        let mut by: BTreeMap<(String, u32), [usize; 4]> = BTreeMap::new();
        let mut tot = [0usize; 4];
        // run-level operand facts over runs >= 2 (instr counts)
        let (mut in2, mut opmem, mut opreg, mut contig_op, mut contig_dst, mut stored, mut ops_n) =
            (0usize, 0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
        let mut hist: BTreeMap<usize, usize> = BTreeMap::new();
        for &(a, b) in &runs {
            if lives[a].guarded != guarded {
                continue;
            }
            let len = b - a;
            *hist.entry(len.min(64)).or_default() += len;
            // split by width within the run
            for l in &lives[a..b] {
                let e = by.entry((format!("{:?}", l.op), l.w)).or_default();
                e[0] += 1;
                tot[0] += 1;
                for (j, m) in [2, 4, 8].into_iter().enumerate() {
                    if len >= m {
                        e[j + 1] += 1;
                        tot[j + 1] += 1;
                    }
                }
            }
            if len >= 2 {
                in2 += len;
                for (j, l) in lives[a..b].iter().enumerate() {
                    stored += usize::from(l.stored);
                    if j > 0 && l.dst == lives[a + j - 1].dst + 1 {
                        contig_dst += 1;
                    }
                    for x in 0..3 {
                        if l.ops[x] == u32::MAX {
                            continue;
                        }
                        ops_n += 1;
                        if l.mem[x] {
                            opmem += 1;
                        } else {
                            opreg += 1;
                        }
                        if j > 0 && l.ops[x] == lives[a + j - 1].ops[x].wrapping_add(1) {
                            contig_op += 1;
                        }
                    }
                }
            }
        }
        eprintln!(
            "  {}: {} instrs; in runs >=2 {}, >=4 {}, >=8 {}",
            if guarded { "guarded" } else { "unguarded" },
            tot[0],
            tot[1],
            tot[2],
            tot[3]
        );
        eprintln!(
            "    runs>=2: operands {ops_n} ({opmem} from memory, {opreg} in registers), {contig_op} operand lanes contiguous with the previous lane; dsts {in2}: {contig_dst} contiguous, {stored} stored"
        );
        eprintln!("    instrs by run length: {hist:?}");
        let mut v: Vec<_> = by.into_iter().collect();
        v.sort_by_key(|(_, c)| std::cmp::Reverse(c[0]));
        for ((op, w), c) in v.into_iter().take(30) {
            eprintln!(
                "    {op:>9} w<={w:<2}: {:5} | >=2 {:5} >=4 {:5} >=8 {:5}",
                c[0], c[1], c[2], c[3]
            );
        }
    }
}
