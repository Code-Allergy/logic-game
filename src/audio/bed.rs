//! Background beds made live: a [`BedRecipe`] (plain data: bands of
//! filtered noise and soft tones) and a [`BedGen`] that plays it as
//! stereo samples for ever, never repeating.
//!
//! A bed used to be a short file played round and round. A few seconds
//! of noise on a loop is "frozen noise": the ear learns its grain within
//! a few turns and hears the loop. A generator has no loop to hear: its
//! noise comes from a seeded generator whose period is longer than a day,
//! and every layer's level (and a band's cutoff, a tone's pitch) wanders
//! slowly and smoothly at random ([`Drift`]), so the bed breathes without
//! anything the ear can lock onto.
//!
//! Per frame it costs, for each noise band, two noise samples and three
//! cheap filters a side; for each tone, one complex multiplication. The
//! slow controls (levels, cutoffs, pitches) are worked out every
//! [`CONTROL`] frames and the levels are ramped linearly between. Nothing
//! is allocated once the generator is made.
//!
//! The same recipe and seed always give the same samples: the bed's file
//! (`assets/audio/ambient/<name>.wav`) is a preview of the first
//! [`PREVIEW_SECONDS`] ([`render_preview`]), for the sound report and the
//! audition page; the game does not read it, it plays the generator.

use std::f32::consts::{PI, TAU};

use super::synth::{Noise, SAMPLE_RATE};

/// Frames between updates of the slow controls (1.5 ms at 44.1 kHz).
pub const CONTROL: usize = 64;

/// The length of a bed's preview file, in seconds.
pub const PREVIEW_SECONDS: f32 = 20.0;

/// The linear fade at each end of a preview, in seconds (the same as the
/// ambience's fade in and out).
pub const PREVIEW_FADE: f32 = 1.0;

/// A slow random wander: a new target at random every `seconds` or so
/// (between half and one and a half times that), approached smoothly
/// (two one-pole stages, so neither the value nor its slope ever steps).
/// The value stays within `depth` either way of the centre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drift {
    /// How far it wanders either way: dB for a level, a fraction of the
    /// frequency for a cutoff or a pitch (0.003 is 0.3%).
    pub depth: f32,
    /// The mean time between new targets, in seconds. Keep it at several
    /// seconds: the wander should be felt as weather, not heard as a
    /// wobble.
    pub seconds: f32,
}

impl Drift {
    /// No wander.
    pub const NONE: Drift = Drift {
        depth: 0.0,
        seconds: 10.0,
    };

    pub const fn new(depth: f32, seconds: f32) -> Self {
        Self { depth, seconds }
    }
}

/// A band of noise: white noise through a low-pass of three poles
/// (18 dB per octave) and a high-pass of two (12 dB per octave), its own
/// noise on each side (so the band is wide, not a point in the middle).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoiseBand {
    /// Below this the band falls away (Hz): keeps out rumble and DC.
    pub high_pass: f32,
    /// Above this the band falls away (Hz).
    pub low_pass: f32,
    /// The band's level: roughly its RMS on each side, before the
    /// recipe's gain.
    pub gain: f32,
    /// The level's wander, in dB.
    pub level: Drift,
    /// The low-pass cutoff's wander, as a fraction of `low_pass`.
    pub cutoff: Drift,
}

impl NoiseBand {
    /// Noise between `high_pass` and `low_pass` Hz at `gain`, steady.
    pub const fn new(high_pass: f32, low_pass: f32, gain: f32) -> Self {
        Self {
            high_pass,
            low_pass,
            gain,
            level: Drift::NONE,
            cutoff: Drift::NONE,
        }
    }

    /// Its level wanders `db` either way, a new target every `seconds`
    /// or so.
    pub const fn level_drift(mut self, db: f32, seconds: f32) -> Self {
        self.level = Drift::new(db, seconds);
        self
    }

    /// Its low-pass cutoff wanders by `fraction` either way.
    pub const fn cutoff_drift(mut self, fraction: f32, seconds: f32) -> Self {
        self.cutoff = Drift::new(fraction, seconds);
        self
    }
}

