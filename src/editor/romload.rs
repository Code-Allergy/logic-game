//! Loading memory contents and NES and Game Boy cartridges from files,
//! in the game.
//!
//! - **A memory's contents:** the inspector of a selected `Rom` (or a
//!   `Ram2`, whose `init` holds its initial contents) has "Load from
//!   file…". The file's bytes become words as `memfile` cuts a binary
//!   image for the MCP tools: each word takes as many bytes as its width
//!   needs (⌈w/8⌉: one for widths up to 8, two up to 16, ...), least
//!   significant byte first. Bits above the width are dropped, words past
//!   the end of the address space are cut (both reported), a short last
//!   word gets zero high bytes, and addresses after the file's last word
//!   read 0. "Skip" drops that many leading bytes (a 16-byte iNES
//!   header, say). The new contents go through [`SetGateKind`], as any
//!   edit of the part: one undo step, saved with the workspace, and a
//!   running simulation picks a ROM's new contents up at once (a RAM's
//!   `init` at the next reset).
//! - **A cartridge:** when the open workspace is the NES console (see
//!   [`super::cartridge`]) or the Game Boy (see [`super::gb_cartridge`]),
//!   the Library drawer offers "Insert cartridge…", which does what
//!   `nes/gen/cartridge.py insert` or `gb/gen/cartridge.py insert` does
//!   (and sets the `vertical` input for NROM), and resets the console
//!   once the simulation runs the new cartridge (a cartridge swap is a
//!   power cycle; it also loads the NES CHR memory's new `init`). The
//!   file is recognised by its contents (an iNES header, or a Game Boy
//!   cartridge header): one for the other console is refused, saying
//!   which workspace takes it ([`Slot::plan`]).
//!
//! Where files come from: natively, a path typed into the inspector or
//! the drawer, or a file dropped on the window (Bevy's
//! [`FileDragAndDrop`]); in the browser, a hidden `<input type="file">`
//! (read with a `FileReader`, off the frame) or a file dropped on the
//! page. Every file arrives in one inbox ([`deliver`]) and is applied by
//! [`apply_picked_files_system`]. A dropped file goes into the cartridge
//! slot when it is a cartridge (iNES or Game Boy) and a console is open,
//! else into the selected memory.

use std::sync::Mutex;

use bevy::prelude::*;
use bevy::window::FileDragAndDrop;
use uuid::Uuid;

use super::cartridge::{self, Console, Insertion};
use super::gb_cartridge::{self, GbConsole};
use crate::mcp::memfile;
use crate::sim::bridge::sync_design_system;
use crate::sim::{
    ActiveCircuit, AuthoringFeedback, CircuitLibrary, CircuitView, GateIdentity, GateKind,
    GateLabel, GateType, InputDrive, InstanceViewItem, SelectedGate, SetGateKind, SimBridge,
    SimDiagnostics, WorkspaceRevision, apply_set_kind_system,
};

/// What a file is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileTarget {
    /// The contents of the memory part `gate` (in the open view), after
    /// skipping `skip` bytes.
    Memory { gate: Uuid, skip: usize },
    /// The open console's cartridge slot (NES or Game Boy).
    Cartridge,
    /// Dropped on the window: the cartridge slot for a cartridge file in
    /// a console, else the selected memory.
    Dropped,
}

/// A file read for a [`FileTarget`].
#[derive(Debug, Clone)]
pub struct PickedFile {
    pub target: FileTarget,
    /// The file's name (for messages).
    pub name: String,
    pub bytes: Result<Vec<u8>, String>,
}

/// Files read and not yet applied. A static, not a resource: the browser
/// delivers them from its own callbacks, outside any system.
static INBOX: Mutex<Vec<PickedFile>> = Mutex::new(Vec::new());

/// Hand a read file to the game (applied in the next frame).
pub fn deliver(file: PickedFile) {
    INBOX.lock().unwrap_or_else(|e| e.into_inner()).push(file);
}

