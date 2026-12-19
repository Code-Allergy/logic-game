//! The clock: the soft clicks (and, faster, the relay chatter) of a
//! simulation running at a low rate. Heard only while it runs.
//!
//! # What is heard
//!
//! | Tick rate | Sound |
//! | --- | --- |
//! | up to 15 Hz | one click a tick; ticks and tocks take turns |
//! | 15 to 45 Hz | the clicks give way to chatter, equal power |
//! | 45 to 60 Hz | chatter alone |
//! | 60 to 100 Hz | the chatter fades out |
//! | above, or unlimited | silence |
//!
//! There is no whir above the range: a steady tone under the room tone
//! is the first thing the ear tires of, and at those rates the player is
//! watching values, not counting ticks. [`clock_mix`] is the table.
//!
//! # How it is made
//!
//! Nothing here runs per tick. [`clock_system`] (once a frame) turns
//! [`SimActivity`] and the settings into one number, the rate in Hz
//! ([`clock_rate`]; 0 when paused, unlimited, off or under "Reduce
//! sound"), and stores it in the shared [`ClockControl`]. A single live
//! voice ([`ClockGen`], played like a bed: `Voice::clock`) reads it on the
//! audio thread and makes the clicks itself, so each starts on its own
//! sample: a [`Metronome`] puts them `sample_rate / rate` frames apart,
//! evenly, however the frames of the game fall (10 clicks a second at 60
//! frames a second would otherwise be bunched at frame starts, or missing
//! from five frames in six).
//!
//! The rate is the configured one, not the frame's tick count: a frame
//! holds 0 or 1 ticks at 10 Hz, and a rate worked out from that would
//! stutter. If the engine cannot keep its rate the clicks still follow
//! the configured one (listed in the known limits of `docs/audio.md`).
//!
//! The rising and falling halves of a clock are not distinguishable from
//! [`SimActivity`] (`signals_changed` is not filled), so a click is one
//! tick and the sound alternates two close variants, [`SoundId::ClockTick`]
//! and [`SoundId::ClockTock`] (the second a little duller). Each click
//! also varies in gain, pitch and pan within small bounds, so it is not
//! a metronome; its time is exact.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use bevy::audio::{AudioPlayer, PlaybackSettings};
use bevy::prelude::*;

use super::activity::SimActivity;
use super::mix::{AudioSettings, pan_gains};
use super::player::{AudioGate, AudioMixer, SoundBank, Voice};
use super::sounds::{SoundId, SoundSource};
use super::synth::{Noise, SAMPLE_RATE};

/// Up to this many ticks a second every tick is a click.
pub const CLICK_FULL_HZ: f32 = 15.0;
/// From here (ticks a second) the clicks are gone and only chatter is
/// heard.
pub const CHATTER_FULL_HZ: f32 = 45.0;
/// Above this the chatter starts to fade out.
pub const CHATTER_FADE_HZ: f32 = 60.0;
/// At and above this the clock is silent.
pub const SILENT_HZ: f32 = 100.0;

/// Chatter grains a second for each tick a second.
pub const GRAINS_PER_TICK: f32 = 1.0;

/// The level of the whole clock voice, so that it sits about as loud as
/// the editor's room tone (see the test
/// `the_clock_is_about_as_loud_as_the_room_tone`).
pub const CLOCK_GAIN: f32 = 1.0;

/// Gain variation of a click: up to this many dB quieter, never louder.
pub const CLICK_GAIN_DB: f32 = 1.5;
/// Pitch variation of a click, in semitones either way.
pub const CLICK_PITCH: f32 = 0.4;
/// Pan variation of a click, either way (-1 left, 1 right).
pub const CLICK_PAN: f32 = 0.2;
/// The same for a grain of chatter.
pub const GRAIN_GAIN_DB: f32 = 4.0;
pub const GRAIN_PITCH: f32 = 1.5;
pub const GRAIN_PAN: f32 = 0.35;

/// Clicks and grains that may sound at once (a new one beyond this is
/// dropped: at 100 grains a second of 14 ms there are two at a time).
const MAX_PLAYS: usize = 24;

/// A level below this makes no click at all.
const AUDIBLE: f32 = 0.01;

/// Frames between reads of the shared rate.
const POLL: usize = 32;

