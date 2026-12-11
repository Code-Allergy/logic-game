//! Replacing the open circuit: opening a workspace, a demo, an imported
//! netlist, a new empty workspace or an editable copy of a demo, and the
//! unsaved-changes guard in front of all of them.
//!
//! The Library drawer ([`super::ui`]) and the demo map
//! ([`super::demo_map`]) both go through [`request_open`]: when the open
//! workspace is editable and has unsaved changes, the request waits in
//! [`EditorState::pending_open`] and the workshop asks the player to Save,
//! Discard or Cancel first.

use std::sync::Arc;

use bevy::prelude::*;

use crate::sim::{
    ActiveCircuit, CircuitDocument, Demo, LoadWorkspaceEvent, SaveWorkspaceEvent,
    WorkspaceDocument, WorkspaceRevision, demos,
};
use crate::storage::StorageStatus;

use super::EditorState;
use super::workspace::{WorkspaceStore, name_key};

/// Something that replaces the open circuit.
#[derive(Debug, Clone)]
pub enum OpenRequest {
    /// Open this workspace (a saved one, a demo, an imported netlist).
    Workspace {
        name: String,
        workspace: Arc<WorkspaceDocument>,
        read_only: bool,
        /// Not saved anywhere yet (see [`LoadWorkspaceEvent::unsaved`]).
        unsaved: bool,
        /// The status line to show once it is open.
        status: Option<String>,
    },
    /// An editable copy of the built-in demo or gallery item with this id
    /// (see [`copy_demo`]).
    CopyDemo(String),
    /// A new, empty workspace.
    New,
}

impl OpenRequest {
    /// What the confirmation names: "open “Counter”".
    pub fn describe(&self) -> String {
        match self {
            OpenRequest::Workspace { name, .. } => format!("open \"{name}\""),
            OpenRequest::CopyDemo(id) => {
                let title = demos::catalog()
                    .ok()
                    .and_then(|c| c.get(id))
                    .map_or(id.as_str(), |d| d.title.as_str());
                format!("copy \"{title}\"")
            }
            OpenRequest::New => "start a new workspace".to_string(),
        }
    }
}

/// An [`OpenRequest`] waiting for the player's answer.
#[derive(Debug, Clone)]
pub struct PendingOpen {
    pub request: OpenRequest,
    /// "Save" was chosen: the request goes ahead once the save is done.
    pub awaiting_save: bool,
    /// Why the last save failed.
    pub error: Option<String>,
}

/// Whether replacing the open circuit would lose work.
pub fn would_lose_work(active: &ActiveCircuit, revision: &WorkspaceRevision) -> bool {
    !active.read_only && revision.is_dirty()
}

/// Open `request` after saving the open workspace, when it has unsaved
/// changes: for the player's own work they move on from (a challenge's
/// Next, Skip and See it built). As answering "Save" to the
/// unsaved-changes question, which then shows only if the save fails.
pub fn save_then_open(
    editor: &mut EditorState,
    load: &mut MessageWriter<LoadWorkspaceEvent>,
    save: &mut MessageWriter<SaveWorkspaceEvent>,
    active: &ActiveCircuit,
    revision: &WorkspaceRevision,
    request: OpenRequest,
) {
    if !would_lose_work(active, revision) {
        open_now(Some(editor), load, request);
        return;
    }
    editor.last_save = None;
    editor.pending_open = Some(PendingOpen {
        request,
        awaiting_save: true,
        error: None,
    });
    save.write(SaveWorkspaceEvent {
        name: active.name.clone(),
    });
}

/// Open `request`, or, when that would lose unsaved changes, park it in
/// [`EditorState::pending_open`] for the player to confirm.
pub fn request_open(
    editor: &mut EditorState,
    load: &mut MessageWriter<LoadWorkspaceEvent>,
    active: &ActiveCircuit,
    revision: &WorkspaceRevision,
    request: OpenRequest,
) {
    if would_lose_work(active, revision) {
        editor.pending_open = Some(PendingOpen {
            request,
            awaiting_save: false,
            error: None,
        });
    } else {
        open_now(Some(editor), load, request);
    }
}

/// Replace the open circuit now (no questions).
pub fn open_now(
    editor: Option<&mut EditorState>,
    load: &mut MessageWriter<LoadWorkspaceEvent>,
    request: OpenRequest,
) {
    let store = WorkspaceStore::player();
    let (name, workspace, read_only, unsaved, status) = match request {
        OpenRequest::Workspace {
            name,
            workspace,
            read_only,
            unsaved,
            status,
        } => (name, workspace, read_only, unsaved, status),
        OpenRequest::New => {
            let name = store.unique_name("workspace");
            let root = CircuitDocument::new(name.clone());
            (
                name,
                Arc::new(WorkspaceDocument::new(root)),
                false,
                false,
                None,
            )
        }
        OpenRequest::CopyDemo(id) => {
            let Some(demo) = demos::catalog().ok().and_then(|c| c.get(&id)) else {
                warn!("No demo {id} to copy");
                return;
            };
            let copy = copy_demo(demo, &store);
            (
                copy.name,
                Arc::new(copy.workspace),
                false,
                !copy.saved,
                Some(copy.status),
            )
        }
    };
    if let Some(editor) = editor {
        editor.current_workspace = Some(name.clone());
        editor.workspace_file_name = name.clone();
        editor.selected_gate_type = None;
        editor.clear_connection();
        editor.pending_open = None;
        editor.status = status;
        editor.saved_workspaces = None;
    }
    load.write(LoadWorkspaceEvent {
        name,
        workspace,
        read_only,
        unsaved,
    });
}

