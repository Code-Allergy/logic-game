//! The terminal part: its kind in both save formats, what it shows built
//! from the bytes it sends (through the memory probe, on the threadless
//! and the threaded runtimes), bytes pushed into it from the app, and its
//! text kept across an edit and cleared by a reset.

use super::*;
use crate::sim::source;
use crate::sim::visuals::ScreenPicture;
use crate::sim::{SimulationVisualsPlugin, kind};

fn terminal(cols: u16, rows: u16) -> GateKind {
    GateKind::Terminal {
        cols,
        rows,
        scale: 1,
    }
}

/// The text the (only) terminal's picture shows.
fn shown(app: &mut App) -> String {
    let mut q = app.world_mut().query::<&ScreenPicture>();
    let mut ttys = q.iter(app.world()).filter_map(|p| p.tty.as_ref());
    let tty = ttys.next().expect("a terminal's picture");
    assert!(ttys.next().is_none(), "one terminal");
    tty.tty.text()
}

/// An echo built from parts: the terminal's `rx` wired to its `tx`, and
/// `rx_ready AND Take` to `tx_write` and `rx_take`.
fn echo(app: &mut App) -> Entity {
    let t = create_gate(app, terminal(20, 4), "Tty");
    let take = create_gate(app, GateKind::Input { w: 1 }, "Take");
    let and = create_gate(app, GateKind::And { w: 1 }, "Send");
    create_wire(app, t, 0, t, 0);
    create_wire(app, t, 1, and, 0);
    create_wire(app, take, 0, and, 1);
    create_wire(app, and, 0, t, 1);
    create_wire(app, and, 0, t, 2);
    t
}

