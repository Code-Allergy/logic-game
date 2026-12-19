//! "Reduce motion" on the canvas: while the simulation runs, signal
//! changes are shown at most [`REDUCED_MOTION_HZ`] times a second (no
//! fast flashing); edits are shown at once.

use std::time::Duration;

use super::*;
use crate::settings::{REDUCED_MOTION_HZ, Settings};
use crate::sim::bridge::shows_now;

#[test]
fn only_running_ticks_are_held_back() {
    let interval = 1.0 / REDUCED_MOTION_HZ;
    let at = |revision, tick| (revision, tick, 1, 0);
    assert!(shows_now(None, at(1, 5), 0.0, interval), "the first frame");
    assert!(!shows_now(Some(at(1, 5)), at(1, 6), 0.1, interval));
    assert!(shows_now(Some(at(1, 5)), at(1, 6), interval, interval));
    assert!(
        shows_now(Some(at(1, 5)), at(2, 6), 0.0, interval),
        "an edit"
    );
    assert!(
        shows_now(Some(at(1, 5)), (1, 6, 2, 0), 0.0, interval),
        "a rebind"
    );
    assert!(
        shows_now(Some(at(1, 5)), (1, 6, 1, 1), 0.0, interval),
        "a view"
    );
    assert!(
        shows_now(Some(at(1, 5)), at(1, 6), 0.0, 0.0),
        "off: every frame"
    );
}

#[test]
fn a_running_counter_is_shown_a_few_times_a_second() {
    let mut app = app();
    let mut settings = Settings::in_memory();
    settings.reduce_motion = true;
    app.insert_resource(settings);
    if !app.world().contains_resource::<Time<Real>>() {
        app.init_resource::<Time<Real>>();
    }
    // The real clock's first update only starts it.
    app.world_mut()
        .resource_mut::<Time<Real>>()
        .update_with_duration(Duration::ZERO);
    load(&mut app, demo("counter"));
    set_input(&mut app, "Enable", 1);
    let shown = value_at(&mut app, "Count");
    // The clock does not move: ticks run, the canvas holds still.
    run(&mut app, 30);
    assert_eq!(value_at(&mut app, "Count"), shown, "held back");
    // A third of a second later it catches up.
    app.world_mut()
        .resource_mut::<Time<Real>>()
        .update_with_duration(Duration::from_secs_f64(1.0 / REDUCED_MOTION_HZ + 0.01));
    settle(&mut app);
    let now = value_at(&mut app, "Count");
    let t = app.world().resource::<Time<Real>>().elapsed_secs_f64();
    assert!(now > shown, "shown again: {shown} -> {now} at {t}");

    // Off: every tick shows.
    app.world_mut().resource_mut::<Settings>().reduce_motion = false;
    let before = value_at(&mut app, "Count");
    run(&mut app, 30);
    assert!(value_at(&mut app, "Count") > before);
}
