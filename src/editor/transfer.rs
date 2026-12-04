//! Export the open workspace to a file, and import one from a file (web
//! build: a download, and the browser's file chooser; see
//! [`crate::storage::file_io`]). Browser storage can be cleared, so these
//! are how the player keeps work safe or moves it to another browser or
//! to the desktop game (an exported file is a workspace manifest: put it in
//! a workspace folder as `manifest.json`).

use std::sync::Arc;

use bevy::prelude::*;

use super::EditorState;
use super::files::{OpenRequest, request_open};
use super::workspace::{
    WorkspaceStore, export_file_name, import_workspace_file, workspace_to_json,
};
use crate::sim::{ActiveCircuit, CircuitReader, LoadWorkspaceEvent, WorkspaceRevision};
use crate::storage::file_io;

/// The [`file_io::take_picked`] purpose of a workspace being imported.
pub const IMPORT_PURPOSE: &str = "workspace";
/// What the file chooser offers for an import.
pub const IMPORT_ACCEPT: &str = ".json,application/json";

/// Export the open workspace (as it is, saved or not) to a file.
#[derive(Message, Debug, Clone, Default)]
pub struct ExportWorkspace;

/// Open the file chooser for a workspace to import. Call it in the frame
/// of the click.
pub fn request_import(editor: &mut EditorState) {
    if let Err(err) = file_io::pick_file(IMPORT_PURPOSE, IMPORT_ACCEPT) {
        editor.status = Some(format!("Cannot open the file chooser: {err}"));
    }
}

/// Write the open workspace to a download on [`ExportWorkspace`].
pub fn export_workspace_system(
    mut events: MessageReader<ExportWorkspace>,
    reader: CircuitReader,
    mut editor: ResMut<EditorState>,
) {
    if events.read().last().is_none() {
        return;
    }
    let name = reader.active.name.clone();
    let file = export_file_name(&name);
    let result = workspace_to_json(&name, &reader.workspace())
        .map_err(|e| e.to_string())
        .and_then(|text| file_io::download(&file, "application/json", text.as_bytes()));
    editor.status = Some(match result {
        Ok(()) => format!("Exported \"{name}\" as {file}."),
        Err(err) => format!("Cannot export \"{name}\": {err}"),
    });
}

/// Open the workspaces the player picked to import, as unsaved workspaces
/// (behind the unsaved-changes question).
pub fn import_workspace_system(
    mut editor: ResMut<EditorState>,
    mut load: MessageWriter<LoadWorkspaceEvent>,
    active: Res<ActiveCircuit>,
    revision: Res<WorkspaceRevision>,
) {
    let picked = file_io::take_picked(IMPORT_PURPOSE);
    if picked.is_empty() {
        return;
    }
    let store = WorkspaceStore::player();
    for file in picked {
        let imported = file.and_then(|file| import_workspace_file(&store, &file.name, &file.bytes));
        match imported {
            Ok(imported) => request_open(
                &mut editor,
                &mut load,
                &active,
                &revision,
                OpenRequest::Workspace {
                    name: imported.name,
                    workspace: Arc::new(imported.workspace),
                    read_only: false,
                    unsaved: true,
                    status: Some(imported.status),
                },
            ),
            Err(err) => {
                warn!("{err}");
                editor.status = Some(err);
            }
        }
    }
}
