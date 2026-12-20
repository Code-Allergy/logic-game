//! Diagnostics: what is wrong, or probably wrong, in a workspace (issue
//! #73). The editor's diagnostics panel (`editor::diagnostics`) lists
//! them and jumps to the part each one is about.
//!
//! [`analyze`] is a pure function of a [`WorkspaceDocument`] (and of the
//! build errors the engine reported), so the panel, tests and tools can all
//! use it. The panel runs it on a task pool thread after the circuit
//! stops changing, never per frame.
//!
//! Where each kind comes from:
//!
//! - **Errors the build reports.** A combinational loop and an invalid
//!   design come from the compiler through the bridge
//!   ([`BuildIssue`], made where the engine's answer arrives): the compiler
//!   is not run again here.
//! - **Errors the document shows before a build can.** Two wires into one
//!   input pin (the netlist keeps one, so the build never sees the other)
//!   and a wire between pins of different widths.
//! - **Warnings.** Found by walking the circuits' parts and wires, each
//!   circuit once however often it is instanced: inputs nothing drives,
//!   outputs that drive nothing, parts whose results nothing uses, constants
//!   wired to a logic gate, chip and circuit ports that are not used,
//!   speakers and screens with nothing driving them, and the longest
//!   combinational path when it is very long ([`LONG_PATH_LEVELS`], from
//!   [`super::stats::depth_of`]).
//!
//! A diagnostic's [`Target`] names a circuit (the root or a definition),
//! and in it a part and perhaps a wire, by their document ids.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use super::bridge::LoopNode;
use super::netlist::{DesignMap, design_map_of};
use super::stats::depth_of;
use super::{CircuitDocument, CircuitLibrary, DocNode, GateKind, WorkspaceDocument};

/// A combinational path of this many gate levels or more is reported:
/// about where a design starts to need pipelining to run fast.
pub const LONG_PATH_LEVELS: u32 = 64;

/// How bad a diagnostic is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
}

/// What a diagnostic is about; diagnostics of one kind are listed together.
/// The order is the order of the groups.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    // Errors.
    /// A combinational loop (the compiler's).
    Loop,
    /// The compiler refused the design for another reason.
    Invalid,
    /// Two wires drive one input pin.
    MultipleDrivers,
    /// A wire joins pins of different widths.
    WidthMismatch,
    // Warnings.
    /// An input pin nothing drives (it reads 0).
    UnconnectedInput,
    /// A speaker, screen or readout with nothing driving it.
    UndrivenSink,
    /// An output pin that drives nothing.
    UnusedOutput,
    /// A part whose results reach nothing that has an effect.
    NoEffect,
    /// A constant wired straight to a logic gate.
    ConstantInput,
    /// A circuit port that is not used.
    UnusedPort,
    /// A very long combinational path.
    LongPath,
}

impl Kind {
    pub const ALL: [Kind; 11] = [
        Kind::Loop,
        Kind::Invalid,
        Kind::MultipleDrivers,
        Kind::WidthMismatch,
        Kind::UnconnectedInput,
        Kind::UndrivenSink,
        Kind::UnusedOutput,
        Kind::NoEffect,
        Kind::ConstantInput,
        Kind::UnusedPort,
        Kind::LongPath,
    ];

    pub fn severity(self) -> Severity {
        match self {
            Kind::Loop | Kind::Invalid | Kind::MultipleDrivers | Kind::WidthMismatch => {
                Severity::Error
            }
            _ => Severity::Warning,
        }
    }

    /// The heading of the group.
    pub fn title(self) -> &'static str {
        match self {
            Kind::Loop => "Combinational loops",
            Kind::Invalid => "Build errors",
            Kind::MultipleDrivers => "Inputs with several drivers",
            Kind::WidthMismatch => "Width mismatches",
            Kind::UnconnectedInput => "Unconnected inputs",
            Kind::UndrivenSink => "Undriven speakers and screens",
            Kind::UnusedOutput => "Outputs that drive nothing",
            Kind::NoEffect => "Parts with no effect",
            Kind::ConstantInput => "Constant inputs to gates",
            Kind::UnusedPort => "Unused ports",
            Kind::LongPath => "Long combinational paths",
        }
    }
}

