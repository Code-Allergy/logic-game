//! Which demos the player has opened and which challenges they have
//! completed, for the demo map.
//!
//! On native builds the record is a small JSON file next to the saved
//! workspaces, `<workspaces>/.demo-progress.json` (the leading dot keeps it
//! out of the workspace list; the folder is
//! [`crate::editor::workspace::WorkspaceStore::player`]'s), written
//! atomically like a workspace manifest (to `.demo-progress.json.tmp`,
//! then renamed, the previous file kept as `.demo-progress.json.bak`). A
//! file that cannot be read is kept as `.demo-progress.json.corrupt`
//! before the record starts over:
//!
//! ```json
//! { "format": "gatequest-progress", "version": 3,
//!   "opened": ["counter", "gates"], "last": "counter",
//!   "completed": ["half_adder"], "skipped": ["and_from_nand"],
//!   "lesson": "done" }
//! ```
//!
//! `opened` holds demo and gallery ids (sorted); `last` is the one opened
//! most recently; `completed` holds the ids of the challenges whose check
//! passed (sorted, added in version 2; version 1 files still load, with
//! none completed). `skipped` holds the challenges the player skipped
//! (sorted; completing one takes it out) and `lesson` is where the first
//! lesson stands: `"new"`, `"done"` or `"skipped"` (both added in version
//! 3; a version 1 or 2 file loads with none skipped, and with the lesson
//! `"skipped"` when it records any progress, so a returning player is not
//! sent into the lesson, else `"new"`). Ids that are no longer in the catalog are kept but not
//! counted. The web build keeps the same JSON in the page's localStorage
//! under [`PROGRESS_KEY`] (see [`crate::storage::kv`]); a value that
//! cannot be read is kept under `<key>.corrupt` there.
//!
//! [`road_status`] turns the record into what the map draws: which stops
//! were visited, where "You are here" is, and the next stop.

use std::collections::BTreeSet;
use std::io;
use std::path::Path;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::storage::kv::{self, Place};

/// The progress file, inside the workspaces folder.
pub const PROGRESS_FILE: &str = ".demo-progress.json";
pub const PROGRESS_FORMAT: &str = "gatequest-progress";
pub const PROGRESS_VERSION: u32 = 3;
/// The localStorage key of the record in the web build.
pub const PROGRESS_KEY: &str = "gatequest.progress";
/// Older versions this build still reads.
const READABLE_VERSIONS: [u32; 3] = [1, 2, 3];

/// Where the first lesson stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LessonState {
    /// Not finished nor skipped: a new player.
    #[default]
    New,
    Done,
    Skipped,
}

#[derive(Debug, Serialize, Deserialize)]
struct ProgressFile {
    format: String,
    version: u32,
    #[serde(default)]
    opened: Vec<String>,
    #[serde(default)]
    last: Option<String>,
    #[serde(default)]
    completed: Vec<String>,
    #[serde(default)]
    skipped: Vec<String>,
    /// Missing in version 1 and 2 files.
    #[serde(default)]
    lesson: Option<LessonState>,
}

/// The opened demos and where they are kept.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct DemoProgress {
    opened: BTreeSet<String>,
    last: Option<String>,
    /// Challenges whose check passed.
    completed: BTreeSet<String>,
    /// Challenges skipped (never also completed).
    skipped: BTreeSet<String>,
    lesson: LessonState,
    /// Where the record is saved after every change (a file, or a
    /// localStorage key on the web); `None` keeps it in memory (tests,
    /// tools).
    place: Option<Place>,
}

impl DemoProgress {
    /// An empty record kept in memory.
    pub fn in_memory() -> Self {
        Self::default()
    }