/// `x` from 0 to 1 eased at both ends.
fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// How much of the clicks and of the chatter is heard at `rate` ticks a
/// second, each 0 to 1. The clicks fade into the chatter over
/// [`CLICK_FULL_HZ`] to [`CHATTER_FULL_HZ`] at equal power (the sum of
/// the squares is 1, so the texture does not dip in the middle); the
/// chatter fades out over [`CHATTER_FADE_HZ`] to [`SILENT_HZ`]; nothing at
/// 0 or below, or at and above [`SILENT_HZ`].
pub fn clock_mix(rate: f32) -> (f32, f32) {
    if !rate.is_finite() || rate <= 0.0 || rate >= SILENT_HZ {
        return (0.0, 0.0);
    }
    if rate <= CLICK_FULL_HZ {
        return (1.0, 0.0);
    }
    if rate < CHATTER_FULL_HZ {
        let t = smooth((rate - CLICK_FULL_HZ) / (CHATTER_FULL_HZ - CLICK_FULL_HZ));
        let angle = t * std::f32::consts::FRAC_PI_2;
        return (angle.cos(), angle.sin());
    }
    if rate <= CHATTER_FADE_HZ {
        return (0.0, 1.0);
    }
    let t = smooth((rate - CHATTER_FADE_HZ) / (SILENT_HZ - CHATTER_FADE_HZ));
    (0.0, 1.0 - t)
}

/// The rate the clock is to sound at, in ticks a second: the
/// simulation's configured rate while it runs, and 0 (silence) when it
/// is paused (a single step has its own sound), unlimited or above
/// [`SILENT_HZ`], with "Clock ticks" off, under "Reduce sound", or before
/// the browser allows sound.
pub fn clock_rate(activity: &SimActivity, settings: &AudioSettings, gate: AudioGate) -> f32 {
    if !activity.running || !settings.clock_ticks || settings.reduce || !gate.unlocked {
        return 0.0;
    }
    match activity.tick_rate {
        Some(hz) if hz.is_finite() && hz > 0.0 && hz < f64::from(SILENT_HZ) => hz as f32,
        _ => 0.0,
    }
}

/// The rate the clock voice reads, shared between the game's thread and
/// the audio thread.
#[derive(Debug, Default)]
pub struct ClockControl {
    rate: AtomicU32,
}

impl ClockControl {
    pub fn set_rate(&self, hz: f32) {
        let hz = if hz.is_finite() { hz.max(0.0) } else { 0.0 };
        self.rate.store(hz.to_bits(), Ordering::Relaxed);
    }

    pub fn rate(&self) -> f32 {
        f32::from_bits(self.rate.load(Ordering::Relaxed))
    }
}

/// Puts a beat at an exact spacing: [`Metronome::step`] is called once a
/// frame and says when a beat starts. The first beat of a run is at once;
/// the following ones are `sample_rate / rate` frames apart, to within
/// one frame (the fraction is carried, not rounded away).
#[derive(Debug, Clone)]
pub struct Metronome {
    owed: f64,
}

impl Default for Metronome {
    fn default() -> Self {
        Self::new()
    }
}

impl Metronome {
    pub fn new() -> Self {
        Self { owed: 1.0 }
    }

    /// Whether a beat starts at this frame, with `rate` beats a second.
    /// At 0 (or less) it is idle and the next run starts with a beat.
    pub fn step(&mut self, rate: f32, sample_rate: u32) -> bool {
        if rate.is_nan() || rate <= 0.0 {
            self.owed = 1.0;
            return false;
        }
        let beat = self.owed >= 1.0;
        if beat {
            self.owed -= 1.0;
        }
        self.owed += f64::from(rate) / f64::from(sample_rate.max(1));
        beat
    }
}

/// The samples the clock plays and the control it follows: what a
/// [`Voice`] of the clock carries.
#[derive(Clone)]
pub struct ClockKit {
    pub tick: Arc<[f32]>,
    pub tock: Arc<[f32]>,
    pub grain: Arc<[f32]>,
    pub control: Arc<ClockControl>,
}

impl ClockKit {
    /// A kit of three mono clips at [`SAMPLE_RATE`].
    pub fn new(
        tick: Vec<f32>,
        tock: Vec<f32>,
        grain: Vec<f32>,
        control: Arc<ClockControl>,
    ) -> Self {
        Self {
            tick: tick.into(),
            tock: tock.into(),
            grain: grain.into(),
            control,
        }
    }

