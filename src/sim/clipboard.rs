//! The clipboard: copy, cut, paste and duplicate of the selected parts
//! ([`ClipboardCommand`], sent by the editor's `Ctrl+C`, `Ctrl+X`,
//! `Ctrl+V` and `Ctrl+D`).
//!
//! ## What is copied
//!
//! The selected parts of the open circuit (the root, or the definition of
//! the open subcircuit view) as a small circuit ([`ClipContent`]): each
//! part with its kind and parameters, label, position, layer and
//! properties (a bound key, memory contents); the wires whose both ends
//! are selected (a wire to a part left out is dropped); every chip
//! definition those parts instance, with the definitions' stored tests;
//! and what a part carries outside the save format: the value an input
//! drives and a readout's format. A chip copies as an instance of its
//! definition.
//!
//! ## Where it lives
//!
//! The in-game [`Clipboard`] keeps the last copy for the session, across
//! workspaces and views. A copy also writes it as text to the system
//! clipboard (a version 5 workspace, `docs/save-format.md`, whose root is
//! the copied parts; the editor does the writing, see
//! `crate::editor::clipboard`), and a paste reads the system clipboard
//! first where the editor can (natively): text that is a workspace and is
//! not the clipboard's own copy is parsed and checked
//! ([`ClipContent::from_text`]), and pasted only when it is valid; text
//! that is not a workspace is ignored and the in-game copy pasted.
//!
//! ## Pasting
//!
//! A paste is one edit, one undo step: every part and wire is spawned in
//! the frame. From the keyboard with the pointer over the canvas, the copy
//! lands at the pointer: the middle of its parts' bounding box goes there,
//! moved by whole grid steps so parts on the grid stay on it
//! ([`cursor_offset`]); pasting again at the same place cascades one step
//! ([`PASTE_STEP`]) down and right each time. Otherwise (the pointer is
//! off the canvas) the copy lands one step down and right of where it was
//! copied, the next paste of the same copy one step further (after a cut,
//! the first paste goes back where the parts were). The pasted parts become the selection, ready to
//! be dragged as a group. Parts get new ids; ports (inputs, outputs,
//! readouts) whose label the circuit already has get the next free
//! `"label n"`, since labels name a chip's pins. A chip this workspace
//! has in another version keeps its version; the pasted wires on it follow
//! their ports (by port id, else by name and width, as a refresh does),
//! and those whose port it lacks are dropped, with a toast. Duplicate is a copy and
//! a paste one step away that leaves the clipboard alone.
//!
//! Cut, paste and duplicate are edits: refused in a read-only demo, with
//! the usual toast. Copy is not: a demo's parts can be copied into the
//! player's own workspace.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use uuid::Uuid;

use super::document::{
    CircuitDocument, CircuitLibrary, CircuitTests, DocNode, Incoming, WorkspaceDocument,
};
use super::view::{CircuitView, InstanceViewItem, PinRemap};
use super::{
    ActiveCircuit, AuthoringFeedback, DisplayConfig, DocumentQueries, GateIdentity, GateKind,
    GateType, InputDrive, MultiSelection, RegisterDefinitions, RootItems, SelectedGate,
    WireEndpoints, WorkspaceRevision, WorkspaceTests, spawn_gate, spawn_wire,
};

/// The name of the circuit a copy is written as.
pub const CLIPBOARD_NAME: &str = "Gate Quest clipboard";

/// How far a paste lands from where its parts were copied (a multiple of
/// the snap grid, so pasted parts stay on it).
pub const PASTE_STEP: Vec2 = Vec2::new(30.0, -30.0);

/// The longest clipboard text that is read (bytes).
pub const MAX_CLIPBOARD_TEXT: usize = 8 * 1024 * 1024;

/// The most parts a pasted text may hold.
pub const MAX_PASTED_PARTS: usize = 20_000;

/// The largest coordinate a pasted part may have.
const MAX_COORDINATE: f32 = 1.0e6;

