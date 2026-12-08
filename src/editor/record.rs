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
}

/// The recording under way, if any.
#[derive(Resource, Default)]
pub struct RecordState {
    active: Option<Active>,
    /// Where the last recording was saved (native), for the status line.
    pub last_saved: Option<String>,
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
        tick_rate.max(1.0)
    }
}

/// The stereo frames of a recording, at 44.1 kHz.
pub fn render(sites: &[SpeakerSite], clocks: &[f64], rec: &Recording, ticks: u64) -> Vec<f32> {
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
    render_recording(&streams, ticks)
}

/// A file name for a recording: `speakers-<seconds since the epoch>.wav`.
pub fn file_name() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    format!("speakers-{secs}.wav")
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
pub fn save(bytes: &[u8]) -> Result<String, String> {
    let name = file_name();
    if file_io::AVAILABLE {
        file_io::download(&name, "audio/wav", bytes)?;
        Ok(format!("downloaded as {name}"))
    } else {
        save_in(&recordings_dir(), &name, bytes).map(|p| format!("saved to {}", p.display()))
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
) {
    if config.record_request {
        config.record_request = false;
        if state.active.is_none() {
            let seconds = config.record_seconds.clamp(1, MAX_SECONDS);
            let sites: Vec<SpeakerSite> = bridge.speakers().to_vec();
            let clocks: Vec<f64> = sites
                .iter()
                .map(|s| clock_of(s, config.tick_rate))
                .collect();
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
                    });
                    config.record_progress = Some(0.0);
                    editor.status = Some(format!("Recording {seconds} s of sound…"));
                }
                None => editor.fail("There is no speaker in this circuit to record.".into()),
            }
        }
    }
    let Some(active) = &state.active else { return };
    let progress = {
        let r = active.recording.lock().unwrap_or_else(|e| e.into_inner());
        (!r.done).then(|| (r.reached - r.start) as f32 / (r.end - r.start).max(1) as f32)
    };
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
    let frames = render(&active.sites, &active.clocks, &rec, active.ticks);
    let bytes = wav::encode_pcm16(&frames, 2, crate::audio::synth::SAMPLE_RATE);
    let saved = save(&bytes);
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
    let lost = if rec.lost > 0 {
        format!(" ({} events were lost)", rec.lost)
    } else {
        String::new()
    };
    match saved {
        Ok(place) => {
            editor.status = Some(format!("Recorded and {place}{lost}."));
            state.last_saved = Some(place);
        }
        Err(e) => editor.fail(format!("Recorded, but it could not be saved: {e}")),
    }
}
