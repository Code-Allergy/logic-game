//! The anti-fatigue policy: which requests play, which are dropped, and
//! which playing voice gives way.
//!
//! [`VoicePolicy`] is pure bookkeeping: it is told the time (seconds on
//! any clock) with every call, so the tests drive it with a fake clock.
//! The player asks it before starting a voice and stops the voices it
//! names.

use super::sounds::{Fatigue, SoundId, Steal};
use super::synth::Noise;

/// The most voices that play at once, over every sound.
pub const MAX_VOICES: usize = 16;

/// The identity of a playing voice, given out by [`VoicePolicy::request`].
pub type VoiceId = u64;

/// Why a request did not play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dropped {
    /// Sooner than the sound's minimum retrigger interval.
    TooSoon,
}

/// What to do with a request.
#[derive(Debug, Clone, PartialEq)]
pub enum Decision {
    /// Start a voice with this id, after stopping `stolen`.
    Play {
        voice: VoiceId,
        stolen: Vec<VoiceId>,
    },
    Drop(Dropped),
}

#[derive(Debug, Clone, PartialEq)]
struct Voice {
    id: VoiceId,
    sound: SoundId,
    started: f64,
    ends: f64,
    gain: f32,
}

/// The playing voices and when each sound last started.
#[derive(Debug)]
pub struct VoicePolicy {
    max_voices: usize,
    voices: Vec<Voice>,
    last_start: Vec<(SoundId, f64)>,
    next_id: VoiceId,
}

impl Default for VoicePolicy {
    fn default() -> Self {
        Self::new(MAX_VOICES)
    }
}

impl VoicePolicy {
    pub fn new(max_voices: usize) -> Self {
        Self {
            max_voices: max_voices.max(1),
            voices: Vec::new(),
            last_start: Vec::new(),
            next_id: 1,
        }
    }

    /// Forget the voices that have ended by `now`; their ids.
    pub fn expire(&mut self, now: f64) -> Vec<VoiceId> {
        let mut ended = Vec::new();
        self.voices.retain(|v| {
            let over = v.ends <= now;
            if over {
                ended.push(v.id);
            }
            !over
        });
        ended
    }

    /// A request at `now` to play `sound` at `gain` for `seconds`.
    ///
    /// Dropped when the sound last started less than its minimum interval
    /// ago. Otherwise it plays, first stealing a voice of the same sound
    /// if that sound is at its own limit ([`Fatigue::max_voices`], by its
    /// [`Steal`] rule), then the oldest voice of any sound if the whole
    /// player is at [`MAX_VOICES`].
    pub fn request(
        &mut self,
        now: f64,
        sound: SoundId,
        fatigue: &Fatigue,
        gain: f32,
        seconds: f32,
    ) -> Decision {
        self.expire(now);
        if let Some((_, last)) = self.last_start.iter().find(|(s, _)| *s == sound)
            && now - last < f64::from(fatigue.min_interval)
        {
            return Decision::Drop(Dropped::TooSoon);
        }
        let mut stolen = Vec::new();
        let limit = usize::from(fatigue.max_voices.max(1));
        while self.voices.iter().filter(|v| v.sound == sound).count() >= limit {
            let same = self.voices.iter().filter(|v| v.sound == sound);
            let victim = match fatigue.steal {
                Steal::Oldest => same.min_by(|a, b| a.started.total_cmp(&b.started)),
                Steal::Quietest => same.min_by(|a, b| {
                    a.gain
                        .total_cmp(&b.gain)
                        .then(a.started.total_cmp(&b.started))
                }),
            };
            let Some(id) = victim.map(|v| v.id) else {
                break;
            };
            self.remove(id);
            stolen.push(id);
        }
        while self.voices.len() >= self.max_voices {
            let Some(id) = self
                .voices
                .iter()
                .min_by(|a, b| a.started.total_cmp(&b.started))
                .map(|v| v.id)
            else {
                break;
            };
            self.remove(id);
            stolen.push(id);
        }
        let voice = self.next_id;
        self.next_id += 1;
        self.voices.push(Voice {
            id: voice,
            sound,
            started: now,
            ends: now + f64::from(seconds.max(0.0)),
            gain,
        });
        match self.last_start.iter_mut().find(|(s, _)| *s == sound) {
            Some(entry) => entry.1 = now,
            None => self.last_start.push((sound, now)),
        }
        Decision::Play { voice, stolen }
    }

