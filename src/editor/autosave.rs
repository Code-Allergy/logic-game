//! Autosave and crash recovery: unsaved work is never only in memory for
//! long.
//!
//! While the open workspace is editable and has unsaved changes, its
//! manifest is written every [`AUTOSAVE_INTERVAL`] seconds (when it has
//! changed since the last autosave) to a *recovery record*
//! ([`Recovery`]), apart from the player's workspaces:
//!
//! - natively `.autosave.json` in the workspaces folder (next to the
//!   settings; hidden, so it is never listed as a workspace), written
//!   atomically;
//! - in the web build a hidden slot `.autosave` in browser storage
//!   (IndexedDB, through [`crate::storage::Slots`]), which the workspace
//!   list skips. A workspace can be several MiB, more than localStorage
//!   holds.
//!
//! ```json
//! { "format": "gatequest-autosave", "version": 1,
//!   "name": "Adder", "root": "<uuid>", "saved_at": 1765400000,
//!   "manifest": "<the workspace manifest text, as a save writes it>" }
//! ```
//!
//! The record is cleared when the work it holds is safe: the workspace
//! was saved and the store holds the save (in browser storage, once the
//! IndexedDB write has succeeded), its changes were undone back to the
//! saved state, another workspace was opened with nothing unsaved, or the
//! game exits and its save on exit succeeds
//! ([`crate::sim::systems::save_on_exit_system`]; a failed one keeps the
//! record). An emptied saved workspace is autosaved like any change.
//! So a record found at start-up means the game did not close cleanly
//! (a crash, a killed process, a closed tab). Unless the record holds
//! exactly what is saved under its name (a page closed after its save on
//! hide, see [`super::hide_save`]), the editor asks the player to
//! **Restore** it (opened as an unsaved workspace under its name, or a
//! free name when a different workspace now has it) or **Discard** it
//! (natively kept as `.autosave.discarded.json` until the next discard,
//! in case of a wrong click). Autosave waits until that answer.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bevy::prelude::*;
use bevy_egui::egui;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::EditorState;
use super::files::{OpenRequest, open_now};
use super::workspace::{
    Stored, WorkspaceStore, parse_workspace_text, workspace_to_json, write_atomic,
};
use crate::GameState;
use crate::sim::{
    ActiveCircuit, CircuitReader, LoadWorkspaceEvent, WorkspaceDocument, WorkspaceRevision,
};
use crate::storage::SharedSlots;
use crate::storage::slots::{Slot, SlotState, StorageState};

pub const AUTOSAVE_FORMAT: &str = "gatequest-autosave";
pub const AUTOSAVE_VERSION: u32 = 1;
/// The recovery file, in the workspaces folder.
pub const AUTOSAVE_FILE: &str = ".autosave.json";
/// The last discarded recovery file, kept until the next discard.
pub const DISCARDED_FILE: &str = ".autosave.discarded.json";
/// The recovery slot's key in browser storage. Workspace keys never start
/// with a dot ([`super::workspace::sanitize_workspace_name`]), and the
/// workspace list skips keys that do.
pub const AUTOSAVE_KEY: &str = ".autosave";
/// Seconds between autosaves of changed work.
pub const AUTOSAVE_INTERVAL: f64 = 30.0;

/// Unsaved work kept for recovery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recovery {
    pub format: String,
    pub version: u32,
    /// The name the workspace was open under.
    pub name: String,
    /// Its root circuit id.
    pub root: Uuid,
    /// When it was written, in seconds since 1970 (0 when unknown).
    #[serde(default)]
    pub saved_at: u64,
    /// The workspace manifest, as a save would write it.
    pub manifest: String,
}

