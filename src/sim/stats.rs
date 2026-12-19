//! Facts about a circuit: how big it is, how much state it holds, how deep
//! its logic is and how large the compiled program is (issue #107).
//!
//! [`analyze`] is a pure function of a [`WorkspaceDocument`], so the stats
//! panel (`editor::stats`), tests and the MCP server can all use it. The
//! panel runs it on a task pool thread after each edit, never per frame.
//!
//! - **Counts**: the root circuit's parts by kind ([`Stats::top`]), and the
//!   primitives after flattening every chip ([`Stats::flat`]), found
//!   without flattening: each definition's local counts times how many
//!   times it is instanced.
//! - **State**: register, latch and delay bits, RAM, ROM and screen bits.
//! - **Depth**: the longest combinational path in gate levels, with its
//!   gates named ([`Depth`]). A logic gate, adder, comparator, mux, switch,
//!   reduction, ROM or RAM read is one level; wiring (constants, splits,
//!   merges, extends, ports) is free; a path starts at a state element, a
//!   clock, a constant or a root input and ends where it enters a state
//!   element, screen or output. This is the drawn circuit's depth. The
//!   compiler's own ranks (after it merged gates into words) are in
//!   [`ProgramSize::ranks`].
//! - **Program**: the compiled program's size, from the compiler.

use std::collections::HashMap;

use bevy::platform::time::Instant;
use logi_sim::compile::Options;
use logi_sim::netlist::{CombDeps, DefId, Design, NetId, NodeId, NodeKind};

use super::netlist::{DesignMap, design_map_of};
use super::{GateKind, WorkspaceDocument};
use crate::mcp::compiled::{self, Size};

/// Everything the panel shows about one workspace.
#[derive(Debug, Clone, PartialEq)]
pub struct Stats {
    /// Parts of the root circuit by kind (a chip counts under its name),
    /// most first.
    pub top: Vec<(String, u64)>,
    pub top_parts: u64,
    pub top_wires: u64,
    /// Primitives after flattening every chip, by kind, most first. Ports
    /// are not counted.
    pub flat: Vec<(String, u64)>,
    pub flat_total: u64,
    /// The flattened design as 1-bit, 2-input gates (see [`gate_equivalents`]).
    /// Memories and state are listed in [`Stats::state`], not here.
    pub gate_equivalents: u64,
    /// Chips instanced anywhere, flattened (an instance in an instance
    /// counts each time).
    pub flat_chips: u64,
    /// Chip nesting: 0 for a circuit with no chips.
    pub nesting: u32,
    /// Each chip definition: how many times it is instanced in all, and
    /// the primitives in one instance. Most instances first.
    pub chips: Vec<ChipRow>,
    pub state: StateBits,
    /// `None` when the design could not be built.
    pub depth: Option<Depth>,
    /// `Err` is the build error (the first line).
    pub program: ProgramResult,
}

type ProgramResult = Result<ProgramSize, String>;

impl Default for Stats {
    fn default() -> Self {
        Stats {
            top: Vec::new(),
            top_parts: 0,
            top_wires: 0,
            flat: Vec::new(),
            flat_total: 0,
            gate_equivalents: 0,
            flat_chips: 0,
            nesting: 0,
            chips: Vec::new(),
            state: StateBits::default(),
            depth: None,
            program: Err("not analysed".to_string()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChipRow {
    pub name: String,
    pub instances: u64,
    pub primitives: u64,
}

/// Bits of state, by sort.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StateBits {
    /// Registers, latches and delays.
    pub flops: u64,
    pub ram: u64,
    pub rom: u64,
    pub screen: u64,
}

impl StateBits {
    /// The bits the engine carries between ticks (everything but ROM).
    pub fn total(&self) -> u64 {
        self.flops
            .saturating_add(self.ram)
            .saturating_add(self.screen)
    }
}

/// The longest combinational path.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Depth {
    /// Gate levels on the path.
    pub levels: u32,
    /// The gates on it, from its start to its end, wiring left out.
    pub path: Vec<PathStep>,
}

/// One gate on the critical path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathStep {
    /// The chips it is inside, outermost first, by definition name.
    pub inside: Vec<String>,
    /// The gate's name if it has one, else its kind.
    pub name: String,
    pub kind: String,
    /// Levels from the start of the path up to and including this gate.
    pub level: u32,
    /// The gate in the design (its definition and node), to find it again.
    pub at: (DefId, NodeId),
}

impl PathStep {
    /// `adder8/fa/XOR`, or `XOR` at the top.
    pub fn text(&self) -> String {
        let mut text = self.inside.join("/");
        if !text.is_empty() {
            text.push('/');
        }
        if self.name == self.kind {
            text.push_str(&self.kind);
        } else {
            text.push_str(&format!("{} ({})", self.name, self.kind));
        }
        text
    }
}

/// The compiled program, as the compiler made it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProgramSize {
    /// Instructions, packed lanes counted each.
    pub instructions: usize,
    pub slots: u32,
    pub memories: usize,
    /// State words committed each tick.
    pub state_words: usize,
    /// The settle's ranks: the compiler's critical path.
    pub ranks: u32,
    /// Instructions by operation, most first.
    pub by_op: Vec<(String, usize)>,
    /// How long the compile took, microseconds.
    pub compile_us: u64,
}

