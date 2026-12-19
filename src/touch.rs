//! Touch gestures for phones and tablets.
//!
//! The canvas is driven by a mouse: left press and drag, right press,
//! `Shift`+drag for a selection box, middle drag and the wheel for the
//! view. This module turns fingers into those same inputs, so the one
//! canvas path (`sim::systems::canvas_pointer_system`, `sim::multi_select`,
//! `camera`) serves both and a touch never has a second implementation of
//! selecting, moving, wiring or the camera:
//!
//! - **tap**: a left click (select, toggle a 1-bit input, wire tool);
//! - **one-finger drag**: a left drag. Started on a part it moves the
//!   part, on a pin it draws a wire, and on empty canvas it pans the view
//!   ([`touch_pan_system`]);
//! - **long press** (held still for [`LONG_PRESS_SECS`]): a right press,
//!   which picks the part up at once, and the whole group when it is part
//!   of the selection;
//! - **two fingers**: pinch to zoom and drag to pan, together
//!   ([`pinch_view`]); no click or drag is made;
//! - **Select mode** ([`TouchState::select`], the HUD toggle): the
//!   `Shift` key held for the gesture, so a tap adds or takes a part from
//!   the group and a drag on empty canvas draws the selection box. The
//!   wire tool is the editor's own ([`crate::editor::EditorState`]); the
//!   toggle shows and sets it too.
//!
//! [`TouchGestures`] is the recogniser: it depends only on Bevy's input
//! types ([`Touches`], [`MouseButton`]) and is tested without an app or a
//! window. The systems around it are the bridge to the canvas's state. A
//! native app can reuse the module as it is: Bevy fills [`Touches`] from
//! the platform's touch events on every target.

use bevy::input::InputSystems;
use bevy::input::touch::Touches;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::camera::{MAX_WPP, MIN_WPP, scale_for_wpp, screen_to_world, world_per_pixel};
use crate::sim::multi_select::BoxSelect;
use crate::sim::systems::{CanvasCursor, CanvasPointer, canvas_pointer_system};
use crate::{MainCamera, UiPointerState};

/// How far a finger may move, in logical pixels, and still be a tap or
/// a press and hold. A fingertip is far less steady than a mouse.
pub const TAP_SLOP: f32 = 10.0;
/// How long a finger must stay down, still, to be a long press.
pub const LONG_PRESS_SECS: f32 = 0.45;
/// Two fingers closer than this (logical pixels) make no pinch.
pub const MIN_PINCH_DISTANCE: f32 = 8.0;

/// Where a pinch has moved the two fingers since the last frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pinch {
    pub prev_centre: Vec2,
    pub prev_distance: f32,
    pub centre: Vec2,
    pub distance: f32,
}

/// What one frame of touches asks of the canvas: the virtual mouse's
/// moves and presses, and the view's pinch. Apply in this order: release,
/// cursor, press.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct TouchFrame {
    /// The virtual cursor moves here (logical pixels, y down).
    pub cursor: Option<Vec2>,
    /// A virtual button goes down (at [`cursor`](Self::cursor), or where
    /// the cursor was).
    pub press: Option<MouseButton>,
    /// A virtual button comes up.
    pub release: Option<MouseButton>,
    /// The press in progress is abandoned (a second finger came down, or
    /// the system took the touch): it must not act as a click.
    pub cancel: bool,
    /// Two fingers moved.
    pub pinch: Option<Pinch>,
    /// A press and hold became a right press this frame.
    pub long_press: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    Idle,
    /// One finger is down and has not decided yet: no mouse input has
    /// been made. It becomes a tap, a drag or a long press.
    Pending {
        id: u64,
        start: Vec2,
        held: f32,
    },
    /// The finger is a held mouse button.
    Drag {
        id: u64,
        button: MouseButton,
    },
    Pinch {
        a: u64,
        b: u64,
        last: (Vec2, f32),
    },
    /// These fingers make no gesture (they were on the HUD, or a pinch
    /// lost a finger): wait for all of them to lift.
    Ignore,
}