    /// The kit of the registered clock sounds, rendered from their specs
    /// (the files are the same samples, quantised to 16 bits).
    pub fn of_bank(bank: &SoundBank, control: Arc<ClockControl>) -> Option<Self> {
        let clip = |id: SoundId| match &bank.def(id).source {
            SoundSource::Spec(spec) => Some(super::synth::render(spec, SAMPLE_RATE)),
            _ => None,
        };
        Some(Self::new(
            clip(SoundId::ClockTick)?,
            clip(SoundId::ClockTock)?,
            clip(SoundId::RelayChatter)?,
            control,
        ))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Clip {
    Tick,
    Tock,
    Grain,
}

/// A click or grain being played.
#[derive(Debug, Clone, Copy)]
struct Play {
    clip: Clip,
    /// The next frame of the clip (fractional: pitch is a speed).
    at: f32,
    step: f32,
    left: f32,
    right: f32,
}

/// The clock's samples: stereo frames for ever, silent while the rate is
/// 0. Nothing is allocated once it is made.
pub struct ClockGen {
    kit: ClockKit,
    rng: Noise,
    beat: Metronome,
    /// The next beat is a tock.
    tock: bool,
    /// Frames until the next grain of chatter.
    grain_wait: f32,
    plays: Vec<Play>,
    rate: f32,
    until_poll: usize,
    /// Beats started so far (clicks, whether or not they were audible).
    pub beats: u64,
    /// Grains of chatter started so far.
    pub grains: u64,
}

impl ClockGen {
    pub fn new(kit: &ClockKit) -> Self {
        Self {
            kit: kit.clone(),
            rng: Noise::new(0xC10C_4711),
            beat: Metronome::new(),
            tock: false,
            grain_wait: 0.0,
            plays: Vec::with_capacity(MAX_PLAYS),
            rate: 0.0,
            until_poll: 0,
            beats: 0,
            grains: 0,
        }
    }

    pub fn sample_rate(&self) -> u32 {
        SAMPLE_RATE
    }

    fn clip(&self, clip: Clip) -> &[f32] {
        match clip {
            Clip::Tick => &self.kit.tick,
            Clip::Tock => &self.kit.tock,
            Clip::Grain => &self.kit.grain,
        }
    }

    /// Start `clip` at `level`, varied: quieter by up to `db`, faster or
    /// slower by up to `semitones`, panned within `pan` of the centre.
    fn start(&mut self, clip: Clip, level: f32, db: f32, semitones: f32, pan: f32) {
        if self.plays.len() >= MAX_PLAYS {
            return;
        }
        let quieter = 10f32.powf(-db * self.rng.next_unit() / 20.0);
        let step = 2f32.powf(semitones * self.rng.next_sample() / 12.0);
        let (l, r) = pan_gains(pan * self.rng.next_sample());
        let gain = level * quieter * CLOCK_GAIN;
        self.plays.push(Play {
            clip,
            at: 0.0,
            step,
            left: gain * l,
            right: gain * r,
        });
    }

    /// The next stereo frame.
    pub fn next_frame(&mut self) -> (f32, f32) {
        if self.until_poll == 0 {
            self.rate = self.kit.control.rate();
            self.until_poll = POLL;
        }
        self.until_poll -= 1;
        let sr = SAMPLE_RATE;
        if self.rate <= 0.0 && self.plays.is_empty() {
            self.beat.step(0.0, sr);
            return (0.0, 0.0);
        }
        let (click, chatter) = clock_mix(self.rate);
        if self.beat.step(self.rate, sr) {
            self.beats += 1;
            let clip = if self.tock { Clip::Tock } else { Clip::Tick };
            self.tock = !self.tock;
            if click > AUDIBLE {
                self.start(clip, click, CLICK_GAIN_DB, CLICK_PITCH, CLICK_PAN);
            }
        }
        if chatter > AUDIBLE && self.rate > 0.0 {
            let mean = sr as f32 / (self.rate * GRAINS_PER_TICK);
            // A rate that just rose does not wait out the old interval.
            self.grain_wait = self.grain_wait.min(mean);
            self.grain_wait -= 1.0;
            if self.grain_wait <= 0.0 {
                self.grains += 1;
                self.start(Clip::Grain, chatter, GRAIN_GAIN_DB, GRAIN_PITCH, GRAIN_PAN);
                // Between half and one and a half intervals: dense and
                // irregular, never a beat.
                self.grain_wait += mean * (0.5 + self.rng.next_unit());
            }
        }
        let (mut l, mut r) = (0.0f32, 0.0f32);
        let mut i = 0;
        while i < self.plays.len() {
            let play = self.plays[i];
            let samples = self.clip(play.clip);
            let index = play.at as usize;
            if index + 1 >= samples.len() {
                self.plays.swap_remove(i);
                continue;
            }
            let frac = play.at - index as f32;
            let s = samples[index] * (1.0 - frac) + samples[index + 1] * frac;
            l += s * play.left;
            r += s * play.right;
            self.plays[i].at += play.step;
            i += 1;
        }
        (l, r)
    }
}

/// The one voice of the clock and what it was last told.
#[derive(Resource, Default)]
pub struct Clock {
    pub control: Arc<ClockControl>,
    entity: Option<Entity>,
    /// Voices started (the clock's is made when it is first needed, and
    /// stays).
    pub started: u64,
}

impl Clock {
    /// The rate the voice was last told, in ticks a second.
    pub fn rate(&self) -> f32 {
        self.control.rate()
    }

    pub fn has_voice(&self) -> bool {
        self.entity.is_some()
    }
}

/// Tell the clock voice the rate (see [`clock_rate`]), and make the
/// voice the first time the rate is not 0.
pub fn clock_system(
    activity: Res<SimActivity>,
    mixer: Res<AudioMixer>,
    gate: Res<AudioGate>,
    bank: Res<SoundBank>,
    mut clock: ResMut<Clock>,
    mut voices: Option<ResMut<Assets<Voice>>>,
    mut commands: Commands,
) {
    let clock = clock.bypass_change_detection();
    let rate = clock_rate(&activity, &mixer.settings, *gate);
    clock.control.set_rate(rate);
    if rate <= 0.0 || clock.entity.is_some() {
        return;
    }
    let Some(voices) = voices.as_deref_mut() else {
        return;
    };
    let Some(kit) = ClockKit::of_bank(&bank, clock.control.clone()) else {
        return;
    };
    let voice = voices.add(Voice::clock(
        kit,
        bank.def(SoundId::ClockTick).bus,
        mixer.live().clone(),
    ));
    clock.entity = Some(
        commands
            .spawn((AudioPlayer(voice), PlaybackSettings::DESPAWN))
            .id(),
    );
    clock.started += 1;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::analysis::metrics::analyze;
    use crate::audio::sounds::Bus;
    use crate::audio::wav::Pcm;

    fn kit(control: &Arc<ClockControl>) -> ClockKit {
        let render = |id: SoundId| {
            super::super::synth::render(
                match &id.def().source {
                    SoundSource::Spec(spec) => spec,
                    _ => unreachable!("a clock sound is a spec"),
                },
                SAMPLE_RATE,
            )
        };
        ClockKit::new(
            render(SoundId::ClockTick),
            render(SoundId::ClockTock),
            render(SoundId::RelayChatter),
            control.clone(),
        )
    }

    /// `seconds` of the clock at `rate` as stereo frames.
    fn render_at(rate: f32, seconds: f32) -> Vec<(f32, f32)> {
        let control = Arc::new(ClockControl::default());
        control.set_rate(rate);
        let mut gen_ = ClockGen::new(&kit(&control));
        (0..(seconds * SAMPLE_RATE as f32) as usize)
            .map(|_| gen_.next_frame())
            .collect()
    }

    fn loudness(frames: &[(f32, f32)]) -> f32 {
        let samples = frames.iter().flat_map(|(l, r)| [*l, *r]).collect();
        analyze(&Pcm {
            channels: 2,
            sample_rate: SAMPLE_RATE,
            samples,
        })
        .loudness_db
    }

    /// The frames where a click starts: the signal rises through
    /// `threshold` after at least 15 ms of quiet.
    fn onsets(frames: &[(f32, f32)], threshold: f32) -> Vec<usize> {
        let quiet = (0.015 * SAMPLE_RATE as f32) as usize;
        let mut out = Vec::new();
        let mut last_loud: Option<usize> = None;
        for (i, (l, r)) in frames.iter().enumerate() {
            if l.abs().max(r.abs()) > threshold {
                if last_loud.is_none_or(|at| i - at > quiet) {
                    out.push(i);
                }
                last_loud = Some(i);
            }
        }
        out
    }

    #[test]
    fn the_mix_follows_the_rate() {
        let at = clock_mix;
        assert_eq!(at(0.0), (0.0, 0.0));
        assert_eq!(at(f32::NAN), (0.0, 0.0));
        // Clicks alone up to 15 Hz.
        assert_eq!(at(0.1), (1.0, 0.0));
        assert_eq!(at(10.0), (1.0, 0.0));
        assert_eq!(at(15.0), (1.0, 0.0));
        // A crossfade at equal power, clicks falling and chatter rising.
        let mut last = at(15.0);
        for hz in (16..45).map(|h| h as f32) {
            let (c, t) = at(hz);
            assert!(c <= last.0 && t >= last.1, "monotonic at {hz}");
            assert!((c * c + t * t - 1.0).abs() < 1e-4, "equal power at {hz}");
            last = (c, t);
        }
        // Chatter alone from 45 to 60.
        for hz in [45.0, 50.0, 60.0] {
            assert_eq!(at(hz), (0.0, 1.0), "{hz}");
        }
        // Then it fades out, to nothing at 100 Hz and above.
        let mut last = 1.0;
        for hz in (61..100).map(|h| h as f32) {
            let (c, t) = at(hz);
            assert_eq!(c, 0.0);
            assert!(t < last && t > 0.0, "{hz}");
            last = t;
        }
        for hz in [100.0, 1000.0, 1e6, f32::INFINITY] {
            assert_eq!(at(hz), (0.0, 0.0), "{hz}");
        }
    }

    #[test]
    fn the_rate_is_silent_unless_the_simulation_runs_slowly_and_the_settings_allow() {
        let running = |hz: Option<f64>| SimActivity {
            running: true,
            tick_rate: hz,
            ..SimActivity::default()
        };
        let on = AudioSettings::default();
        let open = AudioGate { unlocked: true };
        assert_eq!(clock_rate(&running(Some(10.0)), &on, open), 10.0);
        assert_eq!(clock_rate(&running(Some(0.1)), &on, open), 0.1);
        assert_eq!(clock_rate(&running(Some(99.0)), &on, open), 99.0);
        // Too fast, unlimited, or no simulation.
        for hz in [Some(100.0), Some(10_000.0), None, Some(0.0), Some(f64::NAN)] {
            assert_eq!(clock_rate(&running(hz), &on, open), 0.0, "{hz:?}");
        }
        // Paused (a step has its own sound), whatever the rate.
        let paused = SimActivity {
            running: false,
            ticks: 1,
            tick_rate: Some(10.0),
            ..SimActivity::default()
        };
        assert_eq!(clock_rate(&paused, &on, open), 0.0);
        // The toggle, "Reduce sound" and the browser's lock.
        let mut off = on;
        off.clock_ticks = false;
        assert_eq!(clock_rate(&running(Some(10.0)), &off, open), 0.0);
        let mut reduced = on;
        reduced.reduce = true;
        assert_eq!(clock_rate(&running(Some(10.0)), &reduced, open), 0.0);
        let locked = AudioGate { unlocked: false };
        assert_eq!(clock_rate(&running(Some(10.0)), &on, locked), 0.0);
    }

    /// N ticks in a frame make N evenly spaced clicks: the metronome
    /// spaces beats by `sample_rate / rate` to within a frame, however
    /// the game's frames fall.
    #[test]
    fn n_ticks_in_a_frame_are_n_evenly_spaced_clicks() {
        let sr = SAMPLE_RATE;
        for (n, seconds) in [
            (1usize, 1.0f32),
            (4, 0.5),
            (10, 1.0),
            (15, 1.0),
            (13, 0.8667),
        ] {
            let rate = n as f32 / seconds;
            let mut beat = Metronome::new();
            let frames = (seconds * sr as f32).round() as usize;
            let mut at = Vec::new();
            for i in 0..frames {
                if beat.step(rate, sr) {
                    at.push(i);
                }
            }
            assert_eq!(at.len(), n, "{n} ticks in {seconds} s");
            assert_eq!(at[0], 0, "the first click is at once");
            let want = sr as f32 / rate;
            for pair in at.windows(2) {
                let gap = (pair[1] - pair[0]) as f32;
                assert!(
                    (gap - want).abs() <= 1.0,
                    "gap {gap}, want {want} at {rate} Hz"
                );
            }
        }
    }

    /// Spread across the frame: at 7 clicks a second and 60 frames a
    /// second, the clicks fall at all offsets within a frame, not at its
    /// start. (Not 10 a second: that is six whole frames a click, so every
    /// click would meet the same offset.)
    #[test]
    fn clicks_are_not_bunched_at_the_start_of_a_game_frame() {
        let sr = SAMPLE_RATE;
        let frame = sr as f32 / 60.0;
        let mut beat = Metronome::new();
        let mut offsets = Vec::new();
        for i in 0..(10 * sr) {
            if beat.step(7.0, sr) {
                offsets.push((i as f32 % frame) / frame);
            }
        }
        assert_eq!(offsets.len(), 70);
        let spread = |lo: f32, hi: f32| offsets.iter().filter(|o| (lo..hi).contains(*o)).count();
        // 70 clicks over four quarters of a frame: no quarter holds
        // more than 30 nor fewer than 8.
        for q in 0..4 {
            let n = spread(q as f32 / 4.0, (q + 1) as f32 / 4.0);
            assert!((8..=30).contains(&n), "quarter {q} holds {n}");
        }
    }

    #[test]
    fn the_voice_clicks_at_the_rate_evenly_and_alternates_two_variants() {
        for rate in [4.0f32, 10.0, 15.0] {
            let frames = render_at(rate, 3.0);
            let at = onsets(&frames, 0.003);
            assert_eq!(at.len(), (3.0 * rate) as usize, "{rate} Hz");
            let want = SAMPLE_RATE as f32 / rate;
            for pair in at.windows(2) {
                // Within 2 ms: the onset is found by a threshold, and a
                // quieter or lower click rises through it a little later.
                let gap = (pair[1] - pair[0]) as f32;
                assert!(
                    (gap - want).abs() < 90.0,
                    "{rate} Hz: gap {gap}, want {want}"
                );
            }
        }
        // Tick and tock differ (the tock is duller) and take turns.
        let control = Arc::new(ClockControl::default());
        let k = kit(&control);
        let mono = |s: &Arc<[f32]>| Pcm::mono(s.to_vec(), SAMPLE_RATE);
        let (tick, tock) = (analyze(&mono(&k.tick)), analyze(&mono(&k.tock)));
        assert!(
            tick.spectral[0].centroid_hz > tock.spectral[0].centroid_hz,
            "the tick is brighter: {} vs {}",
            tick.spectral[0].centroid_hz,
            tock.spectral[0].centroid_hz
        );
        let mut gen_ = ClockGen::new(&k);
        control.set_rate(5.0);
        let mut heard = Vec::new();
        for _ in 0..(2 * SAMPLE_RATE) {
            let beats = gen_.beats;
            gen_.next_frame();
            if gen_.beats != beats {
                heard.push(gen_.tock);
            }
        }
        assert_eq!(heard.len(), 10);
        assert!(
            heard.windows(2).all(|w| w[0] != w[1]),
            "tick, tock, tick, ..."
        );
    }

    #[test]
    fn clicks_vary_a_little_so_it_is_not_a_metronome() {
        let frames = render_at(8.0, 6.0);
        let at = onsets(&frames, 0.003);
        let peaks: Vec<f32> = at
            .windows(2)
            .map(|w| {
                frames[w[0]..w[1]]
                    .iter()
                    .map(|(l, r)| l.abs().max(r.abs()))
                    .fold(0.0, f32::max)
            })
            .collect();
        // Even ticks and even tocks: compare each with the one two before
        // (the same variant): they must not all be equal, nor far apart.
        let same_variant: Vec<f32> = peaks
            .windows(3)
            .map(|w| (w[2] / w[0]).max(w[0] / w[2]))
            .collect();
        let max = same_variant.iter().copied().fold(1.0, f32::max);
        assert!(same_variant.iter().any(|r| *r > 1.02), "gain varies");
        assert!(max < 2.5, "but not wildly: {max}");
    }

    #[test]
    fn the_voice_is_silent_at_rate_zero_and_stops_when_paused() {
        let control = Arc::new(ClockControl::default());
        let mut gen_ = ClockGen::new(&kit(&control));
        // Never given a rate: nothing, for a second.
        assert!((0..SAMPLE_RATE).all(|_| gen_.next_frame() == (0.0, 0.0)));
        // Running: sound.
        control.set_rate(10.0);
        let loud = (0..SAMPLE_RATE)
            .map(|_| gen_.next_frame())
            .filter(|f| f.0 != 0.0)
            .count();
        assert!(loud > 500, "{loud}");
        // Paused: the click in flight finishes (under 50 ms), then silence.
        control.set_rate(0.0);
        for _ in 0..(0.08 * SAMPLE_RATE as f32) as usize {
            gen_.next_frame();
        }
        assert!((0..(2 * SAMPLE_RATE)).all(|_| gen_.next_frame() == (0.0, 0.0)));
        // Running again starts with a click at once.
        control.set_rate(10.0);
        let first = (0..2 * POLL + 64)
            .map(|_| gen_.next_frame())
            .position(|f| f.0 != 0.0);
        assert!(first.is_some_and(|i| i < 2 * POLL + 8), "{first:?}");
    }

    /// The texture's level does not dip or jump across the crossfade, and
    /// the chatter fades to nothing.
    #[test]
    fn the_crossfade_keeps_its_level_and_the_top_fades_out() {
        let level = |hz: f32| loudness(&render_at(hz, 3.0));
        let steady: Vec<(f32, f32)> = [10.0, 14.0, 20.0, 30.0, 40.0, 50.0, 60.0]
            .into_iter()
            .map(|hz| (hz, level(hz)))
            .collect();
        let (lo, hi) = steady
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), (_, l)| {
                (lo.min(*l), hi.max(*l))
            });
        assert!(
            hi - lo < 4.0,
            "levels across the rates (10 Hz and up; fewer clicks a second are quieter): {steady:?}"
        );
        // Above 60 Hz the chatter falls away.
        let (l60, l80, l95) = (level(60.0), level(80.0), level(95.0));
        assert!(l80 < l60 - 1.0 && l95 < l80 - 3.0, "{l60} {l80} {l95}");
        // And is gone at 100 Hz and above.
        assert!(render_at(100.0, 1.0).iter().all(|f| *f == (0.0, 0.0)));
        assert!(render_at(5000.0, 1.0).iter().all(|f| *f == (0.0, 0.0)));
        // Chatter is dense: many more onsets than clicks at 45 Hz.
        let control = Arc::new(ClockControl::default());
        control.set_rate(45.0);
        let mut gen_ = ClockGen::new(&kit(&control));
        for _ in 0..2 * SAMPLE_RATE {
            gen_.next_frame();
        }
        // About one grain a tick: 90 in 2 s, irregularly spaced.
        assert!(
            (70..=110).contains(&gen_.grains),
            "{} grains in 2 s at 45 Hz",
            gen_.grains
        );
        assert_eq!(gen_.beats, 90, "the beats go on underneath, unheard");
    }