impl Recovery {
    /// A record of `workspace`, open as `name`, written `saved_at`.
    pub fn of(
        name: &str,
        workspace: &WorkspaceDocument,
        saved_at: u64,
    ) -> Result<Recovery, String> {
        let manifest = workspace_to_json(name, workspace).map_err(|e| e.to_string())?;
        Ok(Recovery {
            format: AUTOSAVE_FORMAT.into(),
            version: AUTOSAVE_VERSION,
            name: name.to_string(),
            root: workspace.root.id,
            saved_at,
            manifest,
        })
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn from_json(text: &str) -> Result<Recovery, String> {
        let record: Recovery = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if record.format != AUTOSAVE_FORMAT || record.version != AUTOSAVE_VERSION {
            return Err(format!(
                "expected format \"{AUTOSAVE_FORMAT}\" version {AUTOSAVE_VERSION}"
            ));
        }
        Ok(record)
    }

    /// The workspace it holds.
    pub fn workspace(&self) -> Result<WorkspaceDocument, String> {
        parse_workspace_text(&self.name, &self.manifest).map_err(|e| e.to_string())
    }

    /// Whether `store` already holds exactly this work under its name
    /// (compared as documents, so formatting does not matter).
    pub fn matches_saved(&self, store: &WorkspaceStore) -> bool {
        let Ok(saved) = store.read(&self.name) else {
            return false;
        };
        let Ok(mine) = self.workspace() else {
            return false;
        };
        match (
            workspace_to_json(&self.name, &saved),
            workspace_to_json(&self.name, &mine),
        ) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        }
    }

    /// How long ago it was written, for the player ("3 minutes ago").
    pub fn age(&self, now: u64) -> String {
        if self.saved_at == 0 {
            return "recently".into();
        }
        time_ago(self.saved_at, now)
    }
}

/// How long before `now` the moment `then` was (both in seconds since
/// 1970), for the player: "less than a minute ago", "3 minutes ago".
pub fn time_ago(then: u64, now: u64) -> String {
    if now < then {
        return "recently".into();
    }
    let secs = now - then;
    let (n, unit) = match secs {
        0..60 => return "less than a minute ago".into(),
        60..3600 => (secs / 60, "minute"),
        3600..86_400 => (secs / 3600, "hour"),
        _ => (secs / 86_400, "day"),
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

/// Seconds since 1970, now.
pub fn now_unix() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        (js_sys::Date::now() / 1000.0) as u64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    }
}

/// Where the recovery record is kept.
#[derive(Debug, Clone)]
pub enum RecoveryStore {
    /// `.autosave.json` in this folder.
    Dir(PathBuf),
    /// The hidden slot in browser storage (or slots in memory, in tests).
    Slots(SharedSlots),
}

impl RecoveryStore {
    /// The record kept with `store` (a folder or browser slots).
    pub fn beside(store: &WorkspaceStore) -> Option<Self> {
        match (store.slots(), store.dir()) {
            (Some(slots), _) => Some(RecoveryStore::Slots(slots.clone())),
            (None, Some(dir)) => Some(RecoveryStore::Dir(dir.to_path_buf())),
            _ => None,
        }
    }

    /// Whether it can be read yet (browser storage opens asynchronously).
    pub fn ready(&self) -> bool {
        match self {
            RecoveryStore::Dir(_) => true,
            RecoveryStore::Slots(slots) => *slots.lock().state() != StorageState::Loading,
        }
    }

    fn file(dir: &Path) -> PathBuf {
        dir.join(AUTOSAVE_FILE)
    }

    /// The record, if there is one. A record that cannot be read is an
    /// error (it is left where it is).
    pub fn read(&self) -> Result<Option<Recovery>, String> {
        let text = match self {
            RecoveryStore::Dir(dir) => match std::fs::read_to_string(Self::file(dir)) {
                Ok(text) => text,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(e.to_string()),
            },
            RecoveryStore::Slots(slots) => match slots.lock().get(AUTOSAVE_KEY) {
                Some(slot) => slot.text.to_string(),
                None => return Ok(None),
            },
        };
        Recovery::from_json(&text).map(Some)
    }

