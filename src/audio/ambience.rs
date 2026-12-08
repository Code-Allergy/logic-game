//! The background beds: one endless voice at a time on the Ambient bus,
//! chosen by where the player is, crossfaded when that changes.
//!
//! A bed is not a request ([`PlaySound`](super::PlaySound) refuses one):
//! it is a state. Every frame [`ambience_system`] works out the bed that
//! should be playing ([`wanted_bed`]) and, when it is not the one that
//! is, tells the playing one to stop (it fades out over [`BED_FADE`]
//! seconds and ends) and starts the wanted one (fading in over as long):
//! a crossfade. The voice is the player's [`Voice`] with the bed's
//! generator as its source ([`Voice::bed`], `bed::BedGen`: generated
//! live, never a loop), so it follows the Ambient bus's volume and mute
//! and the window's focus live, like any other voice.
//!
//! No bed plays under "Reduce sound", nor before the browser has allowed
//! sound (it starts, fading in, once the player has clicked or pressed a
//! key).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bevy::audio::{AudioPlayer, PlaybackSettings};
use bevy::prelude::*;

use super::mix::AudioSettings;
use super::player::{AudioGate, AudioMixer, DESPAWN_GRACE, SoundBank, Voice};
use super::sounds::SoundId;
use crate::GameState;

/// Seconds a bed takes to fade in, and to fade out once it is stopped.
pub const BED_FADE: f32 = 1.0;

/// The bed of a screen: the title's drone on the title screen and on the
/// demo map (a menu like it), the room tone in the editor, none
/// elsewhere.
pub fn bed_of(state: &GameState) -> Option<SoundId> {
    match state {
        GameState::MainMenu | GameState::DemoMap => Some(SoundId::TitleAmbience),
        GameState::Simulating => Some(SoundId::EditorRoomTone),
        GameState::Loading | GameState::Paused | GameState::Settings => None,
    }
}

/// The bed that should be playing: the screen's ([`bed_of`]), or none
/// under "Reduce sound", before the browser allows sound, and in an app
/// without the game's states (a tool, a test).
pub fn wanted_bed(
    state: Option<&GameState>,
    settings: &AudioSettings,
    gate: AudioGate,
) -> Option<SoundId> {
    if settings.reduce || !gate.unlocked {
        return None;
    }
    state.and_then(bed_of)
}

struct Bed {
    id: SoundId,
    entity: Option<Entity>,
    stop: Arc<AtomicBool>,
}

/// The bed that is playing and the ones fading out.
#[derive(Resource, Default)]
pub struct Ambience {
    current: Option<Bed>,
    /// Stopped beds: the entity, and when it is removed if the audio
    /// output has not done so.
    leaving: Vec<(Option<Entity>, f64)>,
    /// Beds started so far.
    pub started: u64,
}

impl Ambience {
    /// The bed that is playing (or fading in).
    pub fn playing(&self) -> Option<SoundId> {
        self.current.as_ref().map(|bed| bed.id)
    }

    /// How many stopped beds are still fading out.
    pub fn fading_out(&self) -> usize {
        self.leaving.len()
    }

    /// Bring the playing bed in line with `wanted` at `now`: stop the
    /// current one if it is another, and say whether `wanted` is to be
    /// started.
    fn change(&mut self, now: f64, wanted: Option<SoundId>) -> Option<SoundId> {
        if self.playing() != wanted
            && let Some(bed) = self.current.take()
        {
            bed.stop.store(true, Ordering::Relaxed);
            self.leaving
                .push((bed.entity, now + f64::from(BED_FADE) + DESPAWN_GRACE));
        }
        wanted.filter(|_| self.current.is_none())
    }
}

