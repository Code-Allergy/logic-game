//! The audio plugin in a headless app: with no audio output device (CI),
//! with and without Bevy's audio and asset plugins.

use std::sync::Arc;
use std::time::{Duration, Instant};

use bevy::audio::{AudioPlayer, AudioPlugin};

use super::analysis::report::{AssetState, asset_state, assets_dir};
use super::player::{SoundClip, Voice};
use super::*;
use crate::settings::Settings;
use crate::sim::{SimRuntime, SimulationRuntimePlugin};

/// Bevy's audio plugin, which opens the default output device.
///
/// On Windows the audio backend (cpal) keeps one device enumerator for
/// the whole process, a COM object made under the COM of whichever thread
/// asks first, and that thread uninitializes COM when it ends. Each test
/// is a thread of its own, so the second test to open a device used an
/// object whose library was gone and the test binary died of an access
/// violation. The game opens its device on the main thread, which lasts
/// as long as the process. Here a thread that never ends asks first.
fn bevy_audio() -> AudioPlugin {
    #[cfg(windows)]
    {
        static FIRST: std::sync::OnceLock<()> = std::sync::OnceLock::new();
        FIRST.get_or_init(|| {
            let (opened, wait) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let mut app = App::new();
                app.add_plugins((
                    MinimalPlugins,
                    AssetPlugin::default(),
                    AudioPlugin::default(),
                ));
                let _ = opened.send(());
                loop {
                    std::thread::park();
                }
            });
            let _ = wait.recv();
        });
    }
    AudioPlugin::default()
}

fn send(app: &mut App, request: PlaySound) {
    app.world_mut()
        .resource_mut::<Messages<PlaySound>>()
        .write(request);
}

fn stats(app: &App) -> AudioStats {
    app.world().resource::<SoundPlayer>().stats
}

/// Without Bevy's audio: requests are taken, filtered and counted, and
/// nothing is spawned.
#[test]
fn the_plugin_runs_without_an_audio_backend() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, GameAudioPlugin));
    app.update();
    send(&mut app, PlaySound::new(SoundId::Confirm));
    send(&mut app, PlaySound::new(SoundId::Error).on(Bus::Circuit));
    app.update();
    app.update();
    // No files without the asset plugin: counted as such, not played.
    let s = stats(&app);
    assert_eq!((s.played, s.no_clip), (0, 2));
    assert_eq!(app.world().resource::<SoundPlayer>().voices(), 0);
    assert_eq!(
        *app.world().resource::<SimActivity>(),
        SimActivity::default()
    );
    assert!(
        app.world().resource::<AudioGate>().unlocked,
        "native: no lock"
    );
}

/// The mixer starts from the saved settings and follows them; the mix
/// the voices read follows the mixer.
#[test]
fn the_mixer_follows_the_settings() {
    let mut settings = Settings::in_memory();
    settings.audio.volume = [0.5, 1.0, 0.5, 0.0, 0.6, 0.6];
    settings.audio.reduce = true;
    let mut app = App::new();
    app.insert_resource(settings)
        .add_plugins((MinimalPlugins, GameAudioPlugin));
    let live = app.world().resource::<AudioMixer>().live().clone();
    assert_eq!(live.bus_gain(Bus::Circuit), 0.0625, "from the start");
    app.update();
    assert!(app.world().resource::<AudioMixer>().settings.reduce);
    // "Reduce sound" drops a tick before anything else is looked at.
    send(&mut app, PlaySound::new(SoundId::UiClick));
    app.update();
    assert_eq!(stats(&app).reduced, 1);
    // The settings change (loaded, edited elsewhere): the mixer follows.
    app.world_mut().resource_mut::<Settings>().audio.muted[Bus::Master.index()] = true;
    app.update();
    for bus in Bus::ALL {
        assert_eq!(live.bus_gain(bus), 0.0, "{bus:?}");
    }
    // The panel edits the mixer directly (a slider being dragged): live
    // at once, and the settings are left for the panel to commit.
    {
        let mut mixer = app.world_mut().resource_mut::<AudioMixer>();
        mixer.settings.muted = [false; Bus::COUNT];
        mixer.settings.volume[Bus::Master.index()] = 1.0;
    }
    app.update();
    assert_eq!(live.bus_gain(Bus::Interface), 1.0);
    assert!(app.world().resource::<Settings>().audio.muted[0]);
    // Another part of the settings is touched while the slider is held
    // (the Display section marks them changed every frame it is drawn):
    // the drag is not undone.
    app.world_mut().resource_mut::<Settings>().set_changed();
    app.update();
    assert_eq!(live.bus_gain(Bus::Interface), 1.0);
    assert!(!app.world().resource::<AudioMixer>().settings.muted[0]);
}