/// The touch recogniser: [`Touches`] in, [`TouchFrame`] out.
#[derive(Debug)]
pub struct TouchGestures {
    phase: Phase,
    /// The release of a tap, sent the frame after its press so both are
    /// seen (a mouse click spans two frames).
    pending_release: Option<MouseButton>,
}

impl Default for TouchGestures {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            pending_release: None,
        }
    }
}

impl TouchGestures {
    /// A gesture is in progress (or a tap's release is still due).
    pub fn busy(&self) -> bool {
        self.phase != Phase::Idle || self.pending_release.is_some()
    }

    /// A finger is held as the left button: a drag that may pan.
    pub fn dragging_left(&self) -> bool {
        matches!(
            self.phase,
            Phase::Drag {
                button: MouseButton::Left,
                ..
            }
        )
    }

    /// Advance one frame of `dt` seconds. `over_ui` is whether the
    /// pointer is over the HUD: fingers that touch it make no gesture.
    pub fn update(&mut self, touches: &Touches, dt: f32, over_ui: bool) -> TouchFrame {
        let mut out = TouchFrame {
            release: self.pending_release.take(),
            ..default()
        };
        let mut fingers: Vec<(u64, Vec2)> =
            touches.iter().map(|t| (t.id(), t.position())).collect();
        fingers.sort_by_key(|(id, _)| *id);
        let at = |id: u64| fingers.iter().find(|(i, _)| *i == id).map(|(_, p)| *p);
        // Where a finger that left was last, and whether the system took
        // it rather than the hand.
        let gone = |id: u64| {
            touches
                .get_released(id)
                .map(|t| (t.position(), false))
                .or_else(|| {
                    touches
                        .iter_just_canceled()
                        .find(|t| t.id() == id)
                        .map(|t| (t.position(), true))
                })
        };
        let pair = |fingers: &[(u64, Vec2)], keep: Option<u64>| {
            let a = keep.unwrap_or_else(|| fingers[0].0);
            let b = fingers.iter().map(|(i, _)| *i).find(|i| *i != a)?;
            Some((a, b))
        };
        let measure = |a: Vec2, b: Vec2| ((a + b) * 0.5, a.distance(b));

        match self.phase {
            Phase::Idle => {
                if fingers.is_empty() {
                    // A touch that began and ended within one frame.
                    if !over_ui
                        && let Some(t) = touches
                            .iter_just_released()
                            .find(|t| touches.just_pressed(t.id()))
                    {
                        self.tap(t.position(), &mut out);
                    }
                } else if over_ui {
                    self.phase = Phase::Ignore;
                } else if let Some((a, b)) = pair(&fingers, None) {
                    let (pa, pb) = (at(a).unwrap_or_default(), at(b).unwrap_or_default());
                    self.phase = Phase::Pinch {
                        a,
                        b,
                        last: measure(pa, pb),
                    };
                } else {
                    self.phase = Phase::Pending {
                        id: fingers[0].0,
                        start: fingers[0].1,
                        held: 0.0,
                    };
                }
            }
            Phase::Pending { id, start, held } => {
                let held = held + dt;
                if over_ui {
                    self.phase = Phase::Ignore;
                } else if let Some((a, b)) = pair(&fingers, Some(id)).filter(|_| at(id).is_some()) {
                    let (pa, pb) = (at(a).unwrap_or_default(), at(b).unwrap_or_default());
                    self.phase = Phase::Pinch {
                        a,
                        b,
                        last: measure(pa, pb),
                    };
                } else if let Some(pos) = at(id) {
                    if pos.distance(start) > TAP_SLOP {
                        // A drag: the press is where the finger went down.
                        out.cursor = Some(start);
                        out.press = Some(MouseButton::Left);
                        self.phase = Phase::Drag {
                            id,
                            button: MouseButton::Left,
                        };
                    } else if held >= LONG_PRESS_SECS {
                        out.cursor = Some(pos);
                        out.press = Some(MouseButton::Right);
                        out.long_press = true;
                        self.phase = Phase::Drag {
                            id,
                            button: MouseButton::Right,
                        };
                    } else {
                        self.phase = Phase::Pending { id, start, held };
                    }
                } else {
                    // Lifted before it decided: a tap, unless cancelled.
                    self.phase = Phase::Idle;
                    if let Some((pos, false)) = gone(id) {
                        self.tap(pos, &mut out);
                    }
                }
            }
            Phase::Drag { id, button } => {
                if let Some((a, b)) = pair(&fingers, Some(id)).filter(|_| at(id).is_some()) {
                    // A second finger: this was a pinch all along.
                    out.release = Some(button);
                    out.cancel = true;
                    let (pa, pb) = (at(a).unwrap_or_default(), at(b).unwrap_or_default());
                    self.phase = Phase::Pinch {
                        a,
                        b,
                        last: measure(pa, pb),
                    };
                } else if let Some(pos) = at(id) {
                    out.cursor = Some(pos);
                } else {
                    let (pos, cancelled) = gone(id).unzip();
                    out.cursor = pos;
                    out.release = Some(button);
                    out.cancel = cancelled.unwrap_or(false);
                    self.phase = Phase::Idle;
                }
            }
            Phase::Pinch { a, b, last } => match at(a).zip(at(b)) {
                Some((pa, pb)) => {
                    let now = measure(pa, pb);
                    if last.1 >= MIN_PINCH_DISTANCE && now.1 >= MIN_PINCH_DISTANCE {
                        out.pinch = Some(Pinch {
                            prev_centre: last.0,
                            prev_distance: last.1,
                            centre: now.0,
                            distance: now.1,
                        });
                    }
                    self.phase = Phase::Pinch { a, b, last: now };
                }
                None => self.phase = Phase::Ignore,
            },
            Phase::Ignore => {}
        }
        if self.phase == Phase::Ignore && fingers.is_empty() {
            self.phase = Phase::Idle;
        }
        out
    }