#[test]
fn a_terminal_round_trips_through_both_formats() {
    // Every field has a default.
    let k: GateKind = serde_json::from_str(r#"{"type": "Terminal"}"#).unwrap();
    assert_eq!(k, terminal(80, 25));
    assert_eq!(k.check(), Ok(()));
    let wide: GateKind =
        serde_json::from_str(r#"{"type": "Terminal", "cols": 40, "rows": 12, "scale": 2}"#)
            .unwrap();
    assert_eq!(
        wide,
        GateKind::Terminal {
            cols: 40,
            rows: 12,
            scale: 2
        }
    );
    assert!(terminal(200, 25).check().is_err());
    assert!(terminal(80, 2).check().is_err());
    // Version 6: a terminal has no width, and every field may be left out.
    let text = r#"{
  "format": "gatequest-workspace",
  "version": 6,
  "root": "main",
  "circuits": [
    {
      "name": "main",
      "nodes": [
        {"name": "t", "type": "Terminal", "cols": 32, "rows": 8, "at": [0, 0]},
        {"name": "u", "type": "Terminal", "at": [0, 400]}
      ],
      "wires": []
    }
  ]
}
"#;
    let file = source::parse(text).unwrap();
    assert_eq!(source::to_text(&file), text, "canonical");
    let expanded = source::expand(&file, "workspaces/tty", &Default::default()).unwrap();
    let kinds: Vec<GateKind> = expanded
        .workspace
        .root
        .nodes
        .iter()
        .map(|n| n.kind.clone())
        .collect();
    assert!(kinds.contains(&terminal(32, 8)), "{kinds:?}");
    assert!(kinds.contains(&terminal(80, 25)), "{kinds:?}");
    // The simulator's node.
    assert_eq!(
        k.to_netlist(),
        Some(logi_sim::netlist::NodeKind::Terminal {
            tx_bits: kind::TERMINAL_TX_BITS,
            rx_bits: kind::TERMINAL_RX_BITS
        })
    );
    assert_eq!(k.input_pin_names(), &["tx", "tx_write", "rx_take"]);
    assert_eq!(k.output_pin_names(), &["rx", "rx_ready"]);
}

/// Let the engine take in every edit (the threaded one compiles on its
/// own thread).
fn current(app: &mut App) {
    app.world_mut()
        .resource_mut::<SimBridge>()
        .wait_until_current(Duration::from_secs(10));
    app.update();
}

/// Run frames, the simulation running, until the terminal shows `want`.
fn wait_shown(app: &mut App, want: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        app.world().resource::<SimBridge>().step(16);
        app.update();
        app.world().resource::<SimBridge>().request_screens();
        app.update();
        let got = shown(app);
        if got == want {
            return;
        }
        assert!(Instant::now() < deadline, "shows {got:?}, not {want:?}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn echo_shows_what_is_pushed(runtime: SimRuntime) {
    let mut app = app_with(runtime);
    app.add_plugins(SimulationVisualsPlugin);
    let t = echo(&mut app);
    set_input(&mut app, "Take", 1);
    current(&mut app);
    wait_shown(&mut app, "");
    assert!(
        app.world()
            .resource::<SimBridge>()
            .push_bytes(t, b"hello\r\n$ ")
    );
    wait_shown(&mut app, "hello\n$");
    // A gate that is not a terminal takes no bytes.
    let take = gate(&mut app, "Take");
    assert!(!app.world().resource::<SimBridge>().push_bytes(take, b"x"));
    // An unrelated edit keeps the terminal's state, and its text.
    create_gate(&mut app, GateKind::Not { w: 1 }, "unrelated");
    current(&mut app);
    wait_shown(&mut app, "hello\n$");
    // More bytes go on from there.
    app.world().resource::<SimBridge>().push_bytes(t, b"ls");
    wait_shown(&mut app, "hello\n$ ls");
    // A reset clears it.
    app.world().resource::<SimBridge>().reset();
    wait_shown(&mut app, "");
    app.world().resource::<SimBridge>().push_bytes(t, b"hi");
    wait_shown(&mut app, "hi");
    // Even when the circuit sent more after the reset than before it by
    // the time the screen is read again: none of the old text stays.
    let bridge = app.world().resource::<SimBridge>();
    bridge.reset();
    bridge.push_bytes(t, b"0123456789");
    bridge.step(100);
    wait_shown(&mut app, "0123456789");
}

/// A new scale, or a new size, rebuilds the terminal's tile: what it
/// shows stays, though its ring no longer holds all of it.
#[test]
fn a_terminal_keeps_its_text_across_a_new_scale_or_size() {
    let mut app = app_with(SimRuntime::Threadless);
    app.add_plugins(SimulationVisualsPlugin);
    let t = echo(&mut app);
    set_input(&mut app, "Take", 1);
    current(&mut app);
    // A header on the first row, kept by a scroll region below it, then
    // 11 000 bytes, more than the ring's 8 KiB, read as they come: the
    // ring alone no longer has the header.
    let mut text = b"header\x1b[2;4r\x1b[2;1H".to_vec();
    for k in 0..1000 {
        text.extend(format!("line {k:4}\r\n").bytes());
    }
    text.extend(b"end");
    let mut want = crate::sim::teletype::Teletype::new(20, 4);
    want.feed(&text);
    app.world().resource::<SimBridge>().push_bytes(t, &text);
    let deadline = Instant::now() + Duration::from_secs(30);
    while shown(&mut app) != want.text() {
        assert!(Instant::now() < deadline, "shows {:?}", shown(&mut app));
        app.world().resource::<SimBridge>().step(2000);
        app.update();
        app.world().resource::<SimBridge>().request_screens();
        app.update();
    }
    let set_kind = |app: &mut App, kind: GateKind| {
        app.world_mut().get_mut::<GateType>(t).unwrap().kind = kind;
        for _ in 0..3 {
            app.update();
            app.world().resource::<SimBridge>().request_screens();
        }
        app.update();
    };
    set_kind(
        &mut app,
        GateKind::Terminal {
            cols: 20,
            rows: 4,
            scale: 2,
        },
    );
    assert_eq!(shown(&mut app), want.text(), "a new scale");
    set_kind(
        &mut app,
        GateKind::Terminal {
            cols: 30,
            rows: 6,
            scale: 2,
        },
    );
    assert_eq!(shown(&mut app), want.text(), "a bigger size");
}

/// The ring overran while a title (OSC) was being read: the gap marker
/// and what follows it still show.
#[test]
fn a_gap_cuts_off_an_unfinished_sequence() {
    use crate::sim::visuals::TerminalView;
    let ring = 1usize << kind::TERMINAL_TX_BITS;
    let mut mem = vec![0u64; 2 * ring];
    let mut sent = 0usize;
    let mut send = |mem: &mut Vec<u64>, bytes: &[u8]| {
        for &b in bytes {
            mem[sent % ring] = u64::from(b);
            sent += 1;
        }
        mem[ring] = sent as u64;
    };
    let mut view = TerminalView::new(&terminal(20, 4)).unwrap();
    send(&mut mem, b"before\x1b]window title");
    view.update(Some(&mem), 0);
    // More than the ring holds (NULs show nothing), then "after".
    send(&mut mem, &vec![0; ring]);
    send(&mut mem, b"after");
    view.update(Some(&mem), 0);
    assert_eq!(view.tty.text(), "before\n[...]\nafter");
}

#[test]
fn an_echo_shows_what_is_pushed_threadless() {
    echo_shows_what_is_pushed(SimRuntime::Threadless);
}

#[test]
fn an_echo_shows_what_is_pushed_threaded() {
    echo_shows_what_is_pushed(SimRuntime::Threaded);
}

// ─────────────────────────────────────────────────────────────────────────────
// Keyboard capture (`sim::terminal_input`)
// ─────────────────────────────────────────────────────────────────────────────

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardFocusLost, KeyboardInput};

use crate::sim::history::UndoHistory;
use crate::sim::keybind::{HeldKeys, key_binding_system};
use crate::sim::systems::CanvasCursor;
use crate::sim::terminal_input::{
    CaptureChanged, KeyboardCapture, terminal_click_system, terminal_ime_system,
    terminal_keys_system,
};

/// The echo, with the keyboard systems as the game has them, running.
fn keyboard_app() -> (App, Entity) {
    let mut app = app();
    app.add_plugins(bevy::input::InputPlugin)
        .add_plugins(SimulationVisualsPlugin)
        .init_resource::<HeldKeys>()
        .init_resource::<KeyboardCapture>()
        .init_resource::<CanvasCursor>()
        .add_message::<CaptureChanged>()
        .add_message::<bevy::window::Ime>()
        .add_message::<KeyboardFocusLost>()
        .add_systems(
            PreUpdate,
            (
                terminal_keys_system,
                terminal_ime_system,
                key_binding_system,
            )
                .chain()
                .after(bevy::input::InputSystems),
        )
        .add_systems(PostUpdate, terminal_click_system);
    app.world_mut()
        .spawn((Window::default(), bevy::window::PrimaryWindow));
    let t = echo(&mut app);
    set_input(&mut app, "Take", 1);
    app.world_mut()
        .resource_mut::<SimBridge>()
        .set_running(true);
    current(&mut app);
    (app, t)
}

fn press(app: &mut App, code: KeyCode, key: Key, text: Option<&str>) {
    let window = app.world_mut().spawn_empty().id();
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(KeyboardInput {
            key_code: code,
            logical_key: key.clone(),
            state,
            text: (state == ButtonState::Pressed)
                .then(|| text.map(Into::into))
                .flatten(),
            repeat: false,
            window,
        });
    }
}

