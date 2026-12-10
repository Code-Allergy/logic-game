//! Autosave and crash recovery end to end ([`crate::editor::autosave`]):
//! an edit is written to the recovery record after the interval, a
//! session that ends without a clean exit leaves it, the next one offers
//! it back, and Restore opens the work as unsaved; saving it clears the
//! record.

use std::time::Duration;

use super::*;
use crate::editor::EditorState;
use crate::editor::autosave::{
    AUTOSAVE_FILE, AUTOSAVE_INTERVAL, Autosave, RecoveryAnswer, answer_recovery, autosave_system,
    recovery_check_system,
};
use crate::editor::workspace::WorkspaceStore;
use crate::sim::{ActiveCircuit, WorkspaceRevision};

fn autosave_app(dir: &std::path::Path) -> App {
    let mut app = app();
    if !app.world().contains_resource::<Time<Real>>() {
        app.init_resource::<Time<Real>>();
    }
    app.insert_resource(Autosave::new(Some(WorkspaceStore::in_dir(dir))))
        .init_resource::<EditorState>()
        .add_systems(Update, (recovery_check_system, autosave_system).chain());
    app
}

fn wait(app: &mut App, secs: f64) {
    app.world_mut()
        .resource_mut::<Time<Real>>()
        .update_with_duration(Duration::from_secs_f64(secs));
    app.update();
}

fn editable(name: &str) -> WorkspaceDocument {
    crate::sim::demos::editable_copy(&demo("full_adder"), name)
}

#[test]
fn unsaved_work_survives_a_crash_and_is_restored() {
    let dir = temp_dir();
    let record = dir.join(AUTOSAVE_FILE);

    // Session one: an edit, autosaved after the interval.
    let mut app = autosave_app(&dir);
    load(&mut app, editable("Adder"));
    create_gate(&mut app, GateKind::Not { w: 1 }, "late idea");
    assert!(app.world().resource::<WorkspaceRevision>().is_dirty());
    let nodes = root_node_count(&app);
    wait(&mut app, 1.0);
    assert!(!record.exists(), "not before the interval");
    wait(&mut app, AUTOSAVE_INTERVAL);
    assert!(record.exists(), "written after the interval");
    // The session ends without a clean exit.
    drop(app);

    // Session two: the work is offered back.
    let mut app = autosave_app(&dir);
    app.update();
    let offer = app.world().resource::<Autosave>().offer.clone();
    let offer = offer.expect("the unsaved work is offered");
    assert_eq!(offer.name, "Adder");
    // Nothing is written or cleared while the question is open.
    wait(&mut app, AUTOSAVE_INTERVAL * 2.0);
    assert!(record.exists());

    app.world_mut()
        .run_system_once(
            |mut autosave: ResMut<Autosave>,
             mut editor: ResMut<EditorState>,
             mut load: MessageWriter<LoadWorkspaceEvent>| {
                answer_recovery(
                    &mut autosave,
                    RecoveryAnswer::Restore,
                    Some(&mut editor),
                    &mut load,
                );
            },
        )
        .unwrap();
    settle(&mut app);
    let active = app.world().resource::<ActiveCircuit>();
    assert_eq!(active.name, "Adder");
    assert!(!active.read_only);
    assert_eq!(root_node_count(&app), nodes, "the late edit is back");
    gate(&mut app, "late idea");
    assert!(
        app.world().resource::<WorkspaceRevision>().is_dirty(),
        "restored work is unsaved"
    );
    let status = app.world().resource::<EditorState>().status.clone();
    assert!(status.unwrap().contains("Restored"));
    // Still unsaved: the record stays.
    wait(&mut app, 1.0);
    assert!(record.exists());

    // Saved: the record goes.
    let workspace = read_back(&mut app);
    WorkspaceStore::in_dir(&dir)
        .save("Adder", &workspace)
        .unwrap();
    app.world_mut()
        .resource_mut::<WorkspaceRevision>()
        .mark_saved();
    wait(&mut app, 1.0);
    assert!(!record.exists(), "cleared once the work is saved");

    // Session three: nothing to offer.
    let mut app = autosave_app(&dir);
    app.update();
    assert!(app.world().resource::<Autosave>().offer.is_none());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn discarded_work_is_put_aside_and_read_only_demos_are_never_autosaved() {
    let dir = temp_dir();
    let record = dir.join(AUTOSAVE_FILE);
    let mut app = autosave_app(&dir);
    // A read-only demo: never autosaved.
    app.world_mut().write_message(LoadWorkspaceEvent {
        name: "Full adder".into(),
        workspace: Arc::new(demo("full_adder")),
        read_only: true,
        unsaved: false,
    });
    settle(&mut app);
    wait(&mut app, AUTOSAVE_INTERVAL + 1.0);
    assert!(!record.exists());

    load(&mut app, editable("Mine"));
    create_gate(&mut app, GateKind::Not { w: 1 }, "n");
    wait(&mut app, 0.5);
    wait(&mut app, AUTOSAVE_INTERVAL);
    assert!(record.exists());
    drop(app);

    let mut app = autosave_app(&dir);
    app.update();
    app.world_mut()
        .run_system_once(
            |mut autosave: ResMut<Autosave>, mut load: MessageWriter<LoadWorkspaceEvent>| {
                answer_recovery(&mut autosave, RecoveryAnswer::Discard, None, &mut load);
            },
        )
        .unwrap();
    assert!(!record.exists());
    assert!(
        dir.join(crate::editor::autosave::DISCARDED_FILE).exists(),
        "kept aside in case of a wrong click"
    );
    assert!(app.world().resource::<Autosave>().offer.is_none());
    std::fs::remove_dir_all(dir).ok();
}