    fn tap(&mut self, at: Vec2, out: &mut TouchFrame) {
        out.cursor = Some(at);
        out.press = Some(MouseButton::Left);
        self.pending_release = Some(MouseButton::Left);
    }
}

/// The camera centre and world units per pixel after a pinch: the world
/// point that was under the fingers' old centre is under the new one,
/// with the fingers' spread scaling the zoom, within the zoom limits.
pub fn pinch_view(centre: Vec2, wpp: f32, screen: Vec2, pinch: Pinch) -> (Vec2, f32) {
    let anchor = screen_to_world(pinch.prev_centre, screen, centre, wpp);
    let new_wpp = (wpp * pinch.prev_distance / pinch.distance).clamp(MIN_WPP, MAX_WPP);
    let at = Vec2::new(
        pinch.centre.x - screen.x * 0.5,
        screen.y * 0.5 - pinch.centre.y,
    );
    (anchor - at * new_wpp, new_wpp)
}

/// The camera centre that puts world point `anchor` under screen position
/// `finger`: a dragged canvas stays under the finger however far it went.
pub fn pan_to_finger(anchor: Vec2, finger: Vec2, screen: Vec2, wpp: f32) -> Vec2 {
    anchor - Vec2::new(finger.x - screen.x * 0.5, screen.y * 0.5 - finger.y) * wpp
}

/// The touch state the canvas and the HUD share.
#[derive(Resource, Default)]
pub struct TouchState {
    /// A touch was seen: the HUD shows the touch tools.
    pub seen: bool,
    /// Select mode: gestures act with `Shift` held (see the module docs).
    pub select: bool,
    gestures: TouchGestures,
    pinch: Option<Pinch>,
    /// The finger drags as the left button, so it may pan.
    left_drag: bool,
    /// The `Shift` key is held by us, not the keyboard.
    shift_held: bool,
}

