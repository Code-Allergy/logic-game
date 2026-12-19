//! Workspaces named the way the command line and scenes name them
//! (`docs/cli.md`, "Workspaces"): a path, a built-in demo, or a workspace
//! of the player's store.

use std::path::Path;

use crate::editor::workspace::{WorkspaceStore, parse_workspace_text, read_workspace_at};
use crate::sim::{CircuitDocument, WorkspaceDocument};

/// An opened workspace and the name it goes by.
#[derive(Debug, Clone)]
pub struct Opened {
    pub name: String,
    pub workspace: WorkspaceDocument,
}

/// `demo:<id>`, `new:<name>` (an empty workspace), a path (a folder
/// holding `manifest.json`, the manifest, or any workspace file), or the
/// name of a workspace in `store`.
pub fn workspace(spec: &str, store: &WorkspaceStore) -> Result<Opened, String> {
    if let Some(name) = spec.strip_prefix("new:") {
        let name = name.trim();
        if name.is_empty() {
            return Err("new:<name> needs a name".into());
        }
        return Ok(Opened {
            name: name.to_string(),
            workspace: WorkspaceDocument::new(CircuitDocument::new(name)),
        });
    }
    if let Some(id) = spec.strip_prefix("demo:") {
        return Ok(Opened {
            name: id.to_string(),
            workspace: demo(id)?,
        });
    }
    let p = Path::new(spec);
    if p.exists() {
        let (name, workspace) = path(p)?;
        return Ok(Opened { name, workspace });
    }
    match store.read(spec) {
        Ok(workspace) => Ok(Opened {
            name: spec.to_string(),
            workspace,
        }),
        Err(e) => Err(format!(
            "{spec}: not a file or folder, nor a workspace in {} ({e})",
            store.location()
        )),
    }
}

/// An editable copy of the built-in demo or gallery item `id`.
pub fn demo(id: &str) -> Result<WorkspaceDocument, String> {
    let catalog = crate::sim::demos::catalog().map_err(str::to_string)?;
    let demo = catalog.get(id).ok_or_else(|| {
        format!("no demo \"{id}\" (`gatequest info demo:<id>`; ids are in assets/demos)")
    })?;
    Ok(crate::sim::demos::editable_copy(&demo.workspace, id))
}

/// The workspace at `p`, and its name (its folder's, or its file's stem).
pub fn path(p: &Path) -> Result<(String, WorkspaceDocument), String> {
    let manifest = crate::editor::workspace::WORKSPACE_MANIFEST_FILE;
    let folder = if p.is_dir() {
        Some(p)
    } else if p.file_name().is_some_and(|n| n == manifest) {
        p.parent()
    } else {
        None
    };
    match folder {
        Some(folder) => {
            let folder = folder
                .canonicalize()
                .map_err(|e| format!("{}: {e}", folder.display()))?;
            let name = folder
                .file_name()
                .map_or_else(|| "workspace".into(), |n| n.to_string_lossy().into_owned());
            let ws = read_workspace_at(&folder, &name)
                .map_err(|e| format!("{}: {e}", folder.display()))?;
            Ok((name, ws))
        }
        None => {
            let name = p
                .file_stem()
                .map_or_else(|| "workspace".into(), |n| n.to_string_lossy().into_owned());
            let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
            let ws =
                parse_workspace_text(&name, &text).map_err(|e| format!("{}: {e}", p.display()))?;
            Ok((name, ws))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> WorkspaceStore {
        WorkspaceStore::in_dir(std::env::temp_dir().join("gq-open-test-empty"))
    }

    #[test]
    fn a_folder_its_manifest_and_a_demo_open() {
        let root = env!("CARGO_MANIFEST_DIR");
        let by_folder = workspace(&format!("{root}/nes/workspace"), &store()).expect("folder");
        assert_eq!(by_folder.name, "workspace");
        let by_manifest =
            workspace(&format!("{root}/nes/workspace/manifest.json"), &store()).expect("file");
        assert_eq!(by_manifest.workspace, by_folder.workspace);
        let counter = workspace("demo:counter", &store()).expect("a demo");
        assert_eq!(counter.name, "counter");
        assert!(workspace("demo:nope", &store()).is_err());
        let empty = workspace("new:adders", &store()).expect("a new workspace");
        assert_eq!(empty.workspace.root.name, "adders");
        assert!(empty.workspace.root.nodes.is_empty());
        assert!(workspace("no-such-workspace-anywhere", &store()).is_err());
    }
}