fn type_text(app: &mut App, text: &str) {
    for c in text.chars() {
        let s = c.to_string();
        press(
            app,
            KeyCode::KeyA,
            Key::Character(s.as_str().into()),
            Some(&s),
        );
    }
}

/// A left click at the middle of `entity`, or on empty canvas.
fn click(app: &mut App, on: Option<Entity>) {
    let at = on.map_or(Vec2::new(-5000.0, -5000.0), |e| {
        app.world()
            .get::<Transform>(e)
            .unwrap()
            .translation
            .truncate()
    });
    app.world_mut().resource_mut::<CanvasCursor>().world = Some(at);
    let window = app.world_mut().spawn_empty().id();
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut()
            .write_message(bevy::input::mouse::MouseButtonInput {
                button: MouseButton::Left,
                state,
                window,
            });
        app.update();
    }
}

fn captured(app: &App) -> Option<Entity> {
    app.world().resource::<KeyboardCapture>().terminal
}

#[test]
fn a_click_captures_the_keyboard_and_typing_reaches_the_circuit() {
    let (mut app, t) = keyboard_app();
    // Typed before capture: nothing goes to the terminal.
    type_text(&mut app, "no");
    app.update();
    click(&mut app, Some(t));
    assert_eq!(captured(&app), Some(t));
    type_text(&mut app, "ls -l");
    press(&mut app, KeyCode::Enter, Key::Enter, None);
    type_text(&mut app, "x");
    press(&mut app, KeyCode::Backspace, Key::Backspace, None);
    app.update();
    // A bare echo sends Enter back as CR: back to column 0, where the `x`
    // lands on the `l` (a shell echoes CR LF). DEL shows as nothing.
    wait_shown(&mut app, "xs -l");
    assert_eq!(app.world().resource::<KeyboardCapture>().sent, 8);
}

