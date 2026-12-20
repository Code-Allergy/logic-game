//! Workspace files (save format versions 5 and 6; see
//! `docs/save-format.md`).
//!
//! The editor writes version 5, the expanded form. Version 6, the
//! hand-editable authoring form of the built-in demos
//! ([`crate::sim::source`]), is also read: it is expanded on load, with
//! `"demo/circuit"` references resolved against the built-in demos.
//!
//! A workspace is a folder `<workspaces>/<name>/` holding one
//! `manifest.json` (and `manifest.json.bak`, the previous save). The
//! workspaces folder is in the player's data folder (see
//! [`WorkspaceStore::player`]). The web build keeps the same manifests in
//! the browser's storage instead (IndexedDB, see [`crate::storage`]), one
//! per workspace, keyed by [`name_key`]:
//!
//! ```json
//! {
//!   "format": "gatequest-workspace",
//!   "version": 5,
//!   "name": "My circuit",
//!   "root": "<uuid of the root circuit>",
//!   "circuits": [ { "id": "...", "name": "...", "nodes": [...], "wires": [...] } ]
//! }
//! ```
//!
//! Files from earlier versions (manifest versions 1–4 and legacy single
//! `<name>.json` files) are refused with [`WorkspaceError::UnsupportedVersion`];
//! they are not migrated. So are files from a newer version of the game.
//!
//! Names: a workspace name becomes a folder name through
//! [`sanitize_workspace_name`] (no path separators, no `..`, no leading
//! dot, no Windows device names, no trailing dots or spaces), and two
//! names are the same workspace slot when their [`name_key`]s match
//! (case-insensitively, as on Windows and macOS file systems). A save
//! never replaces a *different* workspace (another root circuit id): see
//! [`WorkspaceStore::plan_save`]. Both kinds of store follow these rules.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::DEFAULT_WORKSPACE_EXT;
use crate::sim::document::CircuitTests;
use crate::sim::source::{self, Externals};
use crate::sim::{CircuitDocument, CircuitLibrary, TickRate, WorkspaceDocument, demos};
use crate::storage::slots::{SharedSlots, Slot, SlotState, StorageState};

/// Why the browser store decides nothing yet.
const STORAGE_OPENING: &str = "Browser storage is still opening; try again in a moment.";

pub const WORKSPACE_MANIFEST_FILE: &str = "manifest.json";
/// Format tag written to every manifest.
pub const WORKSPACE_FORMAT: &str = "gatequest-workspace";
/// The version the editor writes: the expanded form. Version 5 is the
/// first written for the simulation v2 circuit model; earlier versions are
/// refused.
pub const WORKSPACE_VERSION: u32 = 5;
/// The hand-editable authoring form, also read (see [`crate::sim::source`]).
pub const SOURCE_VERSION: u32 = source::SOURCE_VERSION as u32;

#[derive(Debug)]
pub enum WorkspaceError {
    Io(io::Error),
    Parse(serde_json::Error),
    /// A workspace in an older (or unknown) format, or made by a newer
    /// version of the game (`newer`).
    UnsupportedVersion {
        name: String,
        found: Option<u64>,
        newer: bool,
    },
    Invalid(String),
}

impl fmt::Display for WorkspaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WorkspaceError::Io(e) => write!(f, "{e}"),
            WorkspaceError::Parse(e) => write!(f, "workspace file is not valid: {e}"),
            WorkspaceError::UnsupportedVersion {
                name,
                found: Some(found),
                newer: true,
            } => write!(
                f,
                "Workspace \"{name}\" was made by a newer version of GateQuest (save format \
                 version {found}); this version reads versions {WORKSPACE_VERSION} and \
                 {SOURCE_VERSION}. Update GateQuest to open it. The file is left as it is."
            ),
            WorkspaceError::UnsupportedVersion { name, found, .. } => {
                let found = found.map_or_else(
                    || "an unknown version".to_string(),
                    |v| format!("version {v}"),
                );
                write!(
                    f,
                    "Workspace \"{name}\" was saved in save format {found}, which this version of \
                     GateQuest cannot open (it reads versions {WORKSPACE_VERSION} and {SOURCE_VERSION}). \
                     Workspaces saved before the simulation v2 update are not converted; rebuild the circuit and save \
                     it again."
                )
            }
            WorkspaceError::Invalid(e) => write!(f, "workspace is invalid: {e}"),
        }
    }
}

impl std::error::Error for WorkspaceError {}

impl From<io::Error> for WorkspaceError {
    fn from(e: io::Error) -> Self {
        WorkspaceError::Io(e)
    }
}

impl From<serde_json::Error> for WorkspaceError {
    fn from(e: serde_json::Error) -> Self {
        WorkspaceError::Parse(e)
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct WorkspaceFile {
    format: String,
    version: u32,
    name: String,
    root: Uuid,
    /// The simulation rate it opens with (left out when it sets none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tick_rate: Option<TickRate>,
    circuits: Vec<CircuitDocument>,
    /// Stored tests by circuit id (left out when there are none).
    #[serde(default, skip_serializing_if = "CircuitTests::is_empty")]
    tests: CircuitTests,
    /// Signals watched in the waveform viewer (left out when there are
    /// none; older files have none).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    watches: Vec<crate::sim::WatchedSignal>,
}

/// Environment variable that overrides the player's data folder (the
/// workspaces go in its `workspaces` subfolder). Tests and tools use it so
/// they never touch the player's files.
pub const DATA_DIR_ENV: &str = "GATEQUEST_DATA_DIR";

/// The player's data folder, from the environment:
///
/// - `GATEQUEST_DATA_DIR` when set;
/// - Windows: `%APPDATA%\GateQuest`;
/// - macOS: `~/Library/Application Support/GateQuest`;
/// - other systems: `$XDG_DATA_HOME/gatequest`, else
///   `~/.local/share/gatequest`.
///
/// `None` when none of these is set (to an absolute path).
pub fn player_data_dir() -> Option<PathBuf> {
    data_dir_from(|key| std::env::var_os(key))
}

/// [`player_data_dir`] with the environment read through `var`.
pub fn data_dir_from(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    if let Some(dir) = var(DATA_DIR_ENV).filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    let absolute = |key: &str| {
        var(key)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    if cfg!(target_os = "windows") {
        absolute("APPDATA").map(|dir| dir.join("GateQuest"))
    } else if cfg!(target_os = "macos") {
        absolute("HOME").map(|home| home.join("Library/Application Support/GateQuest"))
    } else {
        absolute("XDG_DATA_HOME")
            .or_else(|| absolute("HOME").map(|home| home.join(".local/share")))
            .map(|dir| dir.join("gatequest"))
    }
}

/// What is saved under a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stored {
    Missing,
    /// A workspace with this root circuit id.
    Root(Uuid),
    /// Something this version cannot open (an old or newer format, a
    /// damaged file): never overwritten.
    Unreadable,
}

/// What a save does when the name holds a different workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnConflict {
    /// Refuse, with a message (an explicit save: the player picks another
    /// name).
    Refuse,
    /// Save under a free name instead (saving on exit: nothing is lost).
    Rename,
}

/// Where and how a save goes (see [`WorkspaceStore::plan_save`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavePlan {
    pub name: String,
    /// A save under a new name ("Save As"): the copy gets a fresh root id,
    /// so it is a workspace of its own (chips are keyed by root id).
    pub fresh_root: bool,
}

/// What a save did besides writing the file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SaveReport {
    /// Ports that had no label and were named in the file, as
    /// `"in0" (Input in "Adder")`.
    pub named_ports: Vec<String>,
}

/// A finished save of the open workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub name: String,
    /// The root id written (fresh after a Save As).
    pub root: Uuid,
    pub save_as: bool,
    pub report: SaveReport,
}

impl Saved {
    /// The status line for the player.
    pub fn message(&self, previous: &str) -> String {
        let mut message = if self.save_as && !previous.trim().is_empty() {
            format!(
                "Saved as a new workspace \"{}\" (\"{previous}\" is unchanged).",
                self.name
            )
        } else {
            format!("Saved workspace \"{}\".", self.name)
        };
        if !self.report.named_ports.is_empty() {
            message.push_str(&format!(
                " Unlabelled ports were named {}.",
                self.report.named_ports.join(", ")
            ));
        }
        message
    }
}

/// Where a listed workspace comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// Saved by the player.
    Saved,
    /// Built in, not saved: in the web build [`WEB_WORKSPACES`], natively
    /// the folders in [`builtin_workspaces_dir`].
    Builtin,
    /// Saved by the player under the name of a built-in workspace, which
    /// it hides: deleting the saved copy brings the built-in one back.
    SavedOverBuiltin,
}

/// What a delete did (see [`WorkspaceStore::delete`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Deleted {
    Gone,
    /// The built-in workspace of that name is listed again.
    BuiltinBack,
    /// Its folder was moved here (in the hidden trash folder of the
    /// workspaces folder), from where it can be put back by hand.
    Trashed(PathBuf),
}

/// The hidden folder deleted workspaces are moved to, in the workspaces
/// folder.
pub const TRASH_DIR: &str = ".trash";

/// What the workspace browser shows about a saved workspace besides its
/// name (see [`WorkspaceStore::info`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WorkspaceInfo {
    /// When it was last saved, in seconds since 1970 (natively only).
    pub modified: Option<u64>,
    /// The size of its manifest.
    pub bytes: Option<u64>,
}

/// A save worked out and serialized, not written yet (see
/// [`WorkspaceStore::prepare_save`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedSave {
    pub name: String,
    pub root: Uuid,
    pub save_as: bool,
    pub report: SaveReport,
    /// The manifest text.
    pub text: String,
}

/// The player's saved workspaces.
///
/// Natively, a folder of workspace folders, plus, read-only, the folder
/// older versions used (`./workspaces` in the launch folder) so that
/// nothing saved there goes missing, and the built-in workspaces shipped
/// with the game ([`builtin_workspaces_dir`]). Workspaces are always
/// written to the main folder; one found only in the old folder is moved
/// over by its next save (the old copy stays where it is), and a saved
/// built-in one hides the built-in one of the same name (which comes back
/// if the saved folder is removed).
///
/// In the web build, the manifests in the browser's storage
/// ([`crate::storage::slots`]), plus, read-only, the workspaces built into
/// the page ([`WEB_WORKSPACES`]): a saved workspace hides the built-in one
/// of the same name, and deleting it brings that one back.
#[derive(Debug, Clone)]
pub struct WorkspaceStore {
    kind: StoreKind,
}

#[derive(Debug, Clone)]
enum StoreKind {
    Files {
        dir: PathBuf,
        legacy: Option<PathBuf>,
        /// Read-only built-in workspaces, listed under the saved ones.
        builtin: Option<PathBuf>,
    },
    Browser {
        slots: SharedSlots,
        builtins: &'static [(&'static str, &'static str)],
    },
}

impl PartialEq for WorkspaceStore {
    fn eq(&self, other: &Self) -> bool {
        match (&self.kind, &other.kind) {
            (
                StoreKind::Files {
                    dir,
                    legacy,
                    builtin,
                },
                StoreKind::Files {
                    dir: d2,
                    legacy: l2,
                    builtin: b2,
                },
            ) => dir == d2 && legacy == l2 && builtin == b2,
            (
                StoreKind::Browser { slots, builtins },
                StoreKind::Browser {
                    slots: s2,
                    builtins: b2,
                },
            ) => slots.same(s2) && std::ptr::eq(*builtins, *b2),
            _ => false,
        }
    }
}

/// The text of a workspace found in a browser store.
enum Found {
    Saved(Slot),
    Builtin(&'static str, &'static str),
}

impl WorkspaceStore {
    /// The workspaces in `dir` only.
    pub fn in_dir(dir: impl Into<PathBuf>) -> Self {
        Self {
            kind: StoreKind::Files {
                dir: dir.into(),
                legacy: None,
                builtin: None,
            },
        }
    }

    /// The workspaces in `dir`, falling back to `legacy` for reading.
    pub fn with_legacy(dir: impl Into<PathBuf>, legacy: impl Into<PathBuf>) -> Self {
        Self {
            kind: StoreKind::Files {
                dir: dir.into(),
                legacy: Some(legacy.into()),
                builtin: None,
            },
        }
    }

    /// This folder store with the read-only built-in workspaces in
    /// `builtin` (a folder of workspace folders), listed under the saved
    /// ones. (No change to a browser store, whose built-ins are in the
    /// page.)
    pub fn with_builtins(mut self, builtin: impl Into<PathBuf>) -> Self {
        if let StoreKind::Files { builtin: b, .. } = &mut self.kind {
            *b = Some(builtin.into());
        }
        self
    }

    /// The workspaces kept in `slots` (browser storage, or memory in the
    /// tests), with the read-only `builtins` (name, manifest text) listed
    /// under them.
    pub fn in_browser(
        slots: SharedSlots,
        builtins: &'static [(&'static str, &'static str)],
    ) -> Self {
        Self {
            kind: StoreKind::Browser { slots, builtins },
        }
    }

    /// The player's workspaces: natively `workspaces/` in
    /// [`player_data_dir`] (or `./workspaces` when there is no data
    /// folder), reading the old `./workspaces` too when it exists; in the
    /// web build the browser's storage ([`crate::storage::player_slots`])
    /// and the built-in [`WEB_WORKSPACES`].
    #[cfg(target_arch = "wasm32")]
    pub fn player() -> Self {
        Self::in_browser(crate::storage::player_slots(), WEB_WORKSPACES)
    }