/// Where a diagnostic points: a circuit (the root, or a definition), and
/// in it a part and perhaps one of its wires.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Target {
    pub circuit: Uuid,
    pub gate: Option<Uuid>,
    pub wire: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Diagnostic {
    pub kind: Kind,
    pub message: String,
    /// `None` for a problem with no place (the design could not be built).
    pub target: Option<Target>,
}

impl Diagnostic {
    pub fn severity(&self) -> Severity {
        self.kind.severity()
    }
}

/// What the engine reported when a revision did not build, resolved to
/// document ids by the bridge.
#[derive(Debug, Clone, PartialEq)]
pub struct BuildIssue {
    /// A combinational loop (`nodes` are on it), else an invalid design.
    pub is_loop: bool,
    pub message: String,
    /// The circuit holding `nodes` when it is not told by their paths
    /// (`None`: the root). Loop nodes name their circuit by their path.
    pub circuit: Option<Uuid>,
    /// The parts the issue is about, the first one is where it points.
    pub nodes: Vec<LoopNode>,
}

/// The diagnostics of one workspace, errors first.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Report {
    pub items: Vec<Diagnostic>,
}

impl Report {
    pub fn errors(&self) -> usize {
        self.count(Severity::Error)
    }

    pub fn warnings(&self) -> usize {
        self.count(Severity::Warning)
    }

    fn count(&self, severity: Severity) -> usize {
        self.items
            .iter()
            .filter(|d| d.severity() == severity)
            .count()
    }

    /// How many diagnostics of `kind` there are.
    pub fn of_kind(&self, kind: Kind) -> usize {
        self.items.iter().filter(|d| d.kind == kind).count()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// The circuit a path of instance gates from the root leads into, and its
/// document: the root for an empty path.
fn circuit_at<'a>(ws: &'a WorkspaceDocument, path: &[Uuid]) -> Option<&'a CircuitDocument> {
    let mut doc = &ws.root;
    for gate in path {
        let node = doc.nodes.iter().find(|n| n.id == *gate)?;
        let GateKind::SubCircuit { definition } = node.kind else {
            return None;
        };
        doc = ws.definitions.get(&definition)?;
    }
    Some(doc)
}

/// The diagnostics of `ws`, with the build issues of the engine's last
/// failed build (`None` when the circuit builds).
pub fn analyze(ws: &WorkspaceDocument, build: &[BuildIssue]) -> Report {
    let lib = CircuitLibrary {
        definitions: ws.definitions.clone(),
    };
    let mut items = Vec::new();
    for issue in build {
        let circuit = if issue.is_loop {
            issue
                .nodes
                .first()
                .and_then(|n| circuit_at(ws, &n.path))
                .map(|d| d.id)
        } else {
            Some(issue.circuit.unwrap_or(ws.root.id))
        };
        let target = circuit.map(|circuit| Target {
            circuit,
            gate: issue.nodes.first().map(|n| n.gate),
            wire: None,
        });
        items.push(Diagnostic {
            kind: if issue.is_loop {
                Kind::Loop
            } else {
                Kind::Invalid
            },
            message: issue.message.clone(),
            target,
        });
    }
    // Every circuit once: the root, then the definitions it reaches.
    let circuits = reachable(ws);
    let mut effect: HashMap<Uuid, bool> = HashMap::new();
    for doc in &circuits {
        has_effect(ws, doc.id, &mut effect, &mut Vec::new());
    }
    let watched = watched_parts(ws);
    for doc in &circuits {
        check_wires(doc, &lib, &mut items);
        let seeds = watched.get(&doc.id);
        check_parts(doc, doc.id == ws.root.id, &lib, &effect, seeds, &mut items);
    }
    long_path(ws, &mut items);
    // Errors first, then by kind, stably (circuits and parts are walked in
    // document order).
    items.sort_by_key(|d| d.kind);
    Report { items }
}