/// Files handed to this app directly (tests; the [`deliver`]ed ones
/// come through the static inbox), applied with them.
#[derive(Resource, Debug, Default)]
pub struct PickedFiles(pub Vec<PickedFile>);

fn take_delivered() -> Vec<PickedFile> {
    std::mem::take(&mut *INBOX.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Read the file at `path` (natively) for `target`.
#[cfg(not(target_arch = "wasm32"))]
pub fn read_path(target: FileTarget, path: &std::path::Path) {
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into(),
    );
    let bytes = std::fs::metadata(path)
        .and_then(|m| {
            if m.len() > memfile::MAX_BYTES {
                Err(std::io::Error::other(format!(
                    "{} bytes is more than the {} MiB a memory file may be",
                    m.len(),
                    memfile::MAX_BYTES >> 20
                )))
            } else {
                std::fs::read(path)
            }
        })
        .map_err(|e| format!("cannot read {}: {e}", path.display()));
    deliver(PickedFile {
        target,
        name,
        bytes,
    });
}

/// Ask the browser for a file for `target` (the file picker opens; the
/// file arrives later, read off the frame).
#[cfg(target_arch = "wasm32")]
pub fn pick(target: FileTarget) {
    web::pick(target);
}

/// Whether files come from a picker (the browser) or a typed path.
pub const HAS_PICKER: bool = cfg!(target_arch = "wasm32");

// ─────────────────────────────────────────────────────────────────────────────
// Memory contents
// ─────────────────────────────────────────────────────────────────────────────

/// A memory part's address bits and word width, and whether it is a ROM
/// (else a `Ram2`, whose `init` is filled). `None` for other parts.
pub fn memory_geometry(kind: &GateKind) -> Option<(u8, u8, bool)> {
    match kind {
        GateKind::Rom { addr_bits, w, .. } => Some((*addr_bits, *w, true)),
        GateKind::Ram2 { addr_bits, w, .. } => Some((*addr_bits, *w, false)),
        _ => None,
    }
}

/// How many words a memory part's file contents set (without copying).
pub fn loaded_words(kind: &GateKind) -> usize {
    match kind {
        GateKind::Rom { contents, .. } => contents.len(),
        GateKind::Ram2 { init, .. } => init.len(),
        _ => 0,
    }
}

/// Words for a memory of `2^addr_bits` words of `width` bits from a
/// binary image, after skipping `skip` bytes (see the module docs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fill {
    pub words: Vec<u64>,
    /// Bytes per word.
    pub word_bytes: usize,
    /// Words past the end of the address space, cut.
    pub cut: usize,
    /// Words with bits above the width, dropped.
    pub masked: usize,
    /// The last word was short (its high bytes are 0).
    pub padded: bool,
}

pub fn fill(bytes: &[u8], width: u8, addr_bits: u8, skip: usize) -> Result<Fill, String> {
    let Some(bytes) = bytes.get(skip..) else {
        return Err(format!(
            "skip is {skip} bytes, but the file has only {}",
            bytes.len()
        ));
    };
    let word_bytes = memfile::width_bytes(width);
    let mut words = memfile::binary_words(bytes, word_bytes, false);
    let room = 1usize << addr_bits.min(40);
    let cut = words.len().saturating_sub(room);
    words.truncate(room);
    let mask = logi_sim::netlist::mask(width);
    let mut masked = 0;
    for w in &mut words {
        if *w & !mask != 0 {
            masked += 1;
            *w &= mask;
        }
    }
    Ok(Fill {
        padded: !bytes.len().is_multiple_of(word_bytes) && cut == 0,
        words,
        word_bytes,
        cut,
        masked,
    })
}

