//! Cues: how the game asks for its sounds.
//!
//! * [`Sfx`] is the system parameter the game's systems use where the
//!   player did something: `sfx.play(SoundId::WireSnap)`. It is there
//!   whether or not the app has sound (a tool, a test: nothing happens).
//! * [`Cascades`] plays the few timed hits several parts deleted at once
//!   make ([`Sfx::parts_deleted`]): a handful at most, whatever the
//!   number of parts.
//! * [`TitleCues`] plays the title's arrival and the start transition
//!   from the game's state.
//!
//! Sounds are for what the player did. What the program does to the
//! circuit (loading a workspace, an undo's restore, a tool's edits) goes
//! through none of these, so it is silent however many parts it touches.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::player::{PlaySound, SoundBank, SoundClip};
use super::sounds::SoundId;
use crate::GameState;

/// Ask for sounds from a system of the game. Works (and does nothing)
/// without the audio plugin.
#[derive(SystemParam)]
pub struct Sfx<'w> {
    out: Option<ResMut<'w, Messages<PlaySound>>>,
    cascades: Option<ResMut<'w, Cascades>>,
}

impl Sfx<'_> {
    /// The sound as it is.
    pub fn play(&mut self, id: SoundId) {
        self.send(PlaySound::new(id));
    }

    pub fn send(&mut self, request: PlaySound) {
        if let Some(out) = self.out.as_deref_mut() {
            out.write(request);
        }
    }

    /// `count` parts were deleted by one action: nothing for none, the
    /// delete sound for one, a short cascade for more
    /// ([`delete_cascade`]).
    pub fn parts_deleted(&mut self, count: usize) {
        match count {
            0 => {}
            1 => self.play(SoundId::PartDelete),
            _ => {
                if let Some(cascades) = self.cascades.as_deref_mut() {
                    cascades.start(delete_cascade(count));
                }
            }
        }
    }

    /// The player set an input to `value`: on for anything but 0.
    pub fn input_set(&mut self, value: u64) {
        self.play(input_sound(value));
    }
}

/// The sound of an input set to `value`.
pub fn input_sound(value: u64) -> SoundId {
    if value == 0 {
        SoundId::InputOff
    } else {
        SoundId::InputOn
    }
}

/// The most hits a delete of several parts makes: five, for five parts
/// or five hundred.
pub const CASCADE_MAX_HITS: usize = 5;

/// Seconds between the hits of a cascade.
pub const CASCADE_INTERVAL: f32 = 0.055;

/// Semitones each hit of a cascade is below the one before.
pub const CASCADE_STEP_SEMITONES: f32 = 1.5;

/// The hits of `count` parts deleted at once: one a part up to
/// [`CASCADE_MAX_HITS`], [`CASCADE_INTERVAL`] apart, each lower and a
/// little quieter than the one before (the sound's own random variation
/// comes on top). The delay of each, in seconds, and its request.
pub fn delete_cascade(count: usize) -> Vec<(f32, PlaySound)> {
    (0..count.min(CASCADE_MAX_HITS))
        .map(|i| {
            let n = i as f32;
            let pitch = 2f32.powf(-n * CASCADE_STEP_SEMITONES / 12.0);
            (
                n * CASCADE_INTERVAL,
                PlaySound::new(SoundId::PartDeleteMany)
                    .pitch(pitch)
                    .gain(1.0 - 0.1 * n),
            )
        })
        .collect()
}

/// Timed hits waiting to be asked for. One cascade at a time: a new one
/// replaces what is left of the last.
#[derive(Resource, Debug, Default)]
pub struct Cascades {
    /// A cascade started this frame: delays not yet turned into times.
    fresh: Option<Vec<(f32, PlaySound)>>,
    /// Hits and when they are due, soonest first.
    pending: Vec<(f64, PlaySound)>,
}

impl Cascades {
    /// Play `hits` (delay in seconds, request), replacing a cascade
    /// still under way.
    pub fn start(&mut self, hits: Vec<(f32, PlaySound)>) {
        self.fresh = Some(hits);
    }