/// Keep the wanted bed playing (see the module docs).
#[allow(clippy::too_many_arguments)]
pub fn ambience_system(
    state: Option<Res<State<GameState>>>,
    time: Res<Time<Real>>,
    bank: Res<SoundBank>,
    mixer: Res<AudioMixer>,
    gate: Res<AudioGate>,
    mut ambience: ResMut<Ambience>,
    mut voices: Option<ResMut<Assets<Voice>>>,
    mut commands: Commands,
) {
    let now = time.elapsed_secs_f64();
    let ambience = ambience.bypass_change_detection();
    // Beds that have faded out: remove what the output left behind.
    ambience.leaving.retain(|(entity, despawn_at)| {
        if *despawn_at > now {
            return true;
        }
        if let Some(entity) = entity
            && let Ok(mut entity) = commands.get_entity(*entity)
        {
            entity.try_despawn();
        }
        false
    });
    let wanted = wanted_bed(state.as_deref().map(State::get), &mixer.settings, *gate);
    let Some(id) = ambience.change(now, wanted) else {
        return;
    };
    // Nothing to play it on (no audio plugin), or not a bed after all:
    // asked again next frame.
    let (Some(recipe), Some(voices)) = (bank.def(id).bed(), voices.as_deref_mut()) else {
        return;
    };
    let stop = Arc::new(AtomicBool::new(false));
    let voice = voices.add(Voice::bed(
        recipe.clone(),
        bank.def(id).bus,
        BED_FADE,
        mixer.live().clone(),
        stop.clone(),
    ));
    let entity = commands
        .spawn((AudioPlayer(voice), PlaybackSettings::DESPAWN))
        .id();
    ambience.current = Some(Bed {
        id,
        entity: Some(entity),
        stop,
    });
    ambience.started += 1;
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPEN: AudioGate = AudioGate { unlocked: true };

    #[test]
    fn each_screen_has_its_bed() {
        let settings = AudioSettings::default();
        let wanted = |state| wanted_bed(Some(&state), &settings, OPEN);
        assert_eq!(wanted(GameState::MainMenu), Some(SoundId::TitleAmbience));
        assert_eq!(wanted(GameState::DemoMap), Some(SoundId::TitleAmbience));
        assert_eq!(wanted(GameState::Simulating), Some(SoundId::EditorRoomTone));
        assert_eq!(wanted(GameState::Loading), None);
        // No states (a tool): no bed.
        assert_eq!(wanted_bed(None, &settings, OPEN), None);
        for state in [
            GameState::MainMenu,
            GameState::DemoMap,
            GameState::Simulating,
        ] {
            let bed = bed_of(&state).unwrap();
            assert!(bed.is_bed(), "{bed:?}");
            assert_eq!(bed.def().bus, crate::audio::Bus::Ambient);
        }
    }

    #[test]
    fn no_bed_under_reduce_sound_or_before_the_browser_allows_sound() {
        let mut settings = AudioSettings::default();
        let title = GameState::MainMenu;
        let locked = AudioGate { unlocked: false };
        assert_eq!(wanted_bed(Some(&title), &settings, locked), None);
        settings.reduce = true;
        assert_eq!(wanted_bed(Some(&title), &settings, OPEN), None);
        // A muted Ambient bus does not stop the bed: it plays on at gain
        // 0, so it is there, live, when the mute is lifted.
        settings.reduce = false;
        settings.muted[crate::audio::Bus::Ambient.index()] = true;
        assert_eq!(
            wanted_bed(Some(&title), &settings, OPEN),
            Some(SoundId::TitleAmbience)
        );
    }

    #[test]
    fn a_change_of_bed_stops_the_old_one_and_asks_for_the_new() {
        let mut ambience = Ambience::default();
        let (title, room) = (SoundId::TitleAmbience, SoundId::EditorRoomTone);
        assert_eq!(ambience.change(0.0, None), None);
        // Wanted and not playing: to be started (again each frame until
        // its file is there).
        assert_eq!(ambience.change(0.0, Some(title)), Some(title));
        assert_eq!(ambience.change(0.1, Some(title)), Some(title));
        let stop = Arc::new(AtomicBool::new(false));
        ambience.current = Some(Bed {
            id: title,
            entity: None,
            stop: stop.clone(),
        });
        // Playing what is wanted: nothing to do.
        assert_eq!(ambience.change(1.0, Some(title)), None);
        assert!(!stop.load(Ordering::Relaxed));
        assert_eq!(ambience.fading_out(), 0);
        // Another bed: the old one is told to stop (it fades out), the
        // new one starts: a crossfade.
        assert_eq!(ambience.change(2.0, Some(room)), Some(room));
        assert!(stop.load(Ordering::Relaxed));
        assert_eq!(ambience.playing(), None);
        assert_eq!(ambience.fading_out(), 1);
        let removed_at = ambience.leaving[0].1;
        assert!((removed_at - (2.0 + f64::from(BED_FADE) + DESPAWN_GRACE)).abs() < 1e-9);
        // No bed wanted ("Reduce sound"): the playing one stops, nothing
        // starts.
        let stop = Arc::new(AtomicBool::new(false));
        ambience.current = Some(Bed {
            id: room,
            entity: None,
            stop: stop.clone(),
        });
        assert_eq!(ambience.change(3.0, None), None);
        assert!(stop.load(Ordering::Relaxed));
        assert_eq!(ambience.playing(), None);
    }
}