    /// Write `record`, replacing any earlier one.
    pub fn write(&self, record: &Recovery) -> Result<(), String> {
        let text = record.to_json();
        match self {
            RecoveryStore::Dir(dir) => {
                super::workspace::create_private_dir_all(dir).map_err(|e| e.to_string())?;
                write_atomic(&Self::file(dir), text.as_bytes()).map_err(|e| e.to_string())?;
                // `write_atomic` keeps the previous text as a backup:
                // that is not wanted for a record that is replaced
                // every half minute.
                let _ = std::fs::remove_file(dir.join(format!("{AUTOSAVE_FILE}.bak")));
                Ok(())
            }
            RecoveryStore::Slots(slots) => slots
                .lock()
                .put(
                    AUTOSAVE_KEY,
                    Slot {
                        name: AUTOSAVE_KEY.into(),
                        text: text.into(),
                    },
                )
                .map(|_| ()),
        }
    }

    /// Remove the record (the work it held is safe).
    pub fn clear(&self) -> Result<(), String> {
        match self {
            RecoveryStore::Dir(dir) => match std::fs::remove_file(Self::file(dir)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            },
            RecoveryStore::Slots(slots) => {
                let mut slots = slots.lock();
                if slots.get(AUTOSAVE_KEY).is_none() {
                    return Ok(());
                }
                slots.remove(AUTOSAVE_KEY).map(|_| ())
            }
        }
    }

    /// Remove the record the player chose not to restore: natively it is
    /// kept as [`DISCARDED_FILE`] (replacing the last one).
    pub fn discard(&self) -> Result<(), String> {
        match self {
            RecoveryStore::Dir(dir) => {
                match std::fs::rename(Self::file(dir), dir.join(DISCARDED_FILE)) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                    _ => Ok(()),
                }
            }
            RecoveryStore::Slots(_) => self.clear(),
        }
    }
}

/// What start-up found (see [`check_recovery`]).
#[derive(Debug, Clone, PartialEq)]
pub enum Found {
    /// No record, or one that holds what is saved (it was cleared).
    Nothing,
    /// Work to offer back.
    Offer(Recovery),
    /// A record that cannot be read (left in place), and why.
    Unreadable(String),
}

/// Look for work left by a session that did not close cleanly. A record
/// whose work is already saved under its name is cleared.
pub fn check_recovery(recovery: &RecoveryStore, store: &WorkspaceStore) -> Found {
    match recovery.read() {
        Ok(None) => Found::Nothing,
        Err(e) => Found::Unreadable(e),
        Ok(Some(record)) if record.matches_saved(store) => {
            if let Err(e) = recovery.clear() {
                warn!("Cannot clear the autosave: {e}");
            }
            Found::Nothing
        }
        Ok(Some(record)) => match record.workspace() {
            Ok(_) => Found::Offer(record),
            Err(e) => Found::Unreadable(e),
        },
    }
}

/// The request that opens a recovered workspace: unsaved, under its name
/// unless a different workspace is saved there now (then a free name, so
/// that saving it replaces nothing).
pub fn restore_request(record: &Recovery, store: &WorkspaceStore) -> Result<OpenRequest, String> {
    let mut workspace = record.workspace()?;
    let name = match store.stored(&record.name) {
        Stored::Missing => record.name.clone(),
        Stored::Root(root) if root == record.root => record.name.clone(),
        _ => store.unique_name(&format!("{} (recovered)", record.name)),
    };
    workspace.root.name = name.clone();
    let status = if name == record.name {
        format!("Restored the unsaved changes to \"{name}\". Save them to keep them.")
    } else {
        format!(
            "Restored the unsaved changes to \"{}\" as \"{name}\" (a different workspace has \
             that name now). Save them to keep them.",
            record.name
        )
    };
    Ok(OpenRequest::Workspace {
        name,
        workspace: Arc::new(workspace),
        read_only: false,
        unsaved: true,
        status: Some(status),
    })
}

/// When to autosave, from what the frame loop sees.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AutosaveClock {
    /// The open work last written: (root, name, revision).
    written: Option<(Uuid, String, u64)>,
    /// When the open work first had changes not yet written.
    since: Option<f64>,
    /// A record is (or may be) stored for the open work.
    stored: bool,
    /// A restored workspace (its root id) is being opened: until it is
    /// (or [`RESTORE_WAIT`] seconds have passed, from when it was first
    /// looked for), the frames show the workspace before it, whose state
    /// says nothing about the record.
    awaiting: Option<(Uuid, Option<f64>)>,
}