/// [`analyze`] for the circuit the player has open: a read-only demo is
/// shipped with the game and cannot be edited, so only its errors count.
pub fn analyze_for(ws: &WorkspaceDocument, build: &[BuildIssue], read_only: bool) -> Report {
    let mut report = analyze(ws, build);
    if read_only {
        report
            .items
            .retain(|d| d.kind.severity() == Severity::Error);
    }
    report
}

/// The root and every definition it instances, directly or not, once each.
fn reachable(ws: &WorkspaceDocument) -> Vec<&CircuitDocument> {
    let mut seen: HashSet<Uuid> = HashSet::new();
    let mut out: Vec<&CircuitDocument> = vec![&ws.root];
    seen.insert(ws.root.id);
    let mut next = 0;
    while next < out.len() {
        let doc = out[next];
        next += 1;
        for id in doc.instanced_definitions() {
            if let Some(def) = ws.definitions.get(&id)
                && seen.insert(def.id)
            {
                out.push(def);
            }
        }
    }
    out
}

/// `AND "x"` or `AND` for a part without a label.
fn describe(n: &DocNode, lib: &CircuitLibrary) -> String {
    let kind = match &n.kind {
        GateKind::SubCircuit { definition } => lib
            .get(*definition)
            .map_or_else(|| "chip".to_string(), |d| format!("chip {}", d.name)),
        k => k.display_name().to_string(),
    };
    match &n.label {
        Some(l) if !l.is_empty() => format!("{kind} \"{l}\""),
        _ => kind,
    }
}

fn circuit_prefix(doc: &CircuitDocument, is_root: bool) -> String {
    if is_root {
        String::new()
    } else {
        format!("In chip {}: ", doc.name)
    }
}

/// A sink the rest of the world sees: what keeps the parts that feed it
/// from being useless.
fn is_effect(kind: &GateKind, is_root: bool) -> bool {
    matches!(kind, GateKind::Output { .. }) || has_own_effect(kind, is_root)
}

/// A part that shows or plays what it is given (a readout of the root, a
/// screen, a speaker, a terminal), or keeps contents that can be looked at and
/// loaded (a RAM or ROM: the inspector and the test benches read them
/// through no pin): it matters wherever it is, in a chip too.
fn has_own_effect(kind: &GateKind, is_root: bool) -> bool {
    // A readout inside a chip is not simulated there (`sim::netlist`).
    if matches!(kind, GateKind::Display { .. }) {
        return is_root;
    }
    matches!(
        kind,
        GateKind::Screen { .. }
            | GateKind::Speaker { .. }
            | GateKind::Terminal { .. }
            | GateKind::Ram { .. }
            | GateKind::Ram2 { .. }
            | GateKind::Rom { .. }
    )
}

/// Whether a circuit holds a part with an effect of its own (a speaker, a
/// screen, a readout), so that an instance of it matters even when its
/// outputs are unused.
fn has_effect(
    ws: &WorkspaceDocument,
    id: Uuid,
    memo: &mut HashMap<Uuid, bool>,
    stack: &mut Vec<Uuid>,
) -> bool {
    if let Some(&known) = memo.get(&id) {
        return known;
    }
    if stack.contains(&id) {
        return false;
    }
    let doc = if id == ws.root.id {
        Some(&ws.root)
    } else {
        ws.definitions.get(&id).map(|d| d.as_ref())
    };
    let Some(doc) = doc else {
        return false;
    };
    stack.push(id);
    let found = doc.nodes.iter().any(|n| match &n.kind {
        k if has_own_effect(k, id == ws.root.id) => true,
        GateKind::SubCircuit { definition } => has_effect(ws, *definition, memo, stack),
        _ => false,
    });
    stack.pop();
    memo.insert(id, found);
    found
}

