//! The workspace browser: every saved workspace with when it was saved
//! and its size, the recent ones first, and Open, Rename, Duplicate,
//! Export (web build) and Delete. Opened from the Library drawer, the
//! title menu's "Workspaces" button and `Ctrl+O`.
//!
//! Everything goes through [`WorkspaceStore`], so the rules are those of
//! a save: a rename never takes the name of another workspace, a
//! duplicate is a workspace of its own (fresh ids), and a delete on disk
//! moves the folder to the hidden trash folder. Opening goes through the
//! unsaved-changes question ([`super::files::request_open`]).

use std::sync::Arc;

use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};

use super::EditorState;
use super::files::{OpenRequest, request_open};
use super::workspace::{
    Deleted, Origin, WorkspaceInfo, WorkspaceStore, name_key, workspace_to_json,
};
use crate::GameState;
use crate::settings::Settings;
use crate::sim::{ActiveCircuit, LoadWorkspaceEvent, WorkspaceRevision};
use crate::storage::{StorageStatus, file_io};
use crate::theme::Theme;
use crate::ui_style::{caption, card, chunky_button, egui_color, heavy};

/// One listed workspace.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub name: String,
    pub info: WorkspaceInfo,
    /// Saved, built in, or a saved copy of a built-in one.
    pub origin: Option<Origin>,
    /// Kept as a folder on disk (else in browser storage).
    pub in_folder: bool,
}

/// The browser's state.
#[derive(Resource, Debug, Clone, Default)]
pub struct WorkspaceBrowser {
    pub open: bool,
    /// Only names containing this (any case) are listed.
    pub filter: String,
    /// The listed workspaces, read when the browser opens and after every
    /// change (`None`: to be read).
    pub rows: Option<Vec<Row>>,
    /// The workspace being renamed, and the name typed so far.
    pub renaming: Option<(String, String)>,
    /// The workspace whose delete waits for "Yes".
    pub confirm_delete: Option<String>,
    /// The last outcome: `(failed, text)`.
    pub message: Option<(bool, String)>,
    /// The storage generation the rows were read at.
    seen_generation: u64,
}

impl WorkspaceBrowser {
    /// Open the browser (its list read afresh).
    pub fn show(&mut self) {
        self.open = true;
        self.rows = None;
        self.renaming = None;
        self.confirm_delete = None;
        self.message = None;
    }
}

/// The rows of `store`, or why they cannot be listed.
pub fn read_rows(store: &WorkspaceStore) -> Result<Vec<Row>, String> {
    let names = store.list().map_err(|e| e.to_string())?;
    Ok(names
        .into_iter()
        .map(|name| Row {
            info: store.info(&name),
            origin: store.origin(&name),
            in_folder: store.dir().is_some(),
            name,
        })
        .collect())
}

/// The rows to show: those matching `filter` (any case), the recent ones
/// first in their order, then the rest by name.
pub fn ordered_rows<'a>(rows: &'a [Row], recent: &[String], filter: &str) -> Vec<&'a Row> {
    let filter = filter.trim().to_lowercase();
    let rank = |row: &Row| {
        let key = name_key(&row.name);
        recent
            .iter()
            .position(|n| name_key(n) == key)
            .unwrap_or(usize::MAX)
    };
    let mut out: Vec<&Row> = rows
        .iter()
        .filter(|row| filter.is_empty() || row.name.to_lowercase().contains(&filter))
        .collect();
    out.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.name.cmp(&b.name)));
    out
}

/// A size for the player: `840 B`, `12.3 KB`, `1.4 MB`.
pub fn size_label(bytes: u64) -> String {
    match bytes {
        0..1000 => format!("{bytes} B"),
        1000..1_000_000 => format!("{:.1} KB", bytes as f64 / 1000.0),
        _ => format!("{:.1} MB", bytes as f64 / 1_000_000.0),
    }
}

/// The second line of a row: when it was saved, its size, where it is
/// from.
pub fn row_subtitle(row: &Row, now: u64) -> String {
    let mut parts = Vec::new();
    if let Some(at) = row.info.modified {
        parts.push(format!("saved {}", super::autosave::time_ago(at, now)));
    }
    if let Some(bytes) = row.info.bytes {
        parts.push(size_label(bytes));
    }
    match row.origin {
        Some(Origin::Builtin) => parts.push("built in".into()),
        Some(Origin::SavedOverBuiltin) => parts.push("your copy of a built-in one".into()),
        _ => {}
    }
    parts.join(" · ")
}