/// Keys typed just before the click that captures (in the same frame, or
/// the frame before) are the editor's: none reach the terminal.
#[test]
fn keys_typed_before_the_capturing_click_are_not_sent() {
    let (mut app, t) = keyboard_app();
    type_text(&mut app, "ab");
    click(&mut app, Some(t));
    assert_eq!(captured(&app), Some(t));
    let (mut app2, t2) = keyboard_app();
    type_text(&mut app2, "cd");
    app2.update();
    type_text(&mut app2, "ef");
    click(&mut app2, Some(t2));
    for app in [&mut app, &mut app2] {
        app.update();
        assert_eq!(app.world().resource::<KeyboardCapture>().sent, 0);
    }
    // What is typed after it is.
    type_text(&mut app, "g");
    app.update();
    assert_eq!(app.world().resource::<KeyboardCapture>().sent, 1);
    wait_shown(&mut app, "g");
    assert!(!shown(&mut app).contains('a'), "{}", shown(&mut app));
}

fn ime_enabled(app: &mut App) -> bool {
    let mut q = app
        .world_mut()
        .query_filtered::<&Window, With<bevy::window::PrimaryWindow>>();
    q.single(app.world()).unwrap().ime_enabled
}

/// The input method is on while a terminal has the keyboard (composed text
/// comes as a commit), and off again after; a commit of what a key event
/// of the same frame typed is not sent twice.
#[test]
fn the_input_method_is_on_while_captured() {
    let (mut app, t) = keyboard_app();
    assert!(!ime_enabled(&mut app));
    click(&mut app, Some(t));
    assert!(ime_enabled(&mut app));
    let window = app.world_mut().spawn_empty().id();
    // Composed: only a commit.
    app.world_mut().write_message(bevy::window::Ime::Commit {
        window,
        value: "日本".into(),
    });
    app.update();
    assert_eq!(
        app.world().resource::<KeyboardCapture>().sent,
        "日本".len() as u64
    );
    // A plain key, and the same text committed with it: once.
    press(
        &mut app,
        KeyCode::KeyA,
        Key::Character("a".into()),
        Some("a"),
    );
    app.world_mut().write_message(bevy::window::Ime::Commit {
        window,
        value: "a".into(),
    });
    app.update();
    assert_eq!(
        app.world().resource::<KeyboardCapture>().sent,
        "日本".len() as u64 + 1
    );
    click(&mut app, None);
    assert_eq!(captured(&app), None);
    assert!(!ime_enabled(&mut app), "back as it was");
}