/// The stats of `ws`, its root as the open circuit.
pub fn analyze(ws: &WorkspaceDocument) -> Stats {
    let mut stats = Stats::default();
    top_counts(ws, &mut stats);
    let (design, map) = match design_map_of(ws) {
        Ok(built) => built,
        Err(e) => {
            stats.program = Err(e);
            return stats;
        }
    };
    flat_counts(&design, &mut stats);
    stats.depth = Some(depth_of(&design, &gate_names(ws, &map)));
    stats.program = program_of(ws, &design, &map);
    stats
}

fn top_counts(ws: &WorkspaceDocument, stats: &mut Stats) {
    let mut kinds: HashMap<String, u64> = HashMap::new();
    for n in &ws.root.nodes {
        let name = match &n.kind {
            GateKind::SubCircuit { definition } => ws
                .definitions
                .get(definition)
                .map_or_else(|| "chip".to_string(), |d| format!("chip {}", d.name)),
            k => k.display_name().to_string(),
        };
        *kinds.entry(name).or_default() += 1;
    }
    stats.top_parts = ws.root.nodes.len() as u64;
    stats.top_wires = ws.root.wires.len() as u64;
    stats.top = ranked(kinds);
}

fn ranked<K: Ord + std::hash::Hash>(counts: HashMap<K, u64>) -> Vec<(K, u64)> {
    let mut rows: Vec<_> = counts.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    rows
}

/// The variant name of a node kind (`Register`, not `Register { w: 8 }`).
pub fn kind_name(kind: &NodeKind) -> String {
    let text = format!("{kind:?}");
    text.split([' ', '{', '('])
        .next()
        .unwrap_or_default()
        .to_string()
}

/// Bits of a memory of `2^addr_bits` words of `w` bits.
fn bits(addr_bits: u8, w: u8) -> u64 {
    1u64.checked_shl(u32::from(addr_bits))
        .unwrap_or(u64::MAX)
        .saturating_mul(u64::from(w))
}

/// Counts of the flattened design: each definition's local counts times
/// the number of times it is instanced.
fn flat_counts(design: &Design, stats: &mut Stats) {
    let order = design.defs_bottom_up();
    // Instances of each definition in the whole design, parents first.
    let mut times: HashMap<DefId, u64> = HashMap::new();
    times.insert(design.root, 1);
    let mut nesting: HashMap<DefId, u32> = HashMap::new();
    for &d in &order {
        let deepest = design.defs[d]
            .nodes
            .values()
            .filter_map(|n| match n.kind {
                NodeKind::Instance(c) => nesting.get(&c).map(|n| n + 1),
                _ => None,
            })
            .max()
            .unwrap_or(0);
        nesting.insert(d, deepest);
    }
    for &d in order.iter().rev() {
        let here = times.get(&d).copied().unwrap_or(0);
        for node in design.defs[d].nodes.values() {
            if let NodeKind::Instance(c) = node.kind {
                *times.entry(c).or_default() += here;
            }
        }
    }
    stats.nesting = nesting.get(&design.root).copied().unwrap_or(0);
    let mut flat: HashMap<String, u64> = HashMap::new();
    for &d in &order {
        let n = times.get(&d).copied().unwrap_or(0);
        for node in design.defs[d].nodes.values() {
            match &node.kind {
                NodeKind::Input { .. } | NodeKind::Output { .. } => {}
                NodeKind::Instance(_) => stats.flat_chips += n,
                kind => {
                    *flat.entry(kind_name(kind)).or_default() += n;
                    stats.gate_equivalents = stats
                        .gate_equivalents
                        .saturating_add(gate_equivalents(kind).saturating_mul(n));
                    add_state(&mut stats.state, kind, n);
                }
            }
        }
        if d != design.root {
            stats.chips.push(ChipRow {
                name: design.defs[d].name.clone(),
                instances: n,
                primitives: design.flat_primitives(d),
            });
        }
    }
    stats.chips.sort_by(|a, b| {
        b.instances
            .cmp(&a.instances)
            .then_with(|| a.name.cmp(&b.name))
    });
    stats.flat_total = flat.values().sum();
    stats.flat = ranked(flat);
}

/// What `kind` costs in 1-bit, 2-input gates ("if you built it from
/// gates"): a bitwise gate is `w`; a mux is 3 per bit (two ANDs and an OR);
/// an adder is 5 per bit (a full adder); a comparison and a reduction chain
/// one gate per extra bit. Wiring (constants, splits, merges, extends,
/// ports, chips) is free, and state, memories and screens are counted as
/// state, not gates.
pub fn gate_equivalents(kind: &NodeKind) -> u64 {
    let w = |w: &u8| u64::from(*w);
    match kind {
        NodeKind::Not { w: x }
        | NodeKind::And { w: x }
        | NodeKind::Or { w: x }
        | NodeKind::Xor { w: x }
        | NodeKind::Nand { w: x }
        | NodeKind::Nor { w: x }
        | NodeKind::Xnor { w: x }
        | NodeKind::Switch { w: x } => w(x),
        NodeKind::Mux { w: x } => 3 * w(x),
        NodeKind::Add { w: x } => 5 * w(x),
        NodeKind::Eq { w: x } => (2 * w(x)).saturating_sub(1),
        NodeKind::LtU { w: x } => 3 * w(x),
        NodeKind::ReduceOr { w: x }
        | NodeKind::ReduceAnd { w: x }
        | NodeKind::ReduceXor { w: x } => w(x).saturating_sub(1),
        _ => 0,
    }
}