/// The errors a circuit's wires show: two wires into one pin, and a wire
/// between pins of different widths.
fn check_wires(doc: &CircuitDocument, lib: &CircuitLibrary, out: &mut Vec<Diagnostic>) {
    let by_id: HashMap<Uuid, &DocNode> = doc.nodes.iter().map(|n| (n.id, n)).collect();
    // The wires into each input pin.
    let mut into: HashMap<(Uuid, u8), Vec<usize>> = HashMap::new();
    for (i, w) in doc.wires.iter().enumerate() {
        into.entry((w.to.node, w.to.pin)).or_default().push(i);
    }
    let prefix = format!("In {}: ", doc.name);
    for w in &doc.wires {
        let (Some(from), Some(to)) = (by_id.get(&w.from.node), by_id.get(&w.to.node)) else {
            continue;
        };
        let (Some((_, outs)), Some((ins, _))) = (lib.pins(&from.kind), lib.pins(&to.kind)) else {
            continue;
        };
        let (Some(&have), Some(&want)) =
            (outs.get(w.from.pin as usize), ins.get(w.to.pin as usize))
        else {
            continue;
        };
        if have != want {
            out.push(Diagnostic {
                kind: Kind::WidthMismatch,
                message: format!(
                    "{prefix}{} drives {} bit{} into a {}-bit input of {}.",
                    describe(from, lib),
                    have,
                    plural(have as usize),
                    want,
                    describe(to, lib),
                ),
                target: Some(Target {
                    circuit: doc.id,
                    gate: Some(to.id),
                    wire: Some(w.id),
                }),
            });
        }
    }
    // Reported once per pin, at the last wire (the one that is drawn on top).
    let mut pins: Vec<_> = into.into_iter().filter(|(_, ws)| ws.len() > 1).collect();
    pins.sort_by_key(|(_, ws)| ws[0]);
    for ((node, pin), wires) in pins {
        let Some(to) = by_id.get(&node) else {
            continue;
        };
        let names = lib.pin_names(&to.kind).0;
        let pin_name = names
            .get(pin as usize)
            .cloned()
            .unwrap_or_else(|| format!("in{pin}"));
        let last = *wires.last().expect("two or more wires");
        out.push(Diagnostic {
            kind: Kind::MultipleDrivers,
            message: format!(
                "{prefix}input {pin_name} of {} has {} wires into it; only one can drive it.",
                describe(to, lib),
                wires.len()
            ),
            target: Some(Target {
                circuit: doc.id,
                gate: Some(to.id),
                wire: Some(doc.wires[last].id),
            }),
        });
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// The parts the waveform viewer watches, by circuit: a watched part is
/// observed, so what feeds it matters, and so does each chip instance
/// on the way down to it.
fn watched_parts(ws: &WorkspaceDocument) -> HashMap<Uuid, HashSet<Uuid>> {
    let mut out: HashMap<Uuid, HashSet<Uuid>> = HashMap::new();
    for w in &ws.watches {
        let mut doc = &ws.root;
        let mut ok = true;
        for gate in &w.path {
            out.entry(doc.id).or_default().insert(*gate);
            let next = doc
                .nodes
                .iter()
                .find(|n| n.id == *gate)
                .and_then(|n| match n.kind {
                    GateKind::SubCircuit { definition } => ws.definitions.get(&definition),
                    _ => None,
                });
            match next {
                Some(d) => doc = d,
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            out.entry(doc.id).or_default().insert(w.gate);
        }
    }
    out
}

/// The warnings of one circuit's parts.
fn check_parts(
    doc: &CircuitDocument,
    is_root: bool,
    lib: &CircuitLibrary,
    effect: &HashMap<Uuid, bool>,
    watched: Option<&HashSet<Uuid>>,
    out: &mut Vec<Diagnostic>,
) {
    let prefix = circuit_prefix(doc, is_root);
    let by_id: HashMap<Uuid, &DocNode> = doc.nodes.iter().map(|n| (n.id, n)).collect();
    // Which input pins are driven, which output pins are used, and the
    // parts that read each part's outputs.
    let mut driven: HashSet<(Uuid, u8)> = HashSet::new();
    let mut used: HashSet<(Uuid, u8)> = HashSet::new();
    let mut readers: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for w in &doc.wires {
        if by_id.contains_key(&w.from.node) && by_id.contains_key(&w.to.node) {
            driven.insert((w.to.node, w.to.pin));
            used.insert((w.from.node, w.from.pin));
            readers.entry(w.from.node).or_default().push(w.to.node);
        }
    }
    // Parts that reach something with an effect: backwards from the sinks
    // (and from chips that have an effect of their own).
    let mut writers: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for w in &doc.wires {
        writers.entry(w.to.node).or_default().push(w.from.node);
    }
    let mut live: HashSet<Uuid> = HashSet::new();
    let mut stack: Vec<Uuid> = Vec::new();
    for n in &doc.nodes {
        let chip_effect = matches!(&n.kind, GateKind::SubCircuit { definition }
            if effect.get(definition).copied().unwrap_or(false));
        let seen = watched.is_some_and(|w| w.contains(&n.id));
        if (is_effect(&n.kind, is_root) || chip_effect || seen) && live.insert(n.id) {
            stack.push(n.id);
        }
    }
    while let Some(id) = stack.pop() {
        for &w in writers.get(&id).into_iter().flatten() {
            if live.insert(w) {
                stack.push(w);
            }
        }
    }
    let consts: HashMap<Uuid, u64> = doc
        .nodes
        .iter()
        .filter_map(|n| match n.kind {
            GateKind::Const { value, .. } => Some((n.id, value)),
            _ => None,
        })
        .collect();
    let at = |n: &DocNode| {
        Some(Target {
            circuit: doc.id,
            gate: Some(n.id),
            wire: None,
        })
    };
    for n in &doc.nodes {
        // A readout inside a chip is not simulated there.
        if matches!(n.kind, GateKind::Display { .. }) && !is_root {
            continue;
        }
        let Some((ins, outs)) = lib.pins(&n.kind) else {
            continue;
        };
        let (in_names, out_names) = lib.pin_names(&n.kind);
        let what = describe(n, lib);
        let missing: Vec<usize> = (0..ins.len())
            .filter(|&i| !driven.contains(&(n.id, i as u8)))
            .collect();
        let unused: Vec<usize> = (0..outs.len())
            .filter(|&i| !used.contains(&(n.id, i as u8)))
            .collect();
        match &n.kind {
            // Ports are the circuit's pins to the world around it.
            GateKind::Input { .. } => {
                if unused.len() == outs.len() {
                    out.push(Diagnostic {
                        kind: Kind::UnusedPort,
                        message: format!("{prefix}{what} is not used by anything."),
                        target: at(n),
                    });
                }
                continue;
            }
            GateKind::Output { .. } => {
                if !missing.is_empty() {
                    out.push(Diagnostic {
                        kind: Kind::UnusedPort,
                        message: format!("{prefix}{what} is not driven: it reads 0."),
                        target: at(n),
                    });
                }
                continue;
            }
            GateKind::Display { .. } | GateKind::Screen { .. } | GateKind::Speaker { .. }
                if !ins.is_empty() && missing.len() == ins.len() =>
            {
                out.push(Diagnostic {
                    kind: Kind::UndrivenSink,
                    message: format!("{prefix}{what} has nothing driving it."),
                    target: at(n),
                });
                continue;
            }
            _ => {}
        }
        for &i in &missing {
            let pin = in_names.get(i).cloned().unwrap_or_else(|| format!("in{i}"));
            out.push(Diagnostic {
                kind: Kind::UnconnectedInput,
                message: format!("{prefix}input {pin} of {what} is not connected: it reads 0."),
                target: at(n),
            });
        }
        let dead = !live.contains(&n.id);
        let chip = matches!(n.kind, GateKind::SubCircuit { .. });
        if dead && outs.is_empty() && chip {
            // A chip with no outputs, in which nothing shows or plays.
            out.push(Diagnostic {
                kind: Kind::NoEffect,
                message: format!(
                    "{prefix}{what} has no effect: it has no outputs and nothing inside it shows or plays anything."
                ),
                target: at(n),
            });
        } else if dead && !outs.is_empty() {
            out.push(Diagnostic {
                kind: Kind::NoEffect,
                message: if unused.len() == outs.len() {
                    format!("{prefix}{what} has no effect: its output drives nothing.")
                } else {
                    format!("{prefix}{what} has no effect: nothing it drives reaches an output, screen or speaker.")
                },
                target: at(n),
            });
        } else if !outs.is_empty() && is_root {
            // Only in the open circuit: inside a chip an output nobody
            // reads (a carry, a latch's Qn) is the chip's normal shape.
            for &i in &unused {
                let pin = out_names
                    .get(i)
                    .cloned()
                    .unwrap_or_else(|| format!("out{i}"));
                out.push(Diagnostic {
                    kind: Kind::UnusedOutput,
                    message: format!("{prefix}output {pin} of {what} drives nothing."),
                    target: at(n),
                });
            }
        }
        if matches!(
            n.kind,
            GateKind::Not { .. }
                | GateKind::And { .. }
                | GateKind::Or { .. }
                | GateKind::Xor { .. }
                | GateKind::Nand { .. }
                | GateKind::Nor { .. }
                | GateKind::Xnor { .. }
        ) {
            for w in doc.wires.iter().filter(|w| w.to.node == n.id) {
                if let Some(value) = consts.get(&w.from.node) {
                    let pin = in_names
                        .get(w.to.pin as usize)
                        .cloned()
                        .unwrap_or_else(|| format!("in{}", w.to.pin));
                    out.push(Diagnostic {
                        kind: Kind::ConstantInput,
                        message: format!(
                            "{prefix}input {pin} of {what} is the constant {value}: the gate does a fixed job."
                        ),
                        target: Some(Target {
                            circuit: doc.id,
                            gate: Some(n.id),
                            wire: Some(w.id),
                        }),
                    });
                }
            }
        }
    }
}

/// The longest combinational path, when it is very long.
fn long_path(ws: &WorkspaceDocument, out: &mut Vec<Diagnostic>) {
    let Ok((design, map)) = design_map_of(ws) else {
        return;
    };
    let names = super::stats::gate_names(ws, &map);
    let depth = depth_of(&design, &names);
    if depth.levels < LONG_PATH_LEVELS {
        return;
    }
    let last = depth.path.last();
    let target = last.and_then(|step| locate(&map, step.at));
    out.push(Diagnostic {
        kind: Kind::LongPath,
        message: format!(
            "The longest combinational path is {} gate levels, from {} to {}.",
            depth.levels,
            depth
                .path
                .first()
                .map_or_else(|| "?".to_string(), |s| s.text()),
            last.map_or_else(|| "?".to_string(), |s| s.text()),
        ),
        target,
    });
}

/// The document circuit and part of a node of the design built by
/// [`design_map_of`].
fn locate(
    map: &DesignMap,
    at: (logi_sim::netlist::DefId, logi_sim::netlist::NodeId),
) -> Option<Target> {
    let (circuit, _) = map.defs.iter().find(|(_, d)| **d == at.0)?;
    let gate = map
        .nodes
        .get(circuit)?
        .iter()
        .find(|(_, n)| **n == at.1)
        .map(|(g, _)| *g)?;
    Some(Target {
        circuit: *circuit,
        gate: Some(gate),
        wire: None,
    })
}

#[cfg(test)]
mod tests;
