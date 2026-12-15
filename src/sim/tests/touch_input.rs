//! Touch gestures on the canvas ([`crate::touch`]): fingers in
//! [`Touches`], the same canvas systems as the mouse, and the camera. The
//! window is a bare `Window` component (no winit), the camera a bare
//! orthographic projection.

use std::time::Duration;

use bevy::camera::ScalingMode;
use bevy::input::touch::{TouchInput, TouchPhase, Touches, touch_screen_input_system};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use super::*;
use crate::camera::{screen_to_world, world_per_pixel};
use crate::sim::systems::{CanvasCursor, CanvasPointer, canvas_pointer_system};
use crate::sim::wiring::PinPointer;
use crate::sim::{InputDrive, SelectedGate, systems::update_selected_gate};
use crate::temp::GateComponentSelectionEvent;
use crate::touch::{
    LONG_PRESS_SECS, TouchState, touch_input_system, touch_pan_system, touch_pinch_system,
};
use crate::{MainCamera, UiPointerState};

const FRAME: Duration = Duration::from_millis(16);
const SIDE: f32 = 1000.0;

/// What the canvas cursor system does with a real window and camera.
fn mirror_cursor(
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Projection, &Transform), With<MainCamera>>,
    mut cursor: ResMut<CanvasCursor>,
) {
    let (Ok(window), Ok((Projection::Orthographic(ortho), transform))) =
        (windows.single(), cameras.single())
    else {
        return;
    };
    let wpp = world_per_pixel(ortho, window.height());
    let screen = window.cursor_position();
    *cursor = CanvasCursor {
        screen,
        world: screen
            .map(|s| screen_to_world(s, window.size(), transform.translation.truncate(), wpp)),
        world_per_pixel: wpp,
    };
}

fn touch_app() -> App {
    let mut app = app();
    app.init_resource::<UiPointerState>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<Touches>()
        .init_resource::<Time>()
        .init_resource::<TouchState>()
        .init_resource::<CanvasCursor>()
        .init_resource::<CanvasPointer>()
        .init_resource::<PinPointer>()
        .init_resource::<SelectedGate>()
        .add_message::<GateComponentSelectionEvent>()
        .add_message::<TouchInput>()
        .add_systems(
            PreUpdate,
            (touch_screen_input_system, touch_input_system).chain(),
        )
        .add_systems(
            Update,
            (
                (mirror_cursor, canvas_pointer_system, update_selected_gate).chain(),
                (touch_pan_system, touch_pinch_system).after(canvas_pointer_system),
            ),
        );
    app.world_mut().spawn((
        Window {
            resolution: (SIDE as u32, SIDE as u32).into(),
            ..default()
        },
        PrimaryWindow,
    ));
    app.world_mut().spawn((
        MainCamera,
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: SIDE,
            },
            ..OrthographicProjection::default_2d()
        }),
        Transform::from_xyz(0.0, 0.0, 1000.0),
    ));
    app
}

fn place(app: &mut App, kind: GateKind, label: &str, at: Vec2) -> Entity {
    send(
        app,
        CreateGate {
            kind,
            position: at,
            label: Some(label.into()),
        },
    );
    gate(app, label)
}

/// The screen position of world position `world` (the camera at the
/// origin, one world unit a pixel, y flipped).
fn px(world: Vec2) -> Vec2 {
    Vec2::new(SIDE / 2.0 + world.x, SIDE / 2.0 - world.y)
}

fn finger(app: &mut App, phase: TouchPhase, id: u64, at: Vec2) {
    let window = app
        .world_mut()
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(app.world())
        .unwrap();
    app.world_mut().write_message(TouchInput {
        phase,
        position: at,
        window,
        force: None,
        id,
    });
}

/// One frame of `dt`, as the input plugin ends it: the buttons' and
/// touches' transient states clear.
fn frame_for(app: &mut App, dt: Duration) {
    app.world_mut().resource_mut::<Time>().advance_by(dt);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .clear();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .clear();
    settle(app);
}

fn frame(app: &mut App) {
    frame_for(app, FRAME);
}

fn down(app: &mut App, id: u64, at: Vec2) {
    finger(app, TouchPhase::Started, id, at);
    frame(app);
}

fn drag_to(app: &mut App, id: u64, at: Vec2) {
    finger(app, TouchPhase::Moved, id, at);
    frame(app);
}

fn up(app: &mut App, id: u64, at: Vec2) {
    finger(app, TouchPhase::Ended, id, at);
    frame(app);
}

fn tap(app: &mut App, at: Vec2) {
    down(app, 1, at);
    up(app, 1, at);
    // The release of the tap's click.
    frame(app);
}