/// The whole stack as the game has it, on a machine with no audio output
/// device: Bevy's audio plugin, the asset server, the sound files. No
/// panic, the request is handled, and no entity is left behind.
#[test]
fn the_game_audio_boots_and_plays_without_a_device() {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        bevy_audio(),
        GameAudioPlugin,
    ));
    // Wait for the files (read on another thread).
    let deadline = Instant::now() + Duration::from_secs(20);
    let loaded = |app: &App| {
        let bank = app.world().resource::<SoundBank>();
        let clips = app.world().resource::<Assets<SoundClip>>();
        // Every file but the beds' (generated live; their files are
        // previews the game does not load).
        SoundId::ALL
            .into_iter()
            .filter(|id| !id.is_bed())
            .all(|id| bank.clip(id).is_some_and(|h| clips.get(h).is_some()))
    };
    while !loaded(&app) && Instant::now() < deadline {
        app.update();
        std::thread::sleep(Duration::from_millis(5));
    }
    let files_are_audio = SoundId::ALL
        .into_iter()
        .all(|id| asset_state(id, &id.def(), &assets_dir()) == AssetState::InSync);
    if !files_are_audio {
        // A checkout without the LFS files: the loader has made silent
        // clips (or none); the game must still take requests quietly.
        eprintln!(
            "note: assets/audio holds Git LFS pointers (or no files) here, so no voice is \
             started; checking only that requests are dropped without a panic"
        );
        send(&mut app, PlaySound::new(SoundId::Confirm));
        app.update();
        assert_eq!(stats(&app).played, 0);
        assert_eq!(stats(&app).no_clip, 1);
        return;
    }
    assert!(loaded(&app), "the sound files load");
    {
        let bank = app.world().resource::<SoundBank>();
        assert!(
            SoundId::ALL
                .into_iter()
                .all(|id| bank.clip(id).is_some() != id.is_bed()),
            "every file but the beds' is asked for"
        );
    }
    let clip_seconds = {
        let bank = app.world().resource::<SoundBank>();
        let clips = app.world().resource::<Assets<SoundClip>>();
        let clip = clips.get(bank.clip(SoundId::Confirm).unwrap()).unwrap();
        assert_eq!((clip.channels, clip.sample_rate), (1, 44_100));
        clip.seconds()
    };
    send(&mut app, PlaySound::new(SoundId::Confirm));
    send(
        &mut app,
        PlaySound::new(SoundId::Preview).on(Bus::Ambient).pan(-0.5),
    );
    app.update();
    assert_eq!(stats(&app).played, 2);
    assert_eq!(stats(&app).skipped(), 0);
    let voices = |app: &mut App| {
        app.world_mut()
            .query::<&AudioPlayer<Voice>>()
            .iter(app.world())
            .count()
    };
    assert_eq!(voices(&mut app), 2, "one audio entity a voice");
    assert_eq!(app.world().resource::<Assets<Voice>>().len(), 2);
    // They end: with a device Bevy removes them when the sound is over,
    // without one the player does after its grace. Either way none stay.
    let deadline = Instant::now() + Duration::from_secs_f32(clip_seconds + 5.0);
    while voices(&mut app) > 0 && Instant::now() < deadline {
        app.update();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(voices(&mut app), 0, "no voice entity is left behind");
    app.update();
    app.update();
    assert_eq!(
        app.world().resource::<Assets<Voice>>().len(),
        0,
        "nor its asset"
    );
    assert_eq!(app.world().resource::<SoundPlayer>().voices(), 0);
}