/// A click on the interface (a panel, a button) is a click outside: the
/// keyboard comes back, even where a panel lies over the terminal, and
/// such a click never takes it.
#[test]
fn a_click_on_the_interface_gives_the_keyboard_back() {
    let (mut app, t) = keyboard_app();
    app.init_resource::<crate::UiPointerState>();
    click(&mut app, Some(t));
    assert_eq!(captured(&app), Some(t));
    app.world_mut()
        .resource_mut::<crate::UiPointerState>()
        .over_egui = true;
    click(&mut app, Some(t));
    assert_eq!(captured(&app), None, "released");
    click(&mut app, Some(t));
    assert_eq!(captured(&app), None, "not taken through the interface");
    app.world_mut()
        .resource_mut::<crate::UiPointerState>()
        .over_egui = false;
    click(&mut app, Some(t));
    assert_eq!(captured(&app), Some(t));
}

/// The keyboard systems as the game orders them, with the pointer read
/// from a real window and camera (800x600, the world's origin at the
/// middle) in Update, and an interface whose panel covers the screen's
/// left quarter, judged in PostUpdate as the interface's pass is, before
/// the click is.
fn pointer_app() -> (App, Entity) {
    use crate::sim::systems::canvas_cursor_system;
    fn panel_system(cursor: Res<CanvasCursor>, mut ui: ResMut<crate::UiPointerState>) {
        ui.over_egui = cursor.screen.is_some_and(|p| p.x < PANEL_RIGHT);
    }
    let mut app = app();
    app.add_plugins(bevy::input::InputPlugin)
        .add_plugins(SimulationVisualsPlugin)
        .init_resource::<HeldKeys>()
        .init_resource::<KeyboardCapture>()
        .init_resource::<CanvasCursor>()
        .add_message::<CaptureChanged>()
        .add_message::<bevy::window::Ime>()
        .add_message::<KeyboardFocusLost>()
        .add_systems(
            PreUpdate,
            (
                terminal_keys_system,
                terminal_ime_system,
                key_binding_system,
            )
                .chain()
                .after(bevy::input::InputSystems),
        )
        .init_resource::<crate::UiPointerState>()
        .add_systems(Update, canvas_cursor_system)
        .add_systems(PostUpdate, (panel_system, terminal_click_system).chain());
    let mut window = Window::default();
    window.resolution.set(800.0, 600.0);
    app.world_mut().spawn((window, bevy::window::PrimaryWindow));
    let mut camera = Camera::default();
    camera.computed.target_info = Some(bevy::camera::RenderTargetInfo {
        physical_size: UVec2::new(800, 600),
        scale_factor: 1.0,
    });
    camera.computed.clip_from_view = {
        use bevy::camera::CameraProjection;
        let mut projection = OrthographicProjection::default_2d();
        projection.update(800.0, 600.0);
        projection.get_clip_from_view()
    };
    app.world_mut()
        .spawn((camera, Transform::default(), GlobalTransform::default()));
    let t = echo(&mut app);
    set_input(&mut app, "Take", 1);
    app.world_mut()
        .resource_mut::<SimBridge>()
        .set_running(true);
    current(&mut app);
    (app, t)
}

/// The right edge of [`pointer_app`]'s panel, in screen pixels.
const PANEL_RIGHT: f32 = 200.0;

/// Move the pointer to `world` and press and release the left button,
/// all in one frame, then let the next frame run.
fn move_and_click(app: &mut App, world: Vec2) {
    let mut q = app
        .world_mut()
        .query_filtered::<&mut Window, With<bevy::window::PrimaryWindow>>();
    let mut window = q.single_mut(app.world_mut()).unwrap();
    window.set_cursor_position(Some(Vec2::new(world.x + 400.0, 300.0 - world.y)));
    let target = app.world_mut().spawn_empty().id();
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut()
            .write_message(bevy::input::mouse::MouseButtonInput {
                button: MouseButton::Left,
                state,
                window: target,
            });
        app.update();
    }
}