/// What was clicked in the browser this frame.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Action {
    Open(String),
    Rename(String, String),
    Duplicate(String),
    Export(String),
    Delete(String),
    New,
    Import,
    ShowFolder,
}

/// Open the folder `dir` in the system's file manager (native only).
fn show_folder(dir: &std::path::Path) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = dir;
        Err("there are no folders in the web build".into())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let opener = if cfg!(target_os = "windows") {
            "explorer"
        } else if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        std::process::Command::new(opener)
            .arg(dir)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("cannot run {opener}: {e}"))
    }
}

/// `Ctrl+O` (`Cmd+O` on macOS) was pressed.
pub(crate) fn open_shortcut(keys: &ButtonInput<KeyCode>) -> bool {
    let ctrl = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    let cmd = keys.any_pressed([KeyCode::SuperLeft, KeyCode::SuperRight]);
    let modifier = if cfg!(target_os = "macos") {
        cmd
    } else if cfg!(target_arch = "wasm32") {
        ctrl || cmd
    } else {
        ctrl
    };
    modifier && keys.just_pressed(KeyCode::KeyO)
}

/// What the browser reads besides the open workspace.
#[derive(bevy::ecs::system::SystemParam)]
pub struct BrowserEnv<'w> {
    settings: Option<ResMut<'w, Settings>>,
    storage: Option<Res<'w, StorageStatus>>,
    keys: Option<Res<'w, ButtonInput<KeyCode>>>,
    state: Res<'w, State<GameState>>,
}