/// A checkout without Git LFS: every sound file is a pointer, and one is
/// missing altogether. The game starts, loads what there is as silence,
/// and drops the requests; nothing panics and nothing is spawned.
#[test]
fn lfs_pointers_and_missing_files_leave_the_game_silent() {
    let dir = std::env::temp_dir().join(format!("gq-audio-pointers-{}", uuid::Uuid::new_v4()));
    for id in [SoundId::UiClick, SoundId::Confirm, SoundId::Preview] {
        let path = dir.join(id.asset_path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            path,
            "version https://git-lfs.github.com/spec/v1\noid sha256:\
             9aaf9256b3925e9c02bfe1c07e5b8ff4856698f1f8474f3afe7f973bead5d695\nsize 4014\n",
        )
        .unwrap();
    }
    // `error.wav` is not there at all.
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin {
            file_path: dir.to_string_lossy().into_owned(),
            ..default()
        },
        bevy_audio(),
        GameAudioPlugin,
    ));
    let deadline = Instant::now() + Duration::from_secs(20);
    let pointer_clips = |app: &App| {
        let bank = app.world().resource::<SoundBank>();
        let clips = app.world().resource::<Assets<SoundClip>>();
        [SoundId::UiClick, SoundId::Confirm, SoundId::Preview]
            .into_iter()
            .filter_map(|id| clips.get(bank.clip(id)?))
            .map(SoundClip::is_usable)
            .collect::<Vec<_>>()
    };
    while pointer_clips(&app).len() < 3 && Instant::now() < deadline {
        app.update();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(pointer_clips(&app), [false; 3], "loaded, as silence");
    for id in SoundId::ALL {
        send(&mut app, PlaySound::new(id));
    }
    for _ in 0..5 {
        app.update();
    }
    // Every sound but the two beds, which `PlaySound` does not take.
    let s = stats(&app);
    assert_eq!(
        (s.played, s.no_clip, s.bed),
        (0, SoundId::COUNT as u64 - 2, 2)
    );
    let voices = app
        .world_mut()
        .query::<&AudioPlayer<Voice>>()
        .iter(app.world())
        .count();
    assert_eq!(voices, 0);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Every registered sound has its file, and a spec-backed sound's file
/// is what its spec renders: the specs and the assets cannot drift.
///
/// In a checkout without Git LFS the files are pointers; the comparison
/// cannot be made there and the test says so and passes. CI's Linux test
/// job fetches LFS, so it does run there.
#[test]
fn every_sound_has_its_file_and_it_matches_its_spec() {
    let assets = assets_dir();
    let mut pointers = Vec::new();
    for id in SoundId::ALL {
        let path = assets.join(id.asset_path());
        match asset_state(id, &id.def(), &assets) {
            AssetState::InSync | AssetState::FileOnly => {}
            AssetState::LfsPointer => pointers.push(id.name()),
            state => panic!(
                "{}: {} ({}). Run `cargo run --example sound_report -- --bake` and commit \
                 the file.",
                id.name(),
                state.describe(),
                path.display()
            ),
        }
    }
    if !pointers.is_empty() {
        eprintln!(
            "SKIPPED: {} sound file(s) are Git LFS pointers in this checkout ({}), so they \
             were not compared with their specs. Run `git lfs pull` to check them.",
            pointers.len(),
            pointers.join(", ")
        );
    }
}

/// The frame's `SimActivity` follows the bridge: ticks advanced since
/// the last frame, running or paused.
#[test]
fn sim_activity_summarizes_the_frame() {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        SimulationRuntimePlugin {
            runtime: SimRuntime::Threadless,
        },
        GameAudioPlugin,
    ));
    // A circuit to tick: the counter demo.
    let catalog = crate::sim::demos::catalog().expect("the demos load");
    let workspace = catalog
        .get("counter")
        .expect("the counter demo")
        .workspace
        .clone();
    app.world_mut()
        .write_message(crate::sim::LoadWorkspaceEvent {
            name: workspace.root.name.clone(),
            workspace,
            read_only: false,
            unsaved: false,
        });
    app.update();
    app.update();
    fn bridge(app: &mut App) -> Mut<'_, crate::sim::SimBridge> {
        app.world_mut().resource_mut::<crate::sim::SimBridge>()
    }
    bridge(&mut app).pause();
    // Let the load compile and the pause take hold: a step shows the
    // circuit is there, then the counter stands still.
    let deadline = Instant::now() + Duration::from_secs(20);
    let ticks = |app: &App| app.world().resource::<SimActivity>().tick_count;
    let start = ticks(&app);
    bridge(&mut app).step(1);
    while ticks(&app) == start {
        app.update();
        assert!(Instant::now() < deadline, "the circuit did not start");
    }
    for _ in 0..4 {
        app.update();
    }
    let before = *app.world().resource::<SimActivity>();
    assert!(!before.running);
    assert_eq!(before.ticks, 0);
    // Seven steps while paused: one summary of seven ticks, then none.
    bridge(&mut app).step(7);
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut seen = 0;
    while seen < 7 && Instant::now() < deadline {
        app.update();
        let activity = *app.world().resource::<SimActivity>();
        assert!(!activity.running);
        assert_eq!(activity.signals_changed, 0, "a placeholder for now");
        seen += activity.ticks;
    }
    assert_eq!(seen, 7);
    assert_eq!(
        app.world().resource::<SimActivity>().tick_count,
        before.tick_count + 7
    );
    app.update();
    assert_eq!(app.world().resource::<SimActivity>().ticks, 0);
    bridge(&mut app).resume();
    app.update();
    assert!(app.world().resource::<SimActivity>().running);
}