/// A clipboard action of the player on the selection (the parts, by
/// entity) or the clipboard.
#[derive(Message, Debug, Clone, PartialEq)]
pub enum ClipboardCommand {
    Copy(Vec<Entity>),
    /// Copy, then delete the parts (with every wire on them).
    Cut(Vec<Entity>),
    /// Paste the parts again one step away, leaving the clipboard alone.
    Duplicate(Vec<Entity>),
    /// Paste the clipboard. `system_text` is what the system clipboard
    /// held, when the editor could read it; `at` is the pointer on the
    /// canvas (world coordinates), where the copy lands, if it is there.
    Paste {
        system_text: Option<String>,
        at: Option<Vec2>,
    },
}

/// What a part carries that the save format does not.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PartExtras {
    /// The value an input drives.
    pub drive: Option<u64>,
    /// A readout's format.
    pub display: Option<DisplayConfig>,
}

/// Copied parts (see the module docs).
#[derive(Debug, Clone, PartialEq)]
pub struct ClipContent {
    /// The parts and the wires between them, with the ids and positions
    /// they had.
    pub circuit: CircuitDocument,
    /// Every definition the parts instance, directly or not.
    pub definitions: HashMap<Uuid, Arc<CircuitDocument>>,
    /// The stored tests of those definitions.
    pub tests: CircuitTests,
    /// By part id.
    pub extras: HashMap<Uuid, PartExtras>,
}

impl ClipContent {
    pub fn is_empty(&self) -> bool {
        self.circuit.nodes.is_empty()
    }

    /// The parts `selection` of `circuit` and the wires between them.
    pub fn of(
        circuit: &CircuitDocument,
        selection: &HashSet<Uuid>,
        library: &CircuitLibrary,
        tests: &CircuitTests,
    ) -> Self {
        let mut copy = CircuitDocument::new(CLIPBOARD_NAME);
        copy.nodes = circuit
            .nodes
            .iter()
            .filter(|n| selection.contains(&n.id))
            .cloned()
            .collect();
        copy.wires = circuit
            .wires
            .iter()
            .filter(|w| selection.contains(&w.from.node) && selection.contains(&w.to.node))
            .cloned()
            .collect();
        let definitions = library.reachable_from(&copy);
        let tests = tests
            .iter()
            .filter(|(id, t)| definitions.contains_key(id) && !t.is_empty())
            .map(|(id, t)| (*id, t.clone()))
            .collect();
        Self {
            circuit: copy,
            definitions,
            tests,
            extras: HashMap::new(),
        }
    }

    /// The copy as the text of a version 5 workspace, or `None` when it
    /// cannot be written.
    pub fn to_text(&self) -> Option<String> {
        let workspace = WorkspaceDocument {
            root: self.circuit.clone(),
            definitions: self.definitions.clone(),
            tests: self.tests.clone(),
            // A copy carries parts, not the analyzer's traces.
            watches: Vec::new(),
            // A copy carries parts, not the transport's rate.
            tick_rate: None,
        };
        crate::editor::workspace::workspace_to_json(CLIPBOARD_NAME, &workspace).ok()
    }

    /// Read clipboard text: a version 5 workspace whose root holds the
    /// parts. Nothing in it is trusted: besides the checks of a workspace
    /// file (format, definitions present, no chip containing itself,
    /// labelled ports), every part's parameters, position and pins, and
    /// every wire, are checked.
    pub fn from_text(text: &str) -> Result<Self, String> {
        if text.len() > MAX_CLIPBOARD_TEXT {
            return Err("it is too large".into());
        }
        let version = serde_json::from_str::<serde_json::Value>(text)
            .map_err(|e| format!("it is not valid JSON ({e})"))?
            .get("version")
            .and_then(serde_json::Value::as_u64);
        let workspace_version = u64::from(crate::editor::workspace::WORKSPACE_VERSION);
        if version != Some(workspace_version) {
            return Err(format!(
                "only the version {workspace_version} form of the save format is pasted"
            ));
        }
        let workspace = crate::editor::workspace::parse_workspace_text(CLIPBOARD_NAME, text)
            .map_err(|e| e.to_string())?;
        let library = CircuitLibrary {
            definitions: workspace.definitions.clone(),
        };
        let root = &workspace.root;
        if root.nodes.is_empty() {
            return Err("it holds no parts".into());
        }
        if root.nodes.len() > MAX_PASTED_PARTS {
            return Err(format!("it holds more than {MAX_PASTED_PARTS} parts"));
        }
        for circuit in std::iter::once(root).chain(workspace.definitions.values().map(|d| &**d)) {
            check_circuit(circuit, &library)?;
        }
        for node in &root.nodes {
            let ok = |v: f32| v.is_finite() && v.abs() <= MAX_COORDINATE;
            if !ok(node.x) || !ok(node.y) {
                return Err(format!(
                    "a {} is out of the canvas",
                    node.kind.display_name()
                ));
            }
        }
        let tests = workspace.kept_tests();
        Ok(Self {
            circuit: workspace.root,
            definitions: workspace.definitions,
            tests,
            extras: HashMap::new(),
        })
    }
}