    /// An in-memory record with these demos opened, the last one last.
    pub fn with_opened<'a>(ids: impl IntoIterator<Item = &'a str>) -> Self {
        let mut progress = Self::default();
        for id in ids {
            progress.mark_opened(id);
        }
        progress
    }

    /// The player's record: on native from [`PROGRESS_FILE`] in the
    /// player's workspaces folder (read from the old `./workspaces` when
    /// only that one has it), on the web from localStorage
    /// ([`PROGRESS_KEY`]).
    pub fn for_player() -> Self {
        if cfg!(target_arch = "wasm32") {
            return Self::load_key(PROGRESS_KEY);
        }
        let store = crate::editor::workspace::WorkspaceStore::player();
        let Some(dir) = store.dir() else {
            return Self::in_memory();
        };
        match store.legacy() {
            Some(old) if !dir.join(PROGRESS_FILE).exists() => {
                Self::load_from(&old.join(PROGRESS_FILE), dir)
            }
            _ => Self::load_in(dir),
        }
    }

    /// The record kept under `key` (see [`crate::storage::kv`]), saved
    /// back there on change. A value that cannot be read is logged, kept
    /// under `<key>.corrupt`, and the record starts empty.
    pub fn load_key(key: &str) -> Self {
        let mut progress = match kv::get(key) {
            Ok(Some(text)) => Self::from_json(&text).unwrap_or_else(|e| {
                warn!("Ignoring the saved demo progress: {e}");
                if let Err(e) = kv::set(&format!("{key}.corrupt"), &text) {
                    warn!("Cannot back up the demo progress: {e}");
                }
                Self::default()
            }),
            Ok(None) => Self::default(),
            Err(e) => {
                warn!("Cannot read the saved demo progress: {e}");
                Self::default()
            }
        };
        progress.place = Some(Place::Key(key.to_string()));
        progress
    }

    /// The record in `dir`, saved back there on change. A missing file is
    /// an empty record; an unreadable one is logged, kept as
    /// `<file>.corrupt` and starts empty (the file is replaced on the next
    /// change).
    pub fn load_in(dir: &Path) -> Self {
        Self::load_from(&dir.join(PROGRESS_FILE), dir)
    }

    /// The record read from `source`, saved to [`PROGRESS_FILE`] in `dir`.
    fn load_from(source: &Path, dir: &Path) -> Self {
        let path = source;
        let mut progress = match std::fs::read_to_string(path) {
            Ok(text) => Self::from_json(&text).unwrap_or_else(|e| {
                warn!("Ignoring {}: {e}", path.display());
                if source.parent() == Some(dir) {
                    let mut corrupt = path.as_os_str().to_os_string();
                    corrupt.push(".corrupt");
                    if let Err(e) = std::fs::copy(path, &corrupt) {
                        warn!("Cannot back up {}: {e}", path.display());
                    }
                }
                Self::default()
            }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(e) => {
                warn!("Cannot read {}: {e}", path.display());
                Self::default()
            }
        };
        progress.place = Some(Place::File(dir.join(PROGRESS_FILE)));
        progress
    }

    /// Parse the file's text (the record is in memory until saved).
    pub fn from_json(text: &str) -> Result<Self, String> {
        let file: ProgressFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if file.format != PROGRESS_FORMAT || !READABLE_VERSIONS.contains(&file.version) {
            return Err(format!(
                "expected format \"{PROGRESS_FORMAT}\" version {PROGRESS_VERSION}"
            ));
        }
        let completed: BTreeSet<String> = file.completed.into_iter().collect();
        let skipped = file
            .skipped
            .into_iter()
            .filter(|id| !completed.contains(id))
            .collect();
        // Before version 3 there was no lesson: a record with progress in
        // it belongs to a player who found their way without one.
        let lesson = file
            .lesson
            .unwrap_or(if file.opened.is_empty() && completed.is_empty() {
                LessonState::New
            } else {
                LessonState::Skipped
            });
        Ok(Self {
            opened: file.opened.into_iter().collect(),
            last: file.last,
            completed,
            skipped,
            lesson,
            place: None,
        })
    }

    /// The file's text.
    pub fn to_json(&self) -> String {
        let file = ProgressFile {
            format: PROGRESS_FORMAT.into(),
            version: PROGRESS_VERSION,
            opened: self.opened.iter().cloned().collect(),
            last: self.last.clone(),
            completed: self.completed.iter().cloned().collect(),
            skipped: self.skipped.iter().cloned().collect(),
            lesson: Some(self.lesson),
        };
        serde_json::to_string_pretty(&file).unwrap_or_default()
    }

    /// The file the record is saved to, if any.
    pub fn file(&self) -> Option<&Path> {
        match &self.place {
            Some(Place::File(path)) => Some(path),
            _ => None,
        }
    }

    /// Where the record is saved, if anywhere.
    pub fn place(&self) -> Option<&Place> {
        self.place.as_ref()
    }

    /// Write the record to its file (atomically) or key; nothing for an
    /// in-memory record.
    pub fn save(&self) -> io::Result<()> {
        let path = match &self.place {
            None => return Ok(()),
            Some(Place::Key(key)) => {
                return kv::set(key, &self.to_json()).map_err(io::Error::other);
            }
            Some(Place::File(path)) => path,
        };
        if let Some(dir) = path.parent() {
            crate::editor::workspace::create_private_dir_all(dir)?;
        }
        crate::editor::workspace::write_atomic(path, self.to_json().as_bytes())
    }

    pub fn is_opened(&self, id: &str) -> bool {
        self.opened.contains(id)
    }

    /// The demo or gallery item opened most recently.
    pub fn last(&self) -> Option<&str> {
        self.last.as_deref()
    }

    pub fn is_empty(&self) -> bool {
        self.opened.is_empty()
    }

    /// Record that `id` was opened. Returns whether anything changed.
    pub fn mark_opened(&mut self, id: &str) -> bool {
        let added = self.opened.insert(id.to_string());
        let moved = self.last.as_deref() != Some(id);
        self.last = Some(id.to_string());
        added || moved
    }

    /// Tick or untick `id` (the checkbox on a demo card).
    pub fn set_opened(&mut self, id: &str, opened: bool) -> bool {
        if opened {
            return self.mark_opened(id);
        }
        let removed = self.opened.remove(id);
        if removed && self.last.as_deref() == Some(id) {
            self.last = None;
        }
        removed
    }

    /// Whether challenge `id` has been passed.
    pub fn is_completed(&self, id: &str) -> bool {
        self.completed.contains(id)
    }

    /// Record that challenge `id` passed its check. Returns whether
    /// anything changed.
    pub fn mark_completed(&mut self, id: &str) -> bool {
        let unskipped = self.skipped.remove(id);
        self.completed.insert(id.to_string()) || unskipped
    }

    /// Whether challenge `id` was skipped (and not completed since).
    pub fn is_skipped(&self, id: &str) -> bool {
        self.skipped.contains(id)
    }

    /// Record that the player skipped challenge `id`; nothing for one
    /// already completed. Returns whether anything changed.
    pub fn mark_skipped(&mut self, id: &str) -> bool {
        !self.completed.contains(id) && self.skipped.insert(id.to_string())
    }

    /// Where the first lesson stands.
    pub fn lesson(&self) -> LessonState {
        self.lesson
    }

    /// Returns whether anything changed.
    pub fn set_lesson(&mut self, lesson: LessonState) -> bool {
        let changed = self.lesson != lesson;
        self.lesson = lesson;
        changed
    }

    /// Tick or untick challenge `id` (the box on a challenge card).
    pub fn set_completed(&mut self, id: &str, completed: bool) -> bool {
        if completed {
            self.mark_completed(id)
        } else {
            self.completed.remove(id)
        }
    }

    /// How many of `ids` are completed.
    pub fn completed_of<'a>(&self, ids: impl IntoIterator<Item = &'a str>) -> usize {
        ids.into_iter().filter(|id| self.is_completed(id)).count()
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// The road's state
// ─────────────────────────────────────────────────────────────────────────────

/// How a stop is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopState {
    /// A demo of the level has been opened (marigold).
    Visited,
    /// The level of the demo opened last ("You are here", sky).
    Current,
    /// Nothing opened yet (white).
    Unopened,
}