/// A click hits where the pointer is in that frame, not where it was the
/// frame before: moving onto a terminal and clicking takes the keyboard,
/// moving off and clicking gives it back.
#[test]
fn a_click_hits_where_the_pointer_moved_in_that_frame() {
    let (mut app, t) = pointer_app();
    let at = app
        .world()
        .get::<Transform>(t)
        .unwrap()
        .translation
        .truncate();
    let away = at + Vec2::new(0.0, 280.0);
    // Somewhere else for a frame first: that is where the pointer was.
    {
        let mut q = app
            .world_mut()
            .query_filtered::<&mut Window, With<bevy::window::PrimaryWindow>>();
        let mut window = q.single_mut(app.world_mut()).unwrap();
        window.set_cursor_position(Some(Vec2::new(away.x + 400.0, 300.0 - away.y)));
    }
    app.update();
    move_and_click(&mut app, at);
    assert_eq!(captured(&app), Some(t), "moved onto it and clicked");
    move_and_click(&mut app, away);
    assert_eq!(captured(&app), None, "moved off it and clicked");
}

/// The same across a panel's edge: a click as the pointer comes off the
/// panel onto a terminal takes the keyboard; one as it goes onto the panel
/// gives it back, and one through the panel never takes it, even with a
/// terminal under it.
#[test]
fn a_click_across_a_panel_edge_is_judged_where_the_pointer_is() {
    let (mut app, t) = pointer_app();
    // The terminal just right of the panel's edge, at the middle.
    let edge = PANEL_RIGHT - 400.0;
    let width = GateKind::Terminal {
        cols: 20,
        rows: 4,
        scale: 1,
    }
    .size()
    .x;
    let at = Vec2::new(edge + width / 2.0 + 2.0, 0.0);
    app.world_mut().get_mut::<Transform>(t).unwrap().translation = at.extend(0.0);
    app.update();
    let on_panel = Vec2::new(edge - 50.0, 0.0);
    let set = |app: &mut App, world: Vec2| {
        let mut q = app
            .world_mut()
            .query_filtered::<&mut Window, With<bevy::window::PrimaryWindow>>();
        let mut window = q.single_mut(app.world_mut()).unwrap();
        window.set_cursor_position(Some(Vec2::new(world.x + 400.0, 300.0 - world.y)));
    };
    // Over the panel for a frame, then off it onto the terminal and click.
    set(&mut app, on_panel);
    app.update();
    move_and_click(&mut app, at);
    assert_eq!(captured(&app), Some(t), "came off the panel and clicked");
    // Back onto the panel and click: released.
    move_and_click(&mut app, on_panel);
    assert_eq!(captured(&app), None, "went onto the panel and clicked");
    // The terminal under the panel now: a click there never takes it.
    app.world_mut().get_mut::<Transform>(t).unwrap().translation = on_panel.extend(0.0);
    app.update();
    set(&mut app, Vec2::new(edge + 100.0, 0.0));
    app.update();
    move_and_click(&mut app, on_panel);
    assert_eq!(captured(&app), None, "a panel over it");
}

/// A terminal parked away (a chip's view is open over the root) gives
/// the keyboard back, and a click where it was does not take it.
#[test]
fn a_parked_terminal_neither_keeps_nor_takes_the_keyboard() {
    use bevy::ecs::entity_disabling::Disabled;
    let (mut app, t) = keyboard_app();
    click(&mut app, Some(t));
    assert_eq!(captured(&app), Some(t));
    let at = app
        .world()
        .get::<Transform>(t)
        .unwrap()
        .translation
        .truncate();
    app.world_mut().entity_mut(t).insert(Disabled);
    app.update();
    assert_eq!(captured(&app), None, "released when parked");
    app.world_mut().resource_mut::<CanvasCursor>().world = Some(at);
    let window = app.world_mut().spawn_empty().id();
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut()
            .write_message(bevy::input::mouse::MouseButtonInput {
                button: MouseButton::Left,
                state,
                window,
            });
        app.update();
    }
    assert_eq!(captured(&app), None, "not taken where it is parked");
    app.world_mut().entity_mut(t).remove::<Disabled>();
    click(&mut app, Some(t));
    assert_eq!(captured(&app), Some(t), "back on show");
}

