//! The Bevy side of the speakers: one voice that plays every speaker of
//! the running design, started and stopped by the design, and the
//! per-frame upkeep of what it plays.
//!
//! The simulation's thread fills the ring ([`SimBridge::speaker_ring`]);
//! the voice ([`Voice::speakers`]) is a third source of voice beside the
//! clip and the bed: its decoder pulls from the ring on the audio thread
//! (`super::speaker::SpeakerMix`). Nothing here runs per tick or per
//! sample: a frame checks whether the speakers or the settings changed.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bevy::audio::{AudioPlayer, PlaybackSettings};
use bevy::prelude::*;
use logi_sim::stream::StreamRing;

use super::player::{AudioGate, AudioMixer, Voice};
use super::speaker::{SpeakerClock, SpeakerFeed, SpeakerMode, StreamConfig};
use crate::sim::SimBridge;
use crate::sim::speaker::SpeakerParams;

/// The speakers' voice, if one is playing.
#[derive(Resource, Default)]
pub struct SpeakerVoice {
    feed: Option<Arc<SpeakerFeed>>,
    entity: Option<Entity>,
    stop: Option<Arc<AtomicBool>>,
    ring: Option<Arc<StreamRing>>,
    /// The bridge's speaker generation the configs were taken at.
    generation: u64,
    floor: f32,
}

impl SpeakerVoice {
    /// Whether a voice is playing the design's speakers.
    pub fn is_playing(&self) -> bool {
        self.entity.is_some()
            || self
                .stop
                .as_ref()
                .is_some_and(|s| !s.load(Ordering::Relaxed))
    }

    /// What speaker `stream` is doing and how fast the simulation runs for
    /// it, as a fraction of its clock.
    pub fn status(&self, stream: usize) -> Option<(SpeakerMode, f32)> {
        let s = self.feed.as_ref()?.status(stream)?;
        Some((s.mode(), s.speed()))
    }

    /// The feed, for tests and Record.
    pub fn feed(&self) -> Option<&Arc<SpeakerFeed>> {
        self.feed.as_ref()
    }
}

/// The audio config of a speaker.
pub fn stream_config(p: &SpeakerParams) -> StreamConfig {
    StreamConfig {
        width: p.w,
        signed: p.signed,
        clock: if p.clock_hz > 0 {
            SpeakerClock::Hz(f64::from(p.clock_hz))
        } else {
            SpeakerClock::Follow
        },
        volume: f32::from(p.volume.min(100)) / 100.0,
        pan: f32::from(p.pan.clamp(-100, 100)) / 100.0,
        ..StreamConfig::default()
    }
}

/// Start the speakers' voice when the design has speakers (and the sound
/// may start), keep its configs and floor current, and stop it when the
/// speakers are gone.
pub fn speaker_voice_system(
    bridge: Option<Res<SimBridge>>,
    mixer: Res<AudioMixer>,
    gate: Res<AudioGate>,
    mut state: ResMut<SpeakerVoice>,
    mut voices: Option<ResMut<Assets<Voice>>>,
    mut commands: Commands,
) {
    let (ring, sites, generation) = match &bridge {
        Some(b) => (b.speaker_ring(), b.speakers(), b.speaker_generation()),
        None => (None, &[][..], 0),
    };
    // The speakers are gone, or the ring is another one: stop.
    let wanted = ring.is_some() && !sites.is_empty();
    let same_ring = match (&state.ring, ring) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        _ => false,
    };
    if state.feed.is_some() && (!wanted || !same_ring) {
        if let Some(stop) = state.stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
        state.entity = None;
        state.feed = None;
        state.ring = None;
    }
    if !wanted {
        return;
    }
    let ring = ring.expect("wanted").clone();
    if state.feed.is_none() {
        state.feed = Some(SpeakerFeed::new(ring.clone()));
        state.ring = Some(ring);
        state.generation = u64::MAX;
    }
    let feed = state.feed.clone().expect("just made");
    if state.generation != generation {
        feed.set_configs(sites.iter().map(|s| stream_config(&s.params)).collect());
        state.generation = generation;
    }
    let floor = mixer.settings.speaker_floor;
    if state.floor != floor {
        feed.set_floor(floor);
        state.floor = floor;
    }
    // The voice itself: only once sound may start, and only with an audio
    // output to play it (a headless tool has none).
    if state.stop.is_none()
        && gate.unlocked
        && let Some(voices) = voices.as_deref_mut()
    {
        let stop = Arc::new(AtomicBool::new(false));
        let voice = voices.add(Voice::speakers(feed, mixer.live().clone(), stop.clone()));
        let entity = commands
            .spawn((AudioPlayer(voice), PlaybackSettings::DESPAWN))
            .id();
        state.stop = Some(stop);
        state.entity = Some(entity);
    }
}