/// A design with a speaker gets the speakers' voice's feed, with the
/// speaker's config (no output device here, so no voice entity); the
/// speaker going away stops it; "Reduce sound" leaves it alone.
#[test]
fn the_speakers_voice_follows_the_design() {
    use crate::audio::speaker::SpeakerClock;
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        SimulationRuntimePlugin {
            runtime: SimRuntime::Threadless,
        },
        GameAudioPlugin,
    ));
    let spawn = |app: &mut App, kind: crate::sim::GateKind, label: &str| {
        app.world_mut().write_message(crate::sim::CreateGate {
            kind,
            position: Vec2::ZERO,
            label: Some(label.into()),
        });
        app.update();
        app.update();
    };
    app.update();
    assert!(app.world().resource::<SpeakerVoice>().feed().is_none());
    spawn(
        &mut app,
        crate::sim::GateKind::Speaker {
            mode: crate::sim::SpeakerMode::Level,
            w: 1,
            signed: false,
            clock: 44_100,
            volume: 50,
            pan: -100,
        },
        "beeper",
    );
    app.update();
    let feed = app
        .world()
        .resource::<SpeakerVoice>()
        .feed()
        .expect("a speaker starts the voice's feed")
        .clone();
    assert!(Arc::ptr_eq(
        feed.ring(),
        app.world()
            .resource::<crate::sim::SimBridge>()
            .speaker_ring()
            .unwrap()
    ));
    // The floor follows the settings.
    app.world_mut()
        .resource_mut::<AudioMixer>()
        .settings
        .speaker_floor = 0.3;
    app.update();
    assert!((feed.floor() - 0.3).abs() < 1e-6);
    // Its config: one speaker, half volume, hard left, at the declared clock.
    let mut mix = crate::audio::speaker::SpeakerMix::new(feed.clone());
    mix.render(&mut [0.0; 8]);
    assert_eq!(mix.playback_speed(0), Some(1.0));
    let _ = SpeakerClock::Hz(44_100.0);
    // Delete it: the feed goes.
    let e = {
        let mut q = app.world_mut().query::<(Entity, &crate::sim::GateLabel)>();
        q.iter(app.world())
            .find(|(_, l)| l.value == "beeper")
            .unwrap()
            .0
    };
    app.world_mut()
        .write_message(crate::sim::DeleteGate { entity: e });
    app.update();
    app.update();
    app.update();
    assert!(app.world().resource::<SpeakerVoice>().feed().is_none());
}

// ─────────────────────────────────────────────────────────────────────────
// The hooks: what the player does makes its sound, what the program does
// makes none.
// ─────────────────────────────────────────────────────────────────────────

/// Every sound asked for so far, in order.
#[derive(Resource, Default)]
struct Heard(Vec<PlaySound>);

impl Heard {
    fn ids(&self) -> Vec<SoundId> {
        self.0.iter().map(|r| r.id).collect()
    }
}

fn listen(mut requests: MessageReader<PlaySound>, mut heard: ResMut<Heard>) {
    heard.0.extend(requests.read().copied());
}

/// The simulation and the audio, headless, with every request recorded.
fn editing_app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        SimulationRuntimePlugin {
            runtime: SimRuntime::Threadless,
        },
        GameAudioPlugin,
    ))
    .init_resource::<Heard>()
    .add_systems(Last, listen);
    app.update();
    app
}

/// What was asked for since the last call.
fn heard(app: &mut App) -> Vec<SoundId> {
    let ids = app.world().resource::<Heard>().ids();
    app.world_mut().resource_mut::<Heard>().0.clear();
    ids
}

fn gate_entities(app: &mut App) -> Vec<(Entity, uuid::Uuid, crate::sim::GateKind)> {
    let mut q = app
        .world_mut()
        .query::<(Entity, &crate::sim::GateIdentity, &crate::sim::GateType)>();
    q.iter(app.world())
        .map(|(e, id, ty)| (e, id.uuid, ty.kind.clone()))
        .collect()
}