/// A finger from `from` to `to` in steps, and lifted there.
fn swipe(app: &mut App, from: Vec2, to: Vec2) {
    down(app, 1, from);
    for i in 1..=6 {
        drag_to(app, 1, from.lerp(to, i as f32 / 6.0));
    }
    up(app, 1, to);
    frame(app);
}

fn camera(app: &mut App) -> (Vec2, f32) {
    let (projection, transform) = app
        .world_mut()
        .query_filtered::<(&Projection, &Transform), With<MainCamera>>()
        .single(app.world())
        .unwrap();
    let Projection::Orthographic(ortho) = projection else {
        unreachable!()
    };
    (
        transform.translation.truncate(),
        world_per_pixel(ortho, SIDE),
    )
}

fn drive(app: &App, entity: Entity) -> u64 {
    app.world().get::<InputDrive>(entity).unwrap().value
}

fn position(app: &App, entity: Entity) -> Vec2 {
    app.world()
        .get::<Transform>(entity)
        .unwrap()
        .translation
        .truncate()
}

fn selected(app: &App) -> Option<Entity> {
    app.world().resource::<SelectedGate>().0
}

#[test]
fn a_tap_selects_a_part_and_toggles_a_one_bit_input() {
    let mut app = touch_app();
    let a = place(&mut app, GateKind::Input { w: 1 }, "A", Vec2::ZERO);
    tap(&mut app, px(Vec2::new(5.0, -5.0)));
    assert_eq!(drive(&app, a), 1);
    assert_eq!(selected(&app), Some(a));
    tap(&mut app, px(Vec2::ZERO));
    assert_eq!(drive(&app, a), 0);
    // A tap on empty canvas clears the selection and toggles nothing.
    tap(&mut app, px(Vec2::new(-300.0, 0.0)));
    assert_eq!(selected(&app), None);
    assert_eq!(drive(&app, a), 0);
    assert!(app.world().resource::<TouchState>().seen);
}

#[test]
fn a_drag_on_empty_canvas_pans_the_view_and_leaves_the_parts() {
    let mut app = touch_app();
    let a = place(&mut app, GateKind::Input { w: 1 }, "A", Vec2::ZERO);
    let from = px(Vec2::new(-300.0, 100.0));
    let to = from + Vec2::new(120.0, 60.0);
    swipe(&mut app, from, to);
    // The world point under the finger when it went down is under it
    // when it lifted: the view moved left and up by the drag.
    let (centre, wpp) = camera(&mut app);
    assert_eq!(wpp, 1.0);
    assert!(
        (centre - Vec2::new(-120.0, 60.0)).length() < 1e-3,
        "{centre}"
    );
    assert_eq!(position(&app, a), Vec2::ZERO);
    assert_eq!(drive(&app, a), 0);
    // The drag was not a click on anything: no toggle at the lift.
    assert!(app.world().resource::<CanvasPointer>().press.is_none());
}

#[test]
fn a_drag_that_starts_on_a_part_moves_the_part_not_the_view() {
    let mut app = touch_app();
    let a = place(&mut app, GateKind::Input { w: 1 }, "A", Vec2::ZERO);
    swipe(
        &mut app,
        px(Vec2::new(2.0, 2.0)),
        px(Vec2::new(200.0, 100.0)),
    );
    let (centre, _) = camera(&mut app);
    assert_eq!(centre, Vec2::ZERO);
    let at = position(&app, a);
    assert!(at.x > 150.0 && at.y > 60.0, "{at}");
    assert_eq!(
        at,
        crate::sim::layout::snap_to_grid(at),
        "dropped on the grid"
    );
    assert_eq!(drive(&app, a), 0, "a drag is not a click");
}

#[test]
fn a_long_press_picks_a_part_up_like_a_right_press() {
    let mut app = touch_app();
    let a = place(&mut app, GateKind::Input { w: 1 }, "A", Vec2::ZERO);
    let at = px(Vec2::new(2.0, 2.0));
    down(&mut app, 1, at);
    // Held, still: the right press arrives after the long press time.
    frame_for(&mut app, Duration::from_secs_f32(LONG_PRESS_SECS + 0.05));
    frame(&mut app);
    // Now dragging moves the part (and never pans: the part is held).
    for i in 1..=6 {
        drag_to(&mut app, 1, at + Vec2::new(30.0 * i as f32, 0.0));
    }
    up(&mut app, 1, at + Vec2::new(180.0, 0.0));
    frame(&mut app);
    assert!(position(&app, a).x > 150.0, "{}", position(&app, a));
    assert_eq!(camera(&mut app).0, Vec2::ZERO);
    assert_eq!(drive(&app, a), 0, "a held part is not clicked");
}