/// `kind` (a ROM or `Ram2`) with the file's words as its contents, and
/// what to tell the player.
pub fn load_memory(
    kind: &GateKind,
    label: &str,
    name: &str,
    bytes: &[u8],
    skip: usize,
) -> Result<(GateKind, String), String> {
    let Some((addr_bits, w, rom)) = memory_geometry(kind) else {
        return Err(format!(
            "{label} is a {}; only a ROM or a dual-port RAM takes contents from a file",
            kind.display_name()
        ));
    };
    let f = fill(bytes, w, addr_bits, skip)?;
    let n = f.words.len();
    let mut kind = kind.clone();
    match &mut kind {
        GateKind::Rom { contents, .. } => *contents = f.words,
        GateKind::Ram2 { init, .. } => *init = f.words,
        _ => unreachable!("a memory"),
    }
    let order = if f.word_bytes == 1 {
        "a byte a word".to_string()
    } else {
        format!("{} bytes a word, low byte first", f.word_bytes)
    };
    let mut message = format!("Loaded {name} into {label}: {n} words ({order})");
    if skip > 0 {
        message.push_str(&format!(", after skipping {skip} bytes"));
    }
    message.push('.');
    if f.cut > 0 {
        message.push_str(&format!(
            " {} words past its {} were cut.",
            f.cut,
            1usize << addr_bits
        ));
    }
    if f.masked > 0 {
        message.push_str(&format!(
            " {} words had bits above its {w} bits, dropped.",
            f.masked
        ));
    }
    if f.padded {
        message.push_str(" The last word was short (zero-filled).");
    }
    if !rom {
        message.push_str(" These are its initial contents: Reset to load them.");
    }
    Ok((kind, message))
}

// ─────────────────────────────────────────────────────────────────────────────
// Systems
// ─────────────────────────────────────────────────────────────────────────────

/// The reset that follows a cartridge swap, once the simulation runs the
/// new cartridge.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum CartridgeReset {
    #[default]
    Idle,
    /// Inserted this frame: wait for the design to be sent.
    Armed,
    /// Reset when the engine runs this design revision (or a later one).
    Waiting(u64),
}

/// Files to memories and cartridges: the inbox, drops, the reset after
/// a cartridge swap. (The buttons are in the inspector and the Library
/// drawer; the skip and the typed paths are kept in
/// [`super::EditorState`].)
pub struct RomLoadPlugin;

impl Plugin for RomLoadPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CartridgeReset>()
            .init_resource::<PickedFiles>()
            .add_systems(
                Update,
                apply_picked_files_system.before(apply_set_kind_system),
            )
            .add_systems(
                Update,
                file_drop_system
                    .before(apply_picked_files_system)
                    .run_if(resource_exists::<Messages<FileDragAndDrop>>),
            )
            .add_systems(PostUpdate, cartridge_reset_system.after(sync_design_system))
            .add_systems(Update, empty_cartridge_notice_system);
        #[cfg(target_arch = "wasm32")]
        app.add_systems(Startup, web::install);
    }
}

/// Files dropped on the window (natively; the browser's drops come
/// through [`web`]).
fn file_drop_system(mut drops: MessageReader<FileDragAndDrop>) {
    for drop in drops.read() {
        if let FileDragAndDrop::DroppedFile { path_buf, .. } = drop {
            #[cfg(not(target_arch = "wasm32"))]
            read_path(FileTarget::Dropped, path_buf);
            #[cfg(target_arch = "wasm32")]
            let _ = path_buf;
        }
    }
}

type GateRow<'a> = (
    Entity,
    &'a GateIdentity,
    &'a mut GateType,
    &'a GateLabel,
    Option<&'a mut InputDrive>,
    Has<InstanceViewItem>,
);

/// The open circuit, the view, the selection (for drops) and the
/// editor's skip.
type ContextParams<'w> = (
    Res<'w, ActiveCircuit>,
    Res<'w, CircuitView>,
    Option<Res<'w, SelectedGate>>,
    Option<Res<'w, super::EditorState>>,
);

/// A console with a cartridge slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Slot {
    Nes(Console),
    Gb(GbConsole),
}