/// A soft sine, the same on both sides.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tone {
    pub hz: f32,
    /// Its level (the sine's peak), before the recipe's gain.
    pub gain: f32,
    /// The level's wander, in dB.
    pub level: Drift,
    /// The pitch's wander, as a fraction of `hz` (keep it to a fraction
    /// of a percent: a drone, not a siren).
    pub pitch: Drift,
}

impl Tone {
    pub const fn new(hz: f32, gain: f32) -> Self {
        Self {
            hz,
            gain,
            level: Drift::NONE,
            pitch: Drift::NONE,
        }
    }

    pub const fn level_drift(mut self, db: f32, seconds: f32) -> Self {
        self.level = Drift::new(db, seconds);
        self
    }

    pub const fn pitch_drift(mut self, fraction: f32, seconds: f32) -> Self {
        self.pitch = Drift::new(fraction, seconds);
        self
    }
}

/// What a bed is made of: plain data, played by [`BedGen`].
#[derive(Debug, Clone, PartialEq)]
pub struct BedRecipe {
    /// The seed of every random thing in it: the same seed, the same bed.
    pub seed: u32,
    /// The level of the whole bed (linear).
    pub gain: f32,
    pub noise: Vec<NoiseBand>,
    pub tones: Vec<Tone>,
}

impl BedRecipe {
    pub fn new(seed: u32, gain: f32, noise: Vec<NoiseBand>, tones: Vec<Tone>) -> Self {
        Self {
            seed,
            gain,
            noise,
            tones,
        }
    }

    /// The generator of this bed at [`SAMPLE_RATE`].
    pub fn generator(&self) -> BedGen {
        BedGen::new(self, SAMPLE_RATE)
    }

    /// The highest any sample can reach, worked out from the layers'
    /// levels at the top of their wander (the noise taken at five times
    /// its RMS, a margin for its peaks). A bound, not a measurement.
    pub fn peak_bound(&self) -> f32 {
        let up = |d: Drift| 10f32.powf(d.depth.abs() / 20.0);
        let noise: f32 = self.noise.iter().map(|b| 5.0 * b.gain * up(b.level)).sum();
        let tones: f32 = self.tones.iter().map(|t| t.gain * up(t.level)).sum();
        self.gain * (noise + tones)
    }
}

/// The wander of [`Drift`], stepped once per control block. Its value is
/// in -1..=1.
#[derive(Debug, Clone)]
struct Wander {
    rng: Noise,
    target: f32,
    mid: f32,
    value: f32,
    /// Control blocks until the next target.
    left: u32,
    /// The mean number of blocks between targets.
    mean: f32,
    /// The smoothing per block (each of the two stages).
    coef: f32,
}

impl Wander {
    fn new(seed: u32, seconds: f32, sample_rate: u32) -> Self {
        let blocks_per_second = sample_rate as f32 / CONTROL as f32;
        let mean = (seconds.max(0.1) * blocks_per_second).max(1.0);
        // Each stage takes about a third of the time between targets.
        let tau = mean / 3.0;
        let mut rng = Noise::new(seed);
        // Start somewhere along the way, not at the centre each time.
        let start = rng.next_sample();
        let left = (mean * rng.next_unit()) as u32;
        Self {
            rng,
            target: start,
            mid: start,
            value: start,
            left,
            mean,
            coef: 1.0 - (-1.0 / tau).exp(),
        }
    }

    fn step(&mut self) -> f32 {
        if self.left == 0 {
            self.target = self.rng.next_sample();
            self.left = (self.mean * (0.5 + self.rng.next_unit())).max(1.0) as u32;
        }
        self.left -= 1;
        self.mid += self.coef * (self.target - self.mid);
        self.value += self.coef * (self.mid - self.value);
        self.value
    }
}