/// Feed [`TouchState`]'s recogniser with this frame's touches and apply
/// the result as mouse input: the window's cursor, the buttons, and (in
/// Select mode) `Shift`. Runs after Bevy's input systems, before the
/// canvas reads them.
#[allow(clippy::too_many_arguments)]
pub fn touch_input_system(
    touches: Res<Touches>,
    time: Res<Time>,
    ui_pointer: Option<Res<UiPointerState>>,
    mut state: ResMut<TouchState>,
    mut buttons: ResMut<ButtonInput<MouseButton>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    pointer: Option<ResMut<CanvasPointer>>,
    boxed: Option<ResMut<BoxSelect>>,
) {
    if touches.any_just_pressed() {
        state.seen = true;
    }
    let over_ui = ui_pointer.is_some_and(|p| p.over_egui);
    let frame = state.gestures.update(&touches, time.delta_secs(), over_ui);
    state.pinch = frame.pinch;
    // Shift, held from the first touch of a gesture to its release.
    let want_shift = state.select && state.gestures.busy();
    if want_shift && !keys.pressed(KeyCode::ShiftLeft) {
        keys.press(KeyCode::ShiftLeft);
        state.shift_held = true;
    } else if !want_shift && state.shift_held {
        keys.release(KeyCode::ShiftLeft);
        state.shift_held = false;
    }
    state.left_drag = state.gestures.dragging_left();

    if let Some(button) = frame.release {
        buttons.release(button);
    }
    if frame.cancel {
        // Nothing that was begun by the cancelled press goes on.
        if let Some(mut pointer) = pointer {
            pointer.press = None;
        }
        if let Some(mut boxed) = boxed {
            *boxed = BoxSelect::default();
        }
    }
    if let Some(at) = frame.cursor
        && let Ok(mut window) = windows.single_mut()
    {
        window.set_cursor_position(Some(at));
    }
    if let Some(button) = frame.press {
        buttons.press(button);
    }
}

/// A one-finger drag that started on empty canvas (or on a part that
/// cannot move) pans the view, the canvas following the finger. Runs
/// after the pointer system, which has by then decided whether the press
/// moves a part or draws a wire instead.
pub fn touch_pan_system(
    state: Res<TouchState>,
    pointer: Res<CanvasPointer>,
    cursor: Res<CanvasCursor>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut cameras: Query<(&Projection, &mut Transform), With<MainCamera>>,
    mut anchor: Local<Option<Vec2>>,
) -> Result {
    let panning = state.left_drag
        && pointer.press.is_some_and(|p| {
            p.button == MouseButton::Left && p.moved && !p.dragging && !p.wire && !p.cancelled
        });
    let (Some(press), Some(finger), true) = (pointer.press, cursor.screen, panning) else {
        *anchor = None;
        return Ok(());
    };
    let window = windows.single()?;
    let (projection, mut transform) = cameras.single_mut()?;
    let Projection::Orthographic(ortho) = projection else {
        return Ok(());
    };
    let screen = window.size();
    let wpp = world_per_pixel(ortho, screen.y);
    let anchor = *anchor.get_or_insert_with(|| {
        screen_to_world(press.start, screen, transform.translation.truncate(), wpp)
    });
    let centre = pan_to_finger(anchor, finger, screen, wpp);
    transform.translation.x = centre.x;
    transform.translation.y = centre.y;
    Ok(())
}

/// Pinch zoom and two-finger pan.
pub fn touch_pinch_system(
    mut state: ResMut<TouchState>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut cameras: Query<(&mut Projection, &mut Transform), With<MainCamera>>,
) -> Result {
    let Some(pinch) = state.pinch.take() else {
        return Ok(());
    };
    let window = windows.single()?;
    let (mut projection, mut transform) = cameras.single_mut()?;
    let Projection::Orthographic(ortho) = projection.as_mut() else {
        return Ok(());
    };
    let screen = window.size();
    let wpp = world_per_pixel(ortho, screen.y);
    let (centre, new_wpp) = pinch_view(transform.translation.truncate(), wpp, screen, pinch);
    transform.translation.x = centre.x;
    transform.translation.y = centre.y;
    ortho.scale = scale_for_wpp(ortho, screen.y, new_wpp);
    Ok(())
}

/// Touch gestures on the canvas while `state` is current.
pub struct TouchPlugin<S: States>(pub S);