/// Whether `name` is the name of one of the cartridge chips (NES or Game
/// Boy), for the inspector's ROM loader.
pub fn is_cartridge_chip(name: &str) -> bool {
    cartridge::CARTS.iter().any(|(_, n)| *n == name) || gb_cartridge::CARTS.contains(&name)
}

/// Whether `bytes` are a cartridge file of either console.
pub fn is_cartridge(bytes: &[u8]) -> bool {
    cartridge::is_ines(bytes) || gb_cartridge::is_gb(bytes)
}

impl Slot {
    /// The root gate that is the slot.
    pub fn slot(&self) -> Uuid {
        match self {
            Slot::Nes(c) => c.slot,
            Slot::Gb(c) => c.slot,
        }
    }

    /// The NES console's `vertical` input.
    pub fn vertical(&self) -> Option<Uuid> {
        match self {
            Slot::Nes(c) => c.vertical,
            Slot::Gb(_) => None,
        }
    }

    /// The drawer's caption.
    pub fn caption(&self) -> &'static str {
        match self {
            Slot::Nes(_) => "NES cartridge",
            Slot::Gb(_) => "Game Boy cartridge",
        }
    }

    /// Whether the plugged-in cartridge holds no ROM: the built-in NES
    /// ships so (no game is shipped with it).
    pub fn is_empty(&self, library: &CircuitLibrary) -> bool {
        match self {
            Slot::Nes(c) => c.is_empty(library),
            Slot::Gb(c) => c.is_empty(library),
        }
    }

    /// What to do with an empty cartridge slot.
    pub fn empty_hint(&self) -> &'static str {
        match self {
            Slot::Nes(_) => {
                "Insert a cartridge (.nes) to play: Library (☰), NES cartridge, or drop the \
                 file on the window."
            }
            Slot::Gb(_) => {
                "Insert a cartridge (.gb) to play: Library (☰), Game Boy cartridge, or drop \
                 the file on the window."
            }
        }
    }

    /// Which cartridge is in.
    pub fn describe(&self, library: &CircuitLibrary) -> String {
        match self {
            Slot::Nes(c) => c.describe(library),
            Slot::Gb(c) => c.describe(library),
        }
    }

    /// Plan inserting the file `name` (its `bytes`). A file for the other
    /// console is refused, saying which workspace takes it, and so is
    /// anything that is not a cartridge of this one.
    pub fn plan(
        &self,
        library: &CircuitLibrary,
        bytes: &[u8],
        name: &str,
    ) -> Result<Insertion, String> {
        match self {
            Slot::Nes(console) => {
                if gb_cartridge::is_gb(bytes) && !cartridge::is_ines(bytes) {
                    return Err(format!(
                        "{name} is a Game Boy ROM, and the open workspace is the NES console: \
                         open the Game Boy workspace (gb) to play it"
                    ));
                }
                cartridge::parse(bytes)
                    .and_then(|rom| cartridge::insert(console, library, &rom, name))
            }
            Slot::Gb(console) => {
                if cartridge::is_ines(bytes) {
                    return Err(format!(
                        "{name} is an NES cartridge (iNES), and the open workspace is the Game \
                         Boy: open the NES console (nes) to play it"
                    ));
                }
                gb_cartridge::parse(bytes)
                    .and_then(|rom| gb_cartridge::insert(console, library, &rom, name))
            }
        }
    }
}

/// The console in the open workspace, NES or Game Boy (root view only:
/// the root's gates are parked behind a subcircuit view).
pub fn console_of<'a>(
    root: impl IntoIterator<Item = (Uuid, &'a GateKind, &'a str)>,
    library: &CircuitLibrary,
) -> Option<Slot> {
    let root: Vec<_> = root.into_iter().collect();
    cartridge::find_console(root.iter().copied(), library)
        .map(Slot::Nes)
        .or_else(|| gb_cartridge::find_console(root, library).map(Slot::Gb))
}