/// The browser window, over the editor.
#[allow(clippy::too_many_arguments)]
pub fn workspace_browser_system(
    mut contexts: EguiContexts,
    mut browser: ResMut<WorkspaceBrowser>,
    mut editor: ResMut<EditorState>,
    mut load: MessageWriter<LoadWorkspaceEvent>,
    mut active: ResMut<ActiveCircuit>,
    revision: Res<WorkspaceRevision>,
    theme: Res<Theme>,
    mut env: BrowserEnv,
    mut store: Local<Option<WorkspaceStore>>,
) -> Result<(), BevyError> {
    if env.state.get() != &GameState::Simulating {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?;
    if !crate::ui_style::workshop_fonts_ready(ctx) {
        return Ok(());
    }
    if std::mem::take(&mut editor.browse_requested) {
        editor.library_open = false;
        browser.show();
    }
    if !browser.open
        && editor.pending_open.is_none()
        && env.keys.as_deref().is_some_and(open_shortcut)
        && !ctx.egui_wants_keyboard_input()
    {
        browser.show();
    }
    if !browser.open {
        return Ok(());
    }
    let store = store.get_or_insert_with(WorkspaceStore::player).clone();
    // Browser storage changed (opened, a write): read the list again.
    if let Some(storage) = env.storage.as_deref()
        && storage.generation != browser.seen_generation
    {
        browser.seen_generation = storage.generation;
        browser.rows = None;
    }
    let mut list_error = None;
    if browser.rows.is_none() {
        match read_rows(&store) {
            Ok(rows) => browser.rows = Some(rows),
            Err(e) => list_error = Some(e),
        }
    }
    let palette = theme.palette;
    let recent = env
        .settings
        .as_deref()
        .map(|s| s.recent.clone())
        .unwrap_or_default();
    let now = super::autosave::now_unix();
    let open_key = (!active.read_only).then(|| name_key(&active.name));
    let mut action = None;
    let mut close = false;

    let browser_state = browser.bypass_change_detection();
    let modal = egui::Modal::new(egui::Id::new("hud_workspace_browser"))
        .frame(card(&palette).inner_margin(egui::Margin::same(18)))
        .show(ctx, |ui| {
            ui.set_width(600.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Workspaces").font(heavy(20.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("×").on_hover_text("Close (Esc)").clicked() {
                        close = true;
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(format!("In {}", store.location()))
                        .size(13.0)
                        .color(egui_color(palette.text_secondary)),
                );
                if store.dir().is_some()
                    && ui
                        .small_button("Show folder")
                        .on_hover_text("Open the workspaces folder in your file manager")
                        .clicked()
                {
                    action = Some(Action::ShowFolder);
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Find");
                ui.add(
                    egui::TextEdit::singleline(&mut browser_state.filter)
                        .hint_text("part of a name")
                        .desired_width(220.0),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if file_io::AVAILABLE
                        && ui
                            .button("Import from file…")
                            .on_hover_text("Open a workspace .json file exported from GateQuest")
                            .clicked()
                    {
                        action = Some(Action::Import);
                    }
                    if ui.button("New workspace").clicked() {
                        action = Some(Action::New);
                    }
                });
            });
            ui.add_space(6.0);
            if let Some((failed, text)) = &browser_state.message {
                let color = if *failed {
                    palette.fault_text
                } else {
                    palette.io_text
                };
                ui.colored_label(egui_color(color), text);
                ui.add_space(4.0);
            }
            let rows = browser_state.rows.clone().unwrap_or_default();
            let shown = ordered_rows(&rows, &recent, &browser_state.filter);
            egui::ScrollArea::vertical()
                .max_height(380.0)
                .min_scrolled_height(380.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if let Some(e) = &list_error {
                        ui.label(e);
                    } else if rows.is_empty() {
                        ui.label("No saved workspaces yet: copy a demo or start a new one.");
                    } else if shown.is_empty() {
                        ui.label("No workspace name contains that.");
                    }
                    let recent_count = shown
                        .iter()
                        .filter(|row| recent.iter().any(|n| name_key(n) == name_key(&row.name)))
                        .count();
                    for (i, row) in shown.iter().enumerate() {
                        if i == 0 && recent_count > 0 {
                            ui.label(caption(&palette, "Recent"));
                        }
                        if i == recent_count && i > 0 {
                            ui.add_space(4.0);
                            ui.label(caption(&palette, "All workspaces"));
                        }
                        if let Some(a) = row_ui(ui, &palette, browser_state, row, &open_key, now) {
                            action = Some(a);
                        }
                    }
                });
        });
    if modal.should_close() && browser.renaming.is_none() {
        close = true;
    }
    if close {
        browser.open = false;
        browser.confirm_delete = None;
        browser.renaming = None;
    }
    let Some(action) = action else {
        return Ok(());
    };
    // Every action changes the list or leaves the browser.
    browser.rows = None;
    browser.message = None;
    match action {
        Action::Open(name) => match store.read(&name) {
            Ok(ws) => {
                let unsaved = store.opens_unsaved(&name);
                browser.open = false;
                request_open(
                    &mut editor,
                    &mut load,
                    &active,
                    &revision,
                    OpenRequest::Workspace {
                        status: unsaved.then(|| {
                            format!(
                                "\"{name}\" is not saved in this browser yet: save it to keep it."
                            )
                        }),
                        name,
                        workspace: Arc::new(ws),
                        read_only: false,
                        unsaved,
                    },
                );
            }
            Err(e) => browser.message = Some((true, e.to_string())),
        },
        Action::Rename(from, to) => match store.rename(&from, &to) {
            Ok(to) => {
                browser.renaming = None;
                if let Some(settings) = env.settings.as_deref_mut() {
                    settings.rename_recent(&from, &to);
                }
                // The open workspace follows its saved copy (no change
                // detection: it is the same workspace, not a new one).
                if open_key.as_deref() == Some(name_key(&from).as_str()) {
                    active.bypass_change_detection().name = to.clone();
                    editor.current_workspace = Some(to.clone());
                    editor.workspace_file_name = to.clone();
                }
                editor.saved_workspaces = None;
                browser.message = Some((false, format!("Renamed \"{from}\" to \"{to}\".")));
            }
            Err(e) => browser.message = Some((true, e)),
        },
        Action::Duplicate(name) => match store.duplicate(&name) {
            Ok(copy) => {
                editor.saved_workspaces = None;
                browser.message =
                    Some((false, format!("Saved a copy of \"{name}\" as \"{copy}\".")));
            }
            Err(e) => browser.message = Some((true, e)),
        },
        Action::Export(name) => {
            let file = super::workspace::export_file_name(&name);
            let result = store
                .read(&name)
                .map_err(|e| e.to_string())
                .and_then(|ws| workspace_to_json(&name, &ws).map_err(|e| e.to_string()))
                .and_then(|text| file_io::download(&file, "application/json", text.as_bytes()));
            browser.message = Some(match result {
                Ok(()) => (false, format!("Exported \"{name}\" as {file}.")),
                Err(e) => (true, format!("Cannot export \"{name}\": {e}")),
            });
        }
        Action::Delete(name) => {
            browser.confirm_delete = None;
            match store.delete(&name) {
                Ok(deleted) => {
                    let open = open_key.as_deref() == Some(name_key(&name).as_str());
                    // Its work is open and now saved nowhere.
                    editor.open_unsaved |= open;
                    editor.saved_workspaces = None;
                    if let Some(settings) = env.settings.as_deref_mut() {
                        settings.forget_recent(&name);
                    }
                    let keep = if open {
                        " It is still open: save it to keep it."
                    } else {
                        ""
                    };
                    let text = match deleted {
                        Deleted::BuiltinBack => {
                            format!("Deleted your \"{name}\": the built-in one is back.{keep}")
                        }
                        Deleted::Gone => format!("Deleted \"{name}\".{keep}"),
                        Deleted::Trashed(to) => {
                            format!("Deleted \"{name}\" (moved to {}).{keep}", to.display())
                        }
                    };
                    browser.message = Some((false, text));
                }
                Err(e) => browser.message = Some((true, e)),
            }
        }
        Action::New => {
            browser.open = false;
            request_open(&mut editor, &mut load, &active, &revision, OpenRequest::New);
        }
        Action::Import => {
            browser.open = false;
            super::transfer::request_import(&mut editor);
        }
        Action::ShowFolder => {
            if let Some(dir) = store.dir() {
                let _ = super::workspace::create_private_dir_all(dir);
                if let Err(e) = show_folder(dir) {
                    browser.message = Some((true, format!("Cannot show the folder: {e}")));
                }
            }
        }
    }
    Ok(())
}