fn add_state(state: &mut StateBits, kind: &NodeKind, n: u64) {
    let (field, per): (&mut u64, u64) = match kind {
        NodeKind::Delay { w } | NodeKind::Register { w } | NodeKind::DLatch { w } => {
            (&mut state.flops, u64::from(*w))
        }
        NodeKind::SrLatch => (&mut state.flops, 1),
        NodeKind::Ram { addr_bits, w, .. } | NodeKind::Ram2 { addr_bits, w, .. } => {
            (&mut state.ram, bits(*addr_bits, *w))
        }
        NodeKind::Rom { addr_bits, w, .. } => (&mut state.rom, bits(*addr_bits, *w)),
        NodeKind::Screen {
            x_bits, y_bits, w, ..
        } => (&mut state.screen, bits(x_bits.saturating_add(*y_bits), *w)),
        _ => return,
    };
    *field = field.saturating_add(per.saturating_mul(n));
}

/// The labels of the parts of `ws`, by definition and node.
pub fn gate_names(ws: &WorkspaceDocument, map: &DesignMap) -> HashMap<(DefId, NodeId), String> {
    let mut names = HashMap::new();
    let docs = std::iter::once(&ws.root).chain(ws.definitions.values().map(|d| &**d));
    for doc in docs {
        let (Some(&def), Some(nodes)) = (map.defs.get(&doc.id), map.nodes.get(&doc.id)) else {
            continue;
        };
        for part in &doc.nodes {
            if let (Some(label), Some(&node)) = (&part.label, nodes.get(&part.id))
                && !label.is_empty()
            {
                names.insert((def, node), label.clone());
            }
        }
    }
    names
}

fn program_of(ws: &WorkspaceDocument, design: &Design, map: &DesignMap) -> ProgramResult {
    let start = Instant::now();
    let program = compiled::compile_design(ws, design, map, &Options::debug())
        .map_err(|e| e.into_iter().next().unwrap_or_default())?;
    let compile_us = start.elapsed().as_micros() as u64;
    let size = Size::of(&program);
    let mut by_op: Vec<_> = size.by_op.into_iter().collect();
    by_op.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Ok(ProgramSize {
        instructions: size.instructions,
        slots: size.slots,
        memories: size.memories,
        state_words: size.state_words,
        ranks: size.depth,
        by_op,
        compile_us,
    })
}

// ─────────────────────────────────────────────────────────────────────────────
// Depth
// ─────────────────────────────────────────────────────────────────────────────

/// Gate levels one node adds to a path through it.
fn weight(kind: &NodeKind) -> u32 {
    match kind {
        NodeKind::Input { .. }
        | NodeKind::Output { .. }
        | NodeKind::Const { .. }
        | NodeKind::Split { .. }
        | NodeKind::Merge { .. }
        | NodeKind::Extend { .. }
        | NodeKind::Clock { .. }
        | NodeKind::Instance(_) => 0,
        // A read is one level, though the memory is state.
        NodeKind::Ram { .. } | NodeKind::Ram2 { .. } => 1,
        k if k.is_state() => 0,
        _ => 1,
    }
}

/// Whether input `pin` of a node feeds its output `out` within a tick.
fn feeds(kind: &NodeKind, pin: usize, out: usize) -> bool {
    match kind.comb_deps() {
        CombDeps::All => true,
        CombDeps::None | CombDeps::Instance(_) => false,
        CombDeps::Pins(pins) => pins.contains(&(pin as u8)),
        CombDeps::Diagonal { first } => pin == first as usize + out,
    }
}

/// One instance of a definition in the flattened design.
struct Ctx {
    def: DefId,
    /// The instance node in the parent's definition.
    parent: Option<(u32, NodeId)>,
}

struct Flat<'a> {
    design: &'a Design,
    ctxs: Vec<Ctx>,
    children: HashMap<(u32, NodeId), u32>,
    /// Slot of each node of a definition, dense per definition.
    local: HashMap<DefId, HashMap<NodeId, u32>>,
    /// First flat slot of each context.
    base: Vec<u32>,
    slots: Vec<(u32, NodeId)>,
}

impl<'a> Flat<'a> {
    fn new(design: &'a Design) -> Self {
        let mut flat = Flat {
            design,
            ctxs: vec![Ctx {
                def: design.root,
                parent: None,
            }],
            children: HashMap::new(),
            local: HashMap::new(),
            base: Vec::new(),
            slots: Vec::new(),
        };
        let mut next = 0;
        while next < flat.ctxs.len() {
            let ctx = next as u32;
            let def = flat.ctxs[next].def;
            next += 1;
            let local = flat.local.entry(def).or_insert_with(|| {
                design.defs[def]
                    .nodes
                    .keys()
                    .enumerate()
                    .map(|(i, n)| (n, i as u32))
                    .collect()
            });
            let len = local.len() as u32;
            flat.base.push(flat.slots.len() as u32);
            let ids: Vec<NodeId> = design.defs[def].nodes.keys().collect();
            for &n in &ids {
                flat.slots.push((ctx, n));
            }
            debug_assert_eq!(len as usize, ids.len());
            for &n in &ids {
                if let NodeKind::Instance(child) = design.defs[def].nodes[n].kind {
                    let id = flat.ctxs.len() as u32;
                    flat.ctxs.push(Ctx {
                        def: child,
                        parent: Some((ctx, n)),
                    });
                    flat.children.insert((ctx, n), id);
                }
            }
        }
        flat
    }