fn place(app: &mut App, kind: crate::sim::GateKind, x: f32) {
    app.world_mut().write_message(crate::sim::CreateGate {
        kind,
        position: Vec2::new(x, 0.0),
        label: None,
    });
}

/// Loading a circuit of hundreds of parts, and replacing it by another,
/// asks for no sound at all: only the player's own edits do.
#[test]
fn loading_a_big_circuit_is_silent() {
    use crate::sim::{CircuitDocument, DocNode, DocWire, GateKind, WorkspaceDocument};
    let mut app = editing_app();
    let mut root = CircuitDocument::new("big");
    let mut last = None;
    for i in 0..500 {
        let node = DocNode::new(GateKind::Not { w: 1 }, Vec2::new(i as f32 * 80.0, 0.0));
        let id = node.id;
        root.add(node);
        if let Some(from) = last {
            root.wires.push(DocWire::new(from, 0, id, 0));
        }
        last = Some(id);
    }
    let workspace = std::sync::Arc::new(WorkspaceDocument::new(root));
    for name in ["big", "big again"] {
        app.world_mut()
            .write_message(crate::sim::LoadWorkspaceEvent {
                name: name.into(),
                workspace: workspace.clone(),
                read_only: false,
                unsaved: false,
            });
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(gate_entities(&mut app).len(), 500);
        assert_eq!(heard(&mut app), [], "loading {name}");
    }
    assert_eq!(stats(&app), AudioStats::default());
    // A demo, as the game opens them.
    let catalog = crate::sim::demos::catalog().expect("the demos load");
    let demo = catalog.get("counter").expect("the counter demo");
    app.world_mut()
        .write_message(crate::sim::LoadWorkspaceEvent {
            name: demo.title.clone(),
            workspace: demo.workspace.clone(),
            read_only: true,
            unsaved: false,
        });
    for _ in 0..5 {
        app.update();
    }
    assert_eq!(heard(&mut app), []);
}

/// Placing, wiring and deleting through the authoring commands (what the
/// editor sends when the player acts) each ask for their sound, once.
#[test]
fn the_players_edits_ask_for_their_sounds() {
    use crate::sim::{CreateWire, DeleteGate, DeleteWire, FeedbackTone, GateKind};
    let mut app = editing_app();
    place(&mut app, GateKind::Not { w: 1 }, 0.0);
    app.update();
    assert_eq!(heard(&mut app), [SoundId::PartPlace]);
    // Several parts placed in one frame: one sound.
    place(&mut app, GateKind::Not { w: 1 }, 200.0);
    place(&mut app, GateKind::And { w: 8 }, 400.0);
    app.update();
    assert_eq!(heard(&mut app), [SoundId::PartPlace]);
    app.update();
    assert_eq!(heard(&mut app), [], "and nothing after");

    let gates = gate_entities(&mut app);
    let nots: Vec<_> = gates
        .iter()
        .filter(|(.., kind)| matches!(kind, GateKind::Not { .. }))
        .collect();
    let wide = gates
        .iter()
        .find(|(.., kind)| matches!(kind, GateKind::And { .. }))
        .unwrap();
    // A wire that fits: the snap.
    app.world_mut().write_message(CreateWire {
        source_gate: nots[0].1,
        source_pin: 0,
        sink_gate: nots[1].1,
        sink_pin: 0,
    });
    app.update();
    assert_eq!(heard(&mut app), [SoundId::WireSnap]);
    // One that does not (1 bit into 8): no snap; the refusal is marked
    // as a wire's, for the toast to sound it.
    app.world_mut().write_message(CreateWire {
        source_gate: nots[0].1,
        source_pin: 0,
        sink_gate: wide.1,
        sink_pin: 0,
    });
    app.update();
    assert_eq!(heard(&mut app), []);
    let mut feedback = app
        .world_mut()
        .resource_mut::<crate::sim::AuthoringFeedback>();
    assert!(feedback.message.is_some());
    assert_eq!(feedback.take_tone(), FeedbackTone::WireRefused);
    assert_eq!(feedback.take_tone(), FeedbackTone::Notice, "read once");

    // The wire deleted alone.
    let wire = app
        .world_mut()
        .query_filtered::<Entity, With<crate::sim::WireIdentity>>()
        .single(app.world())
        .unwrap();
    app.world_mut().write_message(DeleteWire { entity: wire });
    app.update();
    assert_eq!(heard(&mut app), [SoundId::WireDelete]);
    // One part deleted.
    app.world_mut()
        .write_message(DeleteGate { entity: nots[0].0 });
    app.update();
    assert_eq!(heard(&mut app), [SoundId::PartDelete]);
    // A part that is not there: nothing.
    app.world_mut()
        .write_message(DeleteGate { entity: nots[0].0 });
    app.update();
    assert_eq!(heard(&mut app), []);
}

