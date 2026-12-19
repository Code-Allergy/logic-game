//! Record: the answer when the simulation is too slow for live sound
//! (and the way to keep a tune).
//!
//! "Record" (the transport's `⋯` card) records N seconds of *simulated*
//! time of every speaker, however long that takes to simulate: the
//! simulation runs as fast as it goes, with the live sound off, while the
//! card shows how far it is. Then the events are rendered offline at
//! exactly real speed (the same synthesis as live sound,
//! `audio::speaker::render_recording`), played once on the Speakers bus
//! and saved as a WAV file: in the player's data folder (`recordings`)
//! natively, as a download in the browser.
//!
//! The recording itself is the simulator's ([`logi_sim::stream::Recording`],
//! `SimBridge::start_recording`); this is the editor's side of it.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use bevy::audio::{AudioPlayer, PlaybackSettings};
use bevy::prelude::*;
use logi_sim::stream::{Recording, SharedRecording};

use super::EditorState;
use crate::audio::player::{AudioGate, AudioMixer, SoundClip, Voice};
use crate::audio::speaker::{RecordedStream, render_recording};
use crate::audio::speaker_voice::stream_config;
use crate::audio::{Bus, wav};
use crate::sim::speaker::SpeakerSite;
use crate::sim::{SimBridge, SimulationConfig};
use crate::storage::file_io;

/// The most seconds a recording may ask for.
pub const MAX_SECONDS: u32 = 120;

/// A recording under way.
struct Active {
    recording: SharedRecording,
    sites: Vec<SpeakerSite>,
    /// What a tick is for each speaker, in Hz.
    clocks: Vec<f64>,
    ticks: u64,
    /// The tick the simulation had reached when it last moved, and the
    /// real time then (seconds), to give up on a recording that does not
    /// move.
    reached: u64,
    since: f64,
}

/// Seconds a recording may stand still before it is given up on.
pub const STALL_SECONDS: f64 = 10.0;

/// The recording under way, if any.
#[derive(Resource, Default)]
pub struct RecordState {
    active: Option<Active>,
    /// Where the last recording was saved (native), for the status line.
    pub last_saved: Option<String>,
    /// Save recordings here instead of [`recordings_dir`] (tests).
    pub dir: Option<PathBuf>,
}

impl RecordState {
    pub fn is_recording(&self) -> bool {
        self.active.is_some()
    }
}

/// What a tick is for a speaker: its declared clock, else the transport's
/// tick rate.
pub fn clock_of(site: &SpeakerSite, tick_rate: f64) -> f64 {
    if site.params.clock_hz > 0 {
        f64::from(site.params.clock_hz)
    } else {
        tick_rate.max(crate::audio::speaker::MIN_CLOCK_HZ)
    }
}

/// The stereo frames of a recording, at 44.1 kHz.
///
/// `ticks` is the span of the recording on the simulation's one tick axis;
/// it is `ticks / clocks[0]` seconds, and every speaker, whatever its clock,
/// is rendered for that many seconds and no more (a speaker on a slow clock
/// would otherwise be asked for the same number of ticks of a slow tick).
pub fn render(sites: &[SpeakerSite], clocks: &[f64], rec: &Recording, ticks: u64) -> Vec<f32> {
    let seconds = clocks.first().map_or(0.0, |c| ticks as f64 / c);
    let streams: Vec<RecordedStream> = sites
        .iter()
        .zip(clocks)
        .enumerate()
        .map(|(k, (site, &clock_hz))| RecordedStream {
            cfg: stream_config(&site.params),
            clock_hz,
            events: rec
                .events
                .iter()
                .filter(|e| usize::from(e.0) == k)
                .map(|e| (e.1 - rec.start, e.2))
                .collect(),
        })
        .collect();
    render_recording(&streams, seconds)
}

/// A file name for a recording: `speakers-<seconds since the epoch>-<n>.wav`
/// (`n` counts this run's recordings, so that two in a second are two files).
pub fn file_name() -> String {
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("speakers-{secs}-{n}.wav")
}

