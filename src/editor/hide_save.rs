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
//! and an IndexedDB write starts.
//!
//! # What counts as kept
//!
//! Whether the browser's storage holds a text is a property of its slot
//! ([`crate::storage::slots::SlotState`]): durable only once the browser
//! has reported the last write of it complete. [`HideSaver`] numbers the
//! states of the open workspace with a *generation* that only goes up: it
//! moves on every change the frame loop sees (an edit, an undo, saved or
//! unsaved, a rename, a delete of its saved copy) and whenever the open
//! workspace is replaced (opened again, a new one, an import), even if its
//! revision numbers repeat. A save on hide tags its slot with the
//! generation it holds. The open work is safe exactly when it has no
//! unsaved changes, or a durable slot carries its generation; leaving the
//! page loses work when it is not safe or any slot is not durable (a write
//! running, or one that failed and is kept for this session only). Nothing
//! else is remembered about writes, so nothing can go stale: a failed
//! write leaves no durable slot with that generation, so a new save is made
//! ready and the next hide writes it.
//!
//! Back in the frame loop ([`hide_saved_system`]) the open workspace is
//! marked saved once a durable slot carries its generation (under the
//! name it was saved as).
//!
//! Before the page is left (`beforeunload`, [`on_before_unload`]) the
//! ready save is written too, and the browser asks to confirm leaving
//! while any work is not stored: staying lets the write finish.

use std::sync::Mutex;

use bevy::prelude::*;
use uuid::Uuid;

use super::EditorState;
use super::workspace::{OnConflict, PreparedSave, WorkspaceStore, exit_save_plan};
use crate::sim::{ActiveCircuit, CircuitReader, WorkspaceRevision};
use crate::storage::slots::SlotState;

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

/// A save made ready for generation `generation`.
#[derive(Debug, Clone)]
struct Snapshot {
    generation: u64,
    prepared: PreparedSave,
}

/// The page-hide save's state, shared by the frame loop and the page's
/// event handlers (see the module docs).
#[derive(Debug, Default)]
pub struct HideSaver {
    /// Moves on every change of the open workspace; never goes back.
    generation: u64,
    live: Option<Live>,
    /// When `generation` last moved, in seconds.
    changed_at: f64,
    snapshot: Option<Snapshot>,
    /// A save was made ready for this generation and found nothing to
    /// save (an empty workspace never saved, storage that cannot be used):
    /// not tried again until the generation moves.
    nothing_for: Option<u64>,
}

impl HideSaver {
    /// The generation of the open workspace as last observed.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    fn dirty(&self) -> bool {
        self.live.as_ref().is_some_and(|l| l.dirty)
    }

    /// The state of the slot holding the open workspace's generation.
    fn slot_of_generation(&self, store: &WorkspaceStore) -> Option<(String, SlotState)> {
        let slots = store.slots()?.lock();
        slots
            .tagged(self.generation)
            .map(|(key, state)| (key.clone(), state))
    }

    /// Whether the open work is safe: no unsaved changes, or a durable
    /// slot holds its generation.
    pub fn open_work_safe(&self, store: &WorkspaceStore) -> bool {
        !self.dirty()
            || self
                .slot_of_generation(store)
                .is_some_and(|(_, state)| state == SlotState::Durable)
    }

    /// Note the open workspace (every frame, at `now` seconds; `replaced`:
    /// another workspace, or the same one opened again, since the last
    /// frame). Returns whether a save should be made ready for it now: it
    /// has unsaved changes that no ready, running or stored save holds,
    /// and has not changed for [`SNAPSHOT_DELAY`].
    #[allow(clippy::too_many_arguments)]
    pub fn observe(
        &mut self,
        store: &WorkspaceStore,
        root: Uuid,
        name: &str,
        revision: u64,
        dirty: bool,
        replaced: bool,
        now: f64,
    ) -> bool {
        let live = Live {
            root,
            name: name.to_string(),
            revision,
            dirty,
        };
        if replaced || self.live.as_ref() != Some(&live) {
            self.generation += 1;
            self.live = Some(live);
            self.changed_at = now;
            self.snapshot = None;
            self.nothing_for = None;
        }
        if !dirty {
            return false;
        }
        let generation = self.generation;
        let held = self
            .snapshot
            .as_ref()
            .is_some_and(|s| s.generation == generation)
            || self.nothing_for == Some(generation)
            || self
                .slot_of_generation(store)
                .is_some_and(|(_, state)| matches!(state, SlotState::Durable | SlotState::Pending));
        !held && now - self.changed_at >= SNAPSHOT_DELAY
    }

    /// The save made ready for `generation` (`None`: nothing to save).
    /// Ignored if the workspace changed since.
    pub fn set_snapshot(&mut self, generation: u64, prepared: Option<PreparedSave>) {
        if generation != self.generation {
            return;
        }
        match prepared {
            Some(prepared) => {
                self.snapshot = Some(Snapshot {
                    generation,
                    prepared,
                });
            }
            None => self.nothing_for = Some(generation),
        }
    }

    /// The page is being hidden: write the ready save, if it is that of
    /// the open workspace as it is and no running or stored write holds
    /// it already.
    pub fn write_on_hide(&mut self, store: &WorkspaceStore) {
        let generation = self.generation;
        if !self.dirty()
            || self
                .slot_of_generation(store)
                .is_some_and(|(_, state)| matches!(state, SlotState::Durable | SlotState::Pending))
        {
            return;
        }
        let Some(snapshot) = self.snapshot.take_if(|s| s.generation == generation) else {
            return;
        };
        match store.commit_save_tagged(snapshot.prepared, Some(generation)) {
            Ok(saved) => info!("Saving workspace \"{}\" as the page is hidden", saved.name),
            Err(err) => error!("{err}"),
        }
    }

    /// Whether leaving now could lose work: the open work is not safe, or
    /// any slot is not durable (a write or delete running, or a write
    /// that failed).
    pub fn leaving_loses_work(&self, store: &WorkspaceStore) -> bool {
        let all_durable = store.slots().is_none_or(|s| s.lock().all_durable());
        !self.open_work_safe(store) || !all_durable
    }

    /// The name the open workspace has been stored under by a save on
    /// hide, once that is durable and the workspace has not changed since.
    pub fn stored_as(&self, store: &WorkspaceStore) -> Option<String> {
        if !self.dirty() {
            return None;
        }
        let (key, state) = self.slot_of_generation(store)?;
        (state == SlotState::Durable).then_some(())?;
        store
            .slots()?
            .lock()
            .get(&key)
            .map(|slot| slot.name.clone())
    }
}