/// A two-pole state-variable filter (the trapezoidal form: stable while
/// its cutoff moves), Butterworth damping.
#[derive(Debug, Clone, Copy, Default)]
struct Svf {
    ic1: f32,
    ic2: f32,
}

/// The coefficients of an [`Svf`] at one cutoff.
#[derive(Debug, Clone, Copy, Default)]
struct SvfCoefs {
    a1: f32,
    a2: f32,
    a3: f32,
}

const SVF_K: f32 = std::f32::consts::SQRT_2;

impl SvfCoefs {
    fn new(cutoff: f32, sample_rate: u32) -> Self {
        let nyquist = sample_rate as f32 / 2.0;
        let g = (PI * cutoff.clamp(1.0, nyquist * 0.9) / sample_rate as f32).tan();
        let a1 = 1.0 / (1.0 + g * (g + SVF_K));
        let a2 = g * a1;
        Self { a1, a2, a3: g * a2 }
    }
}

impl Svf {
    /// One sample in; the (low, high) outputs.
    #[inline]
    fn tick(&mut self, c: &SvfCoefs, x: f32) -> (f32, f32) {
        let v3 = x - self.ic2;
        let v1 = c.a1 * self.ic1 + c.a2 * v3;
        let v2 = self.ic2 + c.a2 * self.ic1 + c.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        (v2, x - SVF_K * v1 - v2)
    }
}

/// One side of a noise band: its noise and its filters.
#[derive(Debug, Clone)]
struct BandSide {
    noise: Noise,
    low: Svf,
    /// The third pole of the low-pass.
    pole: f32,
    high: Svf,
}

impl BandSide {
    fn new(seed: u32) -> Self {
        Self {
            noise: Noise::new(seed),
            low: Svf::default(),
            pole: 0.0,
            high: Svf::default(),
        }
    }

    /// The next sample of this side through the band's filters.
    #[inline]
    fn tick(&mut self, low: &SvfCoefs, pole: f32, high: &SvfCoefs) -> f32 {
        let x = self.noise.next_sample();
        let (lp, _) = self.low.tick(low, x);
        self.pole += pole * (lp - self.pole);
        let (_, hp) = self.high.tick(high, self.pole);
        hp
    }
}

#[derive(Debug, Clone)]
struct BandState {
    spec: NoiseBand,
    /// Brings white noise to about RMS 1 in the band.
    norm: f32,
    level: Wander,
    cutoff: Wander,
    low: SvfCoefs,
    pole: f32,
    high: SvfCoefs,
    /// The level now and its step per frame within the block.
    gain: f32,
    step: f32,
    sides: [BandSide; 2],
}

#[derive(Debug, Clone)]
struct ToneState {
    spec: Tone,
    level: Wander,
    pitch: Wander,
    /// The oscillator: a unit complex number turned by `rot` each frame.
    re: f32,
    im: f32,
    rot_re: f32,
    rot_im: f32,
    gain: f32,
    step: f32,
}

/// Plays a [`BedRecipe`]: stereo frames for ever ([`BedGen::next_frame`]),
/// or interleaved samples as an iterator that never ends.
#[derive(Debug, Clone)]
pub struct BedGen {
    sample_rate: u32,
    gain: f32,
    bands: Vec<BandState>,
    tones: Vec<ToneState>,
    /// Frames left in the current control block.
    left: usize,
    /// The right sample of the current frame, waiting (as an iterator).
    pending: Option<f32>,
}

