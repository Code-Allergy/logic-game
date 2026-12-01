//! Saving the open workspace when the web page is hidden, as the native
//! game saves it on exit ([`crate::sim::systems::save_on_exit_system`]).
//!
//! A page can be closed at any moment, and once it is hidden the frame
//! loop stops: the save cannot wait for a frame. So the frame loop keeps a
//! save of the open workspace ready ([`hide_snapshot_system`]): when it has
//! unsaved changes and has not changed for [`SNAPSHOT_DELAY`] seconds, the
//! save the exit would make ([`exit_save_plan`]) is worked out and
//! serialized ([`WorkspaceStore::prepare_save`]). When the page is hidden
//! (`visibilitychange` to hidden, `pagehide`: [`on_page_hidden`]) that
//! save is written, which is quick: the text goes to the in-memory slots
//! and an IndexedDB write starts. Back in the frame loop
//! ([`hide_saved_system`]) the workspace counts as saved if it has not
//! changed since.
//!
//! Before the page is left (`beforeunload`, [`on_before_unload`]) the
//! ready save is written too; when there are changes it does not hold
//! (an edit in the last moment, storage that cannot be used) or earlier
//! writes are still running, the browser is asked to confirm leaving.

use std::sync::Mutex;

use bevy::prelude::*;
use uuid::Uuid;

use super::EditorState;
use super::workspace::{OnConflict, PreparedSave, Saved, WorkspaceStore, exit_save_plan};
use crate::sim::{ActiveCircuit, CircuitReader, WorkspaceRevision};

/// Seconds without a change before the open workspace's save is made
/// ready (serializing a large workspace on every edit would cost frames).
pub const SNAPSHOT_DELAY: f64 = 0.4;

/// The open workspace as the last frame saw it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Live {
    root: Uuid,
    name: String,
    revision: u64,
    /// Editable, with unsaved changes.
    dirty: bool,
}

/// A save made ready for revision `revision` of workspace `root`.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub root: Uuid,
    pub name: String,
    pub revision: u64,
    pub prepared: PreparedSave,
}

/// A save written when the page was hidden.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HideSaved {
    pub root: Uuid,
    pub revision: u64,
    pub saved: Saved,
}

/// The page-hide save's state, shared by the frame loop and the page's
/// event handlers (see the module docs).
#[derive(Debug, Default)]
pub struct HideSaver {
    live: Option<Live>,
    snapshot: Option<Snapshot>,
    /// The workspace and revision last written on hide.
    written: Option<(Uuid, u64)>,
    done: Vec<HideSaved>,
}

impl HideSaver {
    /// Note the open workspace (every frame). Returns whether a save
    /// should be made ready for it: it has unsaved changes that neither
    /// the ready save nor a save on hide holds.
    pub fn observe(&mut self, root: Uuid, name: &str, revision: u64, dirty: bool) -> bool {
        let live = Live {
            root,
            name: name.to_string(),
            revision,
            dirty,
        };
        if self.live.as_ref() != Some(&live) {
            self.live = Some(live);
        }
        if !dirty {
            self.snapshot = None;
            return false;
        }
        !self.holds_live()
    }

    /// Whether the ready save, or the last save on hide, holds the open
    /// workspace as it is.
    fn holds_live(&self) -> bool {
        let Some(live) = &self.live else {
            return true;
        };
        self.written == Some((live.root, live.revision))
            || self.snapshot.as_ref().is_some_and(|s| {
                (s.root, s.revision, s.name.as_str()) == (live.root, live.revision, &live.name)
            })
    }

    /// The save made ready for the open workspace (`None`: nothing to
    /// save, e.g. an empty workspace that was never saved).
    pub fn set_snapshot(&mut self, snapshot: Option<Snapshot>) {
        self.snapshot = snapshot;
    }

