//! The speaker part: its kind in both save formats, the bridge finding
//! every speaker of the design (inside chips too) and giving the engine
//! somewhere to put their events, edits of its sound that recompile
//! nothing, "Real speed", and Record.

use logi_sim::stream::StreamMsg;

use super::*;
use crate::sim::source;
use crate::sim::speaker::{SpeakerMode, SpeakerSite};

fn speaker(w: u8, mode: SpeakerMode) -> GateKind {
    GateKind::Speaker {
        mode,
        w,
        signed: false,
        clock: 0,
        volume: 100,
        pan: 0,
    }
}

/// A clock of `period` ticks (high for half) into a one-bit speaker
/// (`beeper` for the speaker's label, "clk" for the clock).
fn beeper(app: &mut App, period: u32, params: GateKind) -> Entity {
    let clk = create_gate(
        app,
        GateKind::Clock {
            period,
            duty: period / 2,
            phase: 0,
        },
        "clk",
    );
    let spk = create_gate(app, params, "beeper");
    create_wire(app, clk, 0, spk, 0);
    spk
}

fn events(app: &App, stream: u16) -> Vec<(u64, u32)> {
    let ring = app
        .world()
        .resource::<SimBridge>()
        .speaker_ring()
        .expect("the design has a speaker")
        .clone();
    let mut out = Vec::new();
    while let Some(m) = ring.pop() {
        if let StreamMsg::Event {
            stream: s,
            tick,
            value,
        } = m
            && s == stream
        {
            out.push((tick, value));
        }
    }
    out
}

fn sites(app: &App) -> Vec<SpeakerSite> {
    app.world().resource::<SimBridge>().speakers().to_vec()
}

#[test]
fn a_speaker_round_trips_through_both_formats_and_every_field_has_a_default() {
    let mut app = app();
    let kind = GateKind::Speaker {
        mode: SpeakerMode::Strobe,
        w: 8,
        signed: true,
        clock: 5_369_318,
        volume: 40,
        pan: -50,
    };
    assert_eq!(kind.check(), Ok(()));
    create_gate(&mut app, kind.clone(), "dac");
    create_gate(&mut app, speaker(1, SpeakerMode::Level), "beep");
    let saved = read_back(&mut app);
    let dir = temp_dir();
    save_workspace_in(&dir, "speakers", &saved).unwrap();
    let loaded = read_workspace_in(&dir, "speakers").unwrap();
    assert_eq!(loaded, saved);
    assert!(loaded.root.nodes.iter().any(|n| n.kind == kind));
    std::fs::remove_dir_all(dir).ok();

    // Version 6: every field but the type may be left out.
    let text = r#"{
  "format": "gatequest-workspace",
  "version": 6,
  "root": "main",
  "circuits": [
    {
      "name": "main",
      "nodes": [
        {"name": "a", "type": "Speaker", "at": [0, 0]},
        {
          "name": "b",
          "type": "Speaker",
          "w": 8,
          "mode": "Strobe",
          "signed": true,
          "clock": 5369318,
          "volume": 40,
          "pan": -50,
          "at": [0, 200]
        }
      ],
      "wires": []
    }
  ]
}
"#;
    let file = source::parse(text).unwrap();
    assert_eq!(source::to_text(&file), text, "canonical");
    let expanded = source::expand(&file, "workspaces/speakers", &Default::default()).unwrap();
    let kinds: Vec<GateKind> = expanded
        .workspace
        .root
        .nodes
        .iter()
        .map(|n| n.kind.clone())
        .collect();
    assert!(kinds.contains(&speaker(1, SpeakerMode::Level)), "{kinds:?}");
    assert!(kinds.contains(&kind), "{kinds:?}");
    // Version 5 JSON from before any of the fields existed.
    let old: GateKind = serde_json::from_str(r#"{"type": "Speaker"}"#).unwrap();
    assert_eq!(old, speaker(1, SpeakerMode::Level));
}