impl<S: States> Plugin for TouchPlugin<S> {
    fn build(&self, app: &mut App) {
        app.init_resource::<TouchState>()
            .add_systems(
                PreUpdate,
                touch_input_system
                    .after(InputSystems)
                    .run_if(in_state(self.0.clone())),
            )
            .add_systems(
                Update,
                (touch_pan_system, touch_pinch_system)
                    .after(canvas_pointer_system)
                    .run_if(in_state(self.0.clone())),
            );
    }
}

/// The touch tools' HUD card: Move, Wire and Select, shown once a finger
/// has touched the screen. Move is the plain tool; Wire is the editor's
/// wire tool, Select is [`TouchState::select`].
pub fn touch_tools_card_system(
    mut contexts: bevy_egui::EguiContexts,
    theme: Res<crate::theme::Theme>,
    mut state: ResMut<TouchState>,
    editor: Option<ResMut<crate::editor::EditorState>>,
) -> Result {
    use bevy_egui::egui;
    if !state.seen {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?;
    if !crate::ui_style::workshop_fonts_ready(ctx) {
        return Ok(());
    }
    let Some(mut editor) = editor else {
        return Ok(());
    };
    let palette = theme.palette;
    let layout = crate::editor::hud::hud_layout(ctx);
    let wire = editor.connection_mode;
    let select = state.select && !wire;
    let mut pick = None;
    egui::Area::new(egui::Id::new("hud_touch_tools"))
        .fixed_pos({
            let rect = layout.touch_tools_rect();
            egui::pos2(rect.min.x, rect.min.y)
        })
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (label, on, tool) in [
                    ("Move", !wire && !select, 0),
                    ("Wire", wire, 1),
                    ("Select", select, 2),
                ] {
                    if crate::ui_style::chunky_button(ui, &palette, label, on).clicked() {
                        pick = Some(tool);
                    }
                }
            });
        });
    if let Some(tool) = pick {
        state.select = tool == 2;
        if editor.connection_mode != (tool == 1) {
            editor.connection_mode = tool == 1;
            editor.selected_gate_type = None;
            editor.clear_connection();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::touch::{TouchInput, TouchPhase, touch_screen_input_system};

    const FRAME: f32 = 1.0 / 60.0;

    /// A device: [`Touches`] kept by Bevy's own input system, a frame at
    /// a time.
    struct Hand {
        app: App,
        gestures: TouchGestures,
        window: Entity,
    }

    impl Hand {
        fn new() -> Self {
            let mut app = App::new();
            app.add_message::<TouchInput>()
                .init_resource::<Touches>()
                .add_systems(Update, touch_screen_input_system);
            let window = app.world_mut().spawn_empty().id();
            Self {
                app,
                gestures: TouchGestures::default(),
                window,
            }
        }

        fn event(&mut self, phase: TouchPhase, id: u64, position: Vec2) {
            self.app.world_mut().write_message(TouchInput {
                phase,
                position,
                window: self.window,
                force: None,
                id,
            });
        }

        fn down(&mut self, id: u64, at: Vec2) {
            self.event(TouchPhase::Started, id, at);
        }
        fn move_to(&mut self, id: u64, at: Vec2) {
            self.event(TouchPhase::Moved, id, at);
        }
        fn up(&mut self, id: u64, at: Vec2) {
            self.event(TouchPhase::Ended, id, at);
        }
        fn cancel(&mut self, id: u64, at: Vec2) {
            self.event(TouchPhase::Canceled, id, at);
        }

        /// The frame: what the events did, then the recogniser's answer.
        fn frame(&mut self) -> TouchFrame {
            self.frame_over(FRAME, false)
        }

        fn frame_over(&mut self, dt: f32, over_ui: bool) -> TouchFrame {
            self.app.update();
            self.gestures
                .update(self.app.world().resource::<Touches>(), dt, over_ui)
        }

        fn frames(&mut self, n: usize) -> Vec<TouchFrame> {
            (0..n).map(|_| self.frame()).collect()
        }
    }

    fn quiet(frames: &[TouchFrame]) -> bool {
        frames.iter().all(|f| *f == TouchFrame::default())
    }

    #[test]
    fn a_tap_is_a_left_click_over_two_frames() {
        let mut hand = Hand::new();
        let at = Vec2::new(120.0, 80.0);
        hand.down(1, at);
        assert!(quiet(&[hand.frame()]), "a finger down alone clicks nothing");
        hand.up(1, at);
        let press = hand.frame();
        assert_eq!(press.press, Some(MouseButton::Left));
        assert_eq!(press.cursor, Some(at));
        assert_eq!(press.release, None);
        let release = hand.frame();
        assert_eq!(release.release, Some(MouseButton::Left));
        assert_eq!(release.press, None);
        assert!(!hand.gestures.busy());
        assert!(quiet(&hand.frames(3)));
    }

    #[test]
    fn a_touch_that_begins_and_ends_in_one_frame_is_a_tap() {
        let mut hand = Hand::new();
        hand.down(1, Vec2::new(5.0, 5.0));
        hand.up(1, Vec2::new(5.0, 5.0));
        assert_eq!(hand.frame().press, Some(MouseButton::Left));
        assert_eq!(hand.frame().release, Some(MouseButton::Left));
    }

    #[test]
    fn a_drag_presses_where_the_finger_went_down_then_follows_it() {
        let mut hand = Hand::new();
        let start = Vec2::new(100.0, 100.0);
        hand.down(1, start);
        hand.frame();
        // Inside the slop nothing happens.
        hand.move_to(1, start + Vec2::new(TAP_SLOP - 1.0, 0.0));
        assert!(quiet(&[hand.frame()]));
        // Past it, the press is at the start of the touch.
        hand.move_to(1, start + Vec2::new(30.0, 0.0));
        let drag = hand.frame();
        assert_eq!(drag.press, Some(MouseButton::Left));
        assert_eq!(drag.cursor, Some(start));
        assert!(hand.gestures.dragging_left());
        // Then the cursor is the finger.
        hand.move_to(1, start + Vec2::new(60.0, 10.0));
        let follow = hand.frame();
        assert_eq!(follow.cursor, Some(start + Vec2::new(60.0, 10.0)));
        assert_eq!(follow.press, None);
        // Lifting releases at the last position, and clicks nothing more.
        hand.up(1, start + Vec2::new(60.0, 10.0));
        let end = hand.frame();
        assert_eq!(end.release, Some(MouseButton::Left));
        assert_eq!(end.cursor, Some(start + Vec2::new(60.0, 10.0)));
        assert!(!end.cancel);
        assert!(!hand.gestures.busy());
        assert!(quiet(&hand.frames(3)));
    }

    #[test]
    fn a_long_press_is_a_right_press_and_its_drag_is_a_right_drag() {
        let mut hand = Hand::new();
        let at = Vec2::new(200.0, 200.0);
        hand.down(1, at);
        // Held still: nothing until the time is up.
        let mut frames = 0;
        let pressed = loop {
            let f = hand.frame();
            frames += 1;
            assert!(frames < 100, "a long press never came");
            if f.press.is_some() {
                break f;
            }
            assert!(quiet(&[f]));
        };
        assert!(frames as f32 * FRAME >= LONG_PRESS_SECS);
        assert!(frames as f32 * FRAME < LONG_PRESS_SECS + 2.0 * FRAME);
        assert_eq!(pressed.press, Some(MouseButton::Right));
        assert_eq!(pressed.cursor, Some(at));
        assert!(pressed.long_press);
        // Dragging on moves the held part: the cursor follows, right held.
        hand.move_to(1, at + Vec2::new(50.0, 0.0));
        let f = hand.frame();
        assert_eq!(f.cursor, Some(at + Vec2::new(50.0, 0.0)));
        assert_eq!(f.press, None);
        assert!(!hand.gestures.dragging_left(), "a held part does not pan");
        hand.up(1, at + Vec2::new(50.0, 0.0));
        assert_eq!(hand.frame().release, Some(MouseButton::Right));
    }

    #[test]
    fn a_finger_that_moves_before_the_time_is_up_is_not_a_long_press() {
        let mut hand = Hand::new();
        let at = Vec2::new(50.0, 50.0);
        hand.down(1, at);
        hand.frame_over(LONG_PRESS_SECS * 0.8, false);
        hand.move_to(1, at + Vec2::new(40.0, 0.0));
        let f = hand.frame_over(LONG_PRESS_SECS * 0.8, false);
        assert_eq!(f.press, Some(MouseButton::Left));
        // Held long after the move: still the same drag.
        assert!(
            hand.frames(100)
                .iter()
                .all(|f| f.press.is_none() && !f.long_press)
        );
    }

    #[test]
    fn two_fingers_make_a_pinch_and_no_click() {
        let mut hand = Hand::new();
        hand.down(1, Vec2::new(100.0, 200.0));
        hand.down(2, Vec2::new(300.0, 200.0));
        assert!(
            quiet(&[hand.frame()]),
            "the start of a pinch is not a click"
        );
        // Spread: the centre stays, the distance doubles.
        hand.move_to(1, Vec2::new(0.0, 200.0));
        hand.move_to(2, Vec2::new(400.0, 200.0));
        let f = hand.frame();
        let pinch = f.pinch.expect("a pinch");
        assert_eq!(f.press, None);
        assert_eq!(pinch.prev_centre, Vec2::new(200.0, 200.0));
        assert_eq!(pinch.prev_distance, 200.0);
        assert_eq!(pinch.centre, Vec2::new(200.0, 200.0));
        assert_eq!(pinch.distance, 400.0);
        // The next frame measures from this one.
        hand.move_to(1, Vec2::new(0.0, 250.0));
        hand.move_to(2, Vec2::new(400.0, 250.0));
        let pinch = hand.frame().pinch.unwrap();
        assert_eq!(pinch.prev_distance, 400.0);
        assert_eq!(pinch.centre, Vec2::new(200.0, 250.0));
        // Lifting one finger ends it; the other makes no tap or drag,
        // however it moves.
        hand.up(1, Vec2::new(0.0, 250.0));
        let ends = hand.frame();
        assert!(ends.pinch.is_none() && ends.press.is_none());
        hand.move_to(2, Vec2::new(300.0, 400.0));
        assert!(quiet(&[hand.frame()]));
        hand.up(2, Vec2::new(300.0, 400.0));
        assert!(quiet(&hand.frames(2)));
        assert!(!hand.gestures.busy());
        // Then a new touch starts afresh.
        hand.down(3, Vec2::ZERO);
        hand.up(3, Vec2::ZERO);
        assert_eq!(hand.frame().press, Some(MouseButton::Left));
    }

    #[test]
    fn a_second_finger_cancels_a_drag_in_progress() {
        let mut hand = Hand::new();
        hand.down(1, Vec2::new(100.0, 100.0));
        hand.frame();
        hand.move_to(1, Vec2::new(150.0, 100.0));
        assert_eq!(hand.frame().press, Some(MouseButton::Left));
        hand.move_to(1, Vec2::new(180.0, 100.0));
        hand.frame();
        hand.down(2, Vec2::new(300.0, 100.0));
        let f = hand.frame();
        assert_eq!(f.release, Some(MouseButton::Left));
        assert!(f.cancel, "the press must not click");
        assert!(!hand.gestures.dragging_left());
        hand.move_to(2, Vec2::new(340.0, 100.0));
        assert!(hand.frame().pinch.is_some());
    }

    #[test]
    fn fingers_on_the_hud_make_no_gesture() {
        let mut hand = Hand::new();
        hand.down(1, Vec2::new(10.0, 10.0));
        hand.frame_over(FRAME, false);
        // The HUD takes the touch a frame later (egui's state lags).
        hand.move_to(1, Vec2::new(90.0, 10.0));
        let f = hand.frame_over(FRAME, true);
        assert!(quiet(&[f]));
        hand.move_to(1, Vec2::new(200.0, 10.0));
        assert!(quiet(&[hand.frame_over(FRAME, false)]));
        hand.up(1, Vec2::new(200.0, 10.0));
        assert!(quiet(&hand.frames(2)));
        // A tap on the HUD, seen only as it ends, is no click either.
        hand.down(2, Vec2::new(10.0, 10.0));
        hand.frame_over(FRAME, false);
        hand.up(2, Vec2::new(10.0, 10.0));
        let f = hand.frame_over(FRAME, true);
        assert!(f.press.is_none());
        assert!(quiet(&hand.frames(2)));
    }

    #[test]
    fn a_cancelled_touch_is_not_a_tap_and_releases_a_drag_as_cancelled() {
        let mut hand = Hand::new();
        hand.down(1, Vec2::new(10.0, 10.0));
        hand.frame();
        hand.cancel(1, Vec2::new(10.0, 10.0));
        assert!(quiet(&hand.frames(3)));
        hand.down(2, Vec2::new(10.0, 10.0));
        hand.frame();
        hand.move_to(2, Vec2::new(80.0, 10.0));
        hand.frame();
        hand.cancel(2, Vec2::new(80.0, 10.0));
        let f = hand.frame();
        assert_eq!(f.release, Some(MouseButton::Left));
        assert!(f.cancel);
    }

    #[test]
    fn a_pinch_keeps_the_world_under_the_fingers_and_scales_the_zoom() {
        let screen = Vec2::new(800.0, 600.0);
        let (centre, wpp) = (Vec2::new(40.0, -30.0), 2.0);
        let pinch = Pinch {
            prev_centre: Vec2::new(300.0, 200.0),
            prev_distance: 100.0,
            centre: Vec2::new(340.0, 230.0),
            distance: 200.0,
        };
        let (c, w) = pinch_view(centre, wpp, screen, pinch);
        // Fingers twice as far apart: twice as close to the canvas.
        assert!((w - 1.0).abs() < 1e-5);
        // The world point under the old centre is under the new one.
        let before = screen_to_world(pinch.prev_centre, screen, centre, wpp);
        let after = screen_to_world(pinch.centre, screen, c, w);
        assert!((before - after).length() < 1e-3);
        // Pinching in zooms out, within the limits.
        let (_, w) = pinch_view(
            centre,
            wpp,
            screen,
            Pinch {
                distance: 50.0,
                ..pinch
            },
        );
        assert!((w - 4.0).abs() < 1e-5);
        let (_, w) = pinch_view(
            centre,
            MAX_WPP,
            screen,
            Pinch {
                distance: 1.0,
                ..pinch
            },
        );
        assert_eq!(w, MAX_WPP);
        let (_, w) = pinch_view(
            centre,
            MIN_WPP,
            screen,
            Pinch {
                distance: 10_000.0,
                ..pinch
            },
        );
        assert_eq!(w, MIN_WPP);
        // No spread, only a move, is a pan.
        let slide = Pinch {
            distance: pinch.prev_distance,
            ..pinch
        };
        let (c, w) = pinch_view(centre, wpp, screen, slide);
        assert_eq!(w, wpp);
        assert!((c - (centre - Vec2::new(40.0, -30.0) * wpp)).length() < 1e-3);
    }

    #[test]
    fn a_pan_keeps_the_world_point_under_the_finger() {
        let screen = Vec2::new(800.0, 600.0);
        let wpp = 1.5;
        let centre = Vec2::new(10.0, 20.0);
        let start = Vec2::new(400.0, 300.0);
        let anchor = screen_to_world(start, screen, centre, wpp);
        // Where it started, the view has not moved.
        assert!((pan_to_finger(anchor, start, screen, wpp) - centre).length() < 1e-4);
        // Dragged right and down, the view moves left and up in the world.
        let finger = start + Vec2::new(100.0, 50.0);
        let moved = pan_to_finger(anchor, finger, screen, wpp);
        assert!((moved - (centre + Vec2::new(-150.0, 75.0))).length() < 1e-3);
        assert!((screen_to_world(finger, screen, moved, wpp) - anchor).length() < 1e-3);
    }
}