    fn remove(&mut self, id: VoiceId) {
        self.voices.retain(|v| v.id != id);
    }

    /// The number of voices playing (as of the last call that took the
    /// time).
    pub fn playing(&self) -> usize {
        self.voices.len()
    }

    /// The number of voices of `sound` playing.
    pub fn playing_of(&self, sound: SoundId) -> usize {
        self.voices.iter().filter(|v| v.sound == sound).count()
    }
}

/// The random variation of one play: a pitch ratio and a gain factor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Variation {
    /// Multiplies the playback speed.
    pub pitch: f32,
    /// Multiplies the gain; never above 1.
    pub gain: f32,
}

/// Draw the variation of one play from `rng`: the pitch within
/// [`Fatigue::pitch_semitones`] either way, the gain down by at most
/// [`Fatigue::gain_db`].
pub fn vary(fatigue: &Fatigue, rng: &mut Noise) -> Variation {
    let semitones = fatigue.pitch_semitones.abs() * rng.next_sample();
    let db = -fatigue.gain_db.abs() * rng.next_unit();
    Variation {
        pitch: 2.0f32.powf(semitones / 12.0),
        gain: 10.0f32.powf(db / 20.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLICK: SoundId = SoundId::UiClick;
    const CONFIRM: SoundId = SoundId::Confirm;

    fn fatigue(max_voices: u8, min_interval: f32, steal: Steal) -> Fatigue {
        Fatigue {
            max_voices,
            min_interval,
            steal,
            ..Fatigue::NONE
        }
    }

    fn played(decision: Decision) -> (VoiceId, Vec<VoiceId>) {
        match decision {
            Decision::Play { voice, stolen } => (voice, stolen),
            Decision::Drop(why) => panic!("dropped: {why:?}"),
        }
    }

    #[test]
    fn a_retrigger_inside_the_minimum_interval_is_dropped() {
        let mut policy = VoicePolicy::default();
        let f = fatigue(8, 0.1, Steal::Oldest);
        let mut clock = 10.0;
        played(policy.request(clock, CLICK, &f, 1.0, 1.0));
        clock += 0.05;
        assert_eq!(
            policy.request(clock, CLICK, &f, 1.0, 1.0),
            Decision::Drop(Dropped::TooSoon)
        );
        // Another sound has its own interval.
        played(policy.request(clock, CONFIRM, &f, 1.0, 1.0));
        // The dropped request did not restart the interval.
        clock += 0.06;
        played(policy.request(clock, CLICK, &f, 1.0, 1.0));
        assert_eq!(policy.playing_of(CLICK), 2);
        // No interval: every request plays.
        let free = fatigue(8, 0.0, Steal::Oldest);
        played(policy.request(clock, CLICK, &free, 1.0, 1.0));
        played(policy.request(clock, CLICK, &free, 1.0, 1.0));
    }

    #[test]
    fn a_sound_at_its_limit_steals_its_oldest_voice() {
        let mut policy = VoicePolicy::default();
        let f = fatigue(2, 0.0, Steal::Oldest);
        let (a, s) = played(policy.request(0.0, CLICK, &f, 1.0, 5.0));
        assert!(s.is_empty());
        let (b, s) = played(policy.request(0.1, CLICK, &f, 1.0, 5.0));
        assert!(s.is_empty());
        // Another sound does not count against the limit.
        let (other, s) = played(policy.request(0.15, CONFIRM, &f, 1.0, 5.0));
        assert!(s.is_empty());
        let (c, s) = played(policy.request(0.2, CLICK, &f, 1.0, 5.0));
        assert_eq!(s, [a]);
        let (_, s) = played(policy.request(0.3, CLICK, &f, 1.0, 5.0));
        assert_eq!(s, [b]);
        assert_eq!(policy.playing_of(CLICK), 2);
        assert_eq!(policy.playing_of(CONFIRM), 1);
        assert!(a < b && b < other && other < c, "ids rise");
    }

    #[test]
    fn the_quietest_voice_can_be_the_one_stolen() {
        let mut policy = VoicePolicy::default();
        let f = fatigue(3, 0.0, Steal::Quietest);
        let (_loud, _) = played(policy.request(0.0, CLICK, &f, 0.9, 5.0));
        let (quiet, _) = played(policy.request(0.1, CLICK, &f, 0.2, 5.0));
        let (mid, _) = played(policy.request(0.2, CLICK, &f, 0.5, 5.0));
        let (_, s) = played(policy.request(0.3, CLICK, &f, 0.5, 5.0));
        assert_eq!(s, [quiet]);
        // Of equals, the older.
        let (_, s) = played(policy.request(0.4, CLICK, &f, 0.5, 5.0));
        assert_eq!(s, [mid]);
    }

    #[test]
    fn voices_end_on_the_clock() {
        let mut policy = VoicePolicy::default();
        let f = fatigue(1, 0.0, Steal::Oldest);
        let (a, _) = played(policy.request(0.0, CLICK, &f, 1.0, 0.5));
        assert_eq!(policy.playing(), 1);
        assert!(policy.expire(0.4).is_empty());
        assert_eq!(policy.expire(0.5), [a]);
        assert_eq!(policy.playing(), 0);
        // Ended: nothing to steal.
        played(policy.request(0.0, CLICK, &f, 1.0, 0.5));
        let (_, s) = played(policy.request(0.6, CLICK, &f, 1.0, 0.5));
        assert!(s.is_empty());
    }

    #[test]
    fn the_whole_player_has_a_limit_too() {
        let mut policy = VoicePolicy::new(3);
        let f = fatigue(8, 0.0, Steal::Quietest);
        let (a, _) = played(policy.request(0.0, CLICK, &f, 0.1, 9.0));
        let (b, _) = played(policy.request(0.1, CONFIRM, &f, 1.0, 9.0));
        played(policy.request(0.2, SoundId::Error, &f, 1.0, 9.0));
        // Full: the oldest of any sound goes.
        let (_, s) = played(policy.request(0.3, SoundId::Preview, &f, 1.0, 9.0));
        assert_eq!(s, [a]);
        let (_, s) = played(policy.request(0.4, SoundId::Preview, &f, 1.0, 9.0));
        assert_eq!(s, [b]);
        assert_eq!(policy.playing(), 3);
        // Both limits at once: its own voice, and no more than needed.
        let one = fatigue(1, 0.0, Steal::Oldest);
        let (_, s) = played(policy.request(0.5, SoundId::Error, &one, 1.0, 9.0));
        assert_eq!(s.len(), 1);
        assert_eq!(policy.playing(), 3);
        assert_eq!(policy.playing_of(SoundId::Error), 1);
        // A limit of zero is treated as one.
        assert_eq!(VoicePolicy::new(0).max_voices, 1);
    }

    #[test]
    fn variation_stays_inside_its_ranges_and_is_seeded() {
        let f = Fatigue {
            pitch_semitones: 1.0,
            gain_db: 3.0,
            ..Fatigue::NONE
        };
        let mut rng = Noise::new(42);
        let (low, high) = (2.0f32.powf(-1.0 / 12.0), 2.0f32.powf(1.0 / 12.0));
        let floor = 10.0f32.powf(-3.0 / 20.0);
        let mut pitches = Vec::new();
        for _ in 0..2000 {
            let v = vary(&f, &mut rng);
            assert!(v.pitch >= low - 1e-6 && v.pitch <= high + 1e-6);
            assert!(v.gain <= 1.0 && v.gain >= floor - 1e-6);
            pitches.push(v.pitch);
        }
        // It does vary, both ways.
        assert!(pitches.iter().any(|p| *p < 0.97));
        assert!(pitches.iter().any(|p| *p > 1.03));
        // The same seed gives the same sequence.
        let mut a = Noise::new(9);
        let mut b = Noise::new(9);
        for _ in 0..10 {
            assert_eq!(vary(&f, &mut a), vary(&f, &mut b));
        }
        // No ranges: no variation.
        let v = vary(&Fatigue::NONE, &mut rng);
        assert_eq!((v.pitch, v.gain), (1.0, 1.0));
    }
}