/// An editable copy of a demo (see [`copy_demo`]).
#[derive(Debug, Clone)]
pub struct DemoCopy {
    pub name: String,
    pub workspace: WorkspaceDocument,
    /// Written to the player's workspaces.
    pub saved: bool,
    /// What to tell the player.
    pub status: String,
}

/// An editable copy of `demo` under fresh ids, named `"<title> (copy)"`
/// (or `"(copy 2)"`, ... when that name is taken: an earlier copy is never
/// overwritten) and saved right away so it is listed with the saved
/// workspaces. When `store` cannot save (browser storage that is
/// unavailable) it is kept in memory for the session, and the status says
/// why.
pub fn copy_demo(demo: &Demo, store: &WorkspaceStore) -> DemoCopy {
    let base = format!("{} (copy)", demo.title);
    let name = store.unique_name(&base);
    let workspace = demos::editable_copy(&demo.workspace, &name);
    let (saved, status) = match store.availability() {
        Err(why) => (
            false,
            format!(
                "Copied \"{}\": an editable copy for this session only. {why}",
                demo.title
            ),
        ),
        Ok(()) => match store.save(&name, &workspace) {
            Ok(_) => (
                true,
                format!("Copied \"{}\" to your workspace \"{name}\".", demo.title),
            ),
            Err(err) => (
                false,
                format!(
                    "Copied \"{}\" (not saved: {err}). Save it to keep it.",
                    demo.title
                ),
            ),
        },
    };
    DemoCopy {
        name,
        workspace,
        saved,
        status,
    }
}