/// The offset that puts the middle of `content`'s parts at `at`, in
/// whole grid steps ([`SNAP`](super::layout::SNAP)).
pub fn cursor_offset(content: &ClipContent, at: Vec2) -> Vec2 {
    let positions: Vec<Vec2> = content
        .circuit
        .nodes
        .iter()
        .map(|n| Vec2::new(n.x, n.y))
        .collect();
    if positions.is_empty() {
        return Vec2::ZERO;
    }
    let step = super::layout::SNAP;
    ((at - super::arrange::middle(&positions)) / step).round() * step
}

/// Whether `text` is meant as a circuit (a Gate Quest workspace), valid or
/// not: other text on the system clipboard is not for the canvas.
pub fn looks_like_circuit_text(text: &str) -> bool {
    text.trim_start().starts_with('{') && text.contains(crate::editor::workspace::WORKSPACE_FORMAT)
}

/// The checks of one circuit of a pasted text: unique ids, parameters,
/// wires between pins that exist and have the same width, one wire into
/// an input pin.
fn check_circuit(circuit: &CircuitDocument, library: &CircuitLibrary) -> Result<(), String> {
    let mut nodes: HashMap<Uuid, &DocNode> = HashMap::new();
    for node in &circuit.nodes {
        if nodes.insert(node.id, node).is_some() {
            return Err("two parts share an id".into());
        }
        node.kind
            .check()
            .map_err(|e| format!("a {} is not valid: {e}", node.kind.display_name()))?;
    }
    let mut wire_ids = HashSet::new();
    let mut sinks = HashSet::new();
    for wire in &circuit.wires {
        if !wire_ids.insert(wire.id) {
            return Err("two wires share an id".into());
        }
        let (Some(from), Some(to)) = (nodes.get(&wire.from.node), nodes.get(&wire.to.node)) else {
            return Err("a wire leads to a part that is not there".into());
        };
        let (Some((_, outs)), Some((ins, _))) = (library.pins(&from.kind), library.pins(&to.kind))
        else {
            return Err("a part's pins are unknown".into());
        };
        let (Some(a), Some(b)) = (
            outs.get(usize::from(wire.from.pin)),
            ins.get(usize::from(wire.to.pin)),
        ) else {
            return Err("a wire leads to a pin that is not there".into());
        };
        if a != b {
            return Err("a wire joins pins of different widths".into());
        }
        if !sinks.insert((wire.to.node, wire.to.pin)) {
            return Err("two wires drive one input pin".into());
        }
    }
    Ok(())
}

/// The in-game clipboard (see the module docs).
#[derive(Resource, Debug, Default)]
pub struct Clipboard {
    content: Option<ClipContent>,
    /// Steps of [`PASTE_STEP`] the next paste goes from the copied parts.
    next_paste: u32,
    /// The last paste at the pointer: its offset before cascading, and
    /// the pastes made there.
    at_pointer: Option<(Vec2, u32)>,
    /// Text for the system clipboard, taken by the editor.
    pub outgoing: Option<String>,
    /// The last text the clipboard wrote to the system clipboard or read
    /// from it: the system clipboard holding it holds the in-game copy.
    known_text: Option<String>,
}

impl Clipboard {
    pub fn content(&self) -> Option<&ClipContent> {
        self.content.as_ref()
    }

    pub fn is_empty(&self) -> bool {
        self.content.is_none()
    }

    /// Keep `content` (a copy, or a cut when `cut`), and offer it to the
    /// system clipboard.
    fn keep(&mut self, content: ClipContent, cut: bool) {
        let text = content.to_text();
        self.known_text.clone_from(&text);
        self.outgoing = text;
        self.content = Some(content);
        self.next_paste = u32::from(!cut);
        self.at_pointer = None;
    }