    /// The player's workspaces: natively `workspaces/` in
    /// [`player_data_dir`] (or `./workspaces` when there is no data
    /// folder), reading the old `./workspaces` too when it exists; in the
    /// web build the browser's storage ([`crate::storage::player_slots`])
    /// and the built-in [`WEB_WORKSPACES`].
    #[cfg(not(target_arch = "wasm32"))]
    pub fn player() -> Self {
        let old = Path::new(crate::WORKSPACE_DIR);
        let store = match player_data_dir() {
            Some(data) => {
                let dir = data.join("workspaces");
                // An explicit data folder (tests, tools) stands alone.
                let overridden = std::env::var_os(DATA_DIR_ENV).is_some_and(|v| !v.is_empty());
                let same = fs::canonicalize(old).ok() == fs::canonicalize(&dir).ok();
                if !overridden && old.is_dir() && !same {
                    Self::with_legacy(dir, old)
                } else {
                    Self::in_dir(dir)
                }
            }
            None => Self::in_dir(old),
        };
        match builtin_workspaces_dir() {
            Some(builtin) => store.with_builtins(builtin),
            None => store,
        }
    }

    /// The built-in workspaces' folder, if this store has one.
    pub fn builtin_dir(&self) -> Option<&Path> {
        match &self.kind {
            StoreKind::Files { builtin, .. } => builtin.as_deref(),
            StoreKind::Browser { .. } => None,
        }
    }

    /// The folder saves go to (`None` for browser storage).
    pub fn dir(&self) -> Option<&Path> {
        match &self.kind {
            StoreKind::Files { dir, .. } => Some(dir),
            StoreKind::Browser { .. } => None,
        }
    }

    /// The older folder also read, if any.
    pub fn legacy(&self) -> Option<&Path> {
        match &self.kind {
            StoreKind::Files { legacy, .. } => legacy.as_deref(),
            StoreKind::Browser { .. } => None,
        }
    }

    /// Where the workspaces are, for messages: the folder, or the
    /// browser's storage.
    pub fn location(&self) -> String {
        match &self.kind {
            StoreKind::Files { dir, .. } => dir.display().to_string(),
            StoreKind::Browser { .. } => "this browser's storage".to_string(),
        }
    }

    /// The browser store's slots.
    pub fn slots(&self) -> Option<&SharedSlots> {
        match &self.kind {
            StoreKind::Browser { slots, .. } => Some(slots),
            StoreKind::Files { .. } => None,
        }
    }

    /// `Ok` when a save can be tried now; else why not, for the player
    /// (browser storage that is still opening or cannot be used). A folder
    /// is always tried: its errors come with the save.
    pub fn availability(&self) -> Result<(), String> {
        match &self.kind {
            StoreKind::Files { .. } => Ok(()),
            StoreKind::Browser { slots, .. } => slots.lock().writable(),
        }
    }

    /// Whether workspaces can be deleted from the game: always (browser
    /// storage deletes them, a folder moves them to its trash folder).
    pub fn can_delete(&self) -> bool {
        true
    }

    /// Browser storage that has not been read yet: the mirror is empty
    /// though saved workspaces may exist (and hide built-in ones), so
    /// nothing is listed, read or decided from it until it has been read.
    fn still_opening(&self) -> bool {
        matches!(&self.kind, StoreKind::Browser { slots, .. }
            if *slots.lock().state() == StorageState::Loading)
    }

    fn opening_error() -> io::Error {
        io::Error::new(io::ErrorKind::WouldBlock, STORAGE_OPENING)
    }

    /// The folders of saved workspaces: the main one, then the old one.
    fn dirs(&self) -> impl Iterator<Item = &Path> {
        let (dir, legacy) = match &self.kind {
            StoreKind::Files { dir, legacy, .. } => (Some(dir.as_path()), legacy.as_deref()),
            StoreKind::Browser { .. } => (None, None),
        };
        dir.into_iter().chain(legacy)
    }

    /// The built-in workspace `name` in the built-in folder: its folder
    /// path and its name on disk.
    fn find_builtin(&self, name: &str) -> Option<(PathBuf, String)> {
        let dir = self.builtin_dir()?;
        let key = name_key(name);
        list_workspaces_in(dir)
            .ok()?
            .into_iter()
            .find(|entry| name_key(entry) == key)
            .map(|entry| (dir.join(&entry), entry))
    }

    /// Workspace names, sorted; a name in both folders (or saved and
    /// built in) is listed once.
    pub fn list(&self) -> io::Result<Vec<String>> {
        if self.still_opening() {
            return Err(Self::opening_error());
        }
        let mut keys = HashSet::new();
        let mut names = Vec::new();
        if let StoreKind::Browser { slots, builtins } = &self.kind {
            let slots = slots.lock();
            // Keys with a leading dot are the game's own records (the
            // autosave), never a workspace name.
            for (key, slot) in slots.entries().filter(|(key, _)| !key.starts_with('.')) {
                if keys.insert(key.clone()) {
                    names.push(slot.name.clone());
                }
            }
            for (name, _) in builtins.iter() {
                if keys.insert(name_key(name)) {
                    names.push(name.to_string());
                }
            }
        }
        for (i, dir) in self.dirs().enumerate() {
            let listed = match list_workspaces_in(dir) {
                Ok(listed) => listed,
                // The old folder is a courtesy: its errors are not the
                // player's problem.
                Err(_) if i > 0 => continue,
                Err(e) => return Err(e),
            };
            for name in listed {
                if keys.insert(name_key(&name)) {
                    names.push(name);
                }
            }
        }
        // The built-in folder ships with the game: a problem with it is
        // not the player's either.
        if let Some(listed) = self.builtin_dir().and_then(|d| list_workspaces_in(d).ok()) {
            for name in listed {
                if keys.insert(name_key(&name)) {
                    names.push(name);
                }
            }
        }
        names.sort_unstable();
        Ok(names)
    }

    /// The saved entry for `name` (compared by [`name_key`]): its folder
    /// path and its name on disk, main folder first.
    fn find(&self, name: &str) -> Option<(PathBuf, String)> {
        let key = name_key(name);
        self.dirs().find_map(|dir| {
            list_workspaces_in(dir)
                .ok()?
                .into_iter()
                .find(|entry| name_key(entry) == key)
                .map(|entry| (dir.join(&entry), entry))
        })
    }

    /// The browser store's entry for `name`: saved first, then built in.
    fn find_in_browser(&self, name: &str) -> Option<Found> {
        let StoreKind::Browser { slots, builtins } = &self.kind else {
            return None;
        };
        let key = name_key(name);
        if let Some(slot) = slots.lock().get(&key) {
            return Some(Found::Saved(slot.clone()));
        }
        builtins
            .iter()
            .find(|(n, _)| name_key(n) == key)
            .map(|(n, text)| Found::Builtin(n, text))
    }

    /// Where the workspace saved as `name` comes from; `None` when there
    /// is none.
    pub fn origin(&self, name: &str) -> Option<Origin> {
        match &self.kind {
            StoreKind::Files { .. } => {
                match (self.find(name).is_some(), self.find_builtin(name).is_some()) {
                    (true, true) => Some(Origin::SavedOverBuiltin),
                    (true, false) => Some(Origin::Saved),
                    (false, true) => Some(Origin::Builtin),
                    (false, false) => None,
                }
            }
            StoreKind::Browser { slots, builtins } => {
                let key = name_key(name);
                let saved = slots.lock().get(&key).is_some();
                let builtin = builtins.iter().any(|(n, _)| name_key(n) == key);
                match (saved, builtin) {
                    (true, true) => Some(Origin::SavedOverBuiltin),
                    (true, false) => Some(Origin::Saved),
                    (false, true) => Some(Origin::Builtin),
                    (false, false) => None,
                }
            }
        }
    }

    /// Whether a workspace (or anything that looks like one) is saved
    /// under `name`.
    pub fn contains(&self, name: &str) -> bool {
        match &self.kind {
            StoreKind::Files { .. } => self
                .find(name)
                .or_else(|| self.find_builtin(name))
                .is_some(),
            StoreKind::Browser { .. } => self.find_in_browser(name).is_some(),
        }
    }

    pub fn read(&self, name: &str) -> Result<WorkspaceDocument, WorkspaceError> {
        let not_found = || {
            WorkspaceError::Io(io::Error::new(
                io::ErrorKind::NotFound,
                format!("workspace \"{name}\" not found"),
            ))
        };
        match &self.kind {
            StoreKind::Files { .. } => match self.find(name).or_else(|| self.find_builtin(name)) {
                Some((folder, entry)) => read_workspace_at(&folder, &entry),
                None => Err(not_found()),
            },
            StoreKind::Browser { .. } if self.still_opening() => {
                Err(WorkspaceError::Io(Self::opening_error()))
            }
            StoreKind::Browser { .. } => match self.find_in_browser(name) {
                Some(Found::Saved(slot)) => parse_workspace_text(&slot.name, &slot.text),
                Some(Found::Builtin(name, text)) => parse_workspace_text(name, text),
                None => Err(not_found()),
            },
        }
    }

    /// What is saved under `name`.
    pub fn stored(&self, name: &str) -> Stored {
        // Not known yet: nothing may replace it.
        if self.still_opening() {
            return Stored::Unreadable;
        }
        if !self.contains(name) {
            return Stored::Missing;
        }
        match self.read(name) {
            Ok(ws) => Stored::Root(ws.root.id),
            Err(_) => Stored::Unreadable,
        }
    }

    /// Write `workspace` under `name` in the main folder (or the browser's
    /// storage), as it is (see [`WorkspaceStore::save_open`] for the
    /// checks). An existing entry whose name differs only in case is
    /// reused.
    pub fn save(
        &self,
        name: &str,
        workspace: &WorkspaceDocument,
    ) -> Result<SaveReport, WorkspaceError> {
        let (workspace, named_ports) = label_unlabelled_ports(workspace);
        let text = workspace_json(name, &workspace)?;
        self.write_text(name, text, None)?;
        Ok(SaveReport { named_ports })
    }

    /// Write the manifest `text` under `name` (in browser storage tagged
    /// with `tag`: see [`crate::storage::slots::Slots::put_tagged`]).
    fn write_text(&self, name: &str, text: String, tag: Option<u64>) -> Result<(), WorkspaceError> {
        let key = name_key(name);
        match &self.kind {
            StoreKind::Files { dir, .. } => {
                let existing = list_workspaces_in(dir)
                    .ok()
                    .and_then(|names| names.into_iter().find(|entry| name_key(entry) == key))
                    .map(|entry| dir.join(entry))
                    .filter(|path| path.is_dir());
                let folder = existing.unwrap_or_else(|| workspace_path_in(dir, name));
                write_manifest_at(&folder, &text)
            }
            StoreKind::Browser { slots, .. } => {
                let mut slots = slots.lock();
                // As a folder keeps its name: the first save's spelling.
                let listed = slots
                    .get(&key)
                    .map_or_else(|| sanitize_workspace_name(name), |s| s.name.clone());
                slots
                    .put_tagged(
                        &key,
                        Slot {
                            name: listed,
                            text: text.into(),
                        },
                        tag,
                    )
                    .map(|_| ())
                    .map_err(|e| WorkspaceError::Io(io::Error::other(e)))
            }
        }
    }

    /// Delete the saved workspace `name`. In browser storage it is gone
    /// (a built-in workspace of that name is listed again; a built-in one
    /// alone cannot be deleted); on disk its folder is moved to the
    /// hidden [`TRASH_DIR`] of the workspaces folder, so a wrong click
    /// loses nothing.
    pub fn delete(&self, name: &str) -> Result<Deleted, String> {
        let StoreKind::Browser { slots, builtins } = &self.kind else {
            return self.move_to_trash(name);
        };
        let key = name_key(name);
        match slots.lock().remove(&key)? {
            true if builtins.iter().any(|(n, _)| name_key(n) == key) => Ok(Deleted::BuiltinBack),
            true => Ok(Deleted::Gone),
            false => Err(format!(
                "\"{name}\" is not a saved workspace (built-in ones cannot be deleted)."
            )),
        }
    }

    fn move_to_trash(&self, name: &str) -> Result<Deleted, String> {
        let cannot = |e: &dyn fmt::Display| format!("Cannot delete \"{name}\": {e}");
        let StoreKind::Files { dir, .. } = &self.kind else {
            return Err(cannot(&"not a folder of workspaces"));
        };
        let (folder, entry) = self
            .find(name)
            .ok_or_else(|| cannot(&"it is not a saved workspace"))?;
        let trash = dir.join(TRASH_DIR);
        create_private_dir_all(&trash).map_err(|e| cannot(&e))?;
        let stamp = crate::editor::autosave::now_unix();
        let mut target = trash.join(format!("{entry} {stamp}"));
        let mut n = 2;
        while target.exists() {
            target = trash.join(format!("{entry} {stamp} {n}"));
            n += 1;
        }
        // A legacy single-file workspace is a file beside the folders.
        let source = if folder.is_dir() {
            folder
        } else {
            folder.with_file_name(format!("{entry}{DEFAULT_WORKSPACE_EXT}"))
        };
        fs::rename(&source, &target).map_err(|e| cannot(&e))?;
        Ok(Deleted::Trashed(target))
    }