impl BedGen {
    pub fn new(recipe: &BedRecipe, sample_rate: u32) -> Self {
        let sr = sample_rate.max(1);
        let nyquist = sr as f32 / 2.0;
        // Every random stream its own seed, derived from the recipe's.
        let mut seeds = Noise::new(recipe.seed ^ 0xBED5_EED0);
        let mut seed = || seeds.next_u32();
        let bands = recipe
            .noise
            .iter()
            .map(|b| {
                // White noise in -1..1 has a power of 1/3 spread up to
                // the Nyquist frequency; the band keeps about this much
                // of it.
                let width = (1.05 * b.low_pass - 0.9 * b.high_pass).clamp(1.0, nyquist);
                BandState {
                    spec: *b,
                    norm: (3.0 * nyquist / width).sqrt(),
                    level: Wander::new(seed(), b.level.seconds, sr),
                    cutoff: Wander::new(seed(), b.cutoff.seconds, sr),
                    low: SvfCoefs::default(),
                    pole: 0.0,
                    high: SvfCoefs::new(b.high_pass, sr),
                    gain: 0.0,
                    step: 0.0,
                    sides: [BandSide::new(seed()), BandSide::new(seed())],
                }
            })
            .collect();
        let tones = recipe
            .tones
            .iter()
            .map(|t| {
                let level = Wander::new(seed(), t.level.seconds, sr);
                let pitch = Wander::new(seed(), t.pitch.seconds, sr);
                let phase = Noise::new(seed()).next_unit() * TAU;
                ToneState {
                    spec: *t,
                    level,
                    pitch,
                    re: phase.cos(),
                    im: phase.sin(),
                    rot_re: 1.0,
                    rot_im: 0.0,
                    gain: 0.0,
                    step: 0.0,
                }
            })
            .collect();
        let mut generator = Self {
            sample_rate: sr,
            gain: recipe.gain,
            bands,
            tones,
            left: 0,
            pending: None,
        };
        // The first block starts at its own level, not from 0.
        generator.control(true);
        generator.left = CONTROL;
        generator
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Work out the slow controls for the next block: each level's
    /// target at the block's end (ramped to over the block), each
    /// cutoff and pitch.
    fn control(&mut self, first: bool) {
        let sr = self.sample_rate;
        let db = |d: Drift, w: f32| 10f32.powf(d.depth * w / 20.0);
        for band in &mut self.bands {
            let s = band.spec;
            let target = s.gain * band.norm * db(s.level, band.level.step());
            let cutoff = s.low_pass * (1.0 + s.cutoff.depth * band.cutoff.step());
            band.low = SvfCoefs::new(cutoff, sr);
            band.pole = 1.0 - (-TAU * cutoff / sr as f32).exp();
            if first {
                band.gain = target;
            }
            band.step = (target - band.gain) / CONTROL as f32;
        }
        for tone in &mut self.tones {
            let s = tone.spec;
            let target = s.gain * db(s.level, tone.level.step());
            let hz = s.hz * (1.0 + s.pitch.depth * tone.pitch.step());
            let w = TAU * hz / sr as f32;
            (tone.rot_im, tone.rot_re) = w.sin_cos();
            // Keep the oscillator on the unit circle (rounding would
            // slowly change its size).
            let size = (tone.re * tone.re + tone.im * tone.im).sqrt();
            if size > 0.0 {
                tone.re /= size;
                tone.im /= size;
            }
            if first {
                tone.gain = target;
            }
            tone.step = (target - tone.gain) / CONTROL as f32;
        }
    }

    /// The next stereo frame (left, right).
    #[inline]
    pub fn next_frame(&mut self) -> (f32, f32) {
        if self.left == 0 {
            self.control(false);
            self.left = CONTROL;
        }
        self.left -= 1;
        let (mut l, mut r) = (0.0f32, 0.0f32);
        for band in &mut self.bands {
            let BandState {
                low,
                pole,
                high,
                gain,
                step,
                sides: [left, right],
                ..
            } = band;
            *gain += *step;
            l += *gain * left.tick(low, *pole, high);
            r += *gain * right.tick(low, *pole, high);
        }
        let mut c = 0.0f32;
        for tone in &mut self.tones {
            tone.gain += tone.step;
            let re = tone.re * tone.rot_re - tone.im * tone.rot_im;
            tone.im = tone.re * tone.rot_im + tone.im * tone.rot_re;
            tone.re = re;
            c += tone.gain * tone.im;
        }
        ((l + c) * self.gain, (r + c) * self.gain)
    }
}

impl Iterator for BedGen {
    type Item = f32;