    /// The offset of the next paste of `content` (see the module docs):
    /// at the pointer `at` when there is one, else from where it was
    /// copied. Call [`Self::pasted`] with it once the paste is made.
    fn paste_offset(&self, content: &ClipContent, at: Option<Vec2>) -> Vec2 {
        match at {
            Some(at) => {
                let base = cursor_offset(content, at);
                let again = match self.at_pointer {
                    Some((last, n)) if last == base => n,
                    _ => 0,
                };
                base + PASTE_STEP * again as f32
            }
            None => PASTE_STEP * self.next_paste as f32,
        }
    }

    /// A paste of `content` at the pointer `at` (or not) was made.
    fn pasted(&mut self, content: &ClipContent, at: Option<Vec2>) {
        match at {
            Some(at) => {
                let base = cursor_offset(content, at);
                let n = match self.at_pointer {
                    Some((last, n)) if last == base => n + 1,
                    _ => 1,
                };
                self.at_pointer = Some((base, n));
            }
            None => self.next_paste += 1,
        }
    }

    /// What a paste pastes: the system clipboard's circuit when it holds
    /// one that is not the in-game copy (it then becomes the in-game
    /// copy), else the in-game copy. An error when the system clipboard
    /// holds circuit text that is not valid.
    fn take_system_text(&mut self, system_text: Option<&str>) -> Result<(), String> {
        let Some(text) = system_text.filter(|t| looks_like_circuit_text(t)) else {
            return Ok(());
        };
        if self.known_text.as_deref() == Some(text) {
            return Ok(());
        }
        let content = ClipContent::from_text(text)?;
        self.known_text = Some(text.to_owned());
        self.content = Some(content);
        self.next_paste = 1;
        self.at_pointer = None;
        Ok(())
    }
}

/// The open circuit's parts and wires, and what a clipboard action needs
/// around them.
#[derive(SystemParam)]
pub struct ClipboardWorld<'w, 's> {
    commands: Commands<'w, 's>,
    active: Res<'w, ActiveCircuit>,
    view: Res<'w, CircuitView>,
    library: ResMut<'w, CircuitLibrary>,
    tests: Option<ResMut<'w, WorkspaceTests>>,
    revision: ResMut<'w, WorkspaceRevision>,
    feedback: ResMut<'w, AuthoringFeedback>,
    open: DocumentQueries<'w, 's>,
    root: DocumentQueries<'w, 's, RootItems>,
    gates: Query<
        'w,
        's,
        (
            &'static GateIdentity,
            &'static GateType,
            Option<&'static InputDrive>,
            Option<&'static DisplayConfig>,
        ),
    >,
    wires: Query<'w, 's, (Entity, &'static WireEndpoints)>,
    selected: Option<ResMut<'w, SelectedGate>>,
    multi: Option<ResMut<'w, MultiSelection>>,
    register: MessageWriter<'w, RegisterDefinitions>,
}

impl ClipboardWorld<'_, '_> {
    fn circuit_id(&self) -> Uuid {
        self.view.definition().unwrap_or(self.active.uuid)
    }

    /// The parts `selection` of the open circuit, or `None` when none of
    /// them is a part of it.
    fn copy(&self, selection: &[Entity]) -> Option<ClipContent> {
        let mut ids = HashSet::new();
        let mut extras = HashMap::new();
        for &entity in selection {
            let Ok((id, _, drive, display)) = self.gates.get(entity) else {
                continue;
            };
            ids.insert(id.uuid);
            extras.insert(
                id.uuid,
                PartExtras {
                    drive: drive.map(|d| d.value),
                    display: display.copied(),
                },
            );
        }
        if ids.is_empty() {
            return None;
        }
        let circuit = self.open.document(self.circuit_id(), String::new());
        let empty = CircuitTests::new();
        let tests = self.tests.as_deref().map_or(&empty, |t| &t.0);
        let mut content = ClipContent::of(&circuit, &ids, &self.library, tests);
        content.extras = extras;
        Some(content)
    }