#[test]
fn shortcuts_are_quiet_while_captured_and_typing_is_no_edit() {
    let (mut app, t) = keyboard_app();
    click(&mut app, Some(t));
    let undo = app.world().resource::<UndoHistory>().undo_len();
    // Ctrl+Z, Delete, Space, R: to the circuit, not the editor.
    let ctrl = Key::Control;
    let window = app.world_mut().spawn_empty().id();
    app.world_mut().write_message(KeyboardInput {
        key_code: KeyCode::ControlLeft,
        logical_key: ctrl.clone(),
        state: ButtonState::Pressed,
        text: None,
        repeat: false,
        window,
    });
    press(
        &mut app,
        KeyCode::KeyZ,
        Key::Character("z".into()),
        Some("z"),
    );
    app.update();
    {
        let keys = app.world().resource::<ButtonInput<KeyCode>>();
        assert!(!keys.pressed(KeyCode::KeyZ) && !keys.just_pressed(KeyCode::KeyZ));
        assert!(
            !keys.pressed(KeyCode::ControlLeft),
            "the editor sees no Ctrl"
        );
    }
    app.world_mut().write_message(KeyboardInput {
        key_code: KeyCode::ControlLeft,
        logical_key: ctrl,
        state: ButtonState::Released,
        text: None,
        repeat: false,
        window,
    });
    press(&mut app, KeyCode::Delete, Key::Delete, None);
    press(&mut app, KeyCode::Space, Key::Space, Some(" "));
    press(
        &mut app,
        KeyCode::KeyR,
        Key::Character("r".into()),
        Some("r"),
    );
    app.update();
    let keys = app.world().resource::<ButtonInput<KeyCode>>();
    for k in [KeyCode::Delete, KeyCode::Space, KeyCode::KeyR] {
        assert!(!keys.just_pressed(k), "{k:?} is the circuit's");
    }
    // Ctrl+Z (SUB), ESC [ 3 ~, space, r.
    assert_eq!(
        app.world().resource::<KeyboardCapture>().sent,
        1 + 4 + 1 + 1
    );
    assert_eq!(
        app.world().resource::<UndoHistory>().undo_len(),
        undo,
        "no edit"
    );
    assert_eq!(captured(&app), Some(t), "still captured");

    // The arrange keys and the cheat sheet's F1 are the circuit's too.
    let sent = app.world().resource::<KeyboardCapture>().sent;
    press(&mut app, KeyCode::ArrowLeft, Key::ArrowLeft, None);
    press(
        &mut app,
        KeyCode::KeyE,
        Key::Character("e".into()),
        Some("e"),
    );
    press(&mut app, KeyCode::F1, Key::F1, None);
    app.update();
    let keys = app.world().resource::<ButtonInput<KeyCode>>();
    assert_eq!(crate::editor::shortcuts::arrange_shortcut(keys), None);
    assert!(!crate::editor::shortcuts::fired(
        keys,
        crate::editor::shortcuts::Action::Shortcuts
    ));
    // ESC [ D and e (F1 sends nothing).
    assert_eq!(app.world().resource::<KeyboardCapture>().sent, sent + 3 + 1);
}

#[test]
fn escape_goes_to_the_circuit_and_ctrl_bracket_gives_the_keyboard_back() {
    let (mut app, t) = keyboard_app();
    click(&mut app, Some(t));
    press(&mut app, KeyCode::Escape, Key::Escape, None);
    app.update();
    assert_eq!(captured(&app), Some(t), "Escape does not release");
    assert_eq!(app.world().resource::<KeyboardCapture>().sent, 1);
    let window = app.world_mut().spawn_empty().id();
    app.world_mut().write_message(KeyboardInput {
        key_code: KeyCode::ControlRight,
        logical_key: Key::Control,
        state: ButtonState::Pressed,
        text: None,
        repeat: false,
        window,
    });
    press(
        &mut app,
        KeyCode::BracketRight,
        Key::Character("]".into()),
        Some("]"),
    );
    app.update();
    assert_eq!(captured(&app), None, "Ctrl+] releases");
    assert_eq!(
        app.world().resource::<KeyboardCapture>().sent,
        1,
        "and sends nothing"
    );
}