static PAGE: Mutex<Option<HideSaver>> = Mutex::new(None);

pub(crate) fn with_page<R>(f: impl FnOnce(&mut HideSaver) -> R) -> R {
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
    with_page(|page| before_unload(page, &store))
}

/// [`on_before_unload`] on `page` and `store`. A save started here counts
/// as not kept until the browser has stored it: leaving could cut it off,
/// so the browser asks (staying lets it finish).
fn before_unload(page: &mut HideSaver, store: &WorkspaceStore) -> bool {
    page.write_on_hide(store);
    page.leaving_loses_work(store)
}

/// Keep a save of the open workspace ready for when the page is hidden
/// (web build).
pub fn hide_snapshot_system(
    reader: CircuitReader,
    revision: Res<WorkspaceRevision>,
    time: Res<Time<Real>>,
) {
    let active = &reader.active;
    let dirty = !active.read_only && revision.is_dirty();
    let store = WorkspaceStore::player();
    // Opening a workspace changes the resource (a save's rename does not).
    let replaced = active.is_changed();
    let now = time.elapsed_secs_f64();
    let (due, generation) = with_page(|page| {
        let due = page.observe(
            &store,
            active.uuid,
            &active.name,
            revision.current,
            dirty,
            replaced,
            now,
        );
        (due, page.generation())
    });
    // Storage still opening: try again on a later frame.
    if !due || store.availability().is_err() {
        return;
    }
    let workspace = reader.workspace();
    let empty = workspace.root.nodes.is_empty();
    let prepared = exit_save_plan(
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
    });
    with_page(|page| page.set_snapshot(generation, prepared));
}

/// The name the open workspace, as it is now (`live`: root, name,
/// revision, dirty; `replaced` since the last look), has been stored under
/// by a save on hide: `None` unless a durable slot carries its current
/// generation. The generation is brought up to date first, so a change
/// in the same frame as the write's completion is never taken as saved.
fn stored_now(
    page: &mut HideSaver,
    store: &WorkspaceStore,
    live: (Uuid, String, u64, bool),
    replaced: bool,
    now: f64,
) -> Option<String> {
    let (root, name, revision, dirty) = live;
    page.observe(store, root, &name, revision, dirty, replaced, now);
    page.stored_as(store)
}