    /// Delete the parts `selection` with every wire on them.
    fn delete(&mut self, selection: &[Entity]) {
        let mut ids = HashSet::new();
        for &entity in selection {
            if let Ok((id, ..)) = self.gates.get(entity) {
                ids.insert(id.uuid);
                self.commands.entity(entity).despawn();
            }
        }
        for (wire, ep) in &self.wires {
            if ids.contains(&ep.source_gate) || ids.contains(&ep.sink_gate) {
                self.commands.entity(wire).despawn();
            }
        }
        if let Some(selected) = self.selected.as_mut() {
            selected.0 = None;
        }
        if let Some(multi) = self.multi.as_mut() {
            multi.clear();
        }
        self.revision.mark_dirty();
    }

    /// Paste `content` moved by `offset` into the open circuit and select
    /// it. Refused (with the reason) when a chip would contain itself or
    /// a chip would get too many ports.
    fn paste(&mut self, content: &ClipContent, offset: Vec2) -> Result<(), String> {
        // The definitions: one the workspace uses in another version
        // stays as it is here (and the player is asked, as when placing a
        // chip from the catalog); the others come in, replacing whatever
        // the library keeps under their id that the workspace does not
        // use (a chip of a workspace opened earlier).
        let root = self.root.document(self.active.uuid, String::new());
        let mut merged = CircuitLibrary {
            definitions: self.library.reachable_from(&root),
        };
        let report = merged.merge(&content.definitions);
        if !report.added.is_empty()
            && let Some(cycle) = merged.find_cycle()
        {
            let name = merged
                .get(cycle)
                .map_or_else(String::new, |d| d.name.clone());
            return Err(format!("\"{name}\" would contain itself."));
        }
        let chain = self.view.circuit_chain(self.active.uuid);
        let mut placed: Vec<Uuid> = content
            .circuit
            .instanced_definitions()
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        placed.sort();
        for definition in placed {
            if merged.get(definition).is_none() {
                return Err(format!("unknown chip definition {definition}."));
            }
            let refused = chain
                .iter()
                .rev()
                .find_map(|into| merged.recursion_error(definition, *into, &self.active.name));
            if let Some(message) = refused {
                return Err(message);
            }
        }
        let circuit = self.open.document(self.circuit_id(), String::new());
        // Inside a chip, a port is a pin of every placement.
        if !self.view.is_root() {
            for (input, what) in [(true, "inputs"), (false, "outputs")] {
                let side = |kind: &GateKind| match kind {
                    GateKind::Input { .. } => input,
                    GateKind::Output { .. } => !input,
                    _ => false,
                };
                let have = circuit.nodes.iter().filter(|n| side(&n.kind)).count();
                let adds = content
                    .circuit
                    .nodes
                    .iter()
                    .filter(|n| side(&n.kind))
                    .count();
                if adds > 0 && have + adds > super::chip::MAX_CHIP_PINS {
                    return Err(format!(
                        "a chip has at most {} {what} (a wire could not reach more).",
                        super::chip::MAX_CHIP_PINS
                    ));
                }
            }
        }

        // Committed from here on.
        //
        // A chip this workspace keeps in another version may number its
        // pins differently (ports are numbered in label order): the wires
        // on it follow their ports, in the pasted parts and inside every
        // definition the paste adds, and those whose port it does not
        // have are dropped and reported.
        let mut conflicts: Vec<Uuid> = report.conflicts.iter().map(|(id, _)| *id).collect();
        conflicts.sort();
        let remaps: Vec<(Uuid, String, PinRemap)> = conflicts
            .into_iter()
            .filter_map(|id| {
                let kept = self.library.get(id)?;
                let remap = PinRemap::between(content.definitions.get(&id)?, kept)?;
                Some((id, kept.name.clone(), remap))
            })
            .collect();
        let mut notes = Vec::new();
        let mut follow = |doc: &CircuitDocument, inside: Option<&str>| {
            let mut out: Option<CircuitDocument> = None;
            for (id, chip, remap) in &remaps {
                if let Some((renumbered, ports)) = remap.apply(*id, out.as_ref().unwrap_or(doc)) {
                    if let Some(note) = dropped_note(&ports, chip, inside) {
                        notes.push(note);
                    }
                    out = Some(renumbered);
                }
            }
            out
        };
        let mut definitions = content.definitions.clone();
        let mut added = report.added.clone();
        added.sort();
        for id in added {
            let Some(def) = definitions.get(&id).cloned() else {
                continue;
            };
            if let Some(renumbered) = follow(&def, Some(&def.name)) {
                definitions.insert(id, Arc::new(renumbered));
            }
        }
        let pasted =
            follow(&content.circuit, None).map_or(Cow::Borrowed(&content.circuit), Cow::Owned);

        for id in &report.added {
            self.library.replace(Arc::clone(&definitions[id]));
        }
        if let Some(tests) = self.tests.as_mut() {
            for id in &report.added {
                if let Some(t) = content.tests.get(id)
                    && !tests.0.contains_key(id)
                {
                    tests.0.insert(*id, t.clone());
                }
            }
        }
        // A newer (or diverged) copy: ask whether to refresh, as placing
        // it from the catalog does. An older one is just not taken (the
        // toast below says what that did to the pasted wires).
        if report
            .conflicts
            .iter()
            .any(|(_, how)| matches!(how, Incoming::Newer | Incoming::Diverged))
        {
            self.register.write(RegisterDefinitions {
                definitions: content.definitions.clone(),
            });
        }
        let mut labels: HashSet<String> = circuit
            .nodes
            .iter()
            .filter(|n| n.kind.is_port())
            .filter_map(|n| n.label.clone())
            .collect();
        let circuit_id = self.circuit_id();
        let in_view = !self.view.is_root();
        let mut ids: HashMap<Uuid, Uuid> = HashMap::new();
        let mut spawned = Vec::new();
        for node in &content.circuit.nodes {
            let mut new = node.clone();
            new.id = Uuid::new_v4();
            new.x += offset.x;
            new.y += offset.y;
            if new.kind.is_port()
                && let Some(label) = new.label.take()
            {
                let label = unique_label(&label, &labels);
                labels.insert(label.clone());
                new.label = Some(label);
            }
            ids.insert(node.id, new.id);
            let entity = spawn_gate(&mut self.commands, &new, circuit_id);
            let mut e = self.commands.entity(entity);
            if in_view {
                e.insert(InstanceViewItem);
            }
            let extras = content.extras.get(&node.id).copied().unwrap_or_default();
            if let (Some(value), true) = (extras.drive, new.kind.is_input()) {
                let width = new.kind.width().unwrap_or(64);
                e.insert(InputDrive {
                    value: value & logi_sim::netlist::mask(width),
                });
            }
            if let (Some(display), GateKind::Display { .. }) = (extras.display, &new.kind) {
                e.insert(display);
            }
            spawned.push(entity);
        }
        let mut dropped = 0usize;
        let kinds: HashMap<Uuid, &GateKind> = content
            .circuit
            .nodes
            .iter()
            .map(|n| (n.id, &n.kind))
            .collect();
        for wire in &pasted.wires {
            let (Some(&from), Some(&to)) = (ids.get(&wire.from.node), ids.get(&wire.to.node))
            else {
                continue;
            };
            // The pins as this workspace's definitions have them.
            let width = |node: Uuid, pin: u8, output: bool| {
                let (ins, outs) = self.library.pins(kinds[&node])?;
                let pins = if output { outs } else { ins };
                pins.get(usize::from(pin)).copied()
            };
            let fits = match (
                width(wire.from.node, wire.from.pin, true),
                width(wire.to.node, wire.to.pin, false),
            ) {
                (Some(a), Some(b)) => a == b,
                _ => false,
            };
            if !fits {
                dropped += 1;
                continue;
            }
            let mut new = wire.clone();
            new.id = Uuid::new_v4();
            new.from.node = from;
            new.to.node = to;
            let entity = spawn_wire(&mut self.commands, &new, circuit_id);
            if in_view {
                self.commands.entity(entity).insert(InstanceViewItem);
            }
        }
        if let Some(selected) = self.selected.as_mut() {
            selected.0 = spawned.first().copied();
        }
        if let Some(multi) = self.multi.as_mut() {
            multi.clear();
            if spawned.len() > 1 {
                for &e in &spawned {
                    multi.insert(e);
                }
            }
        }
        if dropped > 0 {
            notes.push(format!(
                "Pasted without {dropped} wire(s): this workspace's version of a chip has \
                 other pins."
            ));
        }
        self.feedback.message = (!notes.is_empty()).then(|| notes.join(" "));
        self.revision.mark_dirty();
        Ok(())
    }
}

/// The toast for wires a paste dropped because this workspace's version
/// of `chip` has no port of their name (`inside` a pasted definition, or
/// among the pasted parts).
fn dropped_note(ports: &[String], chip: &str, inside: Option<&str>) -> Option<String> {
    if ports.is_empty() {
        return None;
    }
    let mut names: Vec<String> = ports.iter().map(|p| format!("\"{p}\"")).collect();
    names.sort();
    names.dedup();
    let place = inside.map_or_else(String::new, |d| format!(" inside \"{d}\""));
    Some(format!(
        "Pasted without {} wire(s) to {}{place}: this workspace's \"{chip}\" has no such port.",
        ports.len(),
        names.join(", ")
    ))
}

/// `label`, or the next free `"label n"` when `taken` has it.
pub fn unique_label(label: &str, taken: &HashSet<String>) -> String {
    if !taken.contains(label) {
        return label.to_owned();
    }
    let base = match label.rsplit_once(' ') {
        Some((base, n)) if !base.is_empty() && n.parse::<u32>().is_ok() => base,
        _ => label,
    };
    (2u32..)
        .map(|n| format!("{base} {n}"))
        .find(|l| !taken.contains(l))
        .expect("a free label")
}

/// Apply [`ClipboardCommand`]s (see the module docs). Sounds: `Copy` for
/// a copy, cut or duplicate, `Paste` for a paste; nothing for an action
/// that did nothing or was refused (a refusal has its toast).
pub fn apply_clipboard_system(
    mut events: MessageReader<ClipboardCommand>,
    mut clipboard: ResMut<Clipboard>,
    mut world: ClipboardWorld,
    mut sfx: crate::audio::Sfx,
) {
    for command in events.read() {
        match command {
            ClipboardCommand::Copy(selection) => {
                if let Some(content) = world.copy(selection) {
                    clipboard.keep(content, false);
                    sfx.play(crate::audio::SoundId::Copy);
                }
            }
            ClipboardCommand::Cut(selection) => {
                let Some(content) = world.copy(selection) else {
                    continue;
                };
                if world.active.refuse_edit(&mut world.feedback) {
                    continue;
                }
                clipboard.keep(content, true);
                world.delete(selection);
                sfx.play(crate::audio::SoundId::Copy);
            }
            ClipboardCommand::Duplicate(selection) => {
                let Some(content) = world.copy(selection) else {
                    continue;
                };
                if world.active.refuse_edit(&mut world.feedback) {
                    continue;
                }
                match world.paste(&content, PASTE_STEP) {
                    Ok(()) => sfx.play(crate::audio::SoundId::Copy),
                    Err(e) => world.feedback.refuse(format!("Cannot duplicate: {e}")),
                }
            }
            ClipboardCommand::Paste { system_text, at } => {
                if world.active.refuse_edit(&mut world.feedback) {
                    continue;
                }
                if let Err(e) = clipboard.take_system_text(system_text.as_deref()) {
                    world.feedback.refuse(format!(
                        "Cannot paste: the clipboard holds a circuit that is not valid ({e})."
                    ));
                    continue;
                }
                let Some(content) = clipboard.content.clone() else {
                    world.feedback.message =
                        Some("Nothing to paste: copy some parts first.".into());
                    continue;
                };
                let offset = clipboard.paste_offset(&content, *at);
                match world.paste(&content, offset) {
                    Ok(()) => {
                        clipboard.pasted(&content, *at);
                        sfx.play(crate::audio::SoundId::Paste);
                    }
                    Err(e) => world.feedback.refuse(format!("Cannot paste: {e}")),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_get_the_next_free_number() {
        let taken: HashSet<String> = ["A", "Input 1", "Input 2", "B 3"]
            .into_iter()
            .map(String::from)
            .collect();
        assert_eq!(unique_label("C", &taken), "C");
        assert_eq!(unique_label("A", &taken), "A 2");
        assert_eq!(unique_label("Input 1", &taken), "Input 3");
        assert_eq!(unique_label("B 3", &taken), "B 2");
    }

    #[test]
    fn only_workspace_text_is_taken_for_a_circuit() {
        assert!(!looks_like_circuit_text("hello"));
        assert!(!looks_like_circuit_text("{\"a\": 1}"));
        assert!(looks_like_circuit_text(
            "  {\"format\": \"gatequest-workspace\"}"
        ));
    }
}