    fn slot(&self, ctx: u32, node: NodeId) -> u32 {
        self.base[ctx as usize] + self.local[&self.ctxs[ctx as usize].def][&node]
    }

    /// The primitive output pin a net carries, looking through chip
    /// ports: `None` when nothing drives it.
    fn source(&self, mut ctx: u32, mut net: NetId) -> Option<(u32, NodeId, u8)> {
        // Each step moves through one chip boundary; a state seen twice is
        // a loop of pass-throughs.
        let mut seen: Vec<(u32, NetId)> = Vec::new();
        loop {
            if seen.contains(&(ctx, net)) {
                return None;
            }
            seen.push((ctx, net));
            let def = &self.design.defs[self.ctxs[ctx as usize].def];
            let (node, pin) = def.nets.get(net)?.driver;
            match def.nodes[node].kind {
                NodeKind::Input { .. } => match self.ctxs[ctx as usize].parent {
                    None => return Some((ctx, node, pin)),
                    Some((parent, inst)) => {
                        let index = def.inputs.iter().position(|&n| n == node)?;
                        let pdef = &self.design.defs[self.ctxs[parent as usize].def];
                        net = (*pdef.nodes[inst].inputs.get(index)?)?;
                        ctx = parent;
                    }
                },
                NodeKind::Instance(child) => {
                    let child_ctx = *self.children.get(&(ctx, node))?;
                    let out = *self.design.defs[child].outputs.get(pin as usize)?;
                    net = (*self.design.defs[child].nodes[out].inputs.first()?)?;
                    ctx = child_ctx;
                }
                _ => return Some((ctx, node, pin)),
            }
        }
    }
}

const NONE: u32 = u32::MAX;

/// The longest combinational path of `design`, by a depth-first search over
/// the output pins of the flattened primitives. `names` are the gates'
/// labels, by definition and node.
pub fn depth_of(design: &Design, names: &HashMap<(DefId, NodeId), String>) -> Depth {
    let flat = Flat::new(design);
    // One vertex for each output pin of each node (a node with none, an
    // output port or a screen, has one for its inputs).
    let mut out_base: Vec<u32> = Vec::with_capacity(flat.slots.len() + 1);
    let mut verts: Vec<(u32, u8)> = Vec::new();
    for (slot, &(ctx, node)) in flat.slots.iter().enumerate() {
        out_base.push(verts.len() as u32);
        let def = &design.defs[flat.ctxs[ctx as usize].def];
        for pin in 0..def.nodes[node].outputs.len().max(1) {
            verts.push((slot as u32, pin as u8));
        }
    }
    let n = verts.len();
    let mut level = vec![0u32; n];
    let mut pred = vec![NONE; n];
    // 0 unseen, 1 on the stack, 2 done.
    let mut state = vec![0u8; n];
    let node_of = |slot: u32| {
        let (ctx, node) = flat.slots[slot as usize];
        let def = &design.defs[flat.ctxs[ctx as usize].def];
        (ctx, node, &def.nodes[node])
    };
    // The vertices feeding output `pin` of the node in `slot`.
    let sources = |slot: u32, pin: u8| -> Vec<u32> {
        let (ctx, _, node) = node_of(slot);
        (0..node.inputs.len())
            .filter(|&i| feeds(&node.kind, i, pin as usize))
            .filter_map(|i| {
                let (sc, sn, sp) = flat.source(ctx, node.inputs[i]?)?;
                Some(out_base[flat.slot(sc, sn) as usize] + u32::from(sp))
            })
            .collect()
    };
    let mut best = (0u32, NONE);
    for start in 0..n as u32 {
        if state[start as usize] != 0 {
            continue;
        }
        // (vertex, its sources, next source to look at)
        let (slot, pin) = verts[start as usize];
        let mut stack = vec![(start, sources(slot, pin), 0usize)];
        state[start as usize] = 1;
        while let Some((v, srcs, next)) = stack.last_mut() {
            let v = *v;
            if let Some(&src) = srcs.get(*next) {
                *next += 1;
                if state[src as usize] == 0 {
                    state[src as usize] = 1;
                    let (slot, pin) = verts[src as usize];
                    stack.push((src, sources(slot, pin), 0));
                }
                continue;
            }
            // All sources visited: take the deepest finished one. One still
            // on the stack is a loop (the compile reports it); ignored.
            for &src in srcs.iter() {
                if state[src as usize] == 2 {
                    relax(&mut level, &mut pred, v, src);
                }
            }
            let (slot, _) = verts[v as usize];
            level[v as usize] += weight(&node_of(slot).2.kind);
            if level[v as usize] > best.0 {
                best = (level[v as usize], v);
            }
            state[v as usize] = 2;
            stack.pop();
        }
    }
    let mut path = Vec::new();
    let mut at = best.1;
    while at != NONE {
        let (slot, _) = verts[at as usize];
        let (ctx, node_id, node) = node_of(slot);
        if weight(&node.kind) > 0 {
            let def_id = flat.ctxs[ctx as usize].def;
            let mut inside = Vec::new();
            let mut c = ctx;
            while let Some((parent, _)) = flat.ctxs[c as usize].parent {
                inside.push(design.defs[flat.ctxs[c as usize].def].name.clone());
                c = parent;
            }
            inside.reverse();
            let kind = kind_name(&node.kind);
            path.push(PathStep {
                inside,
                name: names
                    .get(&(def_id, node_id))
                    .cloned()
                    .unwrap_or_else(|| kind.clone()),
                kind,
                level: level[at as usize],
                at: (def_id, node_id),
            });
        }
        at = pred[at as usize];
    }
    path.reverse();
    Depth {
        levels: best.0,
        path,
    }
}