/// Write a recording's WAV into `dir` (made if need be); the path.
pub fn save_in(dir: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(name);
    std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// Where native recordings go: `recordings` in the player's data folder.
pub fn recordings_dir() -> PathBuf {
    super::workspace::player_data_dir()
        .map_or_else(|| PathBuf::from("recordings"), |d| d.join("recordings"))
}

/// Save a finished recording: a file natively, a download in the browser.
/// The place it went, for the status line.
pub fn save(bytes: &[u8], dir: Option<&Path>) -> Result<String, String> {
    let name = file_name();
    if file_io::AVAILABLE {
        file_io::download(&name, "audio/wav", bytes)?;
        Ok(format!("downloaded as {name}"))
    } else {
        let dir = dir.map_or_else(recordings_dir, Path::to_path_buf);
        save_in(&dir, &name, bytes).map(|p| format!("saved to {}", p.display()))
    }
}

/// Start a recording when the transport asks, follow it, and when it is
/// done render, play and save it.
#[allow(clippy::too_many_arguments)]
pub fn record_audio_system(
    mut config: ResMut<SimulationConfig>,
    mut bridge: ResMut<SimBridge>,
    mut state: ResMut<RecordState>,
    mut editor: ResMut<EditorState>,
    mixer: Option<Res<AudioMixer>>,
    gate: Option<Res<AudioGate>>,
    mut voices: Option<ResMut<Assets<Voice>>>,
    mut commands: Commands,
    time: Option<Res<Time<Real>>>,
) {
    let now = time.map_or(0.0, |t| t.elapsed_secs_f64());
    if config.record_request {
        config.record_request = false;
        if state.active.is_none() {
            let seconds = config.record_seconds.clamp(1, MAX_SECONDS);
            let sites: Vec<SpeakerSite> = bridge.speakers().to_vec();
            // What a tick is for a speaker that follows the transport: as
            // live (the rate it is paced at, Real speed's included).
            let follow = config.pacing().unwrap_or(config.tick_rate);
            let clocks: Vec<f64> = sites.iter().map(|s| clock_of(s, follow)).collect();
            let ticks = clocks
                .first()
                .map_or(0, |c| (c * f64::from(seconds)).round() as u64)
                .max(1);
            match bridge.start_recording(ticks) {
                Some(recording) => {
                    state.active = Some(Active {
                        recording,
                        sites,
                        clocks,
                        ticks,
                        reached: 0,
                        since: now,
                    });
                    config.record_progress = Some(0.0);
                    editor.status = Some(format!("Recording {seconds} s of sound…"));
                }
                None => editor.fail("There is no speaker in this circuit to record.".into()),
            }
        }
    }
    let cancel = std::mem::take(&mut config.record_cancel);
    let Some(active) = &mut state.active else {
        return;
    };
    let (progress, reached) = {
        let r = active.recording.lock().unwrap_or_else(|e| e.into_inner());
        (
            (!r.done).then(|| (r.reached - r.start) as f32 / (r.end - r.start).max(1) as f32),
            r.reached,
        )
    };
    if reached != active.reached {
        active.reached = reached;
        active.since = now;
    }
    if progress.is_some() && (cancel || now - active.since > STALL_SECONDS) {
        // Cancelled, or the simulation does not move (no program, a
        // circuit that cannot run): give up, and say which.
        state.active = None;
        config.record_progress = None;
        bridge.finish_recording();
        if cancel {
            editor.status = Some("Recording cancelled.".into());
        } else {
            editor.fail("The recording stopped: the simulation is not running.".into());
        }
        return;
    }
    if let Some(p) = progress {
        config.record_progress = Some(p.clamp(0.0, 1.0));
        return;
    }
    // Done: the simulation goes back to its own rate, and the events are
    // turned into sound.
    let active = state.active.take().expect("checked");
    config.record_progress = None;
    let Some(rec) = bridge.finish_recording() else {
        return;
    };
    if rec.broken {
        editor.fail("The recording was cut short: the circuit was reset or changed.".into());
        return;
    }
    // A recording that kept as many events as it may ended short.
    let ticks = if rec.truncated {
        rec.end - rec.start
    } else {
        active.ticks
    };
    let frames = render(&active.sites, &active.clocks, &rec, ticks);
    let bytes = wav::encode_pcm16(&frames, 2, crate::audio::synth::SAMPLE_RATE);
    let saved = save(&bytes, state.dir.as_deref());
    // Play it once, on the Speakers bus.
    if let (Some(mixer), Some(gate), Some(voices)) = (&mixer, &gate, voices.as_deref_mut())
        && gate.unlocked
    {
        let clip = SoundClip {
            channels: 2,
            sample_rate: crate::audio::synth::SAMPLE_RATE,
            samples: Arc::from(frames),
        };
        let voice = voices.add(Voice::one_shot(
            clip,
            Bus::Speakers,
            1.0,
            0.0,
            mixer.live().clone(),
            Arc::new(AtomicBool::new(false)),
        ));
        commands.spawn((AudioPlayer(voice), PlaybackSettings::DESPAWN));
    }
    let short = if rec.truncated {
        format!(
            " (stopped after {:.1} s: that is as many events as a recording keeps)",
            ticks as f64 / active.clocks.first().copied().unwrap_or(1.0)
        )
    } else {
        String::new()
    };
    let lost = if rec.lost > 0 {
        format!(" ({} events were lost)", rec.lost)
    } else {
        String::new()
    };
    match saved {
        Ok(place) => {
            editor.status = Some(format!("Recorded and {place}{short}{lost}."));
            state.last_saved = Some(place);
        }
        Err(e) => editor.fail(format!("Recorded, but it could not be saved: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::speaker::{SpeakerMode, SpeakerParams};
    use crate::sim::{CreateGate, CreateWire, GateKind, SimRuntime, SimulationRuntimePlugin};
    use std::time::{Duration, Instant};

    fn site(clock_hz: u32, pan: i8) -> SpeakerSite {
        SpeakerSite {
            path: vec![],
            node: Default::default(),
            params: SpeakerParams {
                mode: SpeakerMode::Level,
                w: 1,
                signed: false,
                clock_hz,
                volume: 100,
                pan,
            },
        }
    }

    #[test]
    fn a_speakers_clock_is_its_own_or_the_transports() {
        assert_eq!(clock_of(&site(5_369_318, 0), 1000.0), 5_369_318.0);
        assert_eq!(clock_of(&site(0, 0), 2500.0), 2500.0);
        assert_eq!(
            clock_of(&site(0, 0), 0.0),
            crate::audio::speaker::MIN_CLOCK_HZ
        );
        assert_eq!(
            clock_of(&site(0, 0), 0.5),
            0.5,
            "a transport below 1 Hz is itself"
        );
    }

    #[test]
    fn a_recording_is_rendered_panned_and_at_real_speed() {
        // Two speakers at 1 kHz, one hard left toggling every 10 ticks, one
        // hard right toggling every 20: 50 Hz and 25 Hz tones for 2 s.
        let rec = Recording {
            start: 100,
            end: 2100,
            events: (0..200u64)
                .map(|k| (0u16, 100 + k * 10, u32::from(k % 2 == 0)))
                .chain((0..100u64).map(|k| (1u16, 100 + k * 20, u32::from(k % 2 == 0))))
                .collect(),
            reached: 2100,
            done: true,
            ..Recording::default()
        };
        let sites = [site(1000, -100), site(1000, 100)];
        let frames = render(&sites, &[1000.0, 1000.0], &rec, 2000);
        assert_eq!(frames.len(), 2 * 2 * 44_100, "two seconds of stereo frames");
        let side = |ch: usize| -> f32 {
            frames[44_100..]
                .iter()
                .skip(ch)
                .step_by(2)
                .fold(0.0, |a, s| a.max(s.abs()))
        };
        // Each speaker is on its own side only.
        assert!(side(0) > 0.3 && side(1) > 0.3);
        let (l, r): (Vec<f32>, Vec<f32>) =
            frames.chunks(2).skip(44_100).map(|f| (f[0], f[1])).unzip();
        let crossings = |v: &[f32]| v.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        // 1 s of 50 Hz and of 25 Hz.
        assert!((crossings(&l) as i64 - 50).abs() <= 1, "{}", crossings(&l));
        assert!((crossings(&r) as i64 - 25).abs() <= 1, "{}", crossings(&r));
        // Nothing recorded is silence of the right length.
        let silent = render(&sites, &[1000.0, 1000.0], &Recording::default(), 500);
        assert_eq!(silent.len(), 2 * 22_050);
        assert!(silent.iter().all(|s| *s == 0.0));
    }

    #[test]
    fn a_recording_is_saved_as_a_wav_that_reads_back() {
        let dir = std::env::temp_dir().join(format!("gq-rec-{}", uuid::Uuid::new_v4()));
        let frames: Vec<f32> = (0..4410).flat_map(|i| [i as f32 / 8820.0, -0.25]).collect();
        let bytes = wav::encode_pcm16(&frames, 2, 44_100);
        let place = save(&bytes, Some(&dir)).unwrap();
        assert!(place.starts_with("saved to "), "{place}");
        let files: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
        assert_eq!(files.len(), 1);
        let path = files[0].as_ref().unwrap().path();
        assert!(path.extension().is_some_and(|e| e == "wav"));
        let pcm = wav::decode(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            (pcm.channels, pcm.sample_rate, pcm.frames()),
            (2, 44_100, 4410)
        );
        std::fs::remove_dir_all(dir).ok();
    }

    /// The whole flow in a headless app: the transport asks, the circuit
    /// runs flat out, the card shows progress, and the WAV is written.
    #[test]
    fn the_record_button_records_and_saves_a_wav() {
        let dir = std::env::temp_dir().join(format!("gq-rec-{}", uuid::Uuid::new_v4()));
        let mut app = App::new();
        app.add_plugins(SimulationRuntimePlugin {
            runtime: SimRuntime::Threadless,
        })
        .init_resource::<SimulationConfig>()
        .init_resource::<EditorState>()
        .insert_resource(RecordState {
            dir: Some(dir.clone()),
            ..Default::default()
        })
        .add_systems(Update, record_audio_system);
        // A clock into a speaker that declares 1 kHz.
        let create = |app: &mut App, kind: GateKind, label: &str| {
            app.world_mut().write_message(CreateGate {
                kind,
                position: Vec2::ZERO,
                label: Some(label.into()),
            });
            app.update();
            app.update();
            let mut q = app
                .world_mut()
                .query::<(Entity, &crate::sim::GateLabel, &crate::sim::GateIdentity)>();
            q.iter(app.world())
                .find(|(_, l, _)| l.value == label)
                .map(|(e, _, i)| (e, i.uuid))
                .unwrap()
        };
        let (_, clk) = create(
            &mut app,
            GateKind::Clock {
                period: 20,
                duty: 10,
                phase: 0,
            },
            "clk",
        );
        let (_, spk) = create(
            &mut app,
            GateKind::Speaker {
                mode: crate::sim::SpeakerMode::Level,
                w: 1,
                signed: false,
                clock: 1000,
                volume: 100,
                pan: 0,
            },
            "spk",
        );
        app.world_mut().write_message(CreateWire {
            source_gate: clk,
            source_pin: 0,
            sink_gate: spk,
            sink_pin: 0,
        });
        app.update();
        app.update();
        {
            let mut config = app.world_mut().resource_mut::<SimulationConfig>();
            config.record_seconds = 2;
            config.record_request = true;
        }
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut saw_progress = false;
        loop {
            app.update();
            let config = app.world().resource::<SimulationConfig>();
            saw_progress |= config.record_progress.is_some();
            if !app.world().resource::<RecordState>().is_recording() && saw_progress {
                break;
            }
            assert!(Instant::now() < deadline, "the recording did not finish");
        }
        let editor = app.world().resource::<EditorState>();
        assert!(
            editor
                .status
                .as_deref()
                .is_some_and(|s| s.starts_with("Recorded and saved to")),
            "{:?} / {:?}",
            editor.status,
            editor.status_failed
        );
        assert!(
            app.world()
                .resource::<SimulationConfig>()
                .record_progress
                .is_none()
        );
        assert!(
            app.world().resource::<SimBridge>().recording().is_none(),
            "the live sound and the rate are back"
        );
        let files: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
        assert_eq!(files.len(), 1);
        let pcm = wav::decode(&std::fs::read(files[0].as_ref().unwrap().path()).unwrap()).unwrap();
        // Two seconds of a 50 Hz square wave.
        assert_eq!(
            (pcm.channels, pcm.sample_rate, pcm.frames()),
            (2, 44_100, 88_200)
        );
        let left: Vec<f32> = pcm.samples.iter().step_by(2).skip(8820).copied().collect();
        let crossings = left
            .windows(2)
            .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
            .count();
        assert!(
            (88..=92).contains(&crossings),
            "{crossings} rising edges in 1.8 s of a 50 Hz tone"
        );
        std::fs::remove_dir_all(dir).ok();
    }

    /// A headless app with a clock of 20 ticks into a speaker (1-bit,
    /// level) of the given `clock`; the editor state, the transport and
    /// the record system.
    fn recording_app(clock: u32, dir: &Path) -> (App, uuid::Uuid) {
        let mut app = App::new();
        app.add_plugins(SimulationRuntimePlugin {
            runtime: SimRuntime::Threadless,
        })
        .init_resource::<SimulationConfig>()
        .init_resource::<EditorState>()
        .insert_resource(RecordState {
            dir: Some(dir.to_path_buf()),
            ..Default::default()
        })
        .add_systems(Update, record_audio_system);
        let mut make = |kind: GateKind, label: &str| {
            app.world_mut().write_message(CreateGate {
                kind,
                position: Vec2::ZERO,
                label: Some(label.into()),
            });
            app.update();
            app.update();
            let mut q = app
                .world_mut()
                .query::<(Entity, &crate::sim::GateLabel, &crate::sim::GateIdentity)>();
            q.iter(app.world())
                .find(|(_, l, _)| l.value == label)
                .map(|(e, _, i)| (e, i.uuid))
                .unwrap()
        };
        let (_, clk) = make(
            GateKind::Clock {
                period: 20,
                duty: 10,
                phase: 0,
            },
            "clk",
        );
        let (spk_entity, spk) = make(
            GateKind::Speaker {
                mode: crate::sim::SpeakerMode::Level,
                w: 1,
                signed: false,
                clock,
                volume: 100,
                pan: 0,
            },
            "spk",
        );
        app.world_mut().write_message(CreateWire {
            source_gate: clk,
            source_pin: 0,
            sink_gate: spk,
            sink_pin: 0,
        });
        app.update();
        app.update();
        let _ = spk_entity;
        (app, spk)
    }

    fn run_until_idle(app: &mut App) {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            app.update();
            if !app.world().resource::<RecordState>().is_recording() {
                return;
            }
            assert!(Instant::now() < deadline, "the recording did not finish");
        }
    }

    #[test]
    fn a_speaker_that_follows_the_transport_is_recorded_at_the_rate_it_plays_at() {
        let dir = std::env::temp_dir().join(format!("gq-rec-{}", uuid::Uuid::new_v4()));
        let (mut app, _) = recording_app(0, &dir);
        {
            let mut config = app.world_mut().resource_mut::<SimulationConfig>();
            config.tick_rate = 2000.0;
            config.record_seconds = 2;
            config.record_request = true;
        }
        run_until_idle(&mut app);
        let file = std::fs::read_dir(&dir)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let pcm = wav::decode(&std::fs::read(file).unwrap()).unwrap();
        // 2 s at 2000 ticks a second: a period of 20 ticks is 100 Hz.
        assert_eq!(pcm.frames(), 88_200);
        let left: Vec<f32> = pcm.samples.iter().step_by(2).skip(8820).copied().collect();
        let crossings = left
            .windows(2)
            .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
            .count();
        assert!((178..=182).contains(&crossings), "{crossings}");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_recording_can_be_cancelled_and_ends_when_its_speakers_are_deleted() {
        let dir = std::env::temp_dir().join(format!("gq-rec-{}", uuid::Uuid::new_v4()));
        // A 100 MHz clock: 120 s of it is more ticks than a test waits for.
        let (mut app, spk) = recording_app(100_000_000, &dir);
        // Cancelled: the transport is its own again, and nothing is saved.
        {
            let mut config = app.world_mut().resource_mut::<SimulationConfig>();
            config.record_seconds = 120;
            config.record_request = true;
        }
        app.update();
        assert!(app.world().resource::<RecordState>().is_recording());
        app.world_mut()
            .resource_mut::<SimulationConfig>()
            .record_cancel = true;
        app.update();
        assert!(!app.world().resource::<RecordState>().is_recording());
        assert!(app.world().resource::<SimBridge>().recording().is_none());
        assert!(
            app.world()
                .resource::<EditorState>()
                .status
                .as_deref()
                .is_some_and(|s| s.contains("cancelled"))
        );
        assert!(
            app.world()
                .resource::<SimulationConfig>()
                .record_progress
                .is_none()
        );
        // Every speaker deleted during a recording: it ends, broken, and
        // the simulation is not left running flat out.
        app.world_mut()
            .resource_mut::<SimulationConfig>()
            .record_request = true;
        app.update();
        assert!(app.world().resource::<RecordState>().is_recording());
        let speaker = {
            let mut q = app
                .world_mut()
                .query::<(Entity, &crate::sim::GateIdentity)>();
            q.iter(app.world()).find(|(_, i)| i.uuid == spk).unwrap().0
        };
        app.world_mut()
            .write_message(crate::sim::DeleteGate { entity: speaker });
        run_until_idle(&mut app);
        let editor = app.world().resource::<EditorState>();
        assert!(editor.status_failed, "{:?}", editor.status);
        assert!(app.world().resource::<SimBridge>().recording().is_none());
        assert!(!dir.exists(), "nothing was saved");
    }

    #[test]
    fn speakers_on_different_clocks_are_rendered_for_the_same_seconds() {
        // A speaker on a 1 MHz clock and one on 1 kHz, 2 s of the first:
        // the second is not asked for 2 000 000 ticks of its own clock.
        let rec = Recording {
            start: 0,
            end: 2_000_000,
            events: vec![(0, 0, 1), (1, 500, 1)],
            reached: 2_000_000,
            done: true,
            ..Recording::default()
        };
        let sites = [site(1_000_000, 0), site(1000, 0)];
        let frames = render(&sites, &[1_000_000.0, 1000.0], &rec, 2_000_000);
        assert_eq!(frames.len(), 2 * 88_200);
    }

    #[test]
    fn two_recordings_in_a_second_are_two_files() {
        assert_ne!(file_name(), file_name());
    }
}