/// The most seconds the clock waits for a restored workspace to open.
pub const RESTORE_WAIT: f64 = 5.0;

/// What [`AutosaveClock::step`] asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutosaveStep {
    Nothing,
    /// Write the open work now.
    Write,
    /// The work is safe: remove the record.
    Clear,
}

impl AutosaveClock {
    /// The open work is `live` (root, name, revision), `dirty` when it is
    /// editable with unsaved changes; `now` in seconds.
    /// `stored`: the store holds what was saved (in browser storage a
    /// save is in the mirror at once and stored a moment later, or not
    /// at all if the write fails); a clean workspace whose save is not
    /// stored yet keeps its record.
    pub fn step(
        &mut self,
        live: (Uuid, &str, u64),
        dirty: bool,
        stored: bool,
        now: f64,
    ) -> AutosaveStep {
        if let Some((root, since)) = &mut self.awaiting {
            let since = *since.get_or_insert(now);
            if *root != live.0 && now - since < RESTORE_WAIT {
                return AutosaveStep::Nothing;
            }
            self.awaiting = None;
        }
        if !dirty {
            self.since = None;
            self.written = None;
            if !stored {
                return AutosaveStep::Nothing;
            }
            if std::mem::take(&mut self.stored) {
                return AutosaveStep::Clear;
            }
            return AutosaveStep::Nothing;
        }
        let (root, name, revision) = live;
        let same = self
            .written
            .as_ref()
            .is_some_and(|(r, n, v)| *r == root && n == name && *v == revision);
        if same {
            self.since = None;
            return AutosaveStep::Nothing;
        }
        let since = *self.since.get_or_insert(now);
        if now - since >= AUTOSAVE_INTERVAL {
            AutosaveStep::Write
        } else {
            AutosaveStep::Nothing
        }
    }

    /// The open work was written.
    pub fn written(&mut self, live: (Uuid, &str, u64)) {
        self.written = Some((live.0, live.1.to_string(), live.2));
        self.since = None;
        self.stored = true;
    }

    /// The record of the workspace with root `root` was restored and it
    /// is being opened: the record stays until that work is safe.
    pub fn restoring(&mut self, root: Uuid) {
        self.stored = true;
        self.awaiting = Some((root, None));
    }
}

/// The autosave's state: the workspaces it keeps a record beside, its
/// clock, and the record found at start-up waiting for the player's
/// answer.
#[derive(Resource, Debug, Clone)]
pub struct Autosave {
    /// The player's workspaces (`None`: autosave is off, for tools).
    pub workspaces: Option<WorkspaceStore>,
    /// Where the record is kept, beside them.
    pub store: Option<RecoveryStore>,
    pub clock: AutosaveClock,
    /// Start-up has looked for a record.
    pub checked: bool,
    /// A record waiting for Restore or Discard.
    pub offer: Option<Recovery>,
}

impl Autosave {
    /// Autosave beside `workspaces` (`None`: off, for tools and tests).
    pub fn new(workspaces: Option<WorkspaceStore>) -> Self {
        Self {
            store: workspaces.as_ref().and_then(RecoveryStore::beside),
            workspaces,
            clock: AutosaveClock::default(),
            checked: false,
            offer: None,
        }
    }
}

impl Default for Autosave {
    fn default() -> Self {
        Self::new(None)
    }
}

/// Look for a recovery record once the storage can be read.
pub fn recovery_check_system(mut autosave: ResMut<Autosave>) {
    if autosave.checked {
        return;
    }
    let Some(recovery) = autosave.store.clone() else {
        autosave.checked = true;
        return;
    };
    if !recovery.ready() {
        return;
    }
    autosave.checked = true;
    let Some(store) = autosave.workspaces.clone() else {
        return;
    };
    match check_recovery(&recovery, &store) {
        Found::Nothing => {}
        Found::Offer(record) => {
            info!("Found unsaved work from {}: offering it back", record.name);
            autosave.offer = Some(record);
        }
        Found::Unreadable(e) => warn!("Cannot read the autosave (left in place): {e}"),
    }
}