/// The console of a workspace document's root, if it has one.
pub fn console_of_workspace(ws: &crate::sim::WorkspaceDocument) -> Option<(Slot, CircuitLibrary)> {
    let library = CircuitLibrary {
        definitions: ws.definitions.clone(),
    };
    let console = console_of(
        ws.root
            .nodes
            .iter()
            .map(|n| (n.id, &n.kind, n.label.as_deref().unwrap_or_default())),
        &library,
    )?;
    Some((console, library))
}

/// For tools and benchmarks that run a workspace: an error when it is a
/// console with an empty cartridge slot (the committed NES ships so), so
/// that nothing measures or checks a console running no program.
pub fn refuse_empty_cartridge(ws: &crate::sim::WorkspaceDocument) -> Result<(), String> {
    match console_of_workspace(ws) {
        Some((console, library)) if console.is_empty(&library) => Err(format!(
            "the {} is empty: insert a ROM first (for the NES: `sh nes/tests/fetch_roms.sh \
             other`, then `python3 nes/gen/cartridge.py install --into DIR` and `python3 \
             nes/gen/cartridge.py insert DIR nes/roms/other/nestest.nes`, and pass DIR)",
            console.caption().to_lowercase()
        )),
        _ => Ok(()),
    }
}

/// The root circuit's parts (not an instance view's), parked or not.
type RootGates = (
    Without<InstanceViewItem>,
    Allow<bevy::ecs::entity_disabling::Disabled>,
);

/// When a console workspace opens with an empty cartridge slot (the
/// built-in NES ships with no game), say what to do: once per opened
/// workspace, when its parts have been spawned. (A load sets the open
/// circuit and spawns its parts through commands in one system, so the
/// parts are looked at only in a frame where new ones appeared, never the
/// old workspace's under the new name.)
pub fn empty_cartridge_notice_system(
    active: Res<ActiveCircuit>,
    gates: Query<(&GateIdentity, &GateType, &GateLabel), RootGates>,
    added: Query<(), (Added<GateIdentity>, RootGates)>,
    library: Res<CircuitLibrary>,
    mut feedback: ResMut<AuthoringFeedback>,
    mut checked: Local<Option<Uuid>>,
) {
    if *checked == Some(active.uuid) || added.is_empty() {
        return;
    }
    *checked = Some(active.uuid);
    let console = console_of(
        gates
            .iter()
            .map(|(id, ty, label)| (id.uuid, &ty.kind, label.value.as_str())),
        &library,
    );
    if let Some(console) = console.filter(|c| c.is_empty(&library)) {
        feedback.message = Some(console.empty_hint().to_string());
    }
}