    /// Interleaved stereo: left, right, left, ... It never ends.
    fn next(&mut self) -> Option<f32> {
        if let Some(right) = self.pending.take() {
            return Some(right);
        }
        let (l, r) = self.next_frame();
        self.pending = Some(r);
        Some(l)
    }
}

/// The first `seconds` of the bed as interleaved stereo at
/// [`SAMPLE_RATE`], faded in and out linearly over [`PREVIEW_FADE`] (as
/// the ambience fades a bed): the first and last samples are 0.
pub fn render_preview(recipe: &BedRecipe, seconds: f32) -> Vec<f32> {
    let frames = (seconds.max(0.0) * SAMPLE_RATE as f32).round() as usize;
    let fade = ((PREVIEW_FADE * SAMPLE_RATE as f32) as usize).clamp(1, frames.max(2) / 2);
    let mut generator = recipe.generator();
    let mut out = Vec::with_capacity(frames * 2);
    for i in 0..frames {
        let (l, r) = generator.next_frame();
        let from_end = frames - 1 - i;
        let g = (i.min(from_end) as f32 / fade as f32).min(1.0);
        out.push(l * g);
        out.push(r * g);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::analysis::fft::{Complex, fft, hann, power_spectrum};
    use crate::audio::candidates::candidates;
    use crate::audio::sounds::SoundSource;

    /// Every bed candidate's recipe, by name.
    fn recipes() -> Vec<(&'static str, BedRecipe)> {
        let all: Vec<_> = candidates()
            .into_iter()
            .filter_map(|c| match c.source {
                SoundSource::Bed(recipe) => Some((c.name, recipe)),
                _ => None,
            })
            .collect();
        assert!(all.len() >= 4, "the beds have their variants");
        all
    }

    /// `seconds` of the bed, left and right apart.
    fn run(recipe: &BedRecipe, seconds: f32) -> (Vec<f32>, Vec<f32>) {
        let mut generator = recipe.generator();
        (0..(seconds * SAMPLE_RATE as f32) as usize)
            .map(|_| generator.next_frame())
            .unzip()
    }

    /// The recipe with its tones silenced: the noise alone.
    fn noise_only(recipe: &BedRecipe) -> BedRecipe {
        BedRecipe {
            tones: Vec::new(),
            ..recipe.clone()
        }
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| f64::from(*v) * f64::from(*v)).sum::<f64>() / x.len().max(1) as f64)
            .sqrt() as f32
    }

    fn correlation(a: &[f32], b: &[f32]) -> f32 {
        let dot: f64 = a
            .iter()
            .zip(b)
            .map(|(x, y)| f64::from(*x) * f64::from(*y))
            .sum();
        (dot / (f64::from(rms(a)) * f64::from(rms(b)) * a.len() as f64)) as f32
    }

    /// The normalized autocorrelation of `x` (after removing its mean) at
    /// every lag, through the FFT.
    fn autocorrelation(x: &[f32]) -> Vec<f32> {
        let mean = x.iter().sum::<f32>() / x.len() as f32;
        let len = (2 * x.len()).next_power_of_two();
        let mut data = vec![Complex::default(); len];
        for (d, v) in data.iter_mut().zip(x) {
            d.re = v - mean;
        }
        fft(&mut data);
        // The inverse of a real, even spectrum: the forward transform of
        // the power, conjugated (which changes nothing here).
        for d in &mut data {
            *d = Complex::new(d.power(), 0.0);
        }
        fft(&mut data);
        let zero = data[0].re;
        data[..x.len()].iter().map(|d| d.re / zero).collect()
    }

    /// Average blocks of `factor` samples: the beds have almost nothing
    /// above 2 kHz, so this keeps what matters at a fraction of the cost.
    fn decimate(x: &[f32], factor: usize) -> Vec<f32> {
        x.chunks_exact(factor)
            .map(|c| c.iter().sum::<f32>() / factor as f32)
            .collect()
    }

