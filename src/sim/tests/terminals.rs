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

/// The text the terminal's picture shows.
fn shown(app: &mut App) -> String {
    let mut q = app.world_mut().query::<&ScreenPicture>();
    let p = q.single(app.world()).expect("one picture");
    p.tty.as_ref().expect("a terminal's picture").tty.text()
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
}

#[test]
fn an_echo_shows_what_is_pushed_threadless() {
    echo_shows_what_is_pushed(SimRuntime::Threadless);
}

#[test]
fn an_echo_shows_what_is_pushed_threaded() {
    echo_shows_what_is_pushed(SimRuntime::Threaded);
}