/// Tell the player about browser storage (web build): refresh the
/// workspace list when the stored workspaces change (the storage has been
/// read, a save or delete), and show failed writes. A failed write of the
/// open workspace makes it unsaved again, so that nothing is lost
/// silently: leaving asks first, and the player can save again or export
/// it.
pub fn storage_feedback_system(
    mut status: ResMut<StorageStatus>,
    mut editor: ResMut<EditorState>,
    mut revision: ResMut<WorkspaceRevision>,
    active: Res<ActiveCircuit>,
    mut seen: Local<u64>,
) {
    if editor.open_unsaved {
        editor.open_unsaved = false;
        revision.mark_never_saved();
    }
    if status.generation != *seen {
        *seen = status.generation;
        editor.saved_workspaces = None;
    }
    if status.failures.is_empty() {
        return;
    }
    for failure in std::mem::take(&mut status.failures) {
        // The autosave's own record: worth a log, not a message (the work
        // itself is saved, or still unsaved and asks before it is lost).
        if failure.key.starts_with('.') {
            warn!(
                "Cannot write {} to browser storage: {}",
                failure.key, failure.message
            );
            continue;
        }
        if !failure.delete && failure.key == name_key(&active.name) && !active.read_only {
            revision.mark_never_saved();
        }
        editor.fail(failure.describe());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Moving on from a challenge saves the player's work first, without
    /// a question; with nothing unsaved it opens at once.
    #[test]
    fn save_then_open_saves_unsaved_work_first() {
        use bevy::ecs::system::RunSystemOnce;
        let mut app = App::new();
        app.add_message::<LoadWorkspaceEvent>()
            .add_message::<SaveWorkspaceEvent>()
            .init_resource::<EditorState>();
        let run = |app: &mut App, dirty: bool| {
            app.world_mut()
                .run_system_once(
                    move |mut editor: ResMut<EditorState>,
                          mut load: MessageWriter<LoadWorkspaceEvent>,
                          mut save: MessageWriter<SaveWorkspaceEvent>| {
                        let active = ActiveCircuit {
                            name: "Build a half adder (challenge)".into(),
                            ..Default::default()
                        };
                        let mut revision = WorkspaceRevision::default();
                        if dirty {
                            revision.mark_dirty();
                        }
                        save_then_open(
                            &mut editor,
                            &mut load,
                            &mut save,
                            &active,
                            &revision,
                            OpenRequest::New,
                        );
                    },
                )
                .unwrap();
        };
        let count = |app: &mut App| {
            let loads = app.world().resource::<Messages<LoadWorkspaceEvent>>();
            let saves = app.world().resource::<Messages<SaveWorkspaceEvent>>();
            (
                loads.get_cursor().read(loads).count(),
                saves
                    .get_cursor()
                    .read(saves)
                    .map(|s| s.name.clone())
                    .collect::<Vec<_>>(),
            )
        };
        run(&mut app, false);
        assert_eq!(count(&mut app), (1, vec![]), "opened at once");
        assert!(app.world().resource::<EditorState>().pending_open.is_none());

        let mut app2 = App::new();
        app2.add_message::<LoadWorkspaceEvent>()
            .add_message::<SaveWorkspaceEvent>()
            .init_resource::<EditorState>();
        run(&mut app2, true);
        assert_eq!(
            count(&mut app2),
            (0, vec!["Build a half adder (challenge)".to_string()]),
            "saved first, opened once the save is done"
        );
        let pending = app2.world().resource::<EditorState>().pending_open.clone();
        assert!(pending.is_some_and(|p| p.awaiting_save && p.error.is_none()));
    }

    #[test]
    fn copies_get_free_names_and_never_overwrite_an_earlier_copy() {
        let dir = std::env::temp_dir().join(format!("gatequest-copy-{}", uuid::Uuid::new_v4()));
        let store = WorkspaceStore::in_dir(&dir);
        let demo = demos::catalog().unwrap().get("counter").unwrap();

        let first = copy_demo(demo, &store);
        assert!(first.saved, "{}", first.status);
        assert_eq!(first.name, format!("{} (copy)", demo.title));
        let manifest = dir.join(&first.name).join("manifest.json");
        let before = std::fs::read(&manifest).unwrap();

        let second = copy_demo(demo, &store);
        assert_eq!(second.name, format!("{} (copy 2)", demo.title));
        assert_ne!(second.workspace.root.id, first.workspace.root.id);
        assert_eq!(std::fs::read(&manifest).unwrap(), before);
        assert_eq!(store.list().unwrap().len(), 2);

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn copies_in_the_browser_are_saved_there_or_kept_for_the_session() {
        use crate::storage::slots::{NoPersist, SharedSlots, Slots};
        let demo = demos::catalog().unwrap().get("counter").unwrap();

        // Browser storage that works: saved and listed, like on disk.
        let store = WorkspaceStore::in_browser(SharedSlots::new(Slots::in_memory()), &[]);
        let first = copy_demo(demo, &store);
        assert!(first.saved, "{}", first.status);
        assert!(
            first.status.contains("to your workspace"),
            "{}",
            first.status
        );
        assert_eq!(store.list().unwrap(), std::slice::from_ref(&first.name));
        let second = copy_demo(demo, &store);
        assert_eq!(second.name, format!("{} (copy 2)", demo.title));

        // Storage the browser refuses: in memory, editable, not saved,
        // and the status says why.
        let mut blocked = Slots::new(Box::new(NoPersist));
        blocked.unavailable("blocked by the browser");
        let store = WorkspaceStore::in_browser(SharedSlots::new(blocked), &[]);
        let web = copy_demo(demo, &store);
        assert!(!web.saved);
        assert!(web.status.contains("for this session"), "{}", web.status);
        assert!(
            web.status.contains("blocked by the browser"),
            "{}",
            web.status
        );
        assert!(store.list().unwrap().is_empty());
    }

    #[test]
    fn a_failed_write_of_the_open_workspace_makes_it_unsaved_again() {
        use crate::storage::slots::WriteFailure;
        let mut app = App::new();
        app.init_resource::<StorageStatus>()
            .init_resource::<EditorState>()
            .init_resource::<WorkspaceRevision>()
            .insert_resource(ActiveCircuit {
                name: "Adder".into(),
                ..default()
            })
            .add_systems(Update, storage_feedback_system);
        app.update();
        app.world_mut()
            .resource_mut::<EditorState>()
            .saved_workspaces = Some(vec![]);
        let failure = |name: &str| WriteFailure {
            key: name_key(name),
            name: name.into(),
            delete: false,
            message: "QuotaExceededError".into(),
        };
        {
            let mut status = app.world_mut().resource_mut::<StorageStatus>();
            status.generation += 1;
            status.failures = vec![failure("other"), failure("adder")];
        }
        app.update();
        let editor = app.world().resource::<EditorState>();
        assert!(editor.saved_workspaces.is_none(), "the list is read again");
        let status = editor.status.clone().unwrap();
        assert!(
            status.contains("\"adder\"") && status.contains("Quota"),
            "{status}"
        );
        assert!(app.world().resource::<WorkspaceRevision>().is_dirty());
        assert!(app.world().resource::<StorageStatus>().failures.is_empty());
    }

    #[test]
    fn only_unsaved_editable_work_asks_first() {
        let mut revision = WorkspaceRevision::default();
        let mut active = ActiveCircuit::default();
        assert!(!would_lose_work(&active, &revision));
        revision.mark_dirty();
        assert!(would_lose_work(&active, &revision));
        active.read_only = true;
        assert!(
            !would_lose_work(&active, &revision),
            "a demo is never saved"
        );
        active.read_only = false;
        revision.mark_saved();
        assert!(!would_lose_work(&active, &revision));
    }
}