/// Take in a save on hide once the browser has stored it: the open
/// workspace is saved, under the name it was saved as. (It reads the
/// slots each frame: there is no queue of completions to go stale.)
pub fn hide_saved_system(
    mut revision: ResMut<WorkspaceRevision>,
    mut active: ResMut<ActiveCircuit>,
    editor: Option<ResMut<EditorState>>,
    time: Res<Time<Real>>,
) {
    let store = WorkspaceStore::player();
    // The open workspace as it is now: an edit or a load earlier in this
    // frame moves the generation here, before the save is applied.
    let dirty = !active.read_only && revision.is_dirty();
    let live = (active.uuid, active.name.clone(), revision.current, dirty);
    let replaced = active.is_changed();
    let now = time.elapsed_secs_f64();
    let Some(name) = with_page(|page| stored_now(page, &store, live, replaced, now)) else {
        return;
    };
    revision.mark_saved();
    let mut editor = editor;
    if name != active.name {
        let previous = active.name.clone();
        // As a Save would: no change detection, the camera stays.
        active.bypass_change_detection().name = name.clone();
        if let Some(editor) = editor.as_deref_mut() {
            editor.current_workspace = Some(name.clone());
            editor.workspace_file_name = name.clone();
            editor.status = Some(format!(
                "Saved as \"{name}\" when the page was hidden (a different workspace is \
                 saved as \"{previous}\")."
            ));
        }
    }
    if let Some(editor) = editor.as_deref_mut() {
        editor.saved_workspaces = None;
    }
}

#[cfg(test)]
mod tests {
    //! The page-hide state machine against browser storage whose writes
    //! finish when the test says, one test per case (see the module docs).

    use super::*;
    use crate::editor::workspace::{Deleted, name_key};
    use crate::sim::{CircuitDocument, DocNode, GateKind, WorkspaceDocument};
    use crate::storage::slots::tests::ManualPersist;
    use crate::storage::slots::{NoPersist, SharedSlots, Slots};
    use bevy::math::Vec2;

    fn workspace(name: &str) -> WorkspaceDocument {
        let mut root = CircuitDocument::new(name);
        root.add(DocNode::labeled(GateKind::Input { w: 1 }, Vec2::ZERO, "A"));
        WorkspaceDocument::new(root)
    }

    /// A browser store whose writes stay pending until the test finishes
    /// them.
    fn manual_store() -> (WorkspaceStore, SharedSlots, ManualPersist) {
        let persist = ManualPersist::default();
        let mut slots = Slots::new(Box::new(persist.clone()));
        slots.loaded(Vec::new());
        let slots = SharedSlots::new(slots);
        (
            WorkspaceStore::in_browser(slots.clone(), &[]),
            slots,
            persist,
        )
    }

    /// The page and the open workspace `ws`, as the frame loop drives
    /// them.
    struct Page {
        page: HideSaver,
        store: WorkspaceStore,
        ws: WorkspaceDocument,
        now: f64,
    }

    impl Page {
        fn new(store: WorkspaceStore, ws: WorkspaceDocument) -> Self {
            Self {
                page: HideSaver::default(),
                store,
                ws,
                now: 0.0,
            }
        }

        /// One frame with the workspace at `revision`; makes the save ready
        /// when due (as `hide_snapshot_system` does). Returns whether it
        /// was due.
        fn frame(&mut self, revision: u64, dirty: bool, replaced: bool) -> bool {
            let name = self.ws.root.name.clone();
            let due = self.page.observe(
                &self.store,
                self.ws.root.id,
                &name,
                revision,
                dirty,
                replaced,
                self.now,
            );
            if due {
                let prepared =
                    exit_save_plan(&self.store, &name, self.ws.root.id, false, dirty, false)
                        .and_then(|plan| {
                            self.store
                                .prepare_save(
                                    &plan.name,
                                    &plan.name,
                                    self.ws.clone(),
                                    OnConflict::Rename,
                                )
                                .ok()
                        });
                let generation = self.page.generation();
                self.page.set_snapshot(generation, prepared);
            }
            due
        }

        /// Frames at `revision`, dirty, until the save is ready.
        fn settle(&mut self, revision: u64) {
            self.frame(revision, true, false);
            self.now += SNAPSHOT_DELAY + 0.1;
            self.frame(revision, true, false);
        }

        fn hide(&mut self) {
            self.page.write_on_hide(&self.store);
        }

        fn leaving_asks(&self) -> bool {
            self.page.leaving_loses_work(&self.store)
        }
    }

    fn writes(persist: &ManualPersist) -> usize {
        persist.started.lock().unwrap().len()
    }

    fn last_seq(persist: &ManualPersist) -> u64 {
        persist.started.lock().unwrap().last().unwrap().0
    }