/// One workspace's row: its name, when and how large, and its buttons
/// (or the rename field, or the delete question).
fn row_ui(
    ui: &mut egui::Ui,
    palette: &crate::theme::Palette,
    browser: &mut WorkspaceBrowser,
    row: &Row,
    open_key: &Option<String>,
    now: u64,
) -> Option<Action> {
    let mut action = None;
    let name = &row.name;
    let is_open = open_key.as_deref() == Some(name_key(name).as_str());
    let builtin = row.origin == Some(Origin::Builtin);
    egui::Frame::new()
        .fill(egui_color(palette.well))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some((from, typed)) = browser.renaming.as_mut()
                && from == name
            {
                let mut commit = false;
                let mut cancel = false;
                ui.horizontal(|ui| {
                    let edit = ui.add(
                        egui::TextEdit::singleline(typed)
                            .desired_width(300.0)
                            .hint_text("new name"),
                    );
                    edit.request_focus();
                    if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        commit = true;
                    }
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        cancel = true;
                    }
                    if chunky_button(ui, palette, "Rename", true).clicked() {
                        commit = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
                if commit {
                    action = Some(Action::Rename(from.clone(), typed.clone()));
                }
                if cancel {
                    browser.renaming = None;
                }
                return;
            }
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(name).font(heavy(15.0)));
                        if is_open {
                            ui.label(caption(palette, "open"));
                        }
                    });
                    let subtitle = row_subtitle(row, now);
                    if !subtitle.is_empty() {
                        ui.label(
                            egui::RichText::new(subtitle)
                                .size(13.0)
                                .color(egui_color(palette.text_secondary)),
                        );
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if browser.confirm_delete.as_deref() == Some(name.as_str()) {
                        if ui.button("No").clicked() {
                            browser.confirm_delete = None;
                        }
                        if ui.button("Yes, delete").clicked() {
                            action = Some(Action::Delete(name.clone()));
                        }
                        ui.label("Delete it?");
                        return;
                    }
                    if !builtin
                        && ui
                            .button("Delete")
                            .on_hover_text(if row.in_folder {
                                "Delete this workspace (its folder is moved to the trash folder)"
                            } else {
                                "Delete this workspace from this browser"
                            })
                            .clicked()
                    {
                        browser.confirm_delete = Some(name.clone());
                    }
                    if file_io::AVAILABLE
                        && ui
                            .button("Export")
                            .on_hover_text("Download it as a .json file")
                            .clicked()
                    {
                        action = Some(Action::Export(name.clone()));
                    }
                    if ui
                        .button("Duplicate")
                        .on_hover_text("Save a copy of it as a workspace of its own")
                        .clicked()
                    {
                        action = Some(Action::Duplicate(name.clone()));
                    }
                    if !builtin && ui.button("Rename").clicked() {
                        browser.renaming = Some((name.clone(), name.clone()));
                        browser.confirm_delete = None;
                    }
                    if chunky_button(ui, palette, "Open", true).clicked() {
                        action = Some(Action::Open(name.clone()));
                    }
                });
            });
        });
    ui.add_space(4.0);
    action
}