    #[test]
    fn the_same_seed_gives_the_same_bed() {
        for (name, recipe) in recipes() {
            let (a, b) = (run(&recipe, 2.0), run(&recipe, 2.0));
            assert_eq!(a, b, "{name}");
            let other = BedRecipe {
                seed: recipe.seed + 1,
                ..recipe.clone()
            };
            assert_ne!(
                run(&other, 0.1).0,
                a.0[..4410],
                "{name}: another seed, another bed"
            );
            // As an iterator: the same frames, interleaved, and no end.
            let interleaved: Vec<f32> = recipe.generator().take(8820).collect();
            for (i, frame) in interleaved.as_chunks::<2>().0.iter().enumerate() {
                assert_eq!((frame[0], frame[1]), (a.0[i], a.1[i]), "{name}");
            }
        }
    }

    /// A looped file repeats exactly: its autocorrelation has a peak near
    /// 1 at the loop's length. A minute of each bed's noise has nothing
    /// above the estimate's own noise at any lag from half a second to
    /// half a minute. The whole bed has its tones too: a steady sine is
    /// like itself a moment later by nature (a hum is a hum), and their
    /// slow pitch wander only loosens that over seconds, so the whole
    /// bed's bound is looser, and tighter again past five seconds.
    /// Either is far from a loop's.
    #[test]
    fn a_bed_never_repeats() {
        const FACTOR: usize = 8;
        let rate = SAMPLE_RATE as f32 / FACTOR as f32;
        let (lo, hi) = ((0.5 * rate) as usize, (30.0 * rate) as usize);
        let worst = |x: &[f32]| -> (f32, f32) {
            let r = autocorrelation(&decimate(x, FACTOR));
            let (at, peak) = r[lo..hi]
                .iter()
                .enumerate()
                .map(|(i, v)| (i, v.abs()))
                .fold((0, 0.0), |m, (i, v)| if v > m.1 { (i, v) } else { m });
            ((lo + at) as f32 / rate, peak)
        };
        // The check itself: a two-second loop is caught.
        let (left, _) = run(&recipes()[0].1, 2.0);
        let looped: Vec<f32> = left.iter().cycle().take(left.len() * 15).copied().collect();
        let (at, peak) = worst(&looped);
        assert!(
            peak > 0.9 && (at - 2.0).abs() < 0.01,
            "a loop: {peak} at {at} s"
        );
        for (name, recipe) in recipes() {
            let (left, right) = run(&noise_only(&recipe), 60.0);
            for side in [&left, &right] {
                let (at, peak) = worst(side);
                assert!(
                    peak < 0.05,
                    "{name}: the noise is like itself {at} s later ({peak})"
                );
            }
            let (left, _) = run(&recipe, 60.0);
            let (at, peak) = worst(&left);
            assert!(
                peak < 0.5,
                "{name}: the bed is like itself {at} s later ({peak})"
            );
            let r = autocorrelation(&decimate(&left, FACTOR));
            let late = r[(5.0 * rate) as usize..hi]
                .iter()
                .fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(
                late < 0.25,
                "{name}: the bed is like itself after 5 s ({late})"
            );
        }
    }