/// Apply the files that arrived: a memory's new contents (through
/// [`SetGateKind`]), or a cartridge (the chips in the library, the slot,
/// the NES `vertical` input, then a reset).
#[allow(clippy::too_many_arguments)]
pub fn apply_picked_files_system(
    mut gates: Query<GateRow>,
    mut library: ResMut<CircuitLibrary>,
    mut kinds: MessageWriter<SetGateKind>,
    mut feedback: ResMut<AuthoringFeedback>,
    mut revision: ResMut<WorkspaceRevision>,
    mut reset: ResMut<CartridgeReset>,
    mut picked: ResMut<PickedFiles>,
    (active, view, selected, editor): ContextParams,
) {
    let files: Vec<PickedFile> = picked.0.drain(..).chain(take_delivered()).collect();
    for file in files {
        let bytes = match file.bytes {
            Ok(bytes) => bytes,
            Err(e) => {
                feedback.refuse(format!("Cannot load {}: {e}", file.name));
                continue;
            }
        };
        let console = || {
            let root: Vec<(Uuid, GateKind, String)> = gates
                .iter()
                .filter(|g| !g.5)
                .map(|g| (g.1.uuid, g.2.kind.clone(), g.3.value.clone()))
                .collect();
            console_of(root.iter().map(|(id, k, l)| (*id, k, l.as_str())), &library)
        };
        let target = match file.target {
            FileTarget::Dropped => {
                let selected = selected
                    .as_ref()
                    .and_then(|s| s.0)
                    .and_then(|e| gates.get(e).ok())
                    .filter(|g| memory_geometry(&g.2.kind).is_some())
                    .map(|g| g.1.uuid);
                if is_cartridge(&bytes) && view.is_root() && console().is_some() {
                    FileTarget::Cartridge
                } else if let Some(gate) = selected {
                    let skip = editor.as_ref().map_or(0, |e| e.rom_skip);
                    FileTarget::Memory { gate, skip }
                } else {
                    feedback.refuse(format!(
                        "Dropped {}: select a ROM to load it into{}.",
                        file.name,
                        if cartridge::is_ines(&bytes) {
                            " (or open the NES console to insert it as a cartridge)"
                        } else if gb_cartridge::is_gb(&bytes) {
                            " (or open the Game Boy workspace to insert it as a cartridge)"
                        } else {
                            ""
                        }
                    ));
                    continue;
                }
            }
            target => target,
        };
        if active.read_only {
            feedback.refuse(crate::sim::READ_ONLY_MESSAGE.into());
            continue;
        }
        match target {
            FileTarget::Memory { gate, skip } => {
                let Some((entity, _, ty, label, ..)) = gates.iter().find(|g| g.1.uuid == gate)
                else {
                    feedback.refuse(format!(
                        "Cannot load {}: the memory is not in the open circuit any more.",
                        file.name
                    ));
                    continue;
                };
                let label = if label.value.trim().is_empty() {
                    ty.kind.display_name().to_string()
                } else {
                    format!("\"{}\"", label.value)
                };
                match load_memory(&ty.kind, &label, &file.name, &bytes, skip) {
                    Ok((kind, message)) => {
                        info!("{message}");
                        kinds.write(SetGateKind { entity, kind });
                        feedback.message = Some(message);
                    }
                    Err(e) => feedback.refuse(format!("Cannot load {}: {e}", file.name)),
                }
            }
            FileTarget::Cartridge => {
                if !view.is_root() {
                    feedback.refuse("Go back to the root circuit to insert a cartridge.".into());
                    continue;
                }
                let Some(console) = console() else {
                    feedback.refuse(format!(
                        "Cannot insert {}: this workspace has no cartridge slot (open the NES \
                         console or the Game Boy).",
                        file.name
                    ));
                    continue;
                };
                let plan = match console.plan(&library, &bytes, &file.name) {
                    Ok(plan) => plan,
                    Err(e) => {
                        feedback.refuse(format!("Cannot insert {}: {e}", file.name));
                        continue;
                    }
                };
                for def in &plan.definitions {
                    library.replace(std::sync::Arc::clone(def));
                }
                for (_, id, mut ty, _, drive, in_view) in &mut gates {
                    if in_view {
                        continue;
                    }
                    if id.uuid == console.slot() {
                        ty.set_if_neq(GateType {
                            kind: GateKind::SubCircuit {
                                definition: plan.plug,
                            },
                            orient: ty.orient,
                        });
                    }
                    if Some(id.uuid) == console.vertical()
                        && let (Some(v), Some(mut drive)) = (plan.vertical, drive)
                    {
                        drive.set_if_neq(InputDrive {
                            value: u64::from(v),
                        });
                    }
                }
                revision.mark_dirty();
                *reset = CartridgeReset::Armed;
                info!("{}", plan.summary);
                feedback.message = Some(format!("{} The console resets.", plan.summary));
            }
            FileTarget::Dropped => unreachable!("resolved above"),
        }
    }
}