/// Keep the open workspace first in the recent list whenever it is a
/// saved workspace with nothing unsaved (just opened, or just saved).
pub fn track_recent_system(
    active: Res<ActiveCircuit>,
    revision: Res<WorkspaceRevision>,
    settings: Option<ResMut<Settings>>,
    mut seen: Local<Option<(uuid::Uuid, String, bool)>>,
    mut store: Local<Option<WorkspaceStore>>,
) {
    let Some(mut settings) = settings else {
        return;
    };
    let now = (active.uuid, active.name.clone(), revision.is_dirty());
    if seen.as_ref() == Some(&now) {
        return;
    }
    let store = store.get_or_insert_with(WorkspaceStore::player);
    // Browser storage still opening: look again on a later frame.
    if store.list().is_err() {
        return;
    }
    *seen = Some(now);
    if !active.read_only && !revision.is_dirty() && store.contains(&active.name) {
        settings.note_recent(&active.name);
    }
}

/// The window's title: the open workspace, marked while it has unsaved
/// changes.
pub fn window_title(name: &str, read_only: bool, dirty: bool) -> String {
    let title = crate::GAME_TITLE;
    if name.trim().is_empty() {
        return title.to_string();
    }
    let mark = match (read_only, dirty) {
        (true, _) => " (read-only)",
        (false, true) => " \u{2022}",
        (false, false) => "",
    };
    format!("{name}{mark} \u{2014} {title}")
}