/// Copy, cut and duplicate ask for the copy sound, a paste for the paste
/// sound; one for the action, however many parts it takes. A refused or
/// empty action is silent (a refusal sounds through its toast), and the
/// parts a cut removes make no delete sound of their own.
#[test]
fn the_clipboard_asks_for_its_sounds() {
    use crate::sim::{ClipboardCommand, FeedbackTone, GateKind};
    let mut app = editing_app();
    let send = |app: &mut App, command: ClipboardCommand| {
        app.world_mut().write_message(command);
        app.update();
        heard(app)
    };
    assert_eq!(
        send(
            &mut app,
            ClipboardCommand::Paste {
                system_text: None,
                at: None,
            }
        ),
        [],
        "nothing to paste"
    );
    place(&mut app, GateKind::Not { w: 1 }, 0.0);
    place(&mut app, GateKind::Not { w: 1 }, 200.0);
    app.update();
    assert_eq!(heard(&mut app), [SoundId::PartPlace]);
    let parts: Vec<Entity> = gate_entities(&mut app).iter().map(|g| g.0).collect();
    assert_eq!(
        send(&mut app, ClipboardCommand::Copy(parts.clone())),
        [SoundId::Copy]
    );
    assert_eq!(
        send(
            &mut app,
            ClipboardCommand::Paste {
                system_text: None,
                at: None,
            }
        ),
        [SoundId::Paste]
    );
    assert_eq!(
        send(&mut app, ClipboardCommand::Duplicate(parts.clone())),
        [SoundId::Copy]
    );
    assert_eq!(gate_entities(&mut app).len(), 6);
    assert_eq!(
        send(&mut app, ClipboardCommand::Cut(parts.clone())),
        [SoundId::Copy]
    );
    assert_eq!(gate_entities(&mut app).len(), 4);
    assert_eq!(
        send(&mut app, ClipboardCommand::Copy(parts)),
        [],
        "the parts are gone: nothing to copy"
    );

    // Refused (a read-only demo): no paste sound; the refusal's toast
    // sounds.
    app.world_mut()
        .resource_mut::<crate::sim::ActiveCircuit>()
        .read_only = true;
    assert_eq!(
        send(
            &mut app,
            ClipboardCommand::Paste {
                system_text: None,
                at: None,
            }
        ),
        []
    );
    assert_eq!(
        app.world_mut()
            .resource_mut::<crate::sim::AuthoringFeedback>()
            .take_tone(),
        FeedbackTone::Refused
    );
}