#[test]
fn the_keyboard_comes_back_on_a_click_elsewhere_a_pause_or_focus_lost() {
    let (mut app, t) = keyboard_app();
    // A click outside.
    click(&mut app, Some(t));
    assert_eq!(captured(&app), Some(t));
    click(&mut app, None);
    assert_eq!(captured(&app), None);
    // A pause.
    click(&mut app, Some(t));
    app.world_mut()
        .resource_mut::<SimBridge>()
        .set_running(false);
    app.update();
    assert_eq!(captured(&app), None);
    // Paused, a click does not capture.
    click(&mut app, Some(t));
    assert_eq!(captured(&app), None);
    // The window losing focus.
    app.world_mut()
        .resource_mut::<SimBridge>()
        .set_running(true);
    click(&mut app, Some(t));
    assert_eq!(captured(&app), Some(t));
    app.world_mut().write_message(KeyboardFocusLost);
    app.update();
    assert_eq!(captured(&app), None);
    // The terminal deleted while captured.
    click(&mut app, Some(t));
    app.world_mut().entity_mut(t).despawn();
    app.update();
    assert_eq!(captured(&app), None);
}

/// The riscv-os computer as it ships (`riscv-os/workspace`, NuttX in its
/// ROM), in the app: it boots to NSH's prompt, a click on its terminal
/// takes the keyboard, typed keys go through the UART's interrupt to the
/// shell (a Backspace too), and the terminal shows its answer.
#[test]
fn typing_into_nsh_on_riscv_os() {
    let text = include_str!("../../../riscv-os/workspace/manifest.json");
    let ws = crate::editor::workspace::parse_workspace_text("riscv-os", text).unwrap();
    let mut app = app();
    app.add_plugins(bevy::input::InputPlugin)
        .add_plugins(SimulationVisualsPlugin)
        .init_resource::<HeldKeys>()
        .init_resource::<KeyboardCapture>()
        .init_resource::<CanvasCursor>()
        .add_message::<CaptureChanged>()
        .add_message::<bevy::window::Ime>()
        .add_message::<KeyboardFocusLost>()
        .add_systems(
            PreUpdate,
            (terminal_keys_system, key_binding_system)
                .chain()
                .after(bevy::input::InputSystems),
        )
        .add_systems(PostUpdate, terminal_click_system);
    load(&mut app, ws);
    app.world_mut()
        .resource_mut::<SimBridge>()
        .set_running(true);
    current(&mut app);
    let tty = gate(&mut app, "tty");
    let wait_for = |app: &mut App, want: &str| {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            app.world().resource::<SimBridge>().step(20_000);
            app.update();
            app.world().resource::<SimBridge>().request_screens();
            app.update();
            let got = shown(app);
            if got.contains(want) {
                return got;
            }
            assert!(Instant::now() < deadline, "shows {got:?}, not {want:?}");
        }
    };
    wait_for(&mut app, "NuttShell (NSH)");
    wait_for(&mut app, "nsh>");
    click(&mut app, Some(tty));
    assert_eq!(captured(&app), Some(tty));
    type_text(&mut app, "echo hellox");
    press(&mut app, KeyCode::Backspace, Key::Backspace, None);
    type_text(&mut app, "!");
    press(&mut app, KeyCode::Enter, Key::Enter, Some("\r"));
    app.update();
    let got = wait_for(&mut app, "nsh> echo hello!\nhello!\nnsh>");
    assert!(got.ends_with("nsh>"), "{got}");
}
