//! Logic-circuit editor plugin, UI, and interaction systems.
//!
//! The editor is a floating HUD over a full-window canvas (see
//! [`crate::ui_style::HudLayout`]):
//!
//! - top-left, the file card (workspace name, view breadcrumb, saved or
//!   read-only state) that opens the Library drawer (workspaces, demos,
//!   gallery, import, save, definitions);
//! - top-centre, the transport card and top-right, the build status pill
//!   ([`crate::sim::systems`] and [`hud`]);
//! - right, the inspector of the selected part ([`crate::sim::systems`]);
//! - bottom: the minimap and zoom, the parts bar, the signals card
//!   ([`hud`]).
//!
//! Modules:
//! - `ui`: the file card, the Library drawer, the wire builder and
//!   placement by click.
//! - `hud`: the parts bar, minimap, zoom, build pill, signals and toasts.
//! - `diagnostics`: the errors and warnings list, the jump to a part
//!   (`F8`), and what the build pill shows of it.
//! - `parts`: the parts bar's catalogue (tabs, number keys, names).
//! - `chips`: the selection card (Make chip, Delete for several parts),
//!   the Make chip dialog and the chip update prompt.
//! - `systems`: wire-building selection.
//! - `challenge`: the open build-it challenge, its card and Check.
//! - `undo`: the undo shortcuts and the file card's Undo and Redo buttons.
//! - `clipboard`: the copy, cut, paste and duplicate keys, and the system
//!   clipboard.
//! - `workspace`: the workspace store (the player's data folder, or
//!   browser storage in the web build), safe names, Save As, atomic writes.
//! - `romload`: memory contents and NES and Game Boy cartridges from
//!   files (the inspector's "Load from file…", the drawer's "Insert
//!   cartridge…", files dropped on the window); `cartridge`: the iNES
//!   side of it, `gb_cartridge`: the `.gb` side.
//! - `files`: replacing the open circuit, behind the unsaved-changes
//!   guard, and messages about browser storage.
//! - `transfer`: export the open workspace to a file and import one.
//! - `hide_save`: the web build's save when the page is hidden.
//! - `browser`: the workspace browser (open, rename, duplicate, export,
//!   delete), the recent list and the window title.
//! - `autosave`: the recovery record of unsaved work, and the question
//!   after a crash.
//! - `demo_map`: the full-screen demo map ([`crate::GameState::DemoMap`])
//!   and the record of opened demos.
//!
//! The editor never mutates the circuit directly: it sends the authoring
//! messages of [`crate::sim::authoring`].

pub mod autosave;
pub mod browser;
pub mod cartridge;
pub mod challenge;
pub mod chips;
pub mod clipboard;
pub mod demo_map;
pub mod diagnostics;
pub mod files;
pub mod gb_cartridge;
pub mod hide_save;
pub mod hud;
pub mod palette;
pub mod parts;
pub mod record;
pub mod romload;
pub mod shortcuts;
pub mod stats;
mod systems;
pub mod transfer;
mod ui;
pub mod undo;
pub mod waveform;

pub mod workspace;

use bevy::prelude::*;
use bevy_egui::EguiPrimaryContextPass;

use uuid::Uuid;

use crate::sim::GateKind;

pub use parts::PartTab;

pub use crate::sim::{CloseView, LoadWorkspaceEvent, OpenInstanceView, SaveWorkspaceEvent};
pub use systems::handle_connection_creation;
pub use ui::editor_ui_system;