#[test]
fn a_pinch_zooms_about_the_fingers_and_clicks_nothing() {
    let mut app = touch_app();
    let a = place(&mut app, GateKind::Input { w: 1 }, "A", Vec2::ZERO);
    // Two fingers either side of the input.
    let (l, r) = (px(Vec2::new(-50.0, 0.0)), px(Vec2::new(50.0, 0.0)));
    finger(&mut app, TouchPhase::Started, 1, l);
    finger(&mut app, TouchPhase::Started, 2, r);
    frame(&mut app);
    // Spread to twice the distance about the same centre.
    finger(&mut app, TouchPhase::Moved, 1, l - Vec2::new(50.0, 0.0));
    finger(&mut app, TouchPhase::Moved, 2, r + Vec2::new(50.0, 0.0));
    frame(&mut app);
    let (centre, wpp) = camera(&mut app);
    assert!((wpp - 0.5).abs() < 1e-4, "{wpp}");
    // The world under the fingers' centre stays there: the origin.
    assert!(centre.length() < 1e-3, "{centre}");
    up(&mut app, 1, l);
    up(&mut app, 2, r);
    frame(&mut app);
    assert_eq!(drive(&app, a), 0);
    assert_eq!(selected(&app), None);
    // Two fingers moving together pan.
    finger(&mut app, TouchPhase::Started, 3, l);
    finger(&mut app, TouchPhase::Started, 4, r);
    frame(&mut app);
    finger(&mut app, TouchPhase::Moved, 3, l + Vec2::new(100.0, 0.0));
    finger(&mut app, TouchPhase::Moved, 4, r + Vec2::new(100.0, 0.0));
    frame(&mut app);
    let (panned, wpp2) = camera(&mut app);
    assert!((wpp2 - wpp).abs() < 1e-5);
    assert!(
        (panned.x - (centre.x - 100.0 * wpp)).abs() < 1e-3,
        "{panned}"
    );
}

#[test]
fn a_second_finger_ends_a_pan_and_does_not_leave_a_click() {
    let mut app = touch_app();
    let a = place(&mut app, GateKind::Input { w: 1 }, "A", Vec2::ZERO);
    let from = px(Vec2::new(-300.0, 0.0));
    down(&mut app, 1, from);
    drag_to(&mut app, 1, from + Vec2::new(50.0, 0.0));
    drag_to(&mut app, 1, from + Vec2::new(80.0, 0.0));
    assert!(app.world().resource::<CanvasPointer>().press.is_some());
    finger(
        &mut app,
        TouchPhase::Started,
        2,
        from + Vec2::new(200.0, 0.0),
    );
    frame(&mut app);
    assert!(app.world().resource::<CanvasPointer>().press.is_none());
    up(&mut app, 1, from + Vec2::new(80.0, 0.0));
    up(&mut app, 2, from + Vec2::new(200.0, 0.0));
    frame(&mut app);
    assert_eq!(drive(&app, a), 0);
}

#[test]
fn fingers_on_the_hud_do_nothing_to_the_canvas() {
    let mut app = touch_app();
    let a = place(&mut app, GateKind::Input { w: 1 }, "A", Vec2::ZERO);
    app.world_mut().resource_mut::<UiPointerState>().over_egui = true;
    tap(&mut app, px(Vec2::ZERO));
    assert_eq!(drive(&app, a), 0);
    assert_eq!(selected(&app), None);
    swipe(
        &mut app,
        px(Vec2::new(-300.0, 0.0)),
        px(Vec2::new(-100.0, 0.0)),
    );
    assert_eq!(camera(&mut app).0, Vec2::ZERO);
}

#[test]
fn select_mode_holds_shift_for_the_gesture_and_lets_go_after() {
    let mut app = touch_app();
    place(&mut app, GateKind::Input { w: 1 }, "A", Vec2::ZERO);
    app.world_mut().resource_mut::<TouchState>().select = true;
    let shift = |app: &App| {
        app.world()
            .resource::<ButtonInput<KeyCode>>()
            .pressed(KeyCode::ShiftLeft)
    };
    down(&mut app, 1, px(Vec2::new(-300.0, 0.0)));
    assert!(shift(&app), "held from the first touch");
    drag_to(&mut app, 1, px(Vec2::new(-200.0, 50.0)));
    assert!(shift(&app));
    // Shift+press is the box gesture's, not the pointer's: no pan.
    assert_eq!(camera(&mut app).0, Vec2::ZERO);
    up(&mut app, 1, px(Vec2::new(-200.0, 50.0)));
    assert!(!shift(&app), "let go at the lift");
    // A real shift key is never let go by us.
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ShiftLeft);
    tap(&mut app, px(Vec2::new(-300.0, 0.0)));
    assert!(shift(&app));
}