/// Deleting many parts at once is a handful of hits, never one a part,
/// and not the single delete's sound either.
#[test]
fn a_delete_of_many_parts_is_capped() {
    use crate::audio::cues::{CASCADE_INTERVAL, CASCADE_MAX_HITS, Cascades};
    use crate::sim::{DeleteGate, GateKind};
    for count in [2usize, 3, 40, 300] {
        let mut app = editing_app();
        for i in 0..count {
            place(&mut app, GateKind::Not { w: 1 }, i as f32 * 80.0);
        }
        app.update();
        assert_eq!(heard(&mut app), [SoundId::PartPlace]);
        let gates = gate_entities(&mut app);
        assert_eq!(gates.len(), count);
        for (entity, ..) in &gates {
            app.world_mut()
                .write_message(DeleteGate { entity: *entity });
        }
        // Long enough for the whole cascade to play out.
        let deadline = Instant::now() + Duration::from_secs_f32(CASCADE_INTERVAL * 5.0 + 0.5);
        let mut all = Vec::new();
        while Instant::now() < deadline {
            app.update();
            all.extend(app.world().resource::<Heard>().0.iter().copied());
            app.world_mut().resource_mut::<Heard>().0.clear();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(gate_entities(&mut app).is_empty());
        let hits = count.min(CASCADE_MAX_HITS);
        assert_eq!(all.len(), hits, "{count} parts");
        assert!(all.len() <= 5);
        assert!(all.iter().all(|r| r.id == SoundId::PartDeleteMany));
        for pair in all.windows(2) {
            assert!(pair[1].pitch < pair[0].pitch, "falling");
        }
        assert_eq!(app.world().resource::<Cascades>().waiting(), 0);
    }
}

/// Undo and redo sound when they take a step, and differently when there
/// is none to take.
#[test]
fn undo_and_redo_ask_for_their_sounds() {
    use crate::sim::{GateKind, HistoryCommand};
    let mut app = editing_app();
    let send = |app: &mut App, command: HistoryCommand| {
        app.world_mut().write_message(command);
        app.update();
        heard(app)
    };
    assert_eq!(send(&mut app, HistoryCommand::Undo), [SoundId::UndoEmpty]);
    assert_eq!(send(&mut app, HistoryCommand::Redo), [SoundId::UndoEmpty]);
    place(&mut app, GateKind::Not { w: 1 }, 0.0);
    app.update();
    app.update();
    assert_eq!(heard(&mut app), [SoundId::PartPlace]);
    // The restore of the undo itself (a part removed, then put back) is
    // the program's doing: only the undo and redo sounds.
    assert_eq!(send(&mut app, HistoryCommand::Undo), [SoundId::Undo]);
    assert!(gate_entities(&mut app).is_empty());
    assert_eq!(send(&mut app, HistoryCommand::Redo), [SoundId::Redo]);
    assert_eq!(gate_entities(&mut app).len(), 1);
    assert_eq!(send(&mut app, HistoryCommand::Redo), [SoundId::UndoEmpty]);
}

/// The bed of the screen plays as one generated voice, changes with the
/// screen (the old one is stopped, the new one started) and goes under
/// "Reduce sound". On a machine with no audio device, like the rest. The
/// beds need no file (they are generated), so this runs the same in a
/// checkout without the LFS files.
#[test]
fn the_ambience_follows_the_screen() {
    use bevy::state::app::StatesPlugin;
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        AssetPlugin::default(),
        bevy_audio(),
        GameAudioPlugin,
    ))
    .init_state::<crate::GameState>();
    let playing = |app: &App| app.world().resource::<Ambience>().playing();
    // The bed voices (the title's arrival is a voice too, for a moment).
    let voices = |app: &mut App| {
        let handles: Vec<_> = app
            .world_mut()
            .query::<&AudioPlayer<Voice>>()
            .iter(app.world())
            .map(|player| player.0.clone())
            .collect();
        let assets = app.world().resource::<Assets<Voice>>();
        handles
            .iter()
            .filter(|h| assets.get(*h).is_some_and(Voice::is_bed))
            .count()
    };
    app.update();
    // The title screen: its bed, one voice, generated (not a clip).
    assert_eq!(playing(&app), Some(SoundId::TitleAmbience));
    assert_eq!(voices(&mut app), 1);
    {
        let assets = app.world().resource::<Assets<Voice>>();
        let (_, voice) = assets.iter().find(|(_, v)| v.is_bed()).unwrap();
        assert_eq!(voice.bus, Bus::Ambient);
        assert!(!voice.looped, "not a looped clip");
        assert_eq!((voice.fade_in, voice.fade_out), (1.0, 1.0));
    }
    // It stays one voice.
    for _ in 0..10 {
        app.update();
    }
    assert_eq!(voices(&mut app), 1);
    assert_eq!(app.world().resource::<Ambience>().started, 1);
    // Beds are not requests: none was made for one.
    assert_eq!(stats(&app).bed, 0);
    let title_stop = {
        let assets = app.world().resource::<Assets<Voice>>();
        assets
            .iter()
            .find(|(_, v)| v.is_bed())
            .unwrap()
            .1
            .stop
            .clone()
    };
    // Into the editor: the title's bed is told to stop (it fades out),
    // the room tone starts: two voices for the crossfade, then one.
    app.world_mut()
        .resource_mut::<NextState<crate::GameState>>()
        .set(crate::GameState::Simulating);
    app.update();
    app.update();
    assert_eq!(playing(&app), Some(SoundId::EditorRoomTone));
    assert!(title_stop.load(std::sync::atomic::Ordering::Relaxed));
    assert_eq!(app.world().resource::<Ambience>().fading_out(), 1);
    assert_eq!(voices(&mut app), 2);
    // An audio output despawns the faded voice as soon as it ends; the
    // bookkeeping lets the bed go a grace period after the fade (when it
    // despawns it itself, without an output): wait for both.
    let deadline = Instant::now() + Duration::from_secs(8);
    while (voices(&mut app) > 1 || app.world().resource::<Ambience>().fading_out() > 0)
        && Instant::now() < deadline
    {
        app.update();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(voices(&mut app), 1, "the old bed is gone after its fade");
    assert_eq!(app.world().resource::<Ambience>().fading_out(), 0);
    // "Reduce sound": the bed stops and none starts.
    app.world_mut().resource_mut::<AudioMixer>().settings.reduce = true;
    app.update();
    assert_eq!(playing(&app), None);
    let deadline = Instant::now() + Duration::from_secs(8);
    while voices(&mut app) > 0 && Instant::now() < deadline {
        app.update();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(voices(&mut app), 0, "silent under Reduce sound");
    // Off again: the bed is back.
    app.world_mut().resource_mut::<AudioMixer>().settings.reduce = false;
    app.update();
    assert_eq!(playing(&app), Some(SoundId::EditorRoomTone));
    assert_eq!(voices(&mut app), 1);
}

// ─────────────────────────────────────────────────────────────────────────
// The clock: ticks of the running circuit.
// ─────────────────────────────────────────────────────────────────────────

/// The clock's voice follows the simulation: silent until it runs at a
/// low rate, silent again when paused, with the toggle off or under
/// "Reduce sound", and above the range.
#[test]
fn the_clock_follows_the_running_simulation_and_the_settings() {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        SimulationRuntimePlugin {
            runtime: SimRuntime::Threadless,
        },
        AssetPlugin::default(),
        bevy_audio(),
        GameAudioPlugin,
    ));
    app.update();
    fn bridge(app: &mut App) -> Mut<'_, crate::sim::SimBridge> {
        app.world_mut().resource_mut::<crate::sim::SimBridge>()
    }
    let rate = |app: &App| app.world().resource::<clock::Clock>().rate();
    let voices = |app: &mut App| {
        let handles: Vec<_> = app
            .world_mut()
            .query::<&AudioPlayer<Voice>>()
            .iter(app.world())
            .map(|player| player.0.clone())
            .collect();
        let assets = app.world().resource::<Assets<Voice>>();
        handles
            .iter()
            .filter(|h| assets.get(*h).is_some_and(Voice::is_clock))
            .count()
    };
    // Paused: silent, and no voice yet.
    bridge(&mut app).pause();
    bridge(&mut app).set_tick_rate(Some(10.0));
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(rate(&app), 0.0);
    assert_eq!(voices(&mut app), 0);
    // Running at 10 Hz: the rate is published, one voice (on the Circuit bus).
    bridge(&mut app).resume();
    app.update();
    app.update();
    assert_eq!(rate(&app), 10.0);
    assert_eq!(voices(&mut app), 1);
    {
        let assets = app.world().resource::<Assets<Voice>>();
        let (_, voice) = assets.iter().find(|(_, v)| v.is_clock()).unwrap();
        assert_eq!(voice.bus, Bus::Circuit);
    }
    // A change of rate follows; the voice is the same one.
    bridge(&mut app).set_tick_rate(Some(40.0));
    app.update();
    assert_eq!(rate(&app), 40.0);
    // Above the range, and unlimited: silent.
    bridge(&mut app).set_tick_rate(Some(5_000.0));
    app.update();
    assert_eq!(rate(&app), 0.0);
    bridge(&mut app).set_tick_rate(None);
    app.update();
    assert_eq!(rate(&app), 0.0);
    bridge(&mut app).set_tick_rate(Some(8.0));
    app.update();
    assert_eq!(rate(&app), 8.0);
    // Paused again (a step has its own sound).
    bridge(&mut app).pause();
    app.update();
    assert_eq!(rate(&app), 0.0);
    bridge(&mut app).resume();
    app.update();
    assert_eq!(rate(&app), 8.0);
    // The toggle.
    app.world_mut()
        .resource_mut::<AudioMixer>()
        .settings
        .clock_ticks = false;
    app.update();
    assert_eq!(rate(&app), 0.0);
    app.world_mut()
        .resource_mut::<AudioMixer>()
        .settings
        .clock_ticks = true;
    app.update();
    assert_eq!(rate(&app), 8.0);
    // "Reduce sound".
    app.world_mut().resource_mut::<AudioMixer>().settings.reduce = true;
    app.update();
    assert_eq!(rate(&app), 0.0);
    app.world_mut().resource_mut::<AudioMixer>().settings.reduce = false;
    app.update();
    assert_eq!(rate(&app), 8.0);
    // Never a request, never more than one voice, started once.
    assert_eq!(voices(&mut app), 1);
    assert_eq!(app.world().resource::<clock::Clock>().started, 1);
    assert_eq!(stats(&app).played + stats(&app).skipped(), 0);
}