    /// Rename the saved workspace `from` to `to` (made safe as a folder
    /// name; the same workspace, its root id kept). Returns the name it
    /// is saved under now. A name that holds another workspace is
    /// refused; a change of case only is allowed. A built-in workspace
    /// cannot be renamed (save a copy of it instead).
    pub fn rename(&self, from: &str, to: &str) -> Result<String, String> {
        let cannot = |e: &dyn fmt::Display| format!("Cannot rename \"{from}\": {e}");
        if to.trim().is_empty() {
            return Err(cannot(&"type a new name first"));
        }
        let to = sanitize_workspace_name(to.trim());
        if self.still_opening() {
            return Err(cannot(&STORAGE_OPENING));
        }
        self.availability().map_err(|e| cannot(&e))?;
        let same_key = name_key(&to) == name_key(from);
        if !same_key && self.contains(&to) {
            return Err(cannot(&format_args!(
                "a workspace named \"{to}\" already exists"
            )));
        }
        if self.origin(from) == Some(Origin::Builtin) {
            return Err(cannot(&"it is built in: copy it first"));
        }
        let mut workspace = self.read(from).map_err(|e| cannot(&e))?;
        workspace.root.name = to.clone();
        match &self.kind {
            StoreKind::Files { dir, .. } => {
                let (folder, _) = self
                    .find(from)
                    .ok_or_else(|| cannot(&"it is not a saved workspace"))?;
                if folder.parent() == Some(dir.as_path()) {
                    let target = workspace_path_in(dir, &to);
                    // Something that is not this workspace (a folder
                    // without a manifest, a file) is in the way: refused
                    // before anything moves. On a case-insensitive disk
                    // the new spelling is this same folder.
                    let same_folder =
                        fs::canonicalize(&target).ok() == fs::canonicalize(&folder).ok();
                    if target.exists() && !same_folder {
                        return Err(cannot(&format_args!(
                            "{} is in the way: move it first",
                            target.display()
                        )));
                    }
                    if same_key {
                        // Case-insensitive file systems: through a
                        // temporary name.
                        let step = dir.join(format!(".rename-{}", Uuid::new_v4()));
                        move_through(&folder, &step, &target).map_err(|e| cannot(&e))?;
                    } else {
                        fs::rename(&folder, &target).map_err(|e| cannot(&e))?;
                    }
                }
                // The manifest takes the new name (in the main folder: a
                // workspace only in the old folder is saved there anew,
                // the old copy left as it is).
                self.save(&to, &workspace).map_err(|e| cannot(&e))?;
            }
            StoreKind::Browser { slots, .. } => {
                let (workspace, _) = label_unlabelled_ports(&workspace);
                let text = workspace_json(&to, &workspace).map_err(|e| cannot(&e))?;
                let mut slots = slots.lock();
                // One write under the new key, with the new spelling (a
                // change of case only: the same key, replaced in one
                // write). The old key goes only once the new entry is
                // stored: a failed write loses nothing.
                slots
                    .put(
                        &name_key(&to),
                        Slot {
                            name: to.clone(),
                            text: text.into(),
                        },
                    )
                    .map_err(|e| cannot(&e))?;
                if !same_key {
                    slots
                        .remove_once_stored(&name_key(from), &name_key(&to))
                        .map_err(|e| cannot(&e))?;
                }
            }
        }
        Ok(to)
    }

    /// Save a copy of the saved workspace `name` under fresh ids (a
    /// workspace of its own) as `"<name> (copy)"`, or the next free name.
    /// Returns the copy's name.
    pub fn duplicate(&self, name: &str) -> Result<String, String> {
        let cannot = |e: &dyn fmt::Display| format!("Cannot duplicate \"{name}\": {e}");
        self.availability().map_err(|e| cannot(&e))?;
        let workspace = self.read(name).map_err(|e| cannot(&e))?;
        let copy_name = self.unique_name(&format!("{} (copy)", name.trim()));
        let mut copy = demos::editable_copy(&workspace, &copy_name);
        // Watched signals name parts, whose ids the copy keeps.
        copy.watches = workspace.watches.clone();
        self.save(&copy_name, &copy).map_err(|e| cannot(&e))?;
        Ok(copy_name)
    }

    /// When the workspace `name` was saved and how large it is, as far as
    /// the store knows.
    pub fn info(&self, name: &str) -> WorkspaceInfo {
        match &self.kind {
            StoreKind::Files { .. } => {
                let Some((folder, _)) = self.find(name).or_else(|| self.find_builtin(name)) else {
                    return WorkspaceInfo::default();
                };
                let Ok(meta) = fs::metadata(folder.join(WORKSPACE_MANIFEST_FILE)) else {
                    return WorkspaceInfo::default();
                };
                WorkspaceInfo {
                    modified: meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs()),
                    bytes: Some(meta.len()),
                }
            }
            StoreKind::Browser { .. } => WorkspaceInfo {
                modified: None,
                bytes: match self.find_in_browser(name) {
                    Some(Found::Saved(slot)) => Some(slot.text.len() as u64),
                    Some(Found::Builtin(_, text)) => Some(text.len() as u64),
                    None => None,
                },
            },
        }
    }

    /// `base`, or the first free name after it: `"Adder (2)"`, or for a
    /// copy `"Adder (copy 2)"`.
    pub fn unique_name(&self, base: &str) -> String {
        let taken: HashSet<String> = self
            .list()
            .unwrap_or_default()
            .iter()
            .map(|name| name_key(name))
            .collect();
        unique_name_among(base, |name| taken.contains(&name_key(name)))
    }

    /// Where a save of the open workspace (named `current`, root `root`)
    /// asked under `requested` goes:
    ///
    /// - the same name (by [`name_key`]): a plain save, allowed over the
    ///   same workspace (same root id) or a free name;
    /// - another name: a Save As, to a free name only, with a fresh root
    ///   id.
    ///
    /// A name holding a different workspace (or a file this version cannot
    /// read) is refused, or with [`OnConflict::Rename`] replaced by a free
    /// one.
    pub fn plan_save(
        &self,
        requested: &str,
        current: &str,
        root: Uuid,
        on_conflict: OnConflict,
    ) -> Result<SavePlan, String> {
        let requested = requested.trim();
        if requested.is_empty() {
            return Err("Type a name for the workspace first.".into());
        }
        let save_as = name_key(requested) != name_key(current.trim());
        let fits = match self.stored(requested) {
            Stored::Missing => true,
            Stored::Root(saved) => !save_as && saved == root,
            Stored::Unreadable => false,
        };
        if fits {
            return Ok(SavePlan {
                name: requested.to_string(),
                fresh_root: save_as,
            });
        }
        match on_conflict {
            OnConflict::Refuse => Err(format!(
                "A different workspace named \"{requested}\" is already saved. Pick another \
                 name, or load that one to change it."
            )),
            OnConflict::Rename => Ok(SavePlan {
                name: self.unique_name(requested),
                fresh_root: save_as,
            }),
        }
    }

    /// Work out a save of the open workspace `workspace` (named `current`)
    /// under `requested` following [`WorkspaceStore::plan_save`], and
    /// serialize it, without writing anything: a Save As gives the root a
    /// fresh id, and the root takes the name it is saved under.
    pub fn prepare_save(
        &self,
        requested: &str,
        current: &str,
        mut workspace: WorkspaceDocument,
        on_conflict: OnConflict,
    ) -> Result<PreparedSave, String> {
        self.availability()?;
        let plan = self.plan_save(requested, current, workspace.root.id, on_conflict)?;
        if plan.fresh_root {
            let old = workspace.root.id;
            workspace.root.id = Uuid::new_v4();
            // The root's tests follow it to its new id.
            if let Some(tests) = workspace.tests.remove(&old) {
                workspace.tests.insert(workspace.root.id, tests);
            }
        }
        workspace.root.name = plan.name.clone();
        let (labelled, named_ports) = label_unlabelled_ports(&workspace);
        let text = workspace_json(&plan.name, &labelled)
            .map_err(|e| format!("Could not save \"{}\": {e}", plan.name))?;
        Ok(PreparedSave {
            name: plan.name,
            root: workspace.root.id,
            save_as: plan.fresh_root,
            report: SaveReport { named_ports },
            text,
        })
    }

    /// Write a save made by [`WorkspaceStore::prepare_save`].
    pub fn commit_save(&self, prepared: PreparedSave) -> Result<Saved, String> {
        self.commit_save_tagged(prepared, None)
    }

    /// [`WorkspaceStore::commit_save`], tagging the text in browser
    /// storage with `tag` (see [`crate::storage::slots::Slots::tagged`]).
    pub fn commit_save_tagged(
        &self,
        prepared: PreparedSave,
        tag: Option<u64>,
    ) -> Result<Saved, String> {
        self.write_text(&prepared.name, prepared.text, tag)
            .map_err(|e| format!("Could not save \"{}\": {e}", prepared.name))?;
        Ok(Saved {
            name: prepared.name,
            root: prepared.root,
            save_as: prepared.save_as,
            report: prepared.report,
        })
    }

    /// Whether the browser's storage holds the saved workspace `name` as
    /// the game has it (`None`: not a saved browser workspace). A
    /// workspace whose last write failed is kept for this session only.
    pub fn slot_state(&self, name: &str) -> Option<SlotState> {
        let StoreKind::Browser { slots, .. } = &self.kind else {
            return None;
        };
        slots.lock().slot_state(&name_key(name))
    }

    /// Whether opening the saved workspace `name` opens work that is not
    /// stored (a failed or running write): it opens as unsaved then, so it
    /// is saved again and leaving asks first.
    pub fn opens_unsaved(&self, name: &str) -> bool {
        matches!(
            self.slot_state(name),
            Some(SlotState::Pending | SlotState::SessionOnly(_))
        )
    }

    /// Save the open workspace `workspace` (named `current`) under
    /// `requested` following [`WorkspaceStore::plan_save`]: a Save As
    /// gives the root a fresh id, and the root takes the name it is saved
    /// under.
    pub fn save_open(
        &self,
        requested: &str,
        current: &str,
        workspace: WorkspaceDocument,
        on_conflict: OnConflict,
    ) -> Result<Saved, String> {
        let prepared = self.prepare_save(requested, current, workspace, on_conflict)?;
        self.commit_save(prepared)
    }
}

/// Move `from` to `to` through `step` (a change of case on a
/// case-insensitive disk). When the second move fails, the first is
/// undone, so nothing is left under the temporary name.
fn move_through(from: &Path, step: &Path, to: &Path) -> io::Result<()> {
    fs::rename(from, step)?;
    if let Err(e) = fs::rename(step, to) {
        fs::rename(step, from)?;
        return Err(e);
    }
    Ok(())
}

/// `base`, or the first name after it that `taken` does not hold:
/// `"base (2)"`, `"base (3)"`, ...; a name ending in `" (copy)"` goes on
/// `" (copy 2)"`, `" (copy 3)"`.
pub fn unique_name_among(base: &str, taken: impl Fn(&str) -> bool) -> String {
    let base = base.trim();
    let base = if base.is_empty() { "workspace" } else { base };
    if !taken(base) {
        return base.to_string();
    }
    let (stem, copy) = match base.strip_suffix(" (copy)") {
        Some(stem) => (stem, true),
        None => (base, false),
    };
    // A saved name keeps its first `MAX_NAME_CHARS` characters and
    // `MAX_NAME_BYTES` bytes (`sanitize_workspace_name`): a long stem is cut so that the number
    // is kept, or every candidate would be the same saved name.
    let candidate = |suffix: String| {
        let stem = cap_name(
            stem,
            MAX_NAME_CHARS.saturating_sub(suffix.chars().count()),
            MAX_NAME_BYTES.saturating_sub(suffix.len()),
        );
        format!("{}{suffix}", stem.trim_end())
    };
    (2..=u32::MAX)
        .map(|n| {
            candidate(if copy {
                format!(" (copy {n})")
            } else {
                format!(" ({n})")
            })
        })
        .find(|name| !taken(name))
        .unwrap_or_else(|| candidate(format!(" ({})", Uuid::new_v4())))
}

/// Whether the open workspace must be saved when the app exits (or, in
/// the web build, when the page is hidden), and where: `None` when nothing
/// would be lost (a read-only demo, no unsaved change, or an empty
/// workspace that was never saved) or nothing can be saved (browser
/// storage that cannot be used). A name that holds a different workspace
/// is never overwritten: the save goes to a free name instead.
pub fn exit_save_plan(
    store: &WorkspaceStore,
    name: &str,
    root: Uuid,
    read_only: bool,
    dirty: bool,
    empty: bool,
) -> Option<SavePlan> {
    if read_only || !dirty || store.availability().is_err() {
        return None;
    }
    let name = if name.trim().is_empty() {
        "workspace"
    } else {
        name
    };
    if empty && store.stored(name) != Stored::Root(root) {
        return None;
    }
    store.plan_save(name, name, root, OnConflict::Rename).ok()
}

/// Workspaces built into the web build: listed and opened like saved ones,
/// read-only underneath (saving one keeps the player's copy, which hides
/// it until deleted; see [`WorkspaceStore::in_browser`]). The NES is the
/// committed `nes` workspace, its cartridges empty (the player inserts a
/// game; see `romload::empty_cartridge_notice_system`); the Game
/// Boy the committed `gb` workspace, with Libbet in its slot; `riscv` is
/// the RISC-V computer (`riscv/README.md`), with a game in its ROM;
/// `riscv-os` the one with CSRs, interrupts and a UART
/// (`riscv-os/README.md`), with NuttX and its shell in its ROM, to type
/// into.
#[cfg(target_arch = "wasm32")]
pub const WEB_WORKSPACES: &[(&str, &str)] = &[
    ("nes", include_str!("../../nes/workspace/manifest.json")),
    ("gb", include_str!("../../gb/workspace/manifest.json")),
    ("riscv", include_str!("../../riscv/workspace/manifest.json")),
    (
        "riscv-os",
        include_str!("../../riscv-os/workspace/manifest.json"),
    ),
];
#[cfg(not(target_arch = "wasm32"))]
pub const WEB_WORKSPACES: &[(&str, &str)] = &[];