#[test]
fn a_speaker_checks_its_parameters_and_has_the_pins_of_its_mode() {
    assert!(speaker(0, SpeakerMode::Level).check().is_err());
    assert!(speaker(17, SpeakerMode::Level).check().is_err());
    for w in 1..=16 {
        assert_eq!(speaker(w, SpeakerMode::Strobe).check(), Ok(()));
    }
    let bad = |f: &dyn Fn(&mut GateKind)| {
        let mut k = speaker(4, SpeakerMode::Level);
        f(&mut k);
        k.check().is_err()
    };
    assert!(bad(&|k| {
        if let GateKind::Speaker { volume, .. } = k {
            *volume = 101;
        }
    }));
    assert!(bad(&|k| {
        if let GateKind::Speaker { pan, .. } = k {
            *pan = -101;
        }
    }));
    assert!(bad(&|k| {
        if let GateKind::Speaker { clock, .. } = k {
            *clock = 1_000_000_000;
        }
    }));
    let pins = |k: &GateKind| k.primitive_pins().unwrap();
    assert_eq!(pins(&speaker(8, SpeakerMode::Level)).0.as_slice(), &[8]);
    assert_eq!(pins(&speaker(8, SpeakerMode::Strobe)).0.as_slice(), &[8, 1]);
    assert!(pins(&speaker(8, SpeakerMode::Strobe)).1.is_empty());
    assert_eq!(
        speaker(8, SpeakerMode::Strobe).input_pin_names(),
        ["value", "strobe"]
    );
    assert_eq!(
        speaker(8, SpeakerMode::Strobe).with_width(64).width(),
        Some(16)
    );
    // It is in the parts library.
    let in_library = GateKind::palette(1)
        .into_iter()
        .flat_map(|(_, k)| k)
        .any(|k| matches!(k, GateKind::Speaker { .. }));
    assert!(in_library);
}

#[test]
fn a_beeper_in_the_editor_logs_its_edges_into_the_ring() {
    let mut app = app();
    assert!(app.world().resource::<SimBridge>().speaker_ring().is_none());
    let spk = beeper(&mut app, 8, speaker(1, SpeakerMode::Level));
    let bridge = app.world().resource::<SimBridge>();
    assert_eq!(bridge.speakers().len(), 1);
    assert_eq!(bridge.speaker_stream(spk), Some(0));
    run(&mut app, 40);
    let got = events(&app, 0);
    // High for 4 ticks, low for 4.
    let tick = app.world().resource::<SimBridge>().tick_count();
    let want: Vec<(u64, u32)> = (0..10u64)
        .map(|k| (k * 4, u32::from(k % 2 == 0)))
        .filter(|e| e.0 < tick)
        .collect();
    assert!(want.len() >= 9, "{tick} ticks");
    assert_eq!(got[..want.len()], want[..]);
    // Deleting the speaker unregisters it.
    send(&mut app, DeleteGate { entity: spk });
    assert!(app.world().resource::<SimBridge>().speakers().is_empty());
}

#[test]
fn speakers_inside_chips_are_found_in_every_instance() {
    let text = r#"{
  "format": "gatequest-workspace",
  "version": 6,
  "root": "main",
  "circuits": [
    {
      "name": "voice",
      "nodes": [
        {"name": "clk", "type": "Clock", "period": 6, "duty": 3, "phase": 0, "at": [0, 0]},
        {"name": "spk", "type": "Speaker", "clock": 44100, "volume": 70, "at": [200, 0]}
      ],
      "wires": [["clk", "spk"]]
    },
    {
      "name": "main",
      "nodes": [
        {"name": "one", "use": "voice", "at": [0, 0]},
        {"name": "two", "use": "voice", "at": [0, 200]},
        {"name": "top", "type": "Speaker", "at": [300, 0]}
      ],
      "wires": []
    }
  ]
}
"#;
    let file = source::parse(text).unwrap();
    let ws = source::expand(&file, "workspaces/voices", &Default::default())
        .unwrap()
        .workspace;
    let mut app = app();
    load(&mut app, ws);
    let found = sites(&app);
    assert_eq!(found.len(), 3, "{found:?}");
    // The root's own speaker, then the instances in order.
    let depth: Vec<usize> = found.iter().map(|s| s.path.len()).collect();
    assert_eq!(depth, [0, 1, 1]);
    assert_eq!(found[1].params.clock_hz, 44_100);
    assert_eq!(found[1].params.volume, 70);
    assert_ne!(found[1].path, found[2].path);
    run(&mut app, 60);
    // Both instances log the same edges, in their own streams.
    let mut by_stream: Vec<Vec<(u64, u32)>> = vec![Vec::new(); 3];
    let ring = app
        .world()
        .resource::<SimBridge>()
        .speaker_ring()
        .unwrap()
        .clone();
    while let Some(m) = ring.pop() {
        if let StreamMsg::Event {
            stream,
            tick,
            value,
        } = m
        {
            by_stream[usize::from(stream)].push((tick, value));
        }
    }
    assert!(by_stream[0].is_empty(), "the unwired speaker never changes");
    assert!(by_stream[1].len() >= 15);
    assert_eq!(by_stream[1], by_stream[2]);
    assert_eq!(by_stream[1][..3], [(0, 1), (3, 0), (6, 1)]);
}