/// Make vertex `v`'s level at least that of source `src`, remembering the
/// source when it is the deepest so far.
fn relax(level: &mut [u32], pred: &mut [u32], v: u32, src: u32) {
    let (s, d) = (src as usize, v as usize);
    if pred[d] == NONE || level[s] > level[pred[d] as usize] {
        pred[d] = src;
        level[d] = level[s];
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Rates
// ─────────────────────────────────────────────────────────────────────────────

/// The measured rate as a fraction of the configured one, when there is a
/// configured rate (`None` when unlimited).
pub fn rate_fraction(measured: f64, configured: Option<f64>) -> Option<f64> {
    configured.filter(|c| *c > 0.0).map(|c| measured / c)
}

impl Stats {
    /// The stats as plain text, to paste into an issue or a pull request.
    pub fn to_text(&self) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        let _ = writeln!(
            out,
            "top level: {} parts, {} wires",
            self.top_parts, self.top_wires
        );
        for (kind, n) in &self.top {
            let _ = writeln!(out, "  {n:>8}  {kind}");
        }
        let _ = writeln!(
            out,
            "flattened: {} primitives, {} chips (nesting {})",
            self.flat_total, self.flat_chips, self.nesting
        );
        let _ = writeln!(out, "gate equivalents: {}", self.gate_equivalents);
        for (kind, n) in &self.flat {
            let _ = writeln!(out, "  {n:>8}  {kind}");
        }
        for chip in &self.chips {
            let _ = writeln!(
                out,
                "  chip {}: x{}, {} primitives each",
                chip.name, chip.instances, chip.primitives
            );
        }
        let s = &self.state;
        let _ = writeln!(
            out,
            "state bits: {} flip-flop, {} RAM, {} screen; {} ROM",
            s.flops, s.ram, s.screen, s.rom
        );
        match &self.depth {
            Some(d) => {
                let _ = writeln!(out, "logic depth: {} levels", d.levels);
                for step in &d.path {
                    let _ = writeln!(out, "  {:>4}  {}", step.level, step.text());
                }
            }
            None => {
                let _ = writeln!(out, "logic depth: unknown");
            }
        }
        match &self.program {
            Ok(p) => {
                let _ = writeln!(
                    out,
                    "program: {} instructions, {} ranks, {} slots, {} state words, {} memories, compiled in {} us",
                    p.instructions, p.ranks, p.slots, p.state_words, p.memories, p.compile_us
                );
            }
            Err(e) => {
                let _ = writeln!(out, "program: does not build: {e}");
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::workspace::parse_workspace_text;
    use crate::sim::{CircuitDocument, DocNode};
    use bevy::prelude::Vec2;
    use std::time::Duration;
    use uuid::Uuid;

    fn node(d: &mut CircuitDocument, kind: GateKind, label: &str) -> Uuid {
        d.add(DocNode::labeled(kind, Vec2::ZERO, label))
    }

    fn half_adder() -> CircuitDocument {
        let mut d = CircuitDocument::new("half");
        let a = node(&mut d, GateKind::Input { w: 1 }, "A");
        let b = node(&mut d, GateKind::Input { w: 1 }, "B");
        let x = node(&mut d, GateKind::Xor { w: 1 }, "x");
        let n = node(&mut d, GateKind::And { w: 1 }, "n");
        let s = node(&mut d, GateKind::Output { w: 1 }, "Sum");
        let c = node(&mut d, GateKind::Output { w: 1 }, "Carry");
        d.connect(a, 0, x, 0);
        d.connect(b, 0, x, 1);
        d.connect(a, 0, n, 0);
        d.connect(b, 0, n, 1);
        d.connect(x, 0, s, 0);
        d.connect(n, 0, c, 0);
        d
    }

    /// Inputs A, B, Cin; outputs Cout, Sum (the port order).
    fn full_adder() -> CircuitDocument {
        let mut d = CircuitDocument::new("fa");
        let a = node(&mut d, GateKind::Input { w: 1 }, "A");
        let b = node(&mut d, GateKind::Input { w: 1 }, "B");
        let cin = node(&mut d, GateKind::Input { w: 1 }, "Cin");
        let x1 = node(&mut d, GateKind::Xor { w: 1 }, "x1");
        let s = node(&mut d, GateKind::Xor { w: 1 }, "s");
        let a1 = node(&mut d, GateKind::And { w: 1 }, "a1");
        let a2 = node(&mut d, GateKind::And { w: 1 }, "a2");
        let or = node(&mut d, GateKind::Or { w: 1 }, "or");
        let sum = node(&mut d, GateKind::Output { w: 1 }, "Sum");
        let cout = node(&mut d, GateKind::Output { w: 1 }, "Cout");
        for (f, t, p) in [
            (a, x1, 0),
            (b, x1, 1),
            (x1, s, 0),
            (cin, s, 1),
            (a, a1, 0),
            (b, a1, 1),
            (x1, a2, 0),
            (cin, a2, 1),
            (a1, or, 0),
            (a2, or, 1),
        ] {
            d.connect(f, 0, t, p);
        }
        d.connect(s, 0, sum, 0);
        d.connect(or, 0, cout, 0);
        d
    }

    /// `n` full adders chained by their carries.
    fn ripple(n: usize) -> WorkspaceDocument {
        let fa = full_adder();
        let id = fa.id;
        let mut root = CircuitDocument::new("ripple");
        let mut carry = node(&mut root, GateKind::Input { w: 1 }, "Cin");
        let mut ws = WorkspaceDocument::new(CircuitDocument::new("tmp"));
        for i in 0..n {
            let a = node(&mut root, GateKind::Input { w: 1 }, &format!("A{i}"));
            let b = node(&mut root, GateKind::Input { w: 1 }, &format!("B{i}"));
            let chip = node(&mut root, GateKind::SubCircuit { definition: id }, "fa");
            let s = node(&mut root, GateKind::Output { w: 1 }, &format!("S{i}"));
            root.connect(a, 0, chip, 0);
            root.connect(b, 0, chip, 1);
            root.connect(carry, 0, chip, 2);
            root.connect(chip, 1, s, 0);
            // The next stage takes this one's Cout, output pin 0.
            carry = chip;
            if i + 1 == n {
                let c = node(&mut root, GateKind::Output { w: 1 }, "Cout");
                root.connect(chip, 0, c, 0);
            }
        }
        ws.root = root;
        ws.define(fa);
        ws
    }

    fn analyze_ok(ws: &WorkspaceDocument) -> Stats {
        let s = analyze(ws);
        assert!(s.program.is_ok(), "{:?}", s.program);
        s
    }

    #[test]
    fn half_adder_counts_and_depth() {
        let s = analyze_ok(&WorkspaceDocument::new(half_adder()));
        assert_eq!(s.top_parts, 6);
        assert_eq!(s.top_wires, 6);
        assert_eq!(s.flat_total, 2);
        assert_eq!(s.gate_equivalents, 2);
        assert_eq!(s.flat, vec![("And".into(), 1), ("Xor".into(), 1)]);
        assert_eq!(s.state, StateBits::default());
        assert_eq!(s.nesting, 0);
        let depth = s.depth.unwrap();
        assert_eq!(depth.levels, 1);
        assert_eq!(depth.path.len(), 1);
    }

    #[test]
    fn gate_equivalents_of_word_parts() {
        assert_eq!(gate_equivalents(&NodeKind::And { w: 8 }), 8);
        assert_eq!(gate_equivalents(&NodeKind::Mux { w: 4 }), 12);
        assert_eq!(gate_equivalents(&NodeKind::Add { w: 8 }), 40);
        assert_eq!(gate_equivalents(&NodeKind::Eq { w: 8 }), 15);
        assert_eq!(gate_equivalents(&NodeKind::ReduceOr { w: 8 }), 7);
        assert_eq!(gate_equivalents(&NodeKind::Register { w: 8 }), 0);
        assert_eq!(
            gate_equivalents(&NodeKind::Split {
                w: 8,
                lo: 0,
                len: 4
            }),
            0
        );
    }

    #[test]
    fn ripple_carry_depth_grows_two_levels_per_bit() {
        for n in 1..=8usize {
            let s = analyze_ok(&ripple(n));
            let depth = s.depth.unwrap();
            assert_eq!(depth.levels as usize, 2 * n + 1, "{n} bits");
            assert_eq!(depth.path.len(), 2 * n + 1);
            assert_eq!(depth.path.last().unwrap().level as usize, 2 * n + 1);
            // Five gates a full adder, found through the chip.
            assert_eq!(s.flat_total as usize, 5 * n);
            assert_eq!(s.top_parts, 4 * n as u64 + 2);
            assert_eq!(s.flat_chips as usize, n);
            assert_eq!(s.nesting, 1);
            assert_eq!(s.chips.len(), 1);
            assert_eq!(s.chips[0].instances as usize, n);
            assert_eq!(s.chips[0].primitives, 5);
            assert!(depth.path[0].inside == ["fa".to_string()]);
        }
    }

    #[test]
    fn chips_inside_chips_multiply() {
        // Two half adders in a chip, four of that chip: eight half adders.
        let half = half_adder();
        let pair_id = {
            let mut pair = CircuitDocument::new("pair");
            let a = node(&mut pair, GateKind::Input { w: 1 }, "A");
            let o = node(&mut pair, GateKind::Output { w: 1 }, "O");
            let h1 = node(
                &mut pair,
                GateKind::SubCircuit {
                    definition: half.id,
                },
                "h1",
            );
            let h2 = node(
                &mut pair,
                GateKind::SubCircuit {
                    definition: half.id,
                },
                "h2",
            );
            pair.connect(a, 0, h1, 0);
            pair.connect(a, 0, h1, 1);
            pair.connect(h1, 1, h2, 0);
            pair.connect(h1, 0, h2, 1);
            pair.connect(h2, 1, o, 0);
            pair
        };
        let mut root = CircuitDocument::new("root");
        let input = node(&mut root, GateKind::Input { w: 1 }, "In");
        for _ in 0..4 {
            let c = node(
                &mut root,
                GateKind::SubCircuit {
                    definition: pair_id.id,
                },
                "p",
            );
            root.connect(input, 0, c, 0);
        }
        let mut ws = WorkspaceDocument::new(root);
        ws.define(half);
        ws.define(pair_id);
        let s = analyze(&ws);
        assert_eq!(s.nesting, 2);
        assert_eq!(s.flat_total, 16);
        assert_eq!(s.flat_chips, 4 + 8);
        let half_row = s.chips.iter().find(|c| c.name == "half").unwrap();
        assert_eq!(half_row.instances, 8);
        // The half adders in series: Sum of the first feeds the second.
        assert_eq!(s.depth.unwrap().levels, 2);
    }

    #[test]
    fn a_register_is_state_and_cuts_the_path() {
        let mut d = CircuitDocument::new("reg");
        let q = node(&mut d, GateKind::Register { w: 8 }, "q");
        let en = node(&mut d, GateKind::Input { w: 1 }, "en");
        let one = node(&mut d, GateKind::Const { w: 8, value: 1 }, "one");
        let add = node(&mut d, GateKind::Add { w: 8 }, "add");
        let out = node(&mut d, GateKind::Output { w: 8 }, "Q");
        d.connect(en, 0, q, 0);
        d.connect(q, 0, add, 0);
        d.connect(one, 0, add, 1);
        d.connect(add, 0, q, 1);
        d.connect(q, 0, out, 0);
        let s = analyze_ok(&WorkspaceDocument::new(d));
        assert_eq!(s.state.flops, 8);
        assert_eq!(s.state.total(), 8);
        assert_eq!(s.flat_total, 3);
        // register -> adder -> register: one level, not a loop.
        assert_eq!(s.depth.unwrap().levels, 1);
    }

    #[test]
    fn memories_count_bits() {
        let mut state = StateBits::default();
        add_state(
            &mut state,
            &NodeKind::Ram {
                addr_bits: 8,
                w: 8,
                init: Vec::new().into(),
            },
            2,
        );
        add_state(
            &mut state,
            &NodeKind::Rom {
                addr_bits: 4,
                w: 16,
                contents: Vec::new().into(),
            },
            1,
        );
        assert_eq!((state.ram, state.rom), (2 * 256 * 8, 16 * 16));
        assert_eq!(state.total(), 2 * 256 * 8);
    }

    #[test]
    fn an_edit_changes_the_stats() {
        let mut ws = ripple(3);
        let before = analyze(&ws);
        // One more gate at the root, in series with the last carry.
        let not = node(&mut ws.root, GateKind::Not { w: 1 }, "late");
        let cout = ws
            .root
            .nodes
            .iter()
            .find(|n| n.label.as_deref() == Some("Cout"))
            .unwrap()
            .id;
        ws.root.wires.retain(|w| w.to.node != cout);
        let chip = ws
            .root
            .nodes
            .iter()
            .rfind(|n| matches!(n.kind, GateKind::SubCircuit { .. }))
            .unwrap()
            .id;
        ws.root.connect(chip, 0, not, 0);
        ws.root.connect(not, 0, cout, 0);
        let after = analyze(&ws);
        assert_eq!(
            after.depth.as_ref().unwrap().levels,
            before.depth.as_ref().unwrap().levels + 1
        );
        assert_eq!(after.flat_total, before.flat_total + 1);
        assert_eq!(after.top_parts, before.top_parts + 1);
    }

    #[test]
    fn a_loop_does_not_hang_and_reports_the_build_error() {
        let mut d = CircuitDocument::new("loop");
        let n1 = node(&mut d, GateKind::Not { w: 1 }, "n1");
        let n2 = node(&mut d, GateKind::Not { w: 1 }, "n2");
        d.connect(n1, 0, n2, 0);
        d.connect(n2, 0, n1, 0);
        let s = analyze(&WorkspaceDocument::new(d));
        assert!(s.program.is_err());
        assert_eq!(s.flat_total, 2);
    }

    /// The big built-in workspaces compute without panicking, in a bound
    /// far above what they take.
    #[test]
    fn big_workspaces_are_analysed_within_a_bound() {
        for (name, text) in [
            ("nes", include_str!("../../nes/workspace/manifest.json")),
            ("gb", include_str!("../../gb/workspace/manifest.json")),
            ("riscv", include_str!("../../riscv/workspace/manifest.json")),
        ] {
            let ws = parse_workspace_text(name, text).expect("the workspace loads");
            let start = Instant::now();
            let s = analyze(&ws);
            let took = start.elapsed();
            eprintln!(
                "{name}: {} top parts, {} flat, depth {:?}, {took:?}",
                s.top_parts,
                s.flat_total,
                s.depth.as_ref().map(|d| d.levels)
            );
            assert!(took < Duration::from_secs(120), "{name} took {took:?}");
            assert!(s.flat_total > 100, "{name}");
            assert!(s.depth.as_ref().unwrap().levels > 5, "{name}");
            assert!(s.program.is_ok(), "{name}: {:?}", s.program);
            assert!(s.state.total() > 0, "{name}");
        }
    }

    /// A chain of `n` inverters from `from` to a new output called `name`.
    fn not_chain(d: &mut CircuitDocument, mut from: Uuid, n: usize) -> Uuid {
        for _ in 0..n {
            let g = node(d, GateKind::Not { w: 1 }, "inv");
            d.connect(from, 0, g, 0);
            from = g;
        }
        from
    }

    #[test]
    fn each_read_port_of_a_multiport_ram_depends_on_its_own_address() {
        let mut d = CircuitDocument::new("ram2");
        let ram = node(
            &mut d,
            GateKind::Ram2 {
                addr_bits: 1,
                w: 1,
                reads: 2,
                mask: false,
                init: Vec::new(),
            },
            "ram",
        );
        // Read address 0 comes through three inverters; read address 1 is
        // a constant, but its data goes through three inverters.
        let a = node(&mut d, GateKind::Input { w: 1 }, "A");
        let late = not_chain(&mut d, a, 3);
        d.connect(late, 0, ram, 3);
        let k = node(&mut d, GateKind::Const { w: 1, value: 0 }, "k");
        d.connect(k, 0, ram, 4);
        let o0 = node(&mut d, GateKind::Output { w: 1 }, "O0");
        d.connect(ram, 0, o0, 0);
        let o1 = node(&mut d, GateKind::Output { w: 1 }, "O1");
        let tail = {
            let mut from = ram;
            let mut pin = 1;
            for _ in 0..3 {
                let g = node(&mut d, GateKind::Not { w: 1 }, "tail");
                d.connect(from, pin, g, 0);
                from = g;
                pin = 0;
            }
            from
        };
        d.connect(tail, 0, o1, 0);
        // Address chain 3 + read 1 = 4; read 1 + tail 3 = 4. Not 7.
        let s = analyze(&WorkspaceDocument::new(d));
        assert_eq!(s.depth.unwrap().levels, 4);
    }

    #[test]
    fn a_ram_read_is_one_level_like_a_rom_read() {
        let mut d = CircuitDocument::new("ram");
        let a = node(&mut d, GateKind::Input { w: 1 }, "A");
        let ram = node(&mut d, GateKind::Ram { addr_bits: 1, w: 1 }, "ram");
        let o = node(&mut d, GateKind::Output { w: 1 }, "O");
        d.connect(a, 0, ram, 0);
        d.connect(ram, 0, o, 0);
        let s = analyze(&WorkspaceDocument::new(d));
        let depth = s.depth.unwrap();
        assert_eq!(depth.levels, 1);
        assert_eq!(depth.path[0].kind, "Ram");
    }

    #[test]
    fn a_signal_through_many_chips_in_series_is_found() {
        let mut pass = CircuitDocument::new("pass");
        let i = node(&mut pass, GateKind::Input { w: 1 }, "I");
        let o = node(&mut pass, GateKind::Output { w: 1 }, "O");
        pass.connect(i, 0, o, 0);
        let mut root = CircuitDocument::new("root");
        let input = node(&mut root, GateKind::Input { w: 1 }, "In");
        let mut from = input;
        for _ in 0..8 {
            let c = node(
                &mut root,
                GateKind::SubCircuit {
                    definition: pass.id,
                },
                "p",
            );
            root.connect(from, 0, c, 0);
            from = c;
        }
        let g = node(&mut root, GateKind::Not { w: 1 }, "not");
        root.connect(from, 0, g, 0);
        let out = node(&mut root, GateKind::Output { w: 1 }, "Out");
        root.connect(g, 0, out, 0);
        let mut ws = WorkspaceDocument::new(root);
        ws.define(pass);
        let s = analyze(&ws);
        assert_eq!(s.depth.unwrap().levels, 1);
        // The gate is found behind the chips: a depth through them to a
        // second gate would be 2.
        let mut again = ws.clone();
        let last = again
            .root
            .nodes
            .iter()
            .find(|n| n.label.as_deref() == Some("not"))
            .unwrap()
            .id;
        let second = node(&mut again.root, GateKind::Not { w: 1 }, "second");
        again.root.connect(last, 0, second, 0);
        assert_eq!(analyze(&again).depth.unwrap().levels, 2);
    }

    #[test]
    fn the_path_names_the_gates_by_their_labels() {
        let s = analyze_ok(&ripple(1));
        let path = s.depth.unwrap().path;
        let names: Vec<&str> = path.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["x1", "a2", "or"]);
        assert_eq!(path[1].text(), "fa/a2 (And)");
    }

    #[test]
    fn the_program_is_compiled_as_the_editor_does() {
        let ws = ripple(2);
        let size = Size::of(&compiled::compile(&ws, &Options::debug()).unwrap().program);
        let s = analyze_ok(&ws);
        let p = s.program.unwrap();
        assert_eq!(p.instructions, size.instructions);
        assert_eq!(p.slots, size.slots);
        assert_eq!(p.ranks, size.depth);
    }
}