// ─────────────────────────────────────────────────────────────────────────────
// Editor resource
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Resource)]
pub struct EditorState {
    pub visible: bool,
    pub selected_gate_type: Option<GateKind>,
    pub selected_gate_label: Option<String>,
    /// Width used for width-parametric kinds placed from the palette.
    pub palette_width: u8,
    pub connection_mode: bool,
    pub current_workspace: Option<String>,
    pub workspace_file_name: String,
    /// Saved workspace names, read from disk once and refreshed after a save
    /// or on request (never per frame).
    pub saved_workspaces: Option<Vec<String>>,
    /// Last workspace load/save message (e.g. an unsupported old format).
    pub status: Option<String>,
    /// Path typed into "Import RTL…" (a Yosys JSON netlist).
    pub rtl_import_path: String,
    /// Path typed into the inspector's memory "Load" (native only).
    pub rom_path: String,
    /// Leading bytes a memory file load skips (the inspector's "Skip").
    pub rom_skip: usize,
    /// Path typed into the drawer's "Insert cartridge" (native only).
    pub cartridge_path: String,
    /// First gate picked in connection mode.
    pub connection_source: Option<Entity>,
    /// Output pin on the source gate.
    pub connection_source_pin: u8,
    /// Destination gate in connection mode.
    pub connection_sink: Option<Entity>,
    /// Input pin on the sink gate.
    pub connection_sink_pin: u8,
    /// The Library drawer (workspaces, demos, gallery, import) is open.
    pub library_open: bool,
    /// The shortcut cheat sheet is open (`?`, [`shortcuts`]).
    pub shortcuts_open: bool,
    /// The parts bar's open tab.
    pub part_tab: PartTab,
    /// The parts bar's open shelf (Pinned or Recent), shown instead of
    /// the tab ([`palette`]).
    pub part_shelf: Option<palette::PartShelf>,
    /// What is typed in the parts bar's search box: while it is not
    /// blank, the bar shows the parts that match ([`palette::search`]).
    pub part_search: String,
    /// Give the search box the keyboard when it is next drawn (`/`).
    pub part_search_focus: bool,
    /// A part being dragged from the parts bar onto the canvas.
    pub dragging_part: Option<(GateKind, Option<String>)>,
    /// Gates (by id) pinned to the top of the Signals card.
    pub watched: Vec<Uuid>,
    /// The waveform viewer is open (`waveform`).
    pub waves_open: bool,
    /// A workspace, demo or copy waiting to replace the open circuit until
    /// the player answers the unsaved-changes question.
    pub pending_open: Option<files::PendingOpen>,
    /// The outcome of the last save (set by the save system).
    pub last_save: Option<Result<String, String>>,
    /// A saved workspace the player asked to delete, waiting for "Yes".
    pub confirm_delete: Option<String>,
    /// The open workspace's saved copy was deleted: it is saved nowhere
    /// now (applied by [`files::storage_feedback_system`]).
    pub open_unsaved: bool,
    /// `status` says that something failed ([`EditorState::fail`]): read
    /// once by the toast, for its sound.
    pub status_failed: bool,
    /// The workspace browser was asked for (the Library's button): opened
    /// by [`browser::workspace_browser_system`].
    pub browse_requested: bool,
}

impl Default for EditorState {
    fn default() -> Self {
        EditorState {
            visible: true,
            selected_gate_type: None,
            selected_gate_label: None,
            palette_width: 1,
            connection_mode: false,
            current_workspace: None,
            workspace_file_name: "workspace".to_string(),
            saved_workspaces: None,
            status: None,
            rtl_import_path: String::new(),
            rom_path: String::new(),
            rom_skip: 0,
            cartridge_path: String::new(),
            connection_source: None,
            connection_source_pin: 0,
            connection_sink: None,
            connection_sink_pin: 0,
            library_open: false,
            shortcuts_open: false,
            part_tab: PartTab::default(),
            part_shelf: None,
            part_search: String::new(),
            part_search_focus: false,
            dragging_part: None,
            watched: Vec::new(),
            waves_open: false,
            pending_open: None,
            last_save: None,
            confirm_delete: None,
            open_unsaved: false,
            status_failed: false,
            browse_requested: false,
        }
    }
}

impl EditorState {
    pub fn clear_connection(&mut self) {
        self.connection_source = None;
        self.connection_sink = None;
        self.connection_source_pin = 0;
        self.connection_sink_pin = 0;
    }

    /// Arm a part for placement by click (leaves wire mode).
    pub fn arm(&mut self, kind: GateKind, label: Option<String>) {
        self.selected_gate_type = Some(kind);
        self.selected_gate_label = label;
        self.connection_mode = false;
        self.clear_connection();
    }

    /// Show `message` as the workspace status, as a failure (a status
    /// written straight to `status` is a notice).
    pub fn fail(&mut self, message: String) {
        self.status = Some(message);
        self.status_failed = true;
    }

    /// Whether the status is a failure, read once: the next status is a
    /// notice unless it says otherwise.
    pub fn take_status_failed(&mut self) -> bool {
        std::mem::take(&mut self.status_failed)
    }