#[test]
fn a_change_of_volume_recompiles_nothing_and_keeps_the_state() {
    let mut app = app();
    let spk = beeper(&mut app, 8, speaker(1, SpeakerMode::Level));
    run(&mut app, 20);
    let revision = app.world().resource::<SimBridge>().revision();
    let generation = app.world().resource::<SimBridge>().speaker_generation();
    let ticks = app.world().resource::<SimBridge>().tick_count();
    let louder = GateKind::Speaker {
        mode: SpeakerMode::Level,
        w: 1,
        signed: false,
        clock: 2000,
        volume: 30,
        pan: 40,
    };
    send(
        &mut app,
        SetGateKind {
            entity: spk,
            kind: louder,
        },
    );
    let bridge = app.world().resource::<SimBridge>();
    assert_eq!(
        bridge.revision(),
        revision,
        "nothing was sent to the engine"
    );
    assert!(bridge.tick_count() >= ticks, "the circuit kept running");
    assert_ne!(
        bridge.speaker_generation(),
        generation,
        "the audio side is told"
    );
    let p = bridge.speakers()[0].params;
    assert_eq!((p.volume, p.pan, p.clock_hz), (30, 40, 2000));
    assert_eq!(bridge.declared_clock(), Some(2000.0));
    // A wider sample is another node.
    send(
        &mut app,
        SetGateKind {
            entity: spk,
            kind: speaker(4, SpeakerMode::Level),
        },
    );
    assert!(app.world().resource::<SimBridge>().revision() > revision);
}

#[test]
fn real_speed_paces_the_simulation_at_the_clock_the_speakers_declare() {
    let mut config = SimulationConfig::default();
    assert_eq!(config.pacing(), Some(1000.0));
    config.unlimited_tick_rate = true;
    assert_eq!(config.pacing(), None);
    // Without a declared clock the option does nothing.
    config.real_speed = true;
    assert_eq!(config.pacing(), None);
    config.speaker_clock = Some(5_369_318.0);
    assert_eq!(config.pacing(), Some(5_369_318.0), "even when unlimited");
    config.real_speed = false;
    assert_eq!(config.pacing(), None);

    // The system keeps the config's clock and count up to date, and the
    // bridge's rate follows.
    let mut app = app();
    app.init_resource::<SimulationConfig>();
    app.add_systems(Update, crate::sim::bridge::update_tickrate_system);
    let spk = beeper(&mut app, 8, speaker(1, SpeakerMode::Level));
    app.update();
    assert_eq!(app.world().resource::<SimulationConfig>().speakers, 1);
    assert_eq!(
        app.world().resource::<SimulationConfig>().speaker_clock,
        None
    );
    send(
        &mut app,
        SetGateKind {
            entity: spk,
            kind: GateKind::Speaker {
                mode: SpeakerMode::Level,
                w: 1,
                signed: false,
                clock: 400_000,
                volume: 100,
                pan: 0,
            },
        },
    );
    app.update();
    assert_eq!(
        app.world().resource::<SimulationConfig>().speaker_clock,
        Some(400_000.0)
    );
    app.world_mut()
        .resource_mut::<SimulationConfig>()
        .real_speed = true;
    app.update();
    assert_eq!(
        app.world().resource::<SimBridge>().tick_rate(),
        Some(400_000.0)
    );
}

#[test]
fn a_recording_runs_flat_out_and_hands_back_what_the_speakers_logged() {
    let mut app = app();
    beeper(&mut app, 8, speaker(1, SpeakerMode::Level));
    let rec = app
        .world_mut()
        .resource_mut::<SimBridge>()
        .start_recording(2000)
        .expect("a speaker to record");
    assert!(
        app.world_mut()
            .resource_mut::<SimBridge>()
            .start_recording(10)
            .is_none(),
        "one at a time"
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    while !rec.lock().unwrap().done {
        app.update();
        assert!(Instant::now() < deadline, "the recording did not finish");
    }
    let r = app
        .world_mut()
        .resource_mut::<SimBridge>()
        .finish_recording()
        .unwrap();
    assert!(r.done && !r.broken && r.lost == 0);
    assert_eq!(r.end - r.start, 2000);
    assert_eq!(r.reached, r.end);
    // An edge every four ticks, starting at the tick it began at.
    assert!(
        r.events.len() >= 499 && r.events.len() <= 501,
        "{}",
        r.events.len()
    );
    assert!(r.events.windows(2).all(|w| w[1].1 - w[0].1 == 4));
    // The live ring got nothing during the recording.
    let ring = app
        .world()
        .resource::<SimBridge>()
        .speaker_ring()
        .unwrap()
        .clone();
    let live = std::iter::from_fn(|| ring.pop())
        .filter(|m| matches!(m, StreamMsg::Event { tick, .. } if *tick > r.start + 5))
        .count();
    assert_eq!(live, 0);
    assert!(app.world().resource::<SimBridge>().recording().is_none());
}