/// The road as the progress record sees it. Indices are stop indices (the
/// order of the levels).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoadStatus {
    pub stops: Vec<StopState>,
    /// "You are here".
    pub current: Option<usize>,
    /// The next stop to visit: the first stop after the current one that
    /// still has a demo to open, else the first such stop from the start;
    /// `None` once every demo has been opened.
    pub next: Option<usize>,
    /// The road is marigold up to here: the current stop or the furthest
    /// visited one, whichever is further.
    pub travelled_to: Option<usize>,
    /// Curriculum demos opened, of `total`.
    pub opened: usize,
    pub total: usize,
}

impl RoadStatus {
    /// Stand "You are here" on `stop` instead (the stop of the next
    /// challenge): the stop that had it is a visited one (it had it for a
    /// demo opened there), and the road is travelled at least that far.
    pub fn put_current(&mut self, stop: usize) {
        if stop >= self.stops.len() || self.current == Some(stop) {
            return;
        }
        if let Some(old) = self.current {
            self.stops[old] = StopState::Visited;
        }
        self.stops[stop] = StopState::Current;
        self.current = Some(stop);
        self.travelled_to = self.travelled_to.max(Some(stop));
    }
}

/// The road's state for the `levels` (in order) and the curriculum
/// `demos` as `(level, id)`.
///
/// The current stop is the level of the demo opened last; when that was a
/// gallery item (or something no longer listed), the furthest visited
/// stop.
pub fn road_status(levels: &[u32], demos: &[(u32, &str)], progress: &DemoProgress) -> RoadStatus {
    let stop_of = |level: u32| levels.iter().position(|&l| l == level);
    let mut visited = vec![false; levels.len()];
    let mut unopened = vec![false; levels.len()];
    let mut opened = 0;
    for &(level, id) in demos {
        let Some(stop) = stop_of(level) else { continue };
        if progress.is_opened(id) {
            visited[stop] = true;
            opened += 1;
        } else {
            unopened[stop] = true;
        }
    }
    let furthest = visited.iter().rposition(|&v| v);
    let current = progress
        .last()
        .and_then(|last| demos.iter().find(|(_, id)| *id == last))
        .and_then(|&(level, _)| stop_of(level))
        .or(furthest);
    let start = current.map_or(0, |c| c + 1);
    let next = (start..levels.len())
        .find(|&i| unopened[i])
        .or_else(|| (0..levels.len()).find(|&i| unopened[i]));
    let stops = (0..levels.len())
        .map(|i| {
            if Some(i) == current {
                StopState::Current
            } else if visited[i] {
                StopState::Visited
            } else {
                StopState::Unopened
            }
        })
        .collect();
    RoadStatus {
        stops,
        current,
        next,
        travelled_to: current.max(furthest),
        opened,
        total: demos.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> std::path::PathBuf {
        std::env::temp_dir().join(format!("gatequest-progress-{}", uuid::Uuid::new_v4()))
    }

    #[test]
    fn progress_round_trips_through_its_file() {
        let dir = temp_dir();
        let mut progress = DemoProgress::load_in(&dir);
        assert!(progress.is_empty(), "no file yet");
        assert_eq!(progress.file(), Some(dir.join(PROGRESS_FILE).as_path()));
        assert!(progress.mark_opened("gates"));
        assert!(progress.mark_opened("counter"));
        assert!(!progress.mark_opened("counter"), "nothing new");
        assert!(progress.mark_opened("gates"), "last moves");
        progress.save().unwrap();
        assert!(!dir.join(format!("{PROGRESS_FILE}.tmp")).exists());

        let again = DemoProgress::load_in(&dir);
        assert_eq!(again, progress);
        assert!(again.is_opened("counter") && again.is_opened("gates"));
        assert_eq!(again.last(), Some("gates"));

        // The text is the documented format, ids sorted.
        let value: serde_json::Value = serde_json::from_str(&progress.to_json()).unwrap();
        assert_eq!(value["format"], PROGRESS_FORMAT);
        assert_eq!(value["version"], PROGRESS_VERSION);
        assert_eq!(value["opened"], serde_json::json!(["counter", "gates"]));

        // Unticking forgets it (and `last` when it was last).
        let mut again = again;
        assert!(again.set_opened("gates", false));
        assert_eq!(again.last(), None);
        assert!(!again.is_opened("gates"));

        // The file does not show up as a workspace.
        assert!(
            crate::editor::workspace::list_workspaces_in(&dir)
                .unwrap()
                .is_empty()
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn completed_challenges_round_trip_and_version_1_still_loads() {
        let dir = temp_dir();
        let mut progress = DemoProgress::load_in(&dir);
        assert!(progress.mark_completed("half_adder"));
        assert!(!progress.mark_completed("half_adder"), "nothing new");
        assert!(progress.mark_completed("and_from_nand"));
        progress.mark_opened("gates");
        progress.save().unwrap();
        let again = DemoProgress::load_in(&dir);
        assert_eq!(again, progress);
        assert!(again.is_completed("half_adder") && !again.is_completed("mux2"));
        assert_eq!(
            again.completed_of(["half_adder", "mux2", "and_from_nand"]),
            2
        );
        let value: serde_json::Value = serde_json::from_str(&again.to_json()).unwrap();
        assert_eq!(value["version"], PROGRESS_VERSION);
        assert_eq!(
            value["completed"],
            serde_json::json!(["and_from_nand", "half_adder"])
        );
        let mut again = again;
        assert!(again.set_completed("half_adder", false));
        assert!(!again.is_completed("half_adder"));
        std::fs::remove_dir_all(&dir).unwrap();

        // A version 1 file (before challenges) loads with none completed.
        let old = DemoProgress::from_json(
            r#"{"format": "gatequest-progress", "version": 1, "opened": ["gates"], "last": "gates"}"#,
        )
        .unwrap();
        assert!(old.is_opened("gates") && !old.is_completed("gates"));
        assert_eq!(old.last(), Some("gates"));
    }

    #[test]
    fn skips_and_the_lesson_round_trip_in_version_3() {
        let dir = temp_dir();
        let mut progress = DemoProgress::load_in(&dir);
        assert_eq!(progress.lesson(), LessonState::New, "a new player");
        assert!(progress.mark_skipped("and_from_nand"));
        assert!(!progress.mark_skipped("and_from_nand"), "nothing new");
        assert!(progress.mark_skipped("mux2"));
        assert!(progress.set_lesson(LessonState::Done));
        assert!(!progress.set_lesson(LessonState::Done));
        progress.save().unwrap();
        let again = DemoProgress::load_in(&dir);
        assert_eq!(again, progress);
        assert!(again.is_skipped("mux2") && !again.is_completed("mux2"));
        assert_eq!(again.lesson(), LessonState::Done);
        let value: serde_json::Value = serde_json::from_str(&again.to_json()).unwrap();
        assert_eq!(value["version"], 3);
        assert_eq!(
            value["skipped"],
            serde_json::json!(["and_from_nand", "mux2"])
        );
        assert_eq!(value["lesson"], "done");
        std::fs::remove_dir_all(&dir).unwrap();

        // Completing a skipped challenge takes it off the skipped list,
        // and a completed one cannot be skipped.
        let mut again = again;
        assert!(again.mark_completed("mux2"));
        assert!(!again.is_skipped("mux2") && again.is_completed("mux2"));
        assert!(!again.mark_skipped("mux2"));
        assert!(!again.mark_completed("mux2"), "nothing new");

        // Under a key (the web build) too.
        let key = format!("gq-progress-v3-test-{}", uuid::Uuid::new_v4());
        let mut keyed = DemoProgress::load_key(&key);
        keyed.mark_skipped("d_latch");
        keyed.set_lesson(LessonState::Skipped);
        keyed.save().unwrap();
        let back = DemoProgress::load_key(&key);
        assert_eq!(back, keyed);
        assert_eq!(back.lesson(), LessonState::Skipped);

        // A file that lists an id as both keeps it completed only.
        let both = DemoProgress::from_json(
            r#"{"format": "gatequest-progress", "version": 3, "completed": ["x"],
                "skipped": ["x", "y"], "lesson": "new"}"#,
        )
        .unwrap();
        assert!(both.is_completed("x") && !both.is_skipped("x") && both.is_skipped("y"));
        assert_eq!(both.lesson(), LessonState::New);
    }

    #[test]
    fn older_files_load_with_the_lesson_by_their_progress() {
        let load = |text: &str| DemoProgress::from_json(text).unwrap();
        // Nothing done yet: still a new player.
        let fresh = load(r#"{"format": "gatequest-progress", "version": 2}"#);
        assert_eq!(fresh.lesson(), LessonState::New);
        // A demo opened or a challenge done: a returning player.
        let opened = load(r#"{"format": "gatequest-progress", "version": 1, "opened": ["gates"]}"#);
        assert_eq!(opened.lesson(), LessonState::Skipped);
        let done =
            load(r#"{"format": "gatequest-progress", "version": 2, "completed": ["half_adder"]}"#);
        assert_eq!(done.lesson(), LessonState::Skipped);
        assert!(!done.is_skipped("half_adder"));
        // Saved again, they are version 3 with the lesson written out.
        let value: serde_json::Value = serde_json::from_str(&done.to_json()).unwrap();
        assert_eq!(value["version"], 3);
        assert_eq!(value["lesson"], "skipped");
        assert_eq!(value["skipped"], serde_json::json!([]));
        // An unknown lesson state is refused, like any bad file.
        assert!(
            DemoProgress::from_json(
                r#"{"format": "gatequest-progress", "version": 3, "lesson": "maybe"}"#
            )
            .is_err()
        );
    }

    #[test]
    fn bad_progress_files_start_empty() {
        assert!(DemoProgress::from_json("{}").is_err());
        assert!(
            DemoProgress::from_json(r#"{"format": "gatequest-progress", "version": 9}"#).is_err()
        );
        let p =
            DemoProgress::from_json(r#"{"format": "gatequest-progress", "version": 1}"#).unwrap();
        assert!(p.is_empty() && p.last().is_none());

        let dir = temp_dir();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(PROGRESS_FILE), "not json").unwrap();
        let mut p = DemoProgress::load_in(&dir);
        assert!(p.is_empty());
        assert!(p.file().is_some(), "still saved there on change");
        // The unreadable file is kept before the record starts over, and
        // survives the next saves.
        let corrupt = dir.join(format!("{PROGRESS_FILE}.corrupt"));
        assert_eq!(std::fs::read_to_string(&corrupt).unwrap(), "not json");
        p.mark_opened("gates");
        p.save().unwrap();
        p.mark_opened("counter");
        p.save().unwrap();
        assert_eq!(std::fs::read_to_string(&corrupt).unwrap(), "not json");
        // The save before the last one is the backup.
        let bak = std::fs::read_to_string(dir.join(format!("{PROGRESS_FILE}.bak"))).unwrap();
        assert_eq!(DemoProgress::from_json(&bak).unwrap().last(), Some("gates"));
        std::fs::remove_dir_all(&dir).unwrap();

        assert_eq!(DemoProgress::in_memory().file(), None);
        assert!(DemoProgress::in_memory().save().is_ok());
    }

    #[test]
    fn progress_round_trips_under_a_key_and_keeps_a_bad_value() {
        // The web build's localStorage; natively a map in the process.
        let key = format!("gq-progress-test-{}", uuid::Uuid::new_v4());
        let mut p = DemoProgress::load_key(&key);
        assert!(p.is_empty());
        assert_eq!(p.place(), Some(&Place::Key(key.clone())));
        p.mark_opened("gates");
        p.mark_completed("half_adder");
        p.save().unwrap();
        let again = DemoProgress::load_key(&key);
        assert_eq!(again, p);
        assert!(again.is_completed("half_adder"));

        kv::set(&key, "not json").unwrap();
        let mut fresh = DemoProgress::load_key(&key);
        assert!(fresh.is_empty());
        assert_eq!(
            kv::get(&format!("{key}.corrupt")).unwrap().as_deref(),
            Some("not json")
        );
        fresh.mark_opened("counter");
        fresh.save().unwrap();
        assert_eq!(DemoProgress::load_key(&key).last(), Some("counter"));
    }

    const LEVELS: [u32; 4] = [1, 2, 3, 4];
    const DEMOS: [(u32, &str); 6] = [
        (1, "a1"),
        (1, "a2"),
        (2, "b"),
        (3, "c1"),
        (3, "c2"),
        (4, "d"),
    ];

    fn status(opened: &[&str]) -> RoadStatus {
        road_status(
            &LEVELS,
            &DEMOS,
            &DemoProgress::with_opened(opened.iter().copied()),
        )
    }

    #[test]
    fn next_stop_starts_at_the_first_level() {
        let s = status(&[]);
        assert_eq!(s.current, None);
        assert_eq!(s.next, Some(0));
        assert_eq!(s.travelled_to, None);
        assert_eq!((s.opened, s.total), (0, 6));
        assert!(s.stops.iter().all(|&st| st == StopState::Unopened));
    }

    #[test]
    fn next_stop_is_the_first_unfinished_stop_after_the_current_one() {
        // Level 3 is current; level 4 is next even though level 3 has a
        // demo left (as in the mockup: here, then onwards).
        let s = status(&["a1", "a2", "b", "c1"]);
        assert_eq!(s.current, Some(2));
        assert_eq!(s.next, Some(3));
        assert_eq!(s.travelled_to, Some(2));
        assert_eq!(
            s.stops,
            [
                StopState::Visited,
                StopState::Visited,
                StopState::Current,
                StopState::Unopened
            ]
        );
        assert_eq!(s.opened, 4);

        // At the end of the road with gaps behind: back to the first gap.
        let s = status(&["a1", "d"]);
        assert_eq!(s.current, Some(3));
        assert_eq!(s.next, Some(0), "a2 is left at stop 1");
        assert_eq!(s.travelled_to, Some(3));

        // Going back down the road: the road stays travelled to the
        // furthest stop, "You are here" moves back.
        let s = status(&["c1", "b"]);
        assert_eq!(s.current, Some(1));
        assert_eq!(s.next, Some(2), "c2 is left at stop 3");
        assert_eq!(s.travelled_to, Some(2));

        // Everything opened: no next stop.
        let s = status(&["a1", "a2", "b", "c1", "c2", "d"]);
        assert_eq!(s.next, None);
        assert_eq!((s.opened, s.total), (6, 6));
    }

    #[test]
    fn the_pin_can_stand_on_another_stop() {
        let mut s = status(&["a1", "b"]);
        assert_eq!(s.current, Some(1));
        s.put_current(0);
        assert_eq!(s.current, Some(0));
        assert_eq!(
            s.stops,
            [
                StopState::Current,
                StopState::Visited,
                StopState::Unopened,
                StopState::Unopened
            ]
        );
        assert_eq!(s.travelled_to, Some(1), "the road stays travelled");
        // Forward, onto an unvisited stop: the road is travelled to it.
        s.put_current(3);
        assert_eq!(s.stops[0], StopState::Visited);
        assert_eq!(s.stops[3], StopState::Current);
        assert_eq!(s.travelled_to, Some(3));
        // Nothing opened yet: just the pin.
        let mut s = status(&[]);
        s.put_current(2);
        assert_eq!(s.current, Some(2));
        assert_eq!(s.stops[0], StopState::Unopened);
        // Off the road: nothing changes.
        let before = s.clone();
        s.put_current(9);
        assert_eq!(s, before);
    }

    #[test]
    fn a_gallery_item_last_keeps_you_at_the_furthest_stop() {
        let mut p = DemoProgress::with_opened(["a1", "b"]);
        p.mark_opened("some_gallery_item");
        let s = road_status(&LEVELS, &DEMOS, &p);
        assert_eq!(s.current, Some(1));
        assert_eq!(s.opened, 2, "gallery items are not counted");
    }
}