    /// The page is being hidden: write the ready save, if it is that of
    /// the open workspace as it is.
    pub fn write_on_hide(&mut self, store: &WorkspaceStore) {
        let Some(live) = self.live.clone().filter(|l| l.dirty) else {
            return;
        };
        if self.written == Some((live.root, live.revision)) {
            return;
        }
        let Some(snapshot) = self
            .snapshot
            .take_if(|s| (s.root, s.revision) == (live.root, live.revision))
        else {
            return;
        };
        match store.commit_save(snapshot.prepared) {
            Ok(saved) => {
                info!("Saved workspace \"{}\" as the page was hidden", saved.name);
                self.written = Some((live.root, live.revision));
                self.done.push(HideSaved {
                    root: live.root,
                    revision: live.revision,
                    saved,
                });
            }
            Err(err) => error!("{err}"),
        }
    }

    /// Whether leaving now could lose work: unsaved changes no save holds,
    /// or `pending` earlier writes not finished.
    pub fn leaving_loses_work(&self, pending: usize) -> bool {
        let unsaved = self
            .live
            .as_ref()
            .is_some_and(|live| live.dirty && self.written != Some((live.root, live.revision)));
        unsaved || pending > 0
    }

    /// The saves made on hide since the last call.
    pub fn take_done(&mut self) -> Vec<HideSaved> {
        std::mem::take(&mut self.done)
    }
}

static PAGE: Mutex<Option<HideSaver>> = Mutex::new(None);

fn with_page<R>(f: impl FnOnce(&mut HideSaver) -> R) -> R {
    let mut page = PAGE.lock().unwrap_or_else(|e| e.into_inner());
    f(page.get_or_insert_with(HideSaver::default))
}

/// The page is being hidden (or closed): save the open workspace if a
/// save is ready for it (see the module docs).
pub fn on_page_hidden() {
    let store = WorkspaceStore::player();
    with_page(|page| page.write_on_hide(&store));
}

/// The page is about to be left: save as when hidden, and return whether
/// the browser should ask first (work could be lost).
pub fn on_before_unload() -> bool {
    let store = WorkspaceStore::player();
    let pending = store.slots().map_or(0, |s| s.lock().pending());
    with_page(|page| {
        page.write_on_hide(&store);
        page.leaving_loses_work(pending)
    })
}

/// Keep a save of the open workspace ready for when the page is hidden
/// (web build).
pub fn hide_snapshot_system(
    reader: CircuitReader,
    revision: Res<WorkspaceRevision>,
    time: Res<Time<Real>>,
    mut first_seen: Local<Option<((Uuid, u64), f64)>>,
    mut tried: Local<Option<(Uuid, u64, String)>>,
) {
    let active = &reader.active;
    let dirty = !active.read_only && revision.is_dirty();
    let needed = with_page(|page| page.observe(active.uuid, &active.name, revision.current, dirty));
    if !needed {
        *first_seen = None;
        return;
    }
    let key = (active.uuid, revision.current);
    let now = time.elapsed_secs_f64();
    match *first_seen {
        Some((seen, since)) if seen == key => {
            if now - since < SNAPSHOT_DELAY {
                return;
            }
        }
        _ => {
            *first_seen = Some((key, now));
            return;
        }
    }
    let attempt = (active.uuid, revision.current, active.name.clone());
    if tried.as_ref() == Some(&attempt) {
        return;
    }
    let store = WorkspaceStore::player();
    // Storage still opening: try again on a later frame.
    if store.availability().is_ok() {
        *tried = Some(attempt);
    }
    let workspace = reader.workspace();
    let empty = workspace.root.nodes.is_empty();
    let snapshot = exit_save_plan(
        &store,
        &active.name,
        active.uuid,
        active.read_only,
        dirty,
        empty,
    )
    .and_then(|plan| {
        store
            .prepare_save(&plan.name, &plan.name, workspace, OnConflict::Rename)
            .map_err(|e| warn!("Cannot make the page-hide save ready: {e}"))
            .ok()
    })
    .map(|prepared| Snapshot {
        root: active.uuid,
        name: active.name.clone(),
        revision: revision.current,
        prepared,
    });
    with_page(|page| page.set_snapshot(snapshot));
}