/// The folder of the workspaces built into a native build (the console
/// workspaces, staged by `scripts/stage-release.sh`): `workspaces` in the
/// game's assets folder, found as Bevy finds that folder (beside the
/// executable, `BEVY_ASSET_ROOT` or, under `cargo run`, the package's), or
/// in a macOS bundle's `Contents/Resources/assets`. Failing those, a
/// development build's own copy (`build.rs` puts them in its `OUT_DIR`),
/// so that `cargo run` lists them without staging. `None` when there is no
/// such folder.
pub fn builtin_workspaces_dir() -> Option<PathBuf> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let base = std::env::var_os("BEVY_ASSET_ROOT")
        .or_else(|| std::env::var_os("CARGO_MANIFEST_DIR"))
        .map(PathBuf::from)
        .or_else(|| exe_dir.clone());
    let bundle = exe_dir
        .filter(|_| cfg!(target_os = "macos"))
        .and_then(|dir| Some(dir.parent()?.join("Resources/assets/workspaces")));
    bundle
        .into_iter()
        .chain(base.map(|b| b.join("assets").join("workspaces")))
        .chain(dev_builtin_workspaces_dir())
        .find(|dir| dir.is_dir())
}

/// The copy of the console workspaces a native development build makes
/// (`build.rs`). Not in unit tests, whose stores stand alone.
fn dev_builtin_workspaces_dir() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    option_env!("OUT_DIR").map(|out| Path::new(out).join("workspaces"))
}

/// The console workspaces a native release ships as built-ins (staged
/// from `<name>/workspace` by `scripts/stage-release.sh`; see
/// `THIRD-PARTY.txt`): the NES (cartridges empty), the Game Boy (Libbet
/// in its slot) and the two RISC-V computers.
pub const NATIVE_BUILTINS: [&str; 4] = ["nes", "gb", "riscv", "riscv-os"];

/// The player's saved workspace names (see [`WorkspaceStore::player`]).
pub fn load_saved_workspace_names() -> io::Result<Vec<String>> {
    WorkspaceStore::player().list()
}

/// Read one of the player's saved workspaces (or a built-in one).
pub fn read_workspace(name: &str) -> Result<WorkspaceDocument, WorkspaceError> {
    WorkspaceStore::player().read(name)
}

/// The file name an exported workspace is offered under:
/// `<safe name>.gatequest.json`.
pub fn export_file_name(name: &str) -> String {
    format!("{}.gatequest.json", sanitize_workspace_name(name))
}

/// A workspace read from a file the player picked (see
/// [`import_workspace_file`]).
#[derive(Debug, Clone)]
pub struct ImportedWorkspace {
    /// The name to open it under.
    pub name: String,
    pub workspace: WorkspaceDocument,
    /// What to tell the player.
    pub status: String,
}

/// Read a workspace manifest from the file `file_name` (its `bytes`), as
/// exported by the game (or any version 5 or 6 manifest), to open as an
/// unsaved workspace. It is named as in the file (else after the file);
/// when that name holds a *different* workspace in `store`, it gets a free
/// name, so that saving it never replaces other work. The same workspace
/// (the same root id) keeps its name: saving it restores the exported
/// version.
pub fn import_workspace_file(
    store: &WorkspaceStore,
    file_name: &str,
    bytes: &[u8],
) -> Result<ImportedWorkspace, String> {
    let cannot = |e: &dyn fmt::Display| format!("Cannot import \"{file_name}\": {e}");
    if store.still_opening() {
        return Err(cannot(&STORAGE_OPENING));
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| cannot(&"it is not a text file (a GateQuest workspace is JSON)"))?;
    let stem = file_name
        .trim_end_matches(".json")
        .trim_end_matches(".gatequest")
        .trim();
    let named = serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|v| v.get("name").and_then(|n| n.as_str()).map(str::to_string))
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| stem.to_string());
    let mut workspace = parse_workspace_text(&named, text).map_err(|e| cannot(&e))?;
    let name = match store.stored(&named) {
        Stored::Missing => named.trim().to_string(),
        Stored::Root(root) if root == workspace.root.id => named.trim().to_string(),
        _ => store.unique_name(&named),
    };
    workspace.root.name = name.clone();
    let status = if name_key(&name) == name_key(&named) {
        format!("Imported \"{name}\" from {file_name}. Save it to keep it.")
    } else {
        format!(
            "Imported \"{named}\" from {file_name} as \"{name}\" (a different workspace has \
             that name). Save it to keep it."
        )
    };
    Ok(ImportedWorkspace {
        name,
        workspace,
        status,
    })
}

/// Names of the workspaces in `dir`: folders with a manifest, and legacy
/// single-file workspaces (listed so that opening one explains why it is
/// refused). Hidden entries (a leading dot, such as the demo map's
/// progress file) are not workspaces.
pub fn list_workspaces_in(dir: &Path) -> io::Result<Vec<String>> {
    let mut names = HashSet::new();
    if !dir.exists() {
        return Ok(Vec::new());
    }
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with('.'))
        {
            continue;
        }
        let name = if path.is_dir() {
            path.join(WORKSPACE_MANIFEST_FILE)
                .exists()
                .then(|| {
                    path.file_name()
                        .and_then(|v| v.to_str())
                        .map(str::to_string)
                })
                .flatten()
        } else if path.extension().and_then(|e| e.to_str())
            == Some(DEFAULT_WORKSPACE_EXT.trim_start_matches('.'))
        {
            path.file_stem()
                .and_then(|v| v.to_str())
                .map(str::to_string)
        } else {
            None
        };
        if let Some(name) = name {
            names.insert(name);
        }
    }
    let mut names: Vec<String> = names.into_iter().collect();
    names.sort_unstable();
    Ok(names)
}

fn version_of(value: &serde_json::Value) -> Option<u64> {
    value.get("version").and_then(serde_json::Value::as_u64)
}

pub fn read_workspace_in(dir: &Path, name: &str) -> Result<WorkspaceDocument, WorkspaceError> {
    read_workspace_at(&workspace_path_in(dir, name), name)
}

/// Read the workspace in `folder` (or the legacy single file beside it).
pub fn read_workspace_at(folder: &Path, name: &str) -> Result<WorkspaceDocument, WorkspaceError> {
    let manifest = folder.join(WORKSPACE_MANIFEST_FILE);
    if !manifest.exists() {
        let legacy = folder.file_name().map(|file| {
            let mut file = file.to_os_string();
            file.push(DEFAULT_WORKSPACE_EXT);
            folder.with_file_name(file)
        });
        if let Some(legacy) = legacy.filter(|path| path.is_file()) {
            // Pre-bundle single-file save (format version 1).
            let value: serde_json::Value =
                serde_json::from_slice(&fs::read(legacy)?).unwrap_or(serde_json::Value::Null);
            return Err(WorkspaceError::UnsupportedVersion {
                name: name.to_string(),
                found: version_of(&value).or(Some(1)),
                newer: false,
            });
        }
        return Err(WorkspaceError::Io(io::Error::new(
            io::ErrorKind::NotFound,
            format!("workspace \"{name}\" not found"),
        )));
    }

    parse_workspace_text(name, &fs::read_to_string(manifest)?)
}

/// Parse the text of a workspace manifest (version 5 or 6).
pub fn parse_workspace_text(name: &str, text: &str) -> Result<WorkspaceDocument, WorkspaceError> {
    let value: serde_json::Value = serde_json::from_str(text)?;
    let found = version_of(&value);
    let format_ok = value.get("format").and_then(|v| v.as_str()) == Some(WORKSPACE_FORMAT);
    if format_ok && found == Some(u64::from(SOURCE_VERSION)) {
        return read_source_workspace(name, text);
    }
    if !format_ok || found != Some(u64::from(WORKSPACE_VERSION)) {
        let newest = u64::from(WORKSPACE_VERSION.max(SOURCE_VERSION));
        return Err(WorkspaceError::UnsupportedVersion {
            name: name.to_string(),
            found,
            newer: format_ok && found.is_some_and(|v| v > newest),
        });
    }
    let file: WorkspaceFile = serde_json::from_value(value)?;

    let mut circuits: HashMap<Uuid, CircuitDocument> = HashMap::new();
    for circuit in file.circuits {
        if circuits.insert(circuit.id, circuit).is_some() {
            return Err(WorkspaceError::Invalid("two circuits share an id".into()));
        }
    }
    let root = circuits
        .remove(&file.root)
        .ok_or_else(|| WorkspaceError::Invalid(format!("root circuit {} is missing", file.root)))?;
    for circuit in std::iter::once(&root).chain(circuits.values()) {
        for d in circuit.instanced_definitions() {
            if !circuits.contains_key(&d) {
                return Err(WorkspaceError::Invalid(format!(
                    "circuit \"{}\" instances missing definition {d}",
                    circuit.name
                )));
            }
        }
    }
    let mut workspace = WorkspaceDocument {
        root,
        definitions: circuits
            .into_iter()
            .map(|(id, c)| (id, Arc::new(c)))
            .collect(),
        tests: file.tests,
        watches: file.watches,
        tick_rate: file.tick_rate,
    };
    workspace.tests = workspace.kept_tests();
    let library = CircuitLibrary {
        definitions: workspace.definitions.clone(),
    };
    if let Some(id) = library.find_cycle() {
        let name = library.get(id).map_or_else(String::new, |d| d.name.clone());
        return Err(WorkspaceError::Invalid(format!(
            "subcircuit \"{name}\" ({id}) contains itself"
        )));
    }
    validate_required_io_labels(&workspace)?;
    Ok(workspace)
}

/// Key that derives the ids of a version 6 workspace file.
pub fn workspace_key(name: &str) -> String {
    format!("workspaces/{}", sanitize_workspace_name(name))
}

/// Read a version 6 workspace: expand it, resolving `"demo/circuit"`
/// references against the built-in demos.
fn read_source_workspace(name: &str, text: &str) -> Result<WorkspaceDocument, WorkspaceError> {
    let invalid = |e: source::SourceError| WorkspaceError::Invalid(e.to_string());
    let file = source::parse(text).map_err(invalid)?;
    let externals = demos::catalog()
        .map(|c| c.externals())
        .unwrap_or_else(|_| Externals::default());
    let expansion = source::expand(&file, &workspace_key(name), &externals).map_err(invalid)?;
    validate_required_io_labels(&expansion.workspace)?;
    Ok(expansion.workspace)
}

/// Write `workspace` to `dir` under `name` (see [`save_workspace_at`]).
pub fn save_workspace_in(
    dir: &Path,
    name: &str,
    workspace: &WorkspaceDocument,
) -> Result<SaveReport, WorkspaceError> {
    save_workspace_at(&workspace_path_in(dir, name), name, workspace)
}

/// Write `workspace` as the workspace folder `folder`: the manifest is
/// written atomically, the previous one kept as `manifest.json.bak`.
/// Unlabelled ports are named in the file (see [`label_unlabelled_ports`]).
pub fn save_workspace_at(
    folder: &Path,
    name: &str,
    workspace: &WorkspaceDocument,
) -> Result<SaveReport, WorkspaceError> {
    let (workspace, named_ports) = label_unlabelled_ports(workspace);
    let json = workspace_json(name, &workspace)?;
    write_manifest_at(folder, &json)?;
    Ok(SaveReport { named_ports })
}

/// Write the manifest `text` into the workspace folder `folder` (made if
/// needed; a legacy file in its place is removed), atomically.
fn write_manifest_at(folder: &Path, text: &str) -> Result<(), WorkspaceError> {
    if folder.is_file() {
        fs::remove_file(folder)?;
    }
    create_private_dir_all(folder)?;
    write_atomic(&folder.join(WORKSPACE_MANIFEST_FILE), text.as_bytes())?;
    Ok(())
}

/// Make the folder `dir` (and the folders above it that are missing) for
/// the player's data. On Unix every folder this makes is for its owner
/// only (mode 0700, as the XDG base directory specification asks of a
/// data folder an application makes): the player's workspaces, settings
/// and progress are not for the machine's other accounts to read. A
/// folder that is already there keeps the permissions it has, whoever set
/// them (it may be one the player chose with `GATEQUEST_DATA_DIR`). On
/// other systems the folder takes what its parent gives it (the user's
/// profile, on Windows).
pub fn create_private_dir_all(dir: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    builder.create(dir)
}

/// Write `data` to `path` without ever leaving a half-written file: write
/// and flush `<file>.tmp` to disk, keep the current file as `<file>.bak`,
/// then rename the new file into place (and flush the folder, on Unix).
pub fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    let file_name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no file name"))?
        .to_os_string();
    let sibling = |suffix: &str| {
        let mut name = file_name.clone();
        name.push(suffix);
        path.with_file_name(name)
    };
    let (tmp, bak) = (sibling(".tmp"), sibling(".bak"));
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(data)?;
        file.sync_all()?;
    }
    if path.is_file() {
        // A copy, not a rename: the file stays in place until the new one
        // replaces it.
        fs::copy(path, &bak)?;
        if let Ok(file) = fs::OpenOptions::new().write(true).open(&bak) {
            file.sync_all().ok();
        }
    }
    fs::rename(&tmp, path)?;
    #[cfg(unix)]
    if let Some(dir) = path.parent()
        && let Ok(dir) = fs::File::open(if dir.as_os_str().is_empty() {
            Path::new(".")
        } else {
            dir
        })
    {
        dir.sync_all().ok();
    }
    Ok(())
}