    /// The hits to ask for at `now`.
    pub fn due(&mut self, now: f64) -> Vec<PlaySound> {
        if let Some(hits) = self.fresh.take() {
            self.pending = hits
                .into_iter()
                .map(|(delay, request)| (now + f64::from(delay.max(0.0)), request))
                .collect();
            self.pending.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        let ready = self.pending.iter().take_while(|(at, _)| *at <= now).count();
        self.pending.drain(..ready).map(|(_, r)| r).collect()
    }

    /// Hits not yet asked for.
    pub fn waiting(&self) -> usize {
        self.fresh.as_ref().map_or(0, Vec::len) + self.pending.len()
    }
}

/// Ask for the cascade hits that are due.
pub fn cascade_system(
    time: Res<Time<Real>>,
    mut cascades: ResMut<Cascades>,
    mut out: MessageWriter<PlaySound>,
) {
    if cascades.waiting() == 0 {
        return;
    }
    for request in cascades.due(time.elapsed_secs_f64()) {
        out.write(request);
    }
}

/// How long after the title appears its sound may still start: its file
/// is read in the background, and a sound that comes later than this
/// would mark nothing.
pub const TITLE_APPEAR_WINDOW: f64 = 3.0;

/// The title's two cues, from the game's state: [`SoundId::TitleAppear`]
/// when the title screen appears, [`SoundId::StartTransition`] when the
/// player leaves it into the game.
#[derive(Debug, Default)]
pub struct TitleCues {
    last: Option<GameState>,
    /// The title appeared and its sound has not been asked for: until
    /// when it still may be.
    appear_until: Option<f64>,
}

impl TitleCues {
    /// The cue of this frame. `clip_ready` is whether the arrival's file
    /// is loaded: the request waits for it (a request without its file
    /// is dropped), up to [`TITLE_APPEAR_WINDOW`]. In a browser the
    /// request is then still dropped until the player's first gesture;
    /// it is not kept for later.
    pub fn frame(&mut self, now: f64, state: &GameState, clip_ready: bool) -> Option<SoundId> {
        let title = GameState::MainMenu;
        let was_title = self.last.as_ref() == Some(&title);
        let is_title = *state == title;
        self.last = Some(state.clone());
        if is_title && !was_title {
            self.appear_until = Some(now + TITLE_APPEAR_WINDOW);
        }
        if !is_title {
            self.appear_until = None;
            return was_title.then_some(SoundId::StartTransition);
        }
        match self.appear_until {
            Some(until) if now > until => {
                self.appear_until = None;
                None
            }
            Some(_) if clip_ready => {
                self.appear_until = None;
                Some(SoundId::TitleAppear)
            }
            _ => None,
        }
    }
}

/// Ask for the title's cues ([`TitleCues`]).
pub fn title_cues_system(
    state: Option<Res<State<GameState>>>,
    time: Res<Time<Real>>,
    bank: Res<SoundBank>,
    clips: Option<Res<Assets<SoundClip>>>,
    mut cues: Local<TitleCues>,
    mut out: MessageWriter<PlaySound>,
) {
    let Some(state) = state else { return };
    let ready = bank
        .usable_clip(SoundId::TitleAppear, clips.as_deref())
        .is_some();
    if let Some(id) = cues.frame(time.elapsed_secs_f64(), state.get(), ready) {
        out.write(PlaySound::new(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_delete_of_many_parts_is_a_handful_of_falling_hits() {
        assert!(delete_cascade(0).is_empty());
        for count in [2, 3, 5, 6, 40, 500, 100_000] {
            let hits = delete_cascade(count);
            assert_eq!(hits.len(), count.min(CASCADE_MAX_HITS), "{count} parts");
            assert!(hits.len() <= 5);
            assert_eq!(hits[0].0, 0.0, "the first hit is at once");
            for pair in hits.windows(2) {
                let ((t0, a), (t1, b)) = (pair[0], pair[1]);
                assert!((t1 - t0 - CASCADE_INTERVAL).abs() < 1e-6);
                assert!(b.pitch < a.pitch, "each hit is lower");
                assert!(b.gain < a.gain && b.gain > 0.5);
                let semitones = 12.0 * (a.pitch / b.pitch).log2();
                assert!((semitones - CASCADE_STEP_SEMITONES).abs() < 1e-3);
            }
            assert!(hits.iter().all(|(_, r)| r.id == SoundId::PartDeleteMany));
            // The whole cascade is over in a quarter of a second.
            assert!(hits.last().unwrap().0 < 0.25);
        }
        // The sound lets every hit of a cascade play.
        let fatigue = SoundId::PartDeleteMany.def().fatigue;
        assert!(usize::from(fatigue.max_voices) >= CASCADE_MAX_HITS);
        assert!(fatigue.min_interval < CASCADE_INTERVAL);
    }

    #[test]
    fn a_cascade_plays_out_on_the_clock_and_a_new_one_replaces_it() {
        let mut cascades = Cascades::default();
        assert!(cascades.due(0.0).is_empty());
        cascades.start(delete_cascade(500));
        assert_eq!(cascades.waiting(), 5);
        // The first hit at once, the others as their time comes.
        assert_eq!(cascades.due(10.0).len(), 1);
        assert_eq!(cascades.due(10.0).len(), 0);
        assert_eq!(cascades.due(10.06).len(), 1);
        assert_eq!(
            cascades.due(10.17).len(),
            2,
            "a slow frame plays what is due"
        );
        assert_eq!(cascades.waiting(), 1);
        // Another delete before it is over: its hits, not both.
        cascades.start(delete_cascade(2));
        assert_eq!(cascades.waiting(), 3);
        assert_eq!(cascades.due(10.2).len(), 1);
        assert_eq!(cascades.waiting(), 1);
        assert_eq!(cascades.due(11.0).len(), 1);
        assert_eq!(cascades.waiting(), 0);
        assert!(cascades.due(12.0).is_empty());
    }

    #[test]
    fn the_title_cues_follow_the_state() {
        let (title, game) = (GameState::MainMenu, GameState::Simulating);
        let mut cues = TitleCues::default();
        // The title appears; its file is still loading.
        assert_eq!(cues.frame(0.0, &title, false), None);
        assert_eq!(cues.frame(0.2, &title, false), None);
        // Loaded: the arrival, once.
        assert_eq!(cues.frame(0.4, &title, true), Some(SoundId::TitleAppear));
        assert_eq!(cues.frame(0.5, &title, true), None);
        // Into the game: the transition, once.
        assert_eq!(cues.frame(5.0, &game, true), Some(SoundId::StartTransition));
        assert_eq!(cues.frame(5.1, &game, true), None);
        // The demo map and back is not the title.
        assert_eq!(cues.frame(6.0, &GameState::DemoMap, true), None);
        assert_eq!(cues.frame(7.0, &game, true), None);

        // A file that comes too late marks nothing.
        let mut late = TitleCues::default();
        assert_eq!(late.frame(0.0, &title, false), None);
        assert_eq!(late.frame(TITLE_APPEAR_WINDOW + 0.1, &title, true), None);
        assert_eq!(late.frame(TITLE_APPEAR_WINDOW + 0.2, &title, true), None);
        // Leaving before it played: the transition, and no arrival after.
        let mut quick = TitleCues::default();
        assert_eq!(quick.frame(0.0, &title, false), None);
        assert_eq!(
            quick.frame(0.1, &GameState::DemoMap, true),
            Some(SoundId::StartTransition)
        );
        // An app that starts in the game (a tool) has no title to leave.
        let mut tool = TitleCues::default();
        assert_eq!(tool.frame(0.0, &game, true), None);
    }

    #[test]
    fn an_input_sounds_on_or_off() {
        assert_eq!(input_sound(0), SoundId::InputOff);
        assert_eq!(input_sound(1), SoundId::InputOn);
        assert_eq!(input_sound(0xF0), SoundId::InputOn);
    }
}