/// Take in the saves made while the page was hidden: the workspace is
/// saved if it has not changed since, under the name it was saved as.
pub fn hide_saved_system(
    mut revision: ResMut<WorkspaceRevision>,
    mut active: ResMut<ActiveCircuit>,
    editor: Option<ResMut<EditorState>>,
) {
    let done = with_page(HideSaver::take_done);
    if done.is_empty() {
        return;
    }
    let mut editor = editor;
    for saved in done {
        if saved.root != active.uuid || saved.revision != revision.current {
            continue;
        }
        revision.mark_saved();
        if saved.saved.name != active.name {
            let previous = active.name.clone();
            // As a Save would: no change detection, the camera stays.
            active.bypass_change_detection().name = saved.saved.name.clone();
            if let Some(editor) = editor.as_deref_mut() {
                editor.current_workspace = Some(saved.saved.name.clone());
                editor.workspace_file_name = saved.saved.name.clone();
                editor.status = Some(format!(
                    "Saved as \"{}\" when the page was hidden (a different workspace is saved \
                     as \"{previous}\").",
                    saved.saved.name
                ));
            }
        }
        if let Some(editor) = editor.as_deref_mut() {
            editor.saved_workspaces = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{CircuitDocument, DocNode, GateKind, WorkspaceDocument};
    use crate::storage::slots::{SharedSlots, Slots};
    use bevy::math::Vec2;

    fn workspace(name: &str) -> WorkspaceDocument {
        let mut root = CircuitDocument::new(name);
        root.add(DocNode::labeled(GateKind::Input { w: 1 }, Vec2::ZERO, "A"));
        WorkspaceDocument::new(root)
    }

    fn ready(store: &WorkspaceStore, ws: &WorkspaceDocument, revision: u64) -> Snapshot {
        Snapshot {
            root: ws.root.id,
            name: ws.root.name.clone(),
            revision,
            prepared: store
                .prepare_save(&ws.root.name, &ws.root.name, ws.clone(), OnConflict::Rename)
                .unwrap(),
        }
    }

    #[test]
    fn hiding_the_page_saves_the_ready_save_once() {
        let store = WorkspaceStore::in_browser(SharedSlots::new(Slots::in_memory()), &[]);
        let ws = workspace("mine");
        let mut page = HideSaver::default();
        assert!(
            !page.observe(ws.root.id, "mine", 1, false),
            "nothing to save"
        );
        assert!(!page.leaving_loses_work(0));
        assert!(page.observe(ws.root.id, "mine", 2, true), "an edit");
        assert!(page.leaving_loses_work(0), "no save is ready");
        page.set_snapshot(Some(ready(&store, &ws, 2)));
        assert!(
            !page.observe(ws.root.id, "mine", 2, true),
            "the ready save holds it"
        );

        page.write_on_hide(&store);
        assert_eq!(store.read("mine").unwrap().root.id, ws.root.id);
        assert!(!page.leaving_loses_work(0));
        assert!(page.leaving_loses_work(1), "a write still running");
        let done = page.take_done();
        assert_eq!(done.len(), 1);
        assert_eq!((done[0].revision, done[0].saved.name.as_str()), (2, "mine"));
        // `pagehide` after `visibilitychange`: no second save.
        page.write_on_hide(&store);
        assert!(page.take_done().is_empty());
    }

    #[test]
    fn a_stale_ready_save_is_not_written_and_leaving_asks() {
        let store = WorkspaceStore::in_browser(SharedSlots::new(Slots::in_memory()), &[]);
        let ws = workspace("mine");
        let mut page = HideSaver::default();
        page.observe(ws.root.id, "mine", 2, true);
        page.set_snapshot(Some(ready(&store, &ws, 2)));
        // An edit just before the page is hidden.
        assert!(page.observe(ws.root.id, "mine", 3, true));
        page.write_on_hide(&store);
        assert!(!store.contains("mine"), "revision 2 is not what is open");
        assert!(page.leaving_loses_work(0));
    }

    #[test]
    fn without_storage_nothing_is_saved_and_leaving_asks() {
        let mut slots = Slots::new(Box::new(crate::storage::slots::NoPersist));
        slots.unavailable("blocked");
        let store = WorkspaceStore::in_browser(SharedSlots::new(slots), &[]);
        let ws = workspace("mine");
        assert_eq!(
            exit_save_plan(&store, "mine", ws.root.id, false, true, false),
            None
        );
        let mut page = HideSaver::default();
        page.observe(ws.root.id, "mine", 2, true);
        page.write_on_hide(&store);
        assert!(page.leaving_loses_work(0));
    }
}