/// The version 5 `manifest.json` text of `workspace` (pretty-printed; the
/// root first, then the definitions sorted by id). Unlabelled ports are
/// named as a save names them.
pub fn workspace_to_json(
    name: &str,
    workspace: &WorkspaceDocument,
) -> Result<String, WorkspaceError> {
    workspace_json(name, &label_unlabelled_ports(workspace).0)
}

fn workspace_json(name: &str, workspace: &WorkspaceDocument) -> Result<String, WorkspaceError> {
    validate_required_io_labels(workspace)?;
    let mut definitions: Vec<&Arc<CircuitDocument>> = workspace.definitions.values().collect();
    definitions.sort_by_key(|d| d.id);
    let file = WorkspaceFile {
        format: WORKSPACE_FORMAT.to_string(),
        version: WORKSPACE_VERSION,
        name: name.to_string(),
        root: workspace.root.id,
        tick_rate: workspace.tick_rate,
        circuits: std::iter::once(workspace.root.clone())
            .chain(definitions.into_iter().map(|d| (**d).clone()))
            .collect(),
        tests: workspace.kept_tests(),
        watches: workspace.watches.clone(),
    };
    Ok(serde_json::to_string_pretty(&file)?)
}

fn is_unlabelled_port(node: &crate::sim::DocNode) -> bool {
    node.kind.is_port() && node.label.as_deref().is_none_or(|v| v.trim().is_empty())
}

/// Labels name a chip's pins, so every Input, Output and Display needs
/// one. Name those without: `in0`, `in1`, ... for inputs, `out0`, ... for
/// outputs, `display0`, ... for displays (skipping labels in use in that
/// circuit). Returns the workspace to write and the names given, as
/// `"in0" (Input in "Adder")`.
///
/// A chip's pins are numbered in label order, so naming a port can move
/// its pin: the wires on the chip's placements follow their ports.
pub fn label_unlabelled_ports(
    workspace: &WorkspaceDocument,
) -> (Cow<'_, WorkspaceDocument>, Vec<String>) {
    let needs = |doc: &CircuitDocument| doc.nodes.iter().any(is_unlabelled_port);
    if !needs(&workspace.root) && !workspace.definitions.values().any(|d| needs(d)) {
        return (Cow::Borrowed(workspace), Vec::new());
    }
    let mut named = Vec::new();
    let mut label = |doc: &mut CircuitDocument| {
        let mut used: HashSet<String> = doc
            .nodes
            .iter()
            .filter_map(|n| n.label.as_deref())
            .map(|l| l.trim().to_string())
            .collect();
        for node in doc.nodes.iter_mut().filter(|n| is_unlabelled_port(n)) {
            let prefix = match node.kind {
                crate::sim::GateKind::Input { .. } => "in",
                crate::sim::GateKind::Output { .. } => "out",
                _ => "display",
            };
            let label = (0..)
                .map(|n| format!("{prefix}{n}"))
                .find(|l| !used.contains(l))
                .unwrap_or_default();
            used.insert(label.clone());
            named.push(format!(
                "\"{label}\" ({} in \"{}\")",
                crate::editor::parts::kind_title(&node.kind),
                doc.name
            ));
            node.label = Some(label);
        }
    };
    let mut out = workspace.clone();
    label(&mut out.root);
    let mut ids: Vec<Uuid> = out.definitions.keys().copied().collect();
    ids.sort_unstable();
    for id in ids {
        let Some(old) = out.definitions.get(&id).filter(|d| needs(d)).cloned() else {
            continue;
        };
        let mut new = (*old).clone();
        label(&mut new);
        if let Some(remap) = crate::sim::view::PinRemap::between(&old, &new) {
            // No port is gone, so no wire is dropped; this is the same
            // circuit, so the revision stays.
            let renumber = |doc: &CircuitDocument| {
                remap.apply(id, doc).map(|(mut renumbered, _)| {
                    renumbered.revision = doc.revision;
                    renumbered
                })
            };
            if let Some(root) = renumber(&out.root) {
                out.root = root;
            }
            for def in out.definitions.values_mut() {
                if let Some(doc) = renumber(def) {
                    *def = Arc::new(doc);
                }
            }
        }
        out.definitions.insert(id, Arc::new(new));
    }
    (Cow::Owned(out), named)
}