/// Write the open work to the recovery record every
/// [`AUTOSAVE_INTERVAL`] seconds while it has unsaved changes, and clear
/// the record once it is safe.
pub fn autosave_system(
    reader: CircuitReader,
    revision: Res<WorkspaceRevision>,
    time: Res<Time<Real>>,
    mut autosave: ResMut<Autosave>,
) {
    // Nothing is written or cleared until start-up's record is answered.
    if !autosave.checked || autosave.offer.is_some() {
        return;
    }
    let Some(recovery) = autosave.store.clone() else {
        return;
    };
    let active = &reader.active;
    let dirty = !active.read_only && revision.is_dirty();
    let live = (active.uuid, active.name.as_str(), revision.current);
    // Browser storage: a save is safe once IndexedDB holds it.
    let stored = autosave.workspaces.as_ref().is_none_or(|store| {
        !matches!(
            store.slot_state(&active.name),
            Some(SlotState::Pending | SlotState::SessionOnly(_))
        )
    });
    let step =
        autosave
            .bypass_change_detection()
            .clock
            .step(live, dirty, stored, time.elapsed_secs_f64());
    match step {
        AutosaveStep::Nothing => {}
        AutosaveStep::Clear => {
            if let Err(e) = recovery.clear() {
                warn!("Cannot clear the autosave: {e}");
            }
        }
        AutosaveStep::Write => {
            let workspace = reader.workspace();
            // Mark it written even on failure: retried after the next
            // change, not every frame.
            autosave.bypass_change_detection().clock.written(live);
            // An empty workspace that was never saved has nothing to
            // keep; an emptied saved one does (an older record must not
            // bring its parts back).
            let empty = workspace.root.nodes.is_empty() && workspace.definitions.is_empty();
            let saved = autosave
                .workspaces
                .as_ref()
                .is_some_and(|store| store.stored(&active.name) == Stored::Root(active.uuid));
            if empty && !saved {
                return;
            }
            match Recovery::of(&active.name, &workspace, now_unix())
                .and_then(|record| recovery.write(&record))
            {
                Ok(()) => debug!("Autosaved \"{}\"", active.name),
                Err(e) => warn!("Cannot autosave \"{}\": {e}", active.name),
            }
        }
    }
}

/// After the save on exit: the work is safe, the record goes; if the
/// save failed (the work is still unsaved), it stays for the next start.
pub fn clear_on_exit_system(
    mut exit: MessageReader<AppExit>,
    autosave: Res<Autosave>,
    active: Option<Res<ActiveCircuit>>,
    revision: Option<Res<WorkspaceRevision>>,
) {
    if exit.read().next().is_none() {
        return;
    }
    // Answered or not, a pending offer stays for the next start.
    if autosave.offer.is_some() {
        return;
    }
    // The save on exit marks the work saved when it succeeds: still
    // unsaved, the record is all there is of it.
    let unsaved = revision.is_some_and(|r| r.is_dirty()) && active.is_none_or(|a| !a.read_only);
    if unsaved {
        warn!("Keeping the autosave: the work was not saved on exit");
        return;
    }
    if let Some(recovery) = &autosave.store
        && let Err(e) = recovery.clear()
    {
        warn!("Cannot clear the autosave on exit: {e}");
    }
}

/// The player's answer to the recovery question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryAnswer {
    Restore,
    Discard,
}