    /// The level wanders (it is not a steady hiss) but stays within the
    /// recipe's drift, and no sample goes past the recipe's bound or full
    /// scale. No step from one sample to the next is out of proportion
    /// (a click).
    #[test]
    fn a_bed_drifts_within_its_bounds_without_a_click() {
        for (name, recipe) in recipes() {
            let bound = recipe.peak_bound();
            assert!(bound < 1.0, "{name}: could reach {bound}");
            let (left, right) = run(&recipe, 60.0);
            for side in [&left, &right] {
                let peak = side.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                assert!(peak <= bound, "{name}: {peak} past {bound}");
                // One-second levels, in dB.
                let levels: Vec<f32> = side
                    .as_chunks::<{ SAMPLE_RATE as usize }>()
                    .0
                    .iter()
                    .map(|s| 20.0 * rms(s).log10())
                    .collect();
                let (low, high) = levels
                    .iter()
                    .fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
                let deepest = recipe
                    .noise
                    .iter()
                    .map(|b| b.level.depth)
                    .chain(recipe.tones.iter().map(|t| t.level.depth))
                    .fold(0.0f32, f32::max);
                assert!(
                    high - low > 0.5,
                    "{name}: a steady level ({low} to {high} dB)"
                );
                assert!(
                    high - low < 2.0 * deepest + 2.0,
                    "{name}: wanders {low} to {high} dB, more than its drift"
                );
                // The biggest step is a few times the usual one.
                let steps: Vec<f32> = side.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
                let usual = rms(&steps);
                let biggest = steps.iter().fold(0.0f32, |m, v| m.max(*v));
                assert!(
                    biggest < 8.0 * usual,
                    "{name}: a step of {biggest} ({usual} usual)"
                );
            }
        }
    }

    /// Each side has its own noise: the bed is wide, not one signal in
    /// the middle. (The tones are the same on both sides, so a bed that
    /// is mostly tone is less wide; it is still not mono.)
    #[test]
    fn left_and_right_are_decorrelated() {
        for (name, recipe) in recipes() {
            let (left, right) = run(&noise_only(&recipe), 20.0);
            let r = correlation(&left, &right);
            assert!(r.abs() < 0.05, "{name}: the noise's sides correlate by {r}");
            let (left, right) = run(&recipe, 20.0);
            let r = correlation(&left, &right);
            assert!(r < 0.9, "{name}: the sides correlate by {r}");
        }
    }

    /// The bands are dark: almost nothing above 2 kHz, nothing at DC.
    #[test]
    fn a_bed_is_dark_and_has_no_dc() {
        for (name, recipe) in recipes() {
            let (left, _) = run(&recipe, 10.0);
            // The power spectrum of 2^18 frames (6 s), Hann-windowed.
            let len = 1 << 18;
            let window = hann(len);
            let power = power_spectrum(&left[..len], len, Some(&window));
            let hz = |bin: usize| bin as f32 * SAMPLE_RATE as f32 / len as f32;
            let total: f64 = power.iter().map(|p| f64::from(*p)).sum();
            let above = |from: f32| -> f64 {
                let sum: f64 = power
                    .iter()
                    .enumerate()
                    .filter(|(bin, _)| hz(*bin) >= from)
                    .map(|(_, p)| f64::from(*p))
                    .sum();
                sum / total
            };
            assert!(
                above(2000.0) < 0.002,
                "{name}: {:.3}% above 2 kHz",
                above(2000.0) * 100.0
            );
            assert!(
                above(1500.0) < 0.01,
                "{name}: {:.3}% above 1.5 kHz",
                above(1500.0) * 100.0
            );
            let below_40 = 1.0 - above(40.0);
            assert!(
                below_40 < 0.05,
                "{name}: {:.1}% below 40 Hz",
                below_40 * 100.0
            );
            let mean = left.iter().sum::<f32>() / left.len() as f32;
            assert!(mean.abs() < 0.002, "{name}: DC {mean}");
        }
    }

    #[test]
    fn a_preview_is_the_bed_faded_in_and_out() {
        let (_, recipe) = &recipes()[0];
        let preview = render_preview(recipe, 3.0);
        assert_eq!(preview.len(), 2 * 3 * SAMPLE_RATE as usize);
        let (left, right) = run(recipe, 3.0);
        let fade = (PREVIEW_FADE * SAMPLE_RATE as f32) as usize;
        for (i, frame) in preview.as_chunks::<2>().0.iter().enumerate() {
            let from_end = left.len() - 1 - i;
            let g = (i.min(from_end) as f32 / fade as f32).min(1.0);
            assert_eq!((frame[0], frame[1]), (left[i] * g, right[i] * g));
        }
        assert_eq!(&preview[..2], &[0.0, 0.0]);
        assert_eq!(&preview[preview.len() - 2..], &[0.0, 0.0]);
    }
}