/// Input, Output and Display nodes must be labelled (labels name ports).
fn validate_required_io_labels(workspace: &WorkspaceDocument) -> Result<(), WorkspaceError> {
    let mut missing = Vec::new();
    for circuit in
        std::iter::once(&workspace.root).chain(workspace.definitions.values().map(|d| &**d))
    {
        for node in circuit.nodes.iter().filter(|n| is_unlabelled_port(n)) {
            missing.push(format!(
                "{} in \"{}\"",
                crate::editor::parts::kind_title(&node.kind),
                circuit.name
            ));
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    let count = missing.len();
    missing.sort();
    missing.dedup();
    let preview = if missing.len() > 6 {
        format!("{}, ...", missing[..6].join(", "))
    } else {
        missing.join(", ")
    };
    Err(WorkspaceError::Invalid(format!(
        "{count} {} without a label ({preview}). Labels name a chip's pins: give each \
         Input, Output and Readout a name.",
        if count == 1 { "port is" } else { "ports are" }
    )))
}

pub(crate) fn workspace_path_in(dir: &Path, name: &str) -> PathBuf {
    dir.join(sanitize_workspace_name(name))
}

/// Longest folder name written (in characters), well below file system
/// limits.
const MAX_NAME_CHARS: usize = 80;

/// Longest folder name written (in UTF-8 bytes). File systems limit a name
/// to 255 bytes, and `write_atomic` adds `.tmp` or `.bak` to a file name;
/// 80 four-byte characters would be 320 bytes.
const MAX_NAME_BYTES: usize = 200;

/// The first characters of `s`, at most `chars` of them and `bytes` UTF-8
/// bytes, cut on a character boundary.
fn cap_name(s: &str, chars: usize, bytes: usize) -> String {
    let mut out = String::new();
    for c in s.chars().take(chars) {
        if out.len() + c.len_utf8() > bytes {
            break;
        }
        out.push(c);
    }
    out
}

/// The folder name for workspace `name`, safe on every desktop system:
/// path separators, `:*?"<>|` and control characters become `_`; it never
/// starts with a dot (no `..`, no hidden folder) nor ends with a dot or a
/// space (Windows drops those); Windows device names (`CON`, `NUL`,
/// `COM1`, ...) get a `_` prefix; it is at most 80 characters and 200
/// bytes, and never empty.
pub fn sanitize_workspace_name(name: &str) -> String {
    let mapped: String = name
        .trim()
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let mapped = cap_name(&mapped, MAX_NAME_CHARS, MAX_NAME_BYTES);
    // `str::trim` above drops every Unicode space at the start, so the end
    // drops them too (not only ASCII ones), or a second pass would trim more.
    let trimmed = mapped.trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    let mut out = match trimmed.strip_prefix('.') {
        Some(rest) => format!("_{rest}"),
        None => trimmed.to_string(),
    };
    if out.is_empty() {
        out = "_".to_string();
    }
    let stem = out.split('.').next().unwrap_or_default().trim_end();
    if is_windows_device_name(stem) {
        out.insert(0, '_');
    }
    out
}

fn is_windows_device_name(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        upper.strip_prefix(prefix).is_some_and(|n| {
            matches!(
                n,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    })
}

/// Two names are the same workspace slot when their keys match: the
/// sanitized folder name, lower-cased (file systems on Windows and macOS
/// ignore case).
pub fn name_key(name: &str) -> String {
    sanitize_workspace_name(name).to_lowercase()
}

#[cfg(all(test, unix))]
mod private_dir_tests {
    use std::os::unix::fs::PermissionsExt as _;

    /// The folders the game makes for the player's data are for their
    /// owner only; one that is already there keeps its permissions.
    #[test]
    fn data_folders_are_made_for_their_owner_only() {
        let base = std::env::temp_dir().join(format!(
            "gatequest-private-dir-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&base).unwrap();
        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let made = base.join("data/workspaces/first");
        super::create_private_dir_all(&made).unwrap();
        for dir in [&made, &base.join("data/workspaces"), &base.join("data")] {
            assert_eq!(mode(dir), 0o700, "{}", dir.display());
        }
        assert_eq!(mode(&base), 0o755, "an existing folder is left as it is");
        // Again, and a save into it: nothing changes.
        super::create_private_dir_all(&made).unwrap();
        super::write_manifest_at(&base.join("data/workspaces/second"), "{}").unwrap();
        assert_eq!(mode(&base.join("data/workspaces/second")), 0o700);
        assert_eq!(mode(&base), 0o755);
        let _ = std::fs::remove_dir_all(base);
    }
}

#[cfg(test)]
mod tests {
    /// The web build embeds the committed NES workspace; it must open.
    #[test]
    fn committed_nes_workspace_parses_for_the_web_build() {
        let text = include_str!("../../nes/workspace/manifest.json");
        let workspace = super::parse_workspace_text("nes", text).expect("nes workspace");
        assert!(!workspace.definitions.is_empty());
    }

    use super::*;
    use crate::sim::{DocNode, GateKind};
    use crate::storage::slots::{NoPersist, Slots};
    use bevy::math::Vec2;

    /// A browser store over in-memory slots, with `builtins`.
    fn browser(builtins: &'static [(&'static str, &'static str)]) -> WorkspaceStore {
        WorkspaceStore::in_browser(SharedSlots::new(Slots::in_memory()), builtins)
    }

    /// A built-in workspace list holding `ws` as `name` (leaked: the
    /// store takes `'static` text, as the page's built-ins are).
    fn builtins(
        name: &'static str,
        ws: &WorkspaceDocument,
    ) -> &'static [(&'static str, &'static str)] {
        let text: &'static str = Box::leak(workspace_to_json(name, ws).unwrap().into_boxed_str());
        Box::leak(vec![(name, text)].into_boxed_slice())
    }

    #[test]
    fn browser_saves_follow_the_same_rules_as_folders() {
        let store = browser(&[]);
        assert!(store.list().unwrap().is_empty());
        let ws = workspace("Adder");
        let root = ws.root.id;
        let first = store
            .save_open("Adder", "Adder", ws.clone(), OnConflict::Refuse)
            .unwrap();
        assert_eq!((first.root, first.save_as), (root, false));
        assert_eq!(store.read("adder").unwrap().root.id, root, "any case");
        assert_eq!(store.origin("Adder"), Some(Origin::Saved));

        // Save As: a fresh root under the new name; the old one stays.
        let copy = store
            .save_open("Adder v2", "Adder", ws.clone(), OnConflict::Refuse)
            .unwrap();
        assert!(copy.save_as && copy.root != root);
        assert_eq!(store.list().unwrap(), ["Adder", "Adder v2"]);
        assert_eq!(store.read("Adder").unwrap().root.id, root);

        // A different workspace under a saved name: refused, or on exit a
        // free name.
        let other = workspace("Adder");
        let err = store
            .save_open("ADDER", "Adder", other.clone(), OnConflict::Refuse)
            .unwrap_err();
        assert!(err.contains("different workspace"), "{err}");
        let renamed = store
            .save_open("Adder", "Adder", other, OnConflict::Rename)
            .unwrap();
        assert_eq!(renamed.name, "Adder (2)");
        assert_eq!(store.read("Adder").unwrap().root.id, root);

        // Saving again under another case keeps the first spelling.
        store.save("ADDER", &ws).unwrap();
        assert!(store.list().unwrap().iter().any(|n| n == "Adder"));
        // Anything unreadable is never overwritten.
        store
            .slots()
            .unwrap()
            .lock()
            .put(
                &name_key("future"),
                Slot {
                    name: "future".into(),
                    text: r#"{"format":"gatequest-workspace","version":99}"#.into(),
                },
            )
            .unwrap();
        assert_eq!(store.stored("future"), Stored::Unreadable);
        assert!(
            store
                .save_open("future", "future", workspace("future"), OnConflict::Refuse)
                .is_err()
        );
        assert_eq!(store.dir(), None);
        assert!(store.can_delete());
    }

    #[test]
    fn a_saved_workspace_hides_the_built_in_one_until_it_is_deleted() {
        let nes = workspace("nes");
        let store = browser(builtins("nes", &nes));
        assert_eq!(store.list().unwrap(), ["nes"]);
        assert_eq!(store.origin("nes"), Some(Origin::Builtin));
        assert_eq!(store.stored("NES"), Stored::Root(nes.root.id));
        let err = store.delete("nes").unwrap_err();
        assert!(err.contains("built-in"), "{err}");

        // Editing and saving the built-in one: the same workspace, so a
        // plain save, which hides it.
        let mut edited = store.read("nes").unwrap();
        edited
            .root
            .add(DocNode::labeled(GateKind::Output { w: 1 }, Vec2::ZERO, "Y"));
        store
            .save_open("nes", "nes", edited.clone(), OnConflict::Refuse)
            .unwrap();
        assert_eq!(store.list().unwrap(), ["nes"], "listed once");
        assert_eq!(store.origin("nes"), Some(Origin::SavedOverBuiltin));
        assert_eq!(store.read("nes").unwrap().root.nodes.len(), 2);

        // A different workspace cannot take a built-in name either.
        let err = store
            .save_open("nes", "x", workspace("x"), OnConflict::Refuse)
            .unwrap_err();
        assert!(err.contains("different workspace"), "{err}");

        // Reset: the built-in one is back.
        assert_eq!(store.delete("NES"), Ok(Deleted::BuiltinBack));
        assert_eq!(store.origin("nes"), Some(Origin::Builtin));
        assert_eq!(store.read("nes").unwrap().root.nodes.len(), 1);

        // A plain saved workspace is simply gone.
        store.save("mine", &workspace("mine")).unwrap();
        assert_eq!(store.delete("mine"), Ok(Deleted::Gone));
        assert!(!store.contains("mine"));
        assert!(store.delete("mine").is_err());
        // Nothing saved under the name: nothing to delete, in a folder
        // either.
        assert!(WorkspaceStore::in_dir(temp_dir()).delete("x").is_err());
    }

    /// Rename, duplicate and delete, in a folder and in browser storage:
    /// the same rules, and nothing is ever lost or replaced.
    /// Browser storage whose writes wait for the test, and the storage's
    /// own contents: the writes that succeeded, applied in order.
    struct SlowStorage {
        slots: SharedSlots,
        persist: crate::storage::slots::tests::ManualPersist,
        stored: std::collections::BTreeMap<String, String>,
        done: usize,
    }

    impl SlowStorage {
        fn new() -> Self {
            let persist = crate::storage::slots::tests::ManualPersist::default();
            let mut slots = Slots::new(Box::new(persist.clone()));
            slots.loaded(Vec::new());
            Self {
                slots: SharedSlots::new(slots),
                persist,
                stored: Default::default(),
                done: 0,
            }
        }

        fn store(&self) -> WorkspaceStore {
            WorkspaceStore::in_browser(self.slots.clone(), &[])
        }

        /// Finish the writes started since the last call, in order; a
        /// write of a key in `fail` fails (a full disk).
        fn finish(&mut self, fail: &[&str]) {
            let started: Vec<_> = self.persist.started.lock().unwrap()[self.done..].to_vec();
            self.done += started.len();
            for (seq, key, slot) in started {
                let failed = slot.is_some() && fail.contains(&key.as_str());
                if !failed {
                    match &slot {
                        Some(slot) => self.stored.insert(key.clone(), slot.name.clone()),
                        None => self.stored.remove(&key),
                    };
                }
                let result = if failed {
                    Err("QuotaExceededError".to_string())
                } else {
                    Ok(())
                };
                self.slots.lock().finish(seq, result);
            }
        }
    }

    /// A rename in browser storage never leaves the storage without the
    /// workspace: the old entry goes only once the new one is stored.
    #[test]
    fn a_browser_rename_whose_write_fails_keeps_the_workspace() {
        let mut disk = SlowStorage::new();
        let store = disk.store();
        store.save("Adder", &workspace("Adder")).unwrap();
        disk.finish(&[]);

        // The new entry's write fails: the old one is still stored.
        store.rename("Adder", "Sum").unwrap();
        disk.finish(&[&name_key("Sum")]);
        disk.finish(&[]);
        assert!(
            disk.stored.contains_key(&name_key("Adder")),
            "{:?}",
            disk.stored
        );
        assert!(store.contains("Adder"), "still listed");

        // It works: the old entry goes once the new one is stored.
        store.rename("Adder", "Total").unwrap();
        assert!(store.contains("Adder"), "kept until the new one is stored");
        disk.finish(&[]);
        disk.finish(&[]);
        assert!(
            !disk.stored.contains_key(&name_key("Adder")),
            "{:?}",
            disk.stored
        );
        assert!(disk.stored.contains_key(&name_key("Total")));
        assert!(!store.contains("Adder"));

        // A change of case only is one write under the same key: a failed
        // write leaves the stored entry as it was.
        store.rename("Total", "TOTAL").unwrap();
        disk.finish(&[&name_key("TOTAL")]);
        disk.finish(&[]);
        assert_eq!(
            disk.stored.get(&name_key("Total")).map(String::as_str),
            Some("Total")
        );
        store.rename("TOTAL", "TOTAL").unwrap();
        disk.finish(&[]);
        assert_eq!(
            disk.stored.get(&name_key("Total")).map(String::as_str),
            Some("TOTAL")
        );
    }

    /// A workspace saved again under its old name while its rename's
    /// write is still running is a newer version: the rename must not
    /// delete it when that write finishes.
    #[test]
    fn a_save_under_the_old_name_during_a_rename_is_kept() {
        let mut disk = SlowStorage::new();
        let store = disk.store();
        store.save("Adder", &workspace("Adder")).unwrap();
        disk.finish(&[]);
        store.rename("Adder", "Sum").unwrap();
        // Still listed while the new entry is written: opened, edited and
        // saved again.
        let mut newer = store.read("Adder").unwrap();
        newer
            .root
            .add(DocNode::labeled(GateKind::Output { w: 1 }, Vec2::ZERO, "Y"));
        store.save("Adder", &newer).unwrap();
        disk.finish(&[]);
        disk.finish(&[]);
        assert!(
            disk.stored.contains_key(&name_key("Adder")),
            "{:?}",
            disk.stored
        );
        assert_eq!(store.read("Adder").unwrap().root.nodes.len(), 2);
        assert!(disk.stored.contains_key(&name_key("Sum")));
    }

    /// A change of case on a case-sensitive disk, where a folder of the
    /// new spelling that is not a workspace is in the way: refused, and
    /// the workspace stays where it was (never left hidden under a
    /// temporary name). If the second move fails anyway, the first is
    /// undone.
    #[test]
    fn a_blocked_case_rename_leaves_the_workspace_in_place() {
        let dir = temp_dir();
        let store = WorkspaceStore::in_dir(&dir);
        store.save("Sum", &workspace("Sum")).unwrap();
        let blocker = dir.join("SUM");
        let case_sensitive = !blocker.exists();
        if case_sensitive {
            fs::create_dir_all(&blocker).unwrap();
            fs::write(blocker.join("notes.txt"), "not a workspace").unwrap();
            let err = store.rename("Sum", "SUM").unwrap_err();
            assert!(err.contains("in the way"), "{err}");
        }
        assert!(store.contains("Sum"));
        assert!(store.read("Sum").is_ok());
        let hidden: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with(".rename-"))
            .collect();
        assert!(hidden.is_empty(), "{hidden:?}");

        // The two-step move itself: a failing second step puts it back.
        let from = dir.join("Sum");
        let step = dir.join(".rename-test");
        let blocked = dir.join("Blocked");
        fs::create_dir_all(&blocked).unwrap();
        fs::write(blocked.join("x"), "x").unwrap();
        assert!(move_through(&from, &step, &blocked).is_err());
        assert!(from.join(WORKSPACE_MANIFEST_FILE).is_file(), "moved back");
        assert!(!step.exists());
        std::fs::remove_dir_all(dir).ok();
    }

    /// The desktop's built-in workspaces are never moved, renamed or
    /// trashed from the game; they can be duplicated, and the browser
    /// shows their size.
    #[test]
    fn built_in_folders_are_only_copied() {
        let builtin = temp_dir();
        WorkspaceStore::in_dir(&builtin)
            .save("gb", &workspace("gb"))
            .unwrap();
        let saved = temp_dir();
        let store = WorkspaceStore::in_dir(&saved).with_builtins(&builtin);
        assert_eq!(store.origin("gb"), Some(Origin::Builtin));
        assert!(store.delete("gb").is_err());
        let err = store.rename("gb", "mine").unwrap_err();
        assert!(err.contains("built in"), "{err}");
        assert_eq!(store.duplicate("gb").unwrap(), "gb (copy)");
        assert!(store.info("gb").bytes.is_some());
        assert!(builtin.join("gb").join(WORKSPACE_MANIFEST_FILE).is_file());
        fs::remove_dir_all(&builtin).ok();
        fs::remove_dir_all(&saved).ok();
    }

    /// A duplicate keeps the workspace's watched signals (they name
    /// parts, whose ids a copy keeps).
    #[test]
    fn a_duplicate_keeps_the_watched_signals() {
        let dir = temp_dir();
        let store = WorkspaceStore::in_dir(&dir);
        let mut ws = workspace("Adder");
        let gate = ws.root.nodes[0].id;
        ws.watches.push(crate::sim::WatchedSignal {
            path: Vec::new(),
            gate,
            pin: 0,
            port: None,
            input: false,
            label: "A".into(),
            width: 1,
        });
        store.save("Adder", &ws).unwrap();
        let copy = store.duplicate("Adder").unwrap();
        let copy = store.read(&copy).unwrap();
        assert_eq!(copy.watches, ws.watches);
        assert!(copy.root.nodes.iter().any(|n| n.id == gate));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn workspaces_are_renamed_duplicated_and_deleted_safely() {
        let dir = temp_dir();
        let nes = workspace("nes");
        for store in [WorkspaceStore::in_dir(&dir), browser(builtins("nes", &nes))] {
            let ws = workspace("Adder");
            store.save("Adder", &ws).unwrap();
            store.save("Other", &workspace("Other")).unwrap();

            // Rename: the same workspace under the new name.
            assert_eq!(store.rename("Adder", "Sum").unwrap(), "Sum");
            assert!(!store.contains("Adder"));
            let renamed = store.read("Sum").unwrap();
            assert_eq!(renamed.root.id, ws.root.id);
            assert_eq!(renamed.root.name, "Sum");
            // Case only.
            assert_eq!(store.rename("Sum", "SUM").unwrap(), "SUM");
            assert!(
                store.list().unwrap().iter().any(|n| n == "SUM"),
                "{:?}",
                store.list()
            );
            // Never over another workspace, never to nothing, never a
            // built-in one, never one that is not there.
            let err = store.rename("SUM", "other").unwrap_err();
            assert!(err.contains("already exists"), "{err}");
            assert!(store.rename("SUM", "  ").is_err());
            assert!(store.rename("missing", "x").is_err());
            if store.dir().is_none() {
                let err = store.rename("nes", "mine").unwrap_err();
                assert!(err.contains("built in"), "{err}");
            }
            // Unsafe names are made safe.
            let safe = sanitize_workspace_name("../a:b");
            assert_eq!(store.rename("SUM", "../a:b").unwrap(), safe);
            assert!(!safe.contains('/') && !safe.starts_with('.'), "{safe}");
            store.rename(&safe, "Sum").unwrap();

            // Duplicate: a workspace of its own, under a free name.
            assert_eq!(store.duplicate("Sum").unwrap(), "Sum (copy)");
            assert_eq!(store.duplicate("Sum").unwrap(), "Sum (copy 2)");
            let copy = store.read("Sum (copy)").unwrap();
            assert_ne!(copy.root.id, ws.root.id);
            assert_eq!(copy.root.name, "Sum (copy)");
            assert_eq!(copy.root.nodes.len(), ws.root.nodes.len());
            assert!(store.info("Sum").bytes.unwrap() > 0);

            // Delete.
            let deleted = store.delete("Sum (copy 2)").unwrap();
            assert!(!store.contains("Sum (copy 2)"));
            match (store.dir(), deleted) {
                // On disk the folder is kept in the trash folder, hidden
                // from the list.
                (Some(dir), Deleted::Trashed(to)) => {
                    assert!(to.starts_with(dir.join(TRASH_DIR)), "{}", to.display());
                    assert!(to.join(WORKSPACE_MANIFEST_FILE).is_file());
                    assert!(store.info("Sum").modified.is_some());
                }
                (None, Deleted::Gone) => {}
                (dir, other) => panic!("{dir:?}: {other:?}"),
            }
            let mut listed = store.list().unwrap();
            listed.retain(|n| n != "nes");
            assert_eq!(listed, ["Other", "Sum", "Sum (copy)"]);
        }
        std::fs::remove_dir_all(dir).ok();
    }

    /// Natively, the built-in workspaces are folders shipped with the game
    /// (`assets/workspaces`), read-only and listed under the saved ones,
    /// with the same rules as the web build's: a save of one is the
    /// player's copy, which hides it, and nothing is written to the
    /// built-in folder.
    #[test]
    fn a_folder_store_lists_built_in_workspaces_under_the_saved_ones() {
        let builtin = temp_dir();
        let gb = workspace("gb");
        WorkspaceStore::in_dir(&builtin).save("gb", &gb).unwrap();
        let before = fs::read_to_string(builtin.join("gb/manifest.json")).unwrap();
        let saved = temp_dir();
        let store = WorkspaceStore::in_dir(&saved).with_builtins(&builtin);
        assert_eq!(store.builtin_dir(), Some(builtin.as_path()));
        assert_eq!(store.list().unwrap(), ["gb"]);
        assert_eq!(store.origin("GB"), Some(Origin::Builtin));
        assert!(store.contains("gb"));
        assert_eq!(store.stored("gb"), Stored::Root(gb.root.id));
        assert_eq!(store.read("gb").unwrap().root.id, gb.root.id);
        // The player's folders go to the trash folder from the game; a
        // built-in one is never deleted.
        assert!(
            store.delete("gb").is_err(),
            "a built-in folder is never deleted from the game"
        );
        assert!(builtin.join("gb/manifest.json").is_file());

        // Editing and saving it: the player's copy, in the player's folder.
        let mut edited = store.read("gb").unwrap();
        edited
            .root
            .add(DocNode::labeled(GateKind::Output { w: 1 }, Vec2::ZERO, "Y"));
        store
            .save_open("gb", "gb", edited, OnConflict::Refuse)
            .unwrap();
        assert_eq!(store.list().unwrap(), ["gb"], "listed once");
        assert_eq!(store.origin("gb"), Some(Origin::SavedOverBuiltin));
        assert_eq!(store.read("gb").unwrap().root.nodes.len(), 2);
        assert!(saved.join("gb/manifest.json").is_file());
        assert_eq!(
            fs::read_to_string(builtin.join("gb/manifest.json")).unwrap(),
            before,
            "the built-in folder is never written"
        );
        // A different workspace cannot take a built-in name.
        let err = store
            .save_open("gb", "x", workspace("x"), OnConflict::Refuse)
            .unwrap_err();
        assert!(err.contains("different workspace"), "{err}");
        assert_eq!(store.unique_name("gb"), "gb (2)");

        // The saved copy removed (by the player, in the file manager): the
        // built-in one is back.
        fs::remove_dir_all(saved.join("gb")).unwrap();
        assert_eq!(store.origin("gb"), Some(Origin::Builtin));
        assert_eq!(store.read("gb").unwrap().root.nodes.len(), 1);
        // A missing built-in folder is no error.
        let none = WorkspaceStore::in_dir(&saved).with_builtins(saved.join("nowhere"));
        assert!(none.list().unwrap().is_empty());
        fs::remove_dir_all(&builtin).unwrap();
        fs::remove_dir_all(&saved).unwrap();
    }

    /// The console workspaces a native release ships, laid out as
    /// `scripts/stage-release.sh` stages them (`assets/workspaces/<name>`),
    /// are listed and open.
    #[test]
    fn the_staged_console_workspaces_list_and_open() {
        let builtin = temp_dir();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        for name in NATIVE_BUILTINS {
            let folder = builtin.join(name);
            fs::create_dir_all(&folder).unwrap();
            fs::copy(
                root.join(name).join("workspace/manifest.json"),
                folder.join("manifest.json"),
            )
            .unwrap();
        }
        let store = WorkspaceStore::in_dir(temp_dir()).with_builtins(&builtin);
        let mut expected = NATIVE_BUILTINS.to_vec();
        expected.sort_unstable();
        assert_eq!(store.list().unwrap(), expected);
        for name in NATIVE_BUILTINS {
            assert_eq!(store.origin(name), Some(Origin::Builtin));
            let ws = store.read(name).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(!ws.root.nodes.is_empty(), "{name}");
        }
        fs::remove_dir_all(&builtin).unwrap();
    }

    #[test]
    fn nothing_is_decided_while_browser_storage_is_still_opening() {
        let nes = workspace("nes");
        let slots = SharedSlots::new(Slots::new(Box::new(NoPersist)));
        let store = WorkspaceStore::in_browser(slots.clone(), builtins("nes", &nes));
        // A saved copy may hide the built-in one: not known yet.
        let err = store.read("nes").unwrap_err().to_string();
        assert!(err.contains("still opening"), "{err}");
        assert!(store.list().is_err());
        assert_eq!(store.stored("nes"), Stored::Unreadable, "never overwritten");
        assert!(store.availability().is_err());
        assert!(
            exit_save_plan(&store, "nes", nes.root.id, false, true, false).is_none(),
            "no save on hide either"
        );
        let text = workspace_to_json("nes", &nes).unwrap();
        assert!(import_workspace_file(&store, "nes.json", text.as_bytes()).is_err());

        // Read: the player's copy wins.
        let mut mine = nes.clone();
        mine.root
            .add(DocNode::labeled(GateKind::Output { w: 1 }, Vec2::ZERO, "Y"));
        slots.lock().loaded(vec![(
            name_key("nes"),
            Slot {
                name: "nes".into(),
                text: workspace_to_json("nes", &mine).unwrap().into(),
            },
        )]);
        assert_eq!(store.read("nes").unwrap().root.nodes.len(), 2);
        assert_eq!(store.list().unwrap(), ["nes"]);
    }

    #[test]
    fn a_workspace_whose_write_failed_opens_as_unsaved() {
        let persist = crate::storage::slots::tests::ManualPersist::default();
        let mut slots = Slots::new(Box::new(persist.clone()));
        slots.loaded(Vec::new());
        let store = WorkspaceStore::in_browser(SharedSlots::new(slots), &[]);
        store.save("Adder", &workspace("Adder")).unwrap();
        assert!(store.opens_unsaved("adder"), "not stored yet");
        let seq = persist.started.lock().unwrap()[0].0;
        store
            .slots()
            .unwrap()
            .lock()
            .finish(seq, Err("QuotaExceededError".into()));
        // The session still has it, but the storage does not.
        assert!(store.read("Adder").is_ok());
        assert_eq!(
            store.slot_state("Adder"),
            Some(SlotState::SessionOnly("QuotaExceededError".into()))
        );
        assert!(store.opens_unsaved("Adder"));
        // Saved again: stored.
        store.save("Adder", &workspace("Adder")).unwrap();
        let seq = persist.started.lock().unwrap()[1].0;
        store.slots().unwrap().lock().finish(seq, Ok(()));
        assert!(!store.opens_unsaved("Adder"));
        assert_eq!(store.slot_state("Adder"), Some(SlotState::Durable));
        assert!(!WorkspaceStore::in_dir("/nowhere").opens_unsaved("Adder"));
    }

    #[test]
    fn browser_storage_that_cannot_be_used_refuses_saves_with_the_reason() {
        let mut slots = Slots::new(Box::new(NoPersist));
        slots.unavailable("SecurityError: blocked");
        let store = WorkspaceStore::in_browser(SharedSlots::new(slots), &[]);
        let err = store
            .save_open("a", "a", workspace("a"), OnConflict::Refuse)
            .unwrap_err();
        assert!(err.contains("SecurityError"), "{err}");
        assert!(store.availability().is_err());
        assert!(store.list().unwrap().is_empty());
        assert!(store.delete("a").is_err());
    }

    #[test]
    fn exported_files_import_under_their_name_or_a_free_one() {
        let store = browser(&[]);
        let ws = workspace("Adder");
        store.save("Adder", &ws).unwrap();
        let text = workspace_to_json("Adder", &ws).unwrap();
        assert_eq!(export_file_name("Adder"), "Adder.gatequest.json");
        assert_eq!(export_file_name("a/b"), "a_b.gatequest.json");

        // The same workspace: its own name (saving restores it).
        let back = import_workspace_file(&store, "Adder.gatequest.json", text.as_bytes()).unwrap();
        assert_eq!(back.name, "Adder");
        assert_eq!(back.workspace.root.id, ws.root.id);
        assert!(back.status.contains("Save it"), "{}", back.status);
        let saved = store
            .save_open(&back.name, &back.name, back.workspace, OnConflict::Refuse)
            .unwrap();
        assert!(!saved.save_as);

        // A different workspace of that name: a free name.
        let other = workspace("Adder");
        let text = workspace_to_json("Adder", &other).unwrap();
        let imported = import_workspace_file(&store, "x.json", text.as_bytes()).unwrap();
        assert_eq!(imported.name, "Adder (2)");
        assert_eq!(imported.workspace.root.name, "Adder (2)");
        assert!(
            imported.status.contains("as \"Adder (2)\""),
            "{}",
            imported.status
        );

        // Into an empty store: the name in the file.
        let fresh = import_workspace_file(&browser(&[]), "y.json", text.as_bytes()).unwrap();
        assert_eq!(fresh.name, "Adder");

        // Not a workspace: refused with the file's name.
        let err = import_workspace_file(&store, "photo.png", &[0xff, 0xd8, 0xff]).unwrap_err();
        assert!(
            err.contains("photo.png") && err.contains("not a text file"),
            "{err}"
        );
        let err = import_workspace_file(&store, "a.json", b"{\"format\":\"other\"}").unwrap_err();
        assert!(err.contains("a.json"), "{err}");
    }

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gatequest-ws-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A small editable workspace named `name`.
    fn workspace(name: &str) -> WorkspaceDocument {
        let mut root = CircuitDocument::new(name);
        root.add(DocNode::labeled(GateKind::Input { w: 1 }, Vec2::ZERO, "A"));
        WorkspaceDocument::new(root)
    }

    #[test]
    fn names_never_leave_the_folder_or_hide() {
        for (name, folder) in [
            ("Adder", "Adder"),
            ("  Adder  ", "Adder"),
            ("a/b\\c:d*e?f\"g<h>i|j", "a_b_c_d_e_f_g_h_i_j"),
            ("..", "_"),
            (".", "_"),
            ("", "_"),
            ("../escape", "_._escape"),
            (".hidden", "_hidden"),
            ("trailing. . ", "trailing"),
            ("tab\there", "tab_here"),
            ("CON", "_CON"),
            ("con", "_con"),
            ("Nul.txt", "_Nul.txt"),
            ("COM1", "_COM1"),
            ("lpt9", "_lpt9"),
            ("COM10", "COM10"),
            ("CONSOLE", "CONSOLE"),
            ("v1.2", "v1.2"),
        ] {
            assert_eq!(sanitize_workspace_name(name), folder, "{name:?}");
        }
        assert_eq!(
            sanitize_workspace_name(&"x".repeat(300)).chars().count(),
            MAX_NAME_CHARS
        );
        let dir = Path::new("/data/workspaces");
        for name in ["..", "../..", "/etc", "a/../../b", "..\\..\\x"] {
            let path = workspace_path_in(dir, name);
            assert_eq!(path.parent(), Some(dir), "{name:?} -> {path:?}");
        }
        // Case does not make a different workspace.
        assert_eq!(name_key("Adder"), name_key("adder"));
        assert_eq!(name_key("a/b"), name_key("A_B"));
        assert_ne!(name_key("Adder"), name_key("Adder 2"));
    }

    #[test]
    fn data_dir_comes_from_the_environment() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |key: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, v)| OsString::from(*v))
            }
        };
        assert_eq!(
            data_dir_from(env(&[(DATA_DIR_ENV, "/tmp/gq"), ("HOME", "/home/p")])),
            Some(PathBuf::from("/tmp/gq"))
        );
        assert_eq!(data_dir_from(env(&[])), None);
        if cfg!(all(unix, not(target_os = "macos"))) {
            assert_eq!(
                data_dir_from(env(&[("HOME", "/home/p")])),
                Some(PathBuf::from("/home/p/.local/share/gatequest"))
            );
            assert_eq!(
                data_dir_from(env(&[("HOME", "/home/p"), ("XDG_DATA_HOME", "/xdg")])),
                Some(PathBuf::from("/xdg/gatequest"))
            );
            // A relative XDG_DATA_HOME is ignored, as the spec says.
            assert_eq!(
                data_dir_from(env(&[("HOME", "/home/p"), ("XDG_DATA_HOME", "rel")])),
                Some(PathBuf::from("/home/p/.local/share/gatequest"))
            );
            assert_eq!(data_dir_from(env(&[("HOME", "relative")])), None);
        }
        if cfg!(target_os = "macos") {
            assert_eq!(
                data_dir_from(env(&[("HOME", "/Users/p")])),
                Some(PathBuf::from(
                    "/Users/p/Library/Application Support/GateQuest"
                ))
            );
        }
    }

    #[test]
    fn save_as_gets_a_fresh_root_and_the_new_name() {
        let dir = temp_dir();
        let store = WorkspaceStore::in_dir(&dir);
        let ws = workspace("Adder");
        let root = ws.root.id;
        let first = store
            .save_open("Adder", "Adder", ws.clone(), OnConflict::Refuse)
            .unwrap();
        assert_eq!((first.root, first.save_as), (root, false));
        let before = fs::read(dir.join("Adder/manifest.json")).unwrap();

        let saved = store
            .save_open("Adder v2", "Adder", ws.clone(), OnConflict::Refuse)
            .unwrap();
        assert!(saved.save_as);
        assert_eq!(saved.name, "Adder v2");
        assert_ne!(saved.root, root, "a workspace of its own");
        let copy = store.read("Adder v2").unwrap();
        assert_eq!(copy.root.id, saved.root);
        assert_eq!(copy.root.name, "Adder v2");
        assert_eq!(
            fs::read(dir.join("Adder/manifest.json")).unwrap(),
            before,
            "the old workspace is left as it was"
        );
        assert!(saved.message("Adder").contains("\"Adder\" is unchanged"));

        // Saving again under the same name (any case) is a plain save.
        let again = store
            .save_open("adder v2", "Adder v2", copy.clone(), OnConflict::Refuse)
            .unwrap();
        assert_eq!((again.root, again.save_as), (saved.root, false));
        assert_eq!(store.list().unwrap(), ["Adder", "Adder v2"]);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_different_workspace_is_never_overwritten() {
        let dir = temp_dir();
        let store = WorkspaceStore::in_dir(&dir);
        let mine = workspace("workspace");
        store
            .save_open("workspace", "workspace", mine.clone(), OnConflict::Refuse)
            .unwrap();
        let before = fs::read(dir.join("workspace/manifest.json")).unwrap();

        // Another workspace with the same name (a new empty one, say).
        let other = workspace("workspace");
        let err = store
            .save_open("Workspace", "workspace", other.clone(), OnConflict::Refuse)
            .unwrap_err();
        assert!(err.contains("different workspace"), "{err}");
        // Save As onto a saved name is refused too.
        let err = store
            .save_open("workspace", "elsewhere", other.clone(), OnConflict::Refuse)
            .unwrap_err();
        assert!(err.contains("different workspace"), "{err}");
        assert_eq!(
            fs::read(dir.join("workspace/manifest.json")).unwrap(),
            before
        );

        // On exit it goes to a free name instead.
        let saved = store
            .save_open("workspace", "workspace", other.clone(), OnConflict::Rename)
            .unwrap();
        assert_eq!(saved.name, "workspace (2)");
        assert_eq!(saved.root, other.root.id);
        assert_eq!(
            fs::read(dir.join("workspace/manifest.json")).unwrap(),
            before
        );

        // A file this version cannot read is not overwritten either.
        fs::create_dir_all(dir.join("future")).unwrap();
        fs::write(
            dir.join("future/manifest.json"),
            r#"{"format":"gatequest-workspace","version":99}"#,
        )
        .unwrap();
        assert_eq!(store.stored("future"), Stored::Unreadable);
        assert!(
            store
                .save_open("future", "future", other, OnConflict::Refuse)
                .is_err()
        );
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn free_names_count_up() {
        let taken = ["Adder", "adder (2)", "Counter (copy)", "counter (copy 2)"];
        let taken = |name: &str| taken.iter().any(|t| name_key(t) == name_key(name));
        assert_eq!(unique_name_among("Fresh", taken), "Fresh");
        assert_eq!(unique_name_among("ADDER", taken), "ADDER (3)");
        assert_eq!(
            unique_name_among("Counter (copy)", taken),
            "Counter (copy 3)"
        );
        assert_eq!(unique_name_among("  ", taken), "workspace");
        // A name as long as a saved name may be: the number still fits.
        let long = "n".repeat(MAX_NAME_CHARS);
        let saved = |name: &str| name_key(name) == name_key(&long);
        let free = unique_name_among(&long, saved);
        assert_eq!(free, format!("{} (2)", "n".repeat(MAX_NAME_CHARS - 4)));
        assert_eq!(sanitize_workspace_name(&free), free);
    }

    /// File systems limit a folder name to 255 bytes, not characters: 80
    /// four-byte characters would be 320 bytes.
    #[test]
    fn long_multibyte_names_fit_a_folder_name() {
        let emoji = "\u{1F600}".repeat(MAX_NAME_CHARS);
        let name = sanitize_workspace_name(&emoji);
        assert!(name.len() <= MAX_NAME_BYTES, "{} bytes", name.len());
        assert_eq!(name, "\u{1F600}".repeat(MAX_NAME_BYTES / 4));
        assert_eq!(sanitize_workspace_name(&name), name);
        // CJK (3 bytes) and mixed names are cut on a character boundary.
        let mixed = format!("a{}", "\u{4E2D}".repeat(MAX_NAME_CHARS));
        let name = sanitize_workspace_name(&mixed);
        assert!(name.len() <= MAX_NAME_BYTES);
        assert!(name.starts_with('a') && name.chars().count() > 60);
        // The folder can be made and removed.
        let dir = temp_dir();
        let path = workspace_path_in(&dir, &emoji);
        std::fs::create_dir(&path).expect("a 200-byte folder name");
        std::fs::remove_dir(&path).unwrap();
    }

    #[test]
    fn unique_names_of_long_multibyte_names_stay_distinct() {
        let long = "\u{1F600}".repeat(MAX_NAME_CHARS);
        let saved = |name: &str| name_key(name) == name_key(&long);
        let free = unique_name_among(&long, saved);
        assert!(free.ends_with(" (2)"), "{free}");
        assert!(sanitize_workspace_name(&free).len() <= MAX_NAME_BYTES);
        assert_eq!(sanitize_workspace_name(&free), free);
        assert_ne!(name_key(&free), name_key(&long));
    }

    /// Sanitizing a sanitized name, or taking its key again, changes
    /// nothing, also when the name ends in a Unicode space and a dot.
    #[test]
    fn sanitizing_is_idempotent_for_trailing_unicode_spaces() {
        for raw in [
            "C\u{3000}.",
            "/oL.\u{1F600}:\u{a0}.",
            "x \u{2003}. .",
            "\u{3000}\u{3000}.",
            "a\u{a0}",
        ] {
            let once = sanitize_workspace_name(raw);
            assert_eq!(sanitize_workspace_name(&once), once, "{raw:?}");
            let key = name_key(raw);
            assert_eq!(name_key(&key), key, "{raw:?}");
        }
        assert_eq!(sanitize_workspace_name("C\u{3000}."), "C");
    }

    #[test]
    fn exit_saves_only_what_would_be_lost() {
        let dir = temp_dir();
        let store = WorkspaceStore::in_dir(&dir);
        let root = Uuid::new_v4();
        let plan = |name: &str, read_only, dirty, empty| {
            exit_save_plan(&store, name, root, read_only, dirty, empty)
        };
        let save = |name: &str| SavePlan {
            name: name.to_string(),
            fresh_root: false,
        };
        assert_eq!(plan("mine", false, true, false), Some(save("mine")));
        assert_eq!(plan("mine", true, true, false), None, "a read-only demo");
        assert_eq!(plan("mine", false, false, false), None, "nothing changed");
        assert_eq!(
            plan("workspace", false, true, true),
            None,
            "an empty workspace that was never saved"
        );
        assert_eq!(plan("  ", false, true, false), Some(save("workspace")));
        // Browser storage that cannot be used (web): nothing to save to.
        let mut blocked = Slots::new(Box::new(NoPersist));
        blocked.unavailable("blocked");
        let browser = WorkspaceStore::in_browser(SharedSlots::new(blocked), &[]);
        assert_eq!(
            exit_save_plan(&browser, "mine", root, false, true, false),
            None,
            "no storage (web)"
        );
        // Still opening: nothing yet either.
        let opening =
            WorkspaceStore::in_browser(SharedSlots::new(Slots::new(Box::new(NoPersist))), &[]);
        assert_eq!(
            exit_save_plan(&opening, "mine", root, false, true, false),
            None
        );

        // Emptied after a save: that is an edit to keep.
        let mut ws = workspace("mine");
        ws.root.id = root;
        store.save("mine", &ws).unwrap();
        assert_eq!(plan("mine", false, true, true), Some(save("mine")));
        // Another workspace holds the name: a free one.
        let other = Uuid::new_v4();
        assert_eq!(
            exit_save_plan(&store, "Mine", other, false, true, false),
            Some(save("Mine (2)"))
        );
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn saves_keep_a_backup_and_leave_no_temp_file() {
        let dir = temp_dir();
        let store = WorkspaceStore::in_dir(&dir);
        let mut ws = workspace("Adder");
        store.save("Adder", &ws).unwrap();
        assert!(
            !dir.join("Adder/manifest.json.bak").exists(),
            "nothing before"
        );
        let first = fs::read_to_string(dir.join("Adder/manifest.json")).unwrap();
        ws.root
            .add(DocNode::labeled(GateKind::Output { w: 1 }, Vec2::ZERO, "Y"));
        store.save("adder", &ws).unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("Adder/manifest.json.bak")).unwrap(),
            first
        );
        assert_eq!(store.read("Adder").unwrap(), ws);
        assert!(!dir.join("Adder/manifest.json.tmp").exists());
        assert_eq!(
            store.list().unwrap(),
            ["Adder"],
            "one folder, whatever the case"
        );
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn newer_files_say_so() {
        let dir = temp_dir();
        fs::create_dir_all(dir.join("new")).unwrap();
        fs::write(
            dir.join("new/manifest.json"),
            r#"{"format":"gatequest-workspace","version":7,"root":"x","circuits":[]}"#,
        )
        .unwrap();
        let err = read_workspace_in(&dir, "new").unwrap_err();
        assert!(matches!(
            err,
            WorkspaceError::UnsupportedVersion {
                found: Some(7),
                newer: true,
                ..
            }
        ));
        let message = err.to_string();
        assert!(message.contains("newer version of GateQuest"), "{message}");
        assert!(message.contains("versions 5 and 6"), "{message}");
        assert!(!message.contains("rebuild"), "{message}");
        fs::remove_dir_all(dir).ok();
    }

    /// Any rate the transport accepts is recorded as one a file can hold:
    /// a workspace saved after the transport was set to it opens again.
    #[test]
    fn a_transport_rate_outside_the_file_range_saves_as_one_that_opens() {
        use crate::sim::SimulationConfig;
        use crate::sim::document::TickRate;
        for (hz, want) in [
            (0.01, TickRate::Hz(TickRate::MIN_HZ)),
            (5e12, TickRate::Hz(TickRate::MAX_HZ)),
            (f64::NAN, TickRate::Max),
            (f64::INFINITY, TickRate::Max),
            (60.0, TickRate::Hz(60.0)),
        ] {
            let config = SimulationConfig {
                tick_rate: hz,
                unlimited_tick_rate: false,
                ..Default::default()
            };
            let rate = TickRate::of(&config);
            assert_eq!(rate, want, "{hz}");
            let mut ws = workspace("Rate");
            ws.tick_rate = Some(rate);
            let text = workspace_to_json("Rate", &ws).unwrap();
            assert_eq!(parse_workspace_text("Rate", &text).unwrap(), ws, "{hz}");
        }
    }

    /// `tick_rate` is optional (older files have none), a number of ticks a
    /// second or `"max"`, round-trips, and a bad one is refused.
    #[test]
    fn the_tick_rate_round_trips_and_may_be_absent() {
        let ws = workspace("Rate");
        assert_eq!(ws.tick_rate, None);
        let text = workspace_to_json("Rate", &ws).unwrap();
        assert!(!text.contains("tick_rate"), "left out when there is none");
        assert_eq!(parse_workspace_text("Rate", &text).unwrap(), ws);
        for (rate, written) in [
            (TickRate::Hz(1e6), "\"tick_rate\": 1000000.0,"),
            (TickRate::Hz(0.5), "\"tick_rate\": 0.5,"),
            (TickRate::Max, "\"tick_rate\": \"max\","),
        ] {
            let ws = WorkspaceDocument {
                tick_rate: Some(rate),
                ..ws.clone()
            };
            let text = workspace_to_json("Rate", &ws).unwrap();
            assert!(text.contains(written), "{text}");
            assert_eq!(parse_workspace_text("Rate", &text).unwrap(), ws);
        }
        let with = |rate: &str| {
            text.replacen(
                "\"circuits\"",
                &format!("\"tick_rate\": {rate}, \"circuits\""),
                1,
            )
        };
        assert_eq!(
            parse_workspace_text("Rate", &with("60")).unwrap().tick_rate,
            Some(TickRate::Hz(60.0))
        );
        // `null` is as good as leaving it out.
        assert_eq!(
            parse_workspace_text("Rate", &with("null"))
                .unwrap()
                .tick_rate,
            None
        );
        for bad in ["0", "-5", "1e12", "\"fast\"", "true"] {
            let err = parse_workspace_text("Rate", &with(bad)).unwrap_err();
            assert!(matches!(err, WorkspaceError::Parse(_)), "{bad}: {err}");
        }
    }

    #[test]
    fn the_old_folder_is_read_and_saves_go_to_the_new_one() {
        let (new, old) = (temp_dir(), temp_dir());
        let ws = workspace("Old one");
        WorkspaceStore::in_dir(&old).save("Old one", &ws).unwrap();
        WorkspaceStore::in_dir(&old)
            .save("Both", &workspace("Both"))
            .unwrap();
        let both = workspace("Both");
        WorkspaceStore::in_dir(&new).save("both", &both).unwrap();

        let store = WorkspaceStore::with_legacy(&new, &old);
        assert_eq!(store.list().unwrap(), ["Old one", "both"]);
        assert_eq!(store.read("old one").unwrap(), ws);
        assert_eq!(store.read("Both").unwrap(), both, "the new folder wins");
        // Saving the old workspace moves it over (same root: allowed).
        let saved = store
            .save_open("Old one", "Old one", ws.clone(), OnConflict::Refuse)
            .unwrap();
        assert!(!saved.save_as);
        assert!(new.join("Old one/manifest.json").exists());
        assert!(old.join("Old one/manifest.json").exists(), "left in place");
        fs::remove_dir_all(new).ok();
        fs::remove_dir_all(old).ok();
    }
    #[test]
    fn naming_a_port_keeps_the_wires_of_a_chips_placements_on_their_ports() {
        use crate::sim::GateKind;
        // A chip with an unnamed input and an input `A`: unnamed sorts
        // first, so it is pin 0. Named `in0` it sorts after `A`: pin 1.
        let mut chip = CircuitDocument::new("chip");
        let unnamed = chip.add(DocNode::new(GateKind::Input { w: 1 }, Vec2::ZERO));
        let mut a = DocNode::new(GateKind::Input { w: 1 }, Vec2::ZERO);
        a.label = Some("A".into());
        let a = chip.add(a);
        let pin = |doc: &CircuitDocument, id: Uuid| {
            doc.interface().0.iter().position(|n| n.id == id).unwrap() as u8
        };
        assert_eq!((pin(&chip, unnamed), pin(&chip, a)), (0, 1));

        let mut root = CircuitDocument::new("root");
        let mut port = |label: &str| {
            let mut n = DocNode::new(GateKind::Input { w: 1 }, Vec2::ZERO);
            n.label = Some(label.into());
            root.add(n)
        };
        let (to_unnamed, to_a) = (port("X"), port("Y"));
        let placed = root.add(DocNode::new(
            GateKind::SubCircuit {
                definition: chip.id,
            },
            Vec2::ZERO,
        ));
        root.connect(to_unnamed, 0, placed, 0);
        root.connect(to_a, 0, placed, 1);
        let mut workspace = WorkspaceDocument::new(root);
        let chip_id = workspace.define(chip);

        let (saved, named) = label_unlabelled_ports(&workspace);
        assert_eq!(named.len(), 1, "{named:?}");
        let chip = &saved.definitions[&chip_id];
        assert_eq!((pin(chip, unnamed), pin(chip, a)), (1, 0));
        let sink = |from: Uuid| {
            let wire = saved.root.wires.iter().find(|w| w.from.node == from);
            wire.unwrap().to.pin
        };
        assert_eq!(sink(to_unnamed), pin(chip, unnamed));
        assert_eq!(sink(to_a), pin(chip, a));
        assert_eq!(saved.root.revision, workspace.root.revision);
    }
}