/// Act on the player's answer: open the recovered work (behind nothing:
/// at start-up there is nothing unsaved to lose), or put it aside.
pub fn answer_recovery(
    autosave: &mut Autosave,
    answer: RecoveryAnswer,
    editor: Option<&mut EditorState>,
    load: &mut MessageWriter<LoadWorkspaceEvent>,
) {
    let Some(record) = autosave.offer.take() else {
        return;
    };
    let recovery = autosave.store.clone();
    let store = autosave
        .workspaces
        .clone()
        .unwrap_or_else(WorkspaceStore::player);
    match answer {
        RecoveryAnswer::Restore => match restore_request(&record, &store) {
            Ok(request) => {
                // The record stays until the restored work is saved: the
                // clock clears it on the first clean frame.
                autosave.clock.restoring(record.root);
                open_now(editor, load, request);
            }
            Err(e) => {
                autosave.offer = Some(record);
                if let Some(editor) = editor {
                    editor.fail(format!("Cannot restore the unsaved work: {e}"));
                }
            }
        },
        RecoveryAnswer::Discard => {
            if let Some(recovery) = recovery
                && let Err(e) = recovery.discard()
            {
                warn!("Cannot discard the autosave: {e}");
            }
        }
    }
}

/// The recovery question, over the editor.
pub fn recovery_prompt_system(
    mut contexts: bevy_egui::EguiContexts,
    mut autosave: ResMut<Autosave>,
    mut editor: ResMut<EditorState>,
    mut load: MessageWriter<LoadWorkspaceEvent>,
    theme: Res<crate::theme::Theme>,
    state: Res<State<GameState>>,
) -> Result<(), BevyError> {
    use crate::ui_style::{card, chunky_button, egui_color, heavy};
    let Some(record) = autosave.offer.as_ref() else {
        return Ok(());
    };
    if state.get() != &GameState::Simulating {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?;
    if !crate::ui_style::workshop_fonts_ready(ctx) {
        return Ok(());
    }
    let palette = theme.palette;
    let mut answer = None;
    let when = record.age(now_unix());
    let name = record.name.clone();
    egui::Modal::new(egui::Id::new("hud_recover_work"))
        .frame(card(&palette).inner_margin(egui::Margin::same(18)))
        .show(ctx, |ui| {
            ui.set_max_width(440.0);
            ui.label(egui::RichText::new("Recover unsaved work?").font(heavy(18.0)));
            ui.add_space(6.0);
            ui.label(format!(
                "GateQuest did not close cleanly. Changes to \"{name}\" from {when} were \
                 not saved."
            ));
            ui.add_space(4.0);
            ui.colored_label(
                egui_color(palette.text_secondary),
                "Restore opens them as an unsaved workspace; nothing saved is replaced.",
            );
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if chunky_button(ui, &palette, "Restore", true).clicked() {
                    answer = Some(RecoveryAnswer::Restore);
                }
                if chunky_button(ui, &palette, "Discard", false)
                    .on_hover_text("Throw the unsaved changes away")
                    .clicked()
                {
                    answer = Some(RecoveryAnswer::Discard);
                }
            });
        });
    if let Some(answer) = answer {
        answer_recovery(&mut autosave, answer, Some(&mut editor), &mut load);
    }
    Ok(())
}

/// Autosave, the start-up check and the recovery question.
pub struct AutosavePlugin;