/// Name the open workspace in the window's title, with a dot while it has
/// unsaved changes; the game's name alone outside the editor.
pub fn window_title_system(
    mut windows: Query<&mut Window, With<bevy::window::PrimaryWindow>>,
    active: Res<ActiveCircuit>,
    revision: Res<WorkspaceRevision>,
    state: Option<Res<State<GameState>>>,
) {
    let editing = state.is_none_or(|s| matches!(s.get(), GameState::Simulating));
    let title = if editing {
        window_title(&active.name, active.read_only, revision.is_dirty())
    } else {
        crate::GAME_TITLE.to_string()
    };
    for mut window in &mut windows {
        if window.title != title {
            window.title = title.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str) -> Row {
        Row {
            name: name.into(),
            info: WorkspaceInfo::default(),
            origin: None,
            in_folder: true,
        }
    }

    #[test]
    fn recent_workspaces_come_first_and_the_filter_narrows() {
        let rows = vec![row("Adder"), row("CPU"), row("clock"), row("Zed")];
        let recent = vec!["zed".to_string(), "Gone".to_string(), "CPU".to_string()];
        let names = |filter: &str| -> Vec<String> {
            ordered_rows(&rows, &recent, filter)
                .into_iter()
                .map(|r| r.name.clone())
                .collect()
        };
        assert_eq!(names(""), ["Zed", "CPU", "Adder", "clock"]);
        assert_eq!(names("C"), ["CPU", "clock"]);
        assert_eq!(names("  add "), ["Adder"]);
        assert!(names("nothing").is_empty());
    }

    #[test]
    fn rows_say_when_and_how_large() {
        assert_eq!(size_label(840), "840 B");
        assert_eq!(size_label(12_345), "12.3 KB");
        assert_eq!(size_label(1_400_000), "1.4 MB");
        let mut r = row("a");
        assert_eq!(row_subtitle(&r, 1000), "");
        r.info = WorkspaceInfo {
            modified: Some(1000 - 120),
            bytes: Some(2048),
        };
        assert_eq!(row_subtitle(&r, 1000), "saved 2 minutes ago · 2.0 KB");
        r.origin = Some(Origin::Builtin);
        r.info.modified = None;
        assert_eq!(row_subtitle(&r, 1000), "2.0 KB · built in");
    }

    #[test]
    fn the_window_title_marks_unsaved_work() {
        assert_eq!(
            window_title("Adder", false, false),
            "Adder \u{2014} GateQuest"
        );
        assert_eq!(
            window_title("Adder", false, true),
            "Adder \u{2022} \u{2014} GateQuest"
        );
        assert_eq!(
            window_title("Counter", true, true),
            "Counter (read-only) \u{2014} GateQuest"
        );
        assert_eq!(window_title(" ", false, true), "GateQuest");
    }

    #[test]
    fn opened_and_saved_workspaces_become_recent() {
        use bevy::ecs::system::RunSystemOnce;
        let mut app = App::new();
        app.insert_resource(Settings::in_memory())
            .init_resource::<WorkspaceRevision>()
            .insert_resource(ActiveCircuit {
                name: "Adder".into(),
                ..default()
            });
        let dir = std::env::temp_dir().join(format!("gq-recent-{}", uuid::Uuid::new_v4()));
        let store = WorkspaceStore::in_dir(&dir);
        let run = |app: &mut App, store: &WorkspaceStore| {
            let store = store.clone();
            app.world_mut()
                .run_system_once(
                    move |active: Res<ActiveCircuit>,
                          revision: Res<WorkspaceRevision>,
                          mut settings: ResMut<Settings>| {
                        if !active.read_only && !revision.is_dirty() && store.contains(&active.name)
                        {
                            settings.note_recent(&active.name);
                        }
                    },
                )
                .unwrap();
        };
        // Not saved anywhere: not recent.
        run(&mut app, &store);
        assert!(app.world().resource::<Settings>().recent.is_empty());
        store
            .save(
                "Adder",
                &crate::sim::WorkspaceDocument::new(crate::sim::CircuitDocument::new("Adder")),
            )
            .unwrap();
        run(&mut app, &store);
        assert_eq!(app.world().resource::<Settings>().recent, ["Adder"]);
        // The system itself runs (its parameters are checked).
        app.world_mut()
            .run_system_once(track_recent_system)
            .unwrap();
        std::fs::remove_dir_all(dir).ok();
    }

    /// A row keeps to the browser's width in every state, both themes,
    /// with a long name.
    #[test]
    fn rows_fit_the_browser() {
        for theme in [Theme::day(), Theme::night()] {
            let ctx = crate::ui_style::test_ui::ctx(&theme);
            let long = "A very long workspace name that goes on and on for quite a while";
            let mut r = row(long);
            r.info = WorkspaceInfo {
                modified: Some(0),
                bytes: Some(123_456),
            };
            for state in 0..3 {
                let mut browser = WorkspaceBrowser::default();
                match state {
                    1 => browser.confirm_delete = Some(long.into()),
                    2 => browser.renaming = Some((long.into(), long.into())),
                    _ => {}
                }
                let rect = crate::ui_style::test_ui::measure(&ctx, |ui| {
                    ui.set_width(600.0);
                    let action = row_ui(ui, &theme.palette, &mut browser, &r, &None, 1000);
                    assert_eq!(action, None, "drawing does nothing");
                });
                assert!(
                    rect.width() <= 600.0 + 0.5,
                    "{} in state {state}",
                    rect.width()
                );
            }
        }
    }

    #[test]
    fn rows_come_from_the_store() {
        let dir = std::env::temp_dir().join(format!("gq-browser-{}", uuid::Uuid::new_v4()));
        let store = WorkspaceStore::in_dir(&dir);
        assert!(read_rows(&store).unwrap().is_empty());
        let ws = crate::sim::WorkspaceDocument::new(crate::sim::CircuitDocument::new("A"));
        store.save("A", &ws).unwrap();
        let rows = read_rows(&store).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "A");
        assert!(rows[0].info.bytes.is_some() && rows[0].info.modified.is_some());
        assert_eq!(rows[0].origin, Some(Origin::Saved));
        assert!(rows[0].in_folder);
        std::fs::remove_dir_all(dir).ok();
    }
}