    /// Watch a gate in the Signals card, or stop watching it.
    pub fn toggle_watch(&mut self, gate: Uuid) {
        if let Some(i) = self.watched.iter().position(|g| *g == gate) {
            self.watched.remove(i);
        } else {
            self.watched.push(gate);
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Plugin
// ─────────────────────────────────────────────────────────────────────────────

pub struct EditorPlugin;

impl Plugin for EditorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EditorState>()
            .init_resource::<waveform::WaveUi>()
            .init_resource::<chips::MakeChipDialog>()
            .init_resource::<stats::StatsPanel>()
            .init_resource::<diagnostics::DiagnosticsPanel>()
            .init_resource::<challenge::ActiveChallenge>()
            .init_resource::<challenge::LessonWatch>()
            .init_resource::<challenge::PartsHint>()
            .add_plugins(demo_map::DemoMapPlugin)
            .init_resource::<crate::storage::StorageStatus>()
            .init_resource::<record::RecordState>()
            .add_message::<transfer::ExportWorkspace>()
            .init_resource::<browser::WorkspaceBrowser>()
            .add_systems(
                Update,
                (
                    files::storage_feedback_system,
                    transfer::export_workspace_system,
                    transfer::import_workspace_system,
                    hide_save::hide_saved_system,
                    record::record_audio_system,
                    clipboard::system_clipboard_write_system,
                    browser::track_recent_system,
                    browser::window_title_system,
                ),
            )
            .add_plugins(romload::RomLoadPlugin)
            .add_plugins(autosave::AutosavePlugin)
            .add_systems(
                Update,
                (
                    challenge::track_challenge_system,
                    challenge::lesson_system.run_if(in_state(crate::GameState::Simulating)),
                )
                    .chain(),
            )
            .add_systems(
                EguiPrimaryContextPass,
                (
                    challenge::challenge_card_system,
                    challenge::back_to_challenge_system,
                ),
            )
            .add_systems(
                Update,
                (
                    stats::stats_compute_system,
                    diagnostics::diagnostics_compute_system,
                    diagnostics::diagnostics_jump_system,
                ),
            )
            .add_systems(Update, terminal_capture_status_system)
            .add_systems(
                EguiPrimaryContextPass,
                (
                    editor_ui_system,
                    handle_connection_creation,
                    hud::parts_bar_system,
                    hud::minimap_system,
                    hud::build_pill_system,
                    hud::signals_card_system,
                    waveform::waveform_card_system,
                    stats::stats_panel_system,
                    diagnostics::diagnostics_panel_system,
                    diagnostics::diagnostics_keys_system,
                    hud::toast_system,
                    hud::drawer_sound_system.after(editor_ui_system),
                    hud::editor_keys_system,
                    undo::undo_keys_system,
                    clipboard::clipboard_keys_system,
                    shortcuts::arrange_keys_system,
                    shortcuts::cheat_sheet_system,
                    chips::selection_card_system,
                    chips::chip_update_prompt_system,
                    browser::workspace_browser_system.after(editor_ui_system),
                ),
            );
        // The page-hide save (see `hide_save`): only the web build has
        // pages to hide; natively the save on exit does this.
        if cfg!(target_arch = "wasm32") {
            app.add_systems(Last, hide_save::hide_snapshot_system);
        }
    }
}

/// Say when a terminal takes the keyboard and when it gives it back
/// (`sim::terminal_input`), as a workspace status toast.
fn terminal_capture_status_system(
    mut changes: MessageReader<crate::sim::terminal_input::CaptureChanged>,
    mut state: ResMut<EditorState>,
) {
    use crate::sim::terminal_input::CaptureChanged;
    let Some(last) = changes.read().last() else {
        return;
    };
    state.status = Some(match last {
        CaptureChanged::Captured(_) => {
            let browser = if cfg!(target_arch = "wasm32") {
                " (Ctrl+W, Ctrl+T and Ctrl+N stay the browser's.)"
            } else {
                ""
            };
            format!(
                "The terminal has the keyboard: every key goes to the circuit. \
                 A click outside, a pause or Ctrl+] (the ] key of a US layout, two right of P) gives it back.{browser}"
            )
        }
        CaptureChanged::Released => "The keyboard is the editor's again.".to_string(),
    });
}