    #[test]
    fn leaving_with_nothing_running_asks_only_for_unsaved_changes() {
        let (store, _, _) = manual_store();
        let mut page = Page::new(store, workspace("mine"));
        page.frame(1, false, true);
        assert!(!page.leaving_asks(), "nothing changed");
        page.frame(2, true, false);
        assert!(page.leaving_asks(), "an edit no save holds");
    }

    /// Finding: `beforeunload` counted the running writes before it
    /// started the save, so the new write was not counted.
    #[test]
    fn leaving_asks_until_the_save_made_on_leaving_is_stored() {
        let (store, slots, persist) = manual_store();
        let mut page = Page::new(store.clone(), workspace("mine"));
        page.settle(2);
        assert!(before_unload(&mut page.page, &store), "started, not stored");
        assert!(store.contains("mine"));
        assert_eq!(page.page.stored_as(&store), None, "not saved yet");
        assert!(before_unload(&mut page.page, &store), "still running");
        assert_eq!(writes(&persist), 1, "written once");
        slots.lock().finish(last_seq(&persist), Ok(()));
        assert!(!before_unload(&mut page.page, &store), "stored");
        assert_eq!(page.page.stored_as(&store).as_deref(), Some("mine"));
    }

    /// Finding: a failed write in a later frame left the save on hide
    /// counted as holding the workspace (no new save, no prompt).
    #[test]
    fn a_save_on_hide_that_fails_after_a_frame_is_made_again() {
        let (store, slots, persist) = manual_store();
        let mut page = Page::new(store.clone(), workspace("mine"));
        page.settle(2);
        page.hide();
        assert!(!page.frame(2, true, false), "running: nothing to do");
        assert!(page.leaving_asks());
        slots
            .lock()
            .finish(last_seq(&persist), Err("QuotaExceededError".into()));
        assert!(page.leaving_asks());
        assert!(page.frame(2, true, false), "made ready again");
        page.hide();
        assert_eq!(writes(&persist), 2, "written again");
    }

    /// Finding: a write failing before the next frame left a completion
    /// queued that marked the workspace saved.
    #[test]
    fn a_save_on_hide_that_fails_before_the_next_frame_is_never_taken_as_saved() {
        let (store, slots, persist) = manual_store();
        let mut page = Page::new(store.clone(), workspace("mine"));
        page.settle(2);
        page.hide();
        slots
            .lock()
            .finish(last_seq(&persist), Err("QuotaExceededError".into()));
        assert_eq!(page.page.stored_as(&store), None, "not saved");
        assert!(page.leaving_asks());
        assert!(page.frame(2, true, false), "made ready again");
    }

    /// Finding: opening the workspace again restarts its revisions; edits
    /// reaching the revision of an earlier save on hide were taken as
    /// written.
    #[test]
    fn opening_the_workspace_again_forgets_what_was_stored() {
        let (store, slots, persist) = manual_store();
        let mut page = Page::new(store.clone(), workspace("mine"));
        page.settle(2);
        page.hide();
        slots.lock().finish(last_seq(&persist), Ok(()));
        assert!(!page.leaving_asks());
        page.frame(0, false, true);
        page.frame(1, true, false);
        page.frame(2, true, false);
        assert!(page.leaving_asks(), "revision 2 now is other work");
        assert_eq!(page.page.stored_as(&store), None);
        page.now += SNAPSHOT_DELAY + 0.1;
        assert!(page.frame(2, true, false), "a new save is made ready");
    }

    /// Finding: deleting the saved copy of the open workspace after a save
    /// on hide left that save counted.
    #[test]
    fn deleting_the_saved_copy_after_a_save_on_hide_saves_again() {
        let (store, slots, persist) = manual_store();
        let mut page = Page::new(store.clone(), workspace("mine"));
        page.settle(2);
        page.hide();
        slots.lock().finish(last_seq(&persist), Ok(()));
        assert!(!page.leaving_asks());
        assert_eq!(store.delete("mine"), Ok(Deleted::Gone));
        slots.lock().finish(last_seq(&persist), Ok(()));
        // Still open with the same revision, unsaved.
        assert!(page.leaving_asks(), "nothing holds it now");
        assert!(page.frame(2, true, false), "made ready again");
        page.hide();
        assert!(store.contains("mine"));
    }

    #[test]
    fn a_save_as_while_a_write_runs_is_not_undone_by_it() {
        let (store, slots, persist) = manual_store();
        let mut page = Page::new(store.clone(), workspace("mine"));
        page.settle(2);
        page.hide();
        // Save As under another name (and id) while the write runs.
        page.ws.root.name = "other".into();
        page.ws.root.id = Uuid::new_v4();
        page.frame(2, false, false);
        slots.lock().finish(last_seq(&persist), Ok(()));
        assert_eq!(page.page.stored_as(&store), None, "an earlier state");
        assert!(!page.leaving_asks());
    }