    #[test]
    fn the_clock_is_about_as_loud_as_the_room_tone() {
        let ctx = |db: f32, bus: Bus| {
            db + 20.0 * crate::audio::AudioSettings::default().bus_gain(bus).log10()
        };
        let room = SoundId::EditorRoomTone.def();
        let room_db = analyze(&room.source.render().unwrap()).loudness_db;
        let room = ctx(room_db, room.bus);
        let clock = ctx(loudness(&render_at(10.0, 4.0)), Bus::Circuit);
        assert!(
            (clock - room).abs() < 8.0,
            "the clock at 10 Hz is {clock:.1} dB in context, the room tone {room:.1}"
        );
    }

    #[test]
    fn the_clock_sounds_are_registered_circuit_sounds_of_the_right_size() {
        for id in [
            SoundId::ClockTick,
            SoundId::ClockTock,
            SoundId::RelayChatter,
        ] {
            let def = id.def();
            assert_eq!(def.class, crate::audio::SoundClass::Circuit, "{id:?}");
            assert_eq!(def.bus, Bus::Circuit, "{id:?}");
            let pcm = def.source.render().unwrap();
            let seconds = pcm.samples.len() as f32 / SAMPLE_RATE as f32;
            assert!(seconds < 0.06, "{id:?} is {seconds} s: a click, not a note");
        }
    }
}