/// Reset the console after a cartridge swap, once the engine runs the
/// design with the new cartridge in it (a reset sent earlier would reset
/// the old program, whose memories the new one then carries over).
pub fn cartridge_reset_system(
    mut reset: ResMut<CartridgeReset>,
    bridge: Res<SimBridge>,
    diagnostics: Res<SimDiagnostics>,
) {
    match *reset {
        CartridgeReset::Idle => {}
        // `sync_design_system` has sent this frame's edits.
        CartridgeReset::Armed => *reset = CartridgeReset::Waiting(bridge.revision()),
        CartridgeReset::Waiting(want) => {
            if diagnostics.running_revision.is_some_and(|r| r >= want) {
                bridge.reset();
                *reset = CartridgeReset::Idle;
            } else if diagnostics
                .compile_error
                .as_ref()
                .is_some_and(|e| e.revision >= want)
            {
                *reset = CartridgeReset::Idle;
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// The browser
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(target_arch = "wasm32")]
mod web {
    //! A hidden `<input type="file">` (id [`INPUT_ID`]) and drops on the
    //! page, read with a `FileReader` (asynchronously: the frame never
    //! waits for a file).

    use std::cell::Cell;

    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    use web_sys::{DragEvent, Event, File, FileReader, HtmlInputElement};

    use super::{FileTarget, PickedFile, deliver, memfile};

    /// The id of the hidden file input (tests set files on it).
    pub const INPUT_ID: &str = "gatequest-file-input";

    thread_local! {
        /// What the next file chosen in the input is for.
        static TARGET: Cell<Option<FileTarget>> = const { Cell::new(None) };
    }

    fn input() -> Option<HtmlInputElement> {
        let document = web_sys::window()?.document()?;
        if let Some(el) = document.get_element_by_id(INPUT_ID) {
            return el.dyn_into().ok();
        }
        let input: HtmlInputElement = document.create_element("input").ok()?.dyn_into().ok()?;
        input.set_type("file");
        input.set_id(INPUT_ID);
        input.set_attribute("style", "display: none").ok()?;
        let on_change = Closure::<dyn FnMut(Event)>::new(|event: Event| {
            let Some(input) = event
                .target()
                .and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
            else {
                return;
            };
            let target = TARGET.take().unwrap_or(FileTarget::Dropped);
            if let Some(file) = input.files().and_then(|f| f.get(0)) {
                read(file, target);
            }
            // The same file chosen again is a change too.
            input.set_value("");
        });
        input.set_onchange(Some(on_change.as_ref().unchecked_ref()));
        on_change.forget();
        document.body()?.append_child(&input).ok()?;
        Some(input)
    }

    /// Create the input and listen for drops on the page.
    pub fn install() {
        let _ = input();
        let Some(window) = web_sys::window() else {
            return;
        };
        let over = Closure::<dyn FnMut(DragEvent)>::new(|e: DragEvent| e.prevent_default());
        let drop = Closure::<dyn FnMut(DragEvent)>::new(|e: DragEvent| {
            e.prevent_default();
            if let Some(file) = e
                .data_transfer()
                .and_then(|d| d.files())
                .and_then(|f| f.get(0))
            {
                read(file, FileTarget::Dropped);
            }
        });
        let _ = window.add_event_listener_with_callback("dragover", over.as_ref().unchecked_ref());
        let _ = window.add_event_listener_with_callback("drop", drop.as_ref().unchecked_ref());
        over.forget();
        drop.forget();
    }

    pub fn pick(target: FileTarget) {
        match input() {
            Some(input) => {
                TARGET.set(Some(target));
                input.click();
            }
            None => deliver(PickedFile {
                target,
                name: "a file".into(),
                bytes: Err("the page has no file input".into()),
            }),
        }
    }

    fn read(file: File, target: FileTarget) {
        let name = file.name();
        let fail = |e: String| {
            deliver(PickedFile {
                target,
                name: name.clone(),
                bytes: Err(e),
            })
        };
        if file.size() > memfile::MAX_BYTES as f64 {
            return fail(format!(
                "it is more than the {} MiB a memory file may be",
                memfile::MAX_BYTES >> 20
            ));
        }
        let Ok(reader) = FileReader::new() else {
            return fail("the browser has no FileReader".into());
        };
        let done = {
            let reader = reader.clone();
            let name = name.clone();
            Closure::once_into_js(move |_: Event| {
                let bytes = match reader.result() {
                    Ok(buffer) if !buffer.is_null() => {
                        Ok(js_sys::Uint8Array::new(&buffer).to_vec())
                    }
                    _ => Err("the browser could not read it".to_string()),
                };
                deliver(PickedFile {
                    target,
                    name,
                    bytes,
                });
            })
        };
        reader.set_onloadend(Some(done.unchecked_ref()));
        if reader.read_as_array_buffer(&file).is_err() {
            fail("the browser could not read it".into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_become_words_low_byte_first() {
        let f = fill(&[0x34, 0x12, 0x78, 0x56, 0xAA], 16, 8, 0).unwrap();
        assert_eq!(f.words, vec![0x1234, 0x5678, 0x00AA]);
        assert_eq!((f.word_bytes, f.cut, f.masked, f.padded), (2, 0, 0, true));
        // 8 bits and fewer: a byte a word, extra bits dropped.
        let f = fill(&[0xFF, 0x0F, 0x10], 4, 8, 0).unwrap();
        assert_eq!(f.words, vec![0xF, 0xF, 0x0]);
        assert_eq!(f.masked, 2);
        // 12 bits: two bytes a word, the top four dropped.
        let f = fill(&[0xFF, 0xFF], 12, 8, 0).unwrap();
        assert_eq!((f.words.clone(), f.masked), (vec![0xFFF], 1));
        // 64 bits.
        let f = fill(&(1..=8).collect::<Vec<u8>>(), 64, 1, 0).unwrap();
        assert_eq!(f.words, vec![0x0807_0605_0403_0201]);
    }

    #[test]
    fn a_file_is_cut_to_the_address_space_and_skip_drops_a_header() {
        let bytes: Vec<u8> = (0..40).collect();
        let f = fill(&bytes, 8, 5, 0).unwrap();
        assert_eq!(f.words.len(), 32);
        assert_eq!(f.cut, 8);
        assert!(!f.padded);
        let f = fill(&bytes, 8, 5, 16).unwrap();
        assert_eq!(f.words, (16u64..40).collect::<Vec<_>>());
        assert_eq!(f.cut, 0);
        assert!(fill(&bytes, 8, 5, 41).unwrap_err().contains("only 40"));
        assert!(fill(&bytes, 8, 5, 40).unwrap().words.is_empty());
    }

    #[test]
    fn a_rom_or_dual_port_ram_takes_the_words() {
        let rom = GateKind::Rom {
            addr_bits: 4,
            w: 8,
            contents: vec![9; 3],
        };
        let (kind, message) = load_memory(&rom, "\"prg\"", "a.bin", &[1, 2], 0).unwrap();
        assert_eq!(
            kind,
            GateKind::Rom {
                addr_bits: 4,
                w: 8,
                contents: vec![1, 2],
            }
        );
        assert_eq!(
            message,
            "Loaded a.bin into \"prg\": 2 words (a byte a word)."
        );
        let ram = GateKind::Ram2 {
            addr_bits: 2,
            w: 16,
            reads: 1,
            mask: false,
            init: Vec::new(),
        };
        let (kind, message) = load_memory(&ram, "RAM", "b.bin", &[0; 16 + 10], 16).unwrap();
        assert_eq!(loaded_words(&kind), 4);
        assert!(
            message.contains("2 bytes a word, low byte first"),
            "{message}"
        );
        assert!(message.contains("after skipping 16 bytes"), "{message}");
        assert!(message.contains("1 words past its 4 were cut"), "{message}");
        assert!(message.contains("Reset to load them"), "{message}");
        let ram1 = GateKind::Ram { addr_bits: 2, w: 8 };
        assert!(load_memory(&ram1, "x", "c.bin", &[1], 0).is_err());
    }
}