    #[test]
    fn two_saves_on_hide_finishing_out_of_order() {
        let (store, slots, persist) = manual_store();
        let mut page = Page::new(store.clone(), workspace("mine"));
        page.settle(2);
        page.hide();
        let first = last_seq(&persist);
        page.settle(3);
        page.hide();
        let second = last_seq(&persist);
        assert_ne!(first, second);
        slots.lock().finish(second, Ok(()));
        assert!(page.leaving_asks(), "an earlier write still runs");
        slots.lock().finish(first, Ok(()));
        assert!(!page.leaving_asks());
        assert_eq!(page.page.stored_as(&store).as_deref(), Some("mine"));
    }

    #[test]
    fn a_workspace_kept_for_the_session_only_keeps_leaving_asking() {
        let (store, slots, persist) = manual_store();
        store.save("other", &workspace("other")).unwrap();
        slots
            .lock()
            .finish(last_seq(&persist), Err("QuotaExceededError".into()));
        let mut page = Page::new(store.clone(), workspace("mine"));
        page.frame(1, false, true);
        assert!(page.leaving_asks(), "\"other\" is not stored");
        assert!(store.opens_unsaved("other"));
        assert!(matches!(
            slots.lock().slot_state(&name_key("other")),
            Some(SlotState::SessionOnly(_))
        ));
    }

    #[test]
    fn without_storage_nothing_is_saved_and_leaving_asks() {
        let mut slots = Slots::new(Box::new(NoPersist));
        slots.unavailable("blocked");
        let store = WorkspaceStore::in_browser(SharedSlots::new(slots), &[]);
        let mut page = Page::new(store.clone(), workspace("mine"));
        page.settle(2);
        page.hide();
        assert!(!store.contains("mine"));
        assert!(page.leaving_asks());
        assert!(before_unload(&mut page.page, &store));
    }

    /// A save on hide stored, then the frame where its completion is
    /// taken in: `edit_first` is the order of the change and the system.
    fn stored_with_a_change_in_the_same_frame(
        edit_first: bool,
        load: bool,
    ) -> (Page, Option<String>) {
        let (store, slots, persist) = manual_store();
        let mut page = Page::new(store.clone(), workspace("mine"));
        page.settle(2);
        page.hide();
        slots.lock().finish(last_seq(&persist), Ok(()));
        let root = page.ws.root.id;
        // The change: an edit (revision 3) or the workspace opened again
        // (revision 0, saved).
        let (revision, dirty, replaced) = if load {
            (0, false, true)
        } else {
            (3, true, false)
        };
        let live = |revision| (root, "mine".to_string(), revision, dirty);
        let stored = if edit_first {
            stored_now(&mut page.page, &store, live(revision), replaced, page.now)
        } else {
            let stored = stored_now(
                &mut page.page,
                &store,
                (root, "mine".into(), 2, true),
                false,
                page.now,
            );
            page.frame(revision, dirty, replaced);
            stored
        };
        (page, stored)
    }

    /// Finding: the completion was applied with the previous frame's
    /// generation, so an edit or a load landing in the same frame was
    /// marked saved.
    #[test]
    fn an_edit_in_the_frame_of_the_completion_is_not_marked_saved() {
        // The edit runs first: the completion is of an earlier state.
        let (page, stored) = stored_with_a_change_in_the_same_frame(true, false);
        assert_eq!(stored, None);
        assert!(page.leaving_asks(), "revision 3 is not stored");
        // The completion runs first: it is that state, then the edit.
        let (mut page, stored) = stored_with_a_change_in_the_same_frame(false, false);
        assert_eq!(stored.as_deref(), Some("mine"));
        assert!(page.leaving_asks(), "revision 3 is not stored");
        page.now += SNAPSHOT_DELAY + 0.1;
        assert!(page.frame(3, true, false), "a save of it is made ready");
    }

    #[test]
    fn a_load_in_the_frame_of_the_completion_is_not_marked_saved() {
        let (page, stored) = stored_with_a_change_in_the_same_frame(true, true);
        assert_eq!(
            stored, None,
            "the loaded workspace is not renamed or marked"
        );
        assert!(!page.leaving_asks(), "it is saved as loaded");
        let (page, stored) = stored_with_a_change_in_the_same_frame(false, true);
        assert_eq!(stored.as_deref(), Some("mine"), "applied to the old one");
        assert!(!page.leaving_asks());
    }
}