impl Plugin for AutosavePlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<Autosave>() {
            app.insert_resource(Autosave::new(Some(WorkspaceStore::player())));
        }
        app.add_systems(Update, (recovery_check_system, autosave_system).chain())
            .add_systems(
                bevy_egui::EguiPrimaryContextPass,
                recovery_prompt_system.run_if(resource_exists::<State<GameState>>),
            )
            .add_systems(
                Last,
                clear_on_exit_system
                    .in_set(bevy::app::OnAppExitSystems)
                    .after(crate::sim::systems::save_on_exit_system),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::CircuitDocument;
    use crate::storage::slots::Slots;

    fn temp_dir() -> PathBuf {
        std::env::temp_dir().join(format!("gq-autosave-{}", Uuid::new_v4()))
    }

    fn adder() -> WorkspaceDocument {
        crate::sim::demos::catalog()
            .unwrap()
            .get("counter")
            .map(|d| crate::sim::demos::editable_copy(&d.workspace, "Adder"))
            .unwrap()
    }

    #[test]
    fn a_record_round_trips_through_json() {
        let ws = adder();
        let record = Recovery::of("Adder", &ws, 1_765_400_000).unwrap();
        let back = Recovery::from_json(&record.to_json()).unwrap();
        assert_eq!(back, record);
        let restored = back.workspace().unwrap();
        assert_eq!(restored.root.id, ws.root.id);
        assert_eq!(
            workspace_to_json("Adder", &restored).unwrap(),
            record.manifest
        );
        assert!(Recovery::from_json(r#"{"format":"x","version":1}"#).is_err());
        assert!(Recovery::from_json("not json").is_err());
    }

    #[test]
    fn records_are_written_read_and_cleared_on_disk_and_in_the_browser() {
        let dir = temp_dir();
        let slots = SharedSlots::new(Slots::in_memory());
        let record = Recovery::of("Adder", &adder(), 7).unwrap();
        for recovery in [
            RecoveryStore::Dir(dir.clone()),
            RecoveryStore::Slots(slots.clone()),
        ] {
            assert!(recovery.ready());
            assert_eq!(recovery.read().unwrap(), None);
            recovery.write(&record).unwrap();
            assert_eq!(recovery.read().unwrap().as_ref(), Some(&record));
            recovery.clear().unwrap();
            assert_eq!(recovery.read().unwrap(), None);
            recovery.clear().unwrap();
        }
        // Natively, a discarded record is put aside, not lost.
        let recovery = RecoveryStore::Dir(dir.clone());
        recovery.write(&record).unwrap();
        recovery.discard().unwrap();
        assert_eq!(recovery.read().unwrap(), None);
        let kept = std::fs::read_to_string(dir.join(DISCARDED_FILE)).unwrap();
        assert_eq!(Recovery::from_json(&kept).unwrap(), record);
        // The record is not a workspace.
        assert!(WorkspaceStore::in_dir(&dir).list().unwrap().is_empty());
        let browser = WorkspaceStore::in_browser(slots.clone(), &[]);
        RecoveryStore::Slots(slots).write(&record).unwrap();
        assert!(browser.list().unwrap().is_empty());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn browser_records_wait_for_the_storage_to_open() {
        let slots = SharedSlots::new(Slots::new(Box::new(crate::storage::slots::NoPersist)));
        let recovery = RecoveryStore::Slots(slots.clone());
        assert!(!recovery.ready());
        slots.lock().loaded(vec![]);
        assert!(recovery.ready());
    }

    #[test]
    fn start_up_offers_unsaved_work_and_drops_work_already_saved() {
        let dir = temp_dir();
        let store = WorkspaceStore::in_dir(&dir);
        let recovery = RecoveryStore::Dir(dir.clone());
        let ws = adder();
        assert_eq!(check_recovery(&recovery, &store), Found::Nothing);

        // Never saved: offered.
        let record = Recovery::of("Adder", &ws, 1).unwrap();
        recovery.write(&record).unwrap();
        assert_eq!(
            check_recovery(&recovery, &store),
            Found::Offer(record.clone())
        );

        // Saved as it is (the page was closed after its save on hide):
        // nothing to offer, and the record goes.
        store.save("Adder", &ws).unwrap();
        assert_eq!(check_recovery(&recovery, &store), Found::Nothing);
        assert_eq!(recovery.read().unwrap(), None);

        // Saved, then changed: offered.
        let mut changed = ws.clone();
        changed.root.nodes.truncate(1);
        let record = Recovery::of("Adder", &changed, 1).unwrap();
        recovery.write(&record).unwrap();
        assert_eq!(check_recovery(&recovery, &store), Found::Offer(record));

        // Damaged: left in place, and said so.
        std::fs::write(dir.join(AUTOSAVE_FILE), "{").unwrap();
        assert!(matches!(
            check_recovery(&recovery, &store),
            Found::Unreadable(_)
        ));
        assert!(dir.join(AUTOSAVE_FILE).exists());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn restoring_never_replaces_a_different_workspace() {
        let dir = temp_dir();
        let store = WorkspaceStore::in_dir(&dir);
        let ws = adder();
        let record = Recovery::of("Adder", &ws, 1).unwrap();
        let name_of = |request: OpenRequest| match request {
            OpenRequest::Workspace {
                name,
                unsaved,
                read_only,
                workspace,
                ..
            } => {
                assert!(unsaved && !read_only);
                assert_eq!(workspace.root.name, name);
                name
            }
            other => panic!("{other:?}"),
        };
        // Free name, or the same workspace saved there: its own name.
        assert_eq!(name_of(restore_request(&record, &store).unwrap()), "Adder");
        store.save("Adder", &ws).unwrap();
        assert_eq!(name_of(restore_request(&record, &store).unwrap()), "Adder");
        // Another workspace has the name now: a free one.
        let other = WorkspaceDocument::new(CircuitDocument::new("Adder"));
        std::fs::remove_dir_all(&dir).unwrap();
        store.save("Adder", &other).unwrap();
        assert_eq!(
            name_of(restore_request(&record, &store).unwrap()),
            "Adder (recovered)"
        );
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn the_clock_writes_changed_work_every_interval_and_clears_when_safe() {
        let mut clock = AutosaveClock::default();
        let root = Uuid::new_v4();
        let at = |rev| (root, "Adder", rev);
        // Clean: nothing.
        assert_eq!(clock.step(at(0), false, true, 0.0), AutosaveStep::Nothing);
        // An edit: written once the interval has passed since it began.
        assert_eq!(clock.step(at(1), true, true, 1.0), AutosaveStep::Nothing);
        assert_eq!(clock.step(at(2), true, true, 20.0), AutosaveStep::Nothing);
        assert_eq!(
            clock.step(at(3), true, true, 1.0 + AUTOSAVE_INTERVAL),
            AutosaveStep::Write
        );
        clock.written(at(3));
        // Unchanged since: nothing more, however long.
        assert_eq!(clock.step(at(3), true, true, 500.0), AutosaveStep::Nothing);
        // Changed again: another interval.
        assert_eq!(clock.step(at(4), true, true, 501.0), AutosaveStep::Nothing);
        assert_eq!(
            clock.step(at(4), true, true, 501.0 + AUTOSAVE_INTERVAL),
            AutosaveStep::Write
        );
        clock.written(at(4));
        // Saved but not stored yet (a browser write running): kept.
        assert_eq!(
            clock.step(at(4), false, false, 599.0),
            AutosaveStep::Nothing
        );
        // Saved and stored: the record goes, once.
        assert_eq!(clock.step(at(4), false, true, 600.0), AutosaveStep::Clear);
        assert_eq!(clock.step(at(4), false, true, 601.0), AutosaveStep::Nothing);
        // A restored record: the frames before the restored workspace
        // opens (another one, clean) leave it; once open, it is kept
        // while unsaved and cleared when saved.
        let restored = Uuid::new_v4();
        clock.restoring(restored);
        assert_eq!(clock.step(at(4), false, true, 602.0), AutosaveStep::Nothing);
        assert_eq!(clock.step(at(4), false, true, 603.0), AutosaveStep::Nothing);
        let mine = |rev| (restored, "Adder", rev);
        assert_eq!(
            clock.step(mine(0), true, true, 604.0),
            AutosaveStep::Nothing
        );
        assert_eq!(clock.step(mine(0), false, true, 700.0), AutosaveStep::Clear);
        // A restore that never opens stops holding the clock.
        clock.restoring(Uuid::new_v4());
        assert_eq!(clock.step(at(4), false, true, 800.0), AutosaveStep::Nothing);
        assert_eq!(
            clock.step(at(4), false, true, 800.0 + RESTORE_WAIT),
            AutosaveStep::Clear
        );
    }

    #[test]
    fn ages_read_naturally() {
        let r = |at| Recovery {
            format: AUTOSAVE_FORMAT.into(),
            version: 1,
            name: "a".into(),
            root: Uuid::nil(),
            saved_at: at,
            manifest: String::new(),
        };
        assert_eq!(r(0).age(100), "recently");
        assert_eq!(r(100).age(130), "less than a minute ago");
        assert_eq!(r(100).age(160), "1 minute ago");
        assert_eq!(r(100).age(100 + 7200), "2 hours ago");
        assert_eq!(r(100).age(100 + 3 * 86_400), "3 days ago");
    }
}
