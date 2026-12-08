//! Sound synthesis: every sound of the game is described by a
//! [`SoundSpec`] and rendered to a mono buffer by [`render`]. Nothing is
//! loaded from a file.
//!
//! The toolkit is small on purpose: oscillators ([`Wave`]), envelopes
//! ([`Envelope`]), a pitch sweep ([`Sweep`]), one-pole filters
//! ([`Filter`], [`OnePole`]) and a mix of [`Layer`]s. Rendering is
//! deterministic: the noise is a seeded generator ([`Noise`]), so the
//! same spec always gives the same samples (the tests compare buffers).

use std::f32::consts::TAU;

/// The sample rate every sound is rendered at, in Hz.
pub const SAMPLE_RATE: u32 = 44_100;

/// The fade at the very end of every rendered buffer, in seconds: the
/// last sample is always 0, so a sound never ends with a click.
pub const TAIL_FADE: f32 = 0.003;

/// An oscillator shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Wave {
    Sine,
    Triangle,
    Square,
    /// White noise from [`Noise`] with this seed (the frequency of the
    /// layer is ignored).
    Noise {
        seed: u32,
    },
}

impl Wave {
    /// The value at `phase` (in cycles; any real number), in -1..=1.
    /// [`Wave::Noise`] has no phase: use [`Noise`].
    pub fn at(self, phase: f32) -> f32 {
        let p = phase - phase.floor();
        match self {
            Wave::Sine => (p * TAU).sin(),
            // 0 at phase 0, rising: 0, 1, 0, -1, 0.
            Wave::Triangle => {
                if p < 0.25 {
                    4.0 * p
                } else if p < 0.75 {
                    2.0 - 4.0 * p
                } else {
                    4.0 * p - 4.0
                }
            }
            Wave::Square => {
                if p < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Wave::Noise { .. } => 0.0,
        }
    }
}

/// Seeded white noise (xorshift32), uniform in -1..1.
#[derive(Debug, Clone)]
pub struct Noise(u32);

impl Noise {
    pub fn new(seed: u32) -> Self {
        // Any seed works, 0 included (xorshift needs a non-zero state).
        Self(seed.wrapping_mul(0x9E37_79B9) | 1)
    }

    /// The next raw 32 bits.
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    /// The next sample, in -1..1.
    pub fn next_sample(&mut self) -> f32 {
        // 24 bits: exact in an f32.
        (self.next_u32() >> 8) as f32 / 8_388_608.0 - 1.0
    }

    /// The next value in 0..1.
    pub fn next_unit(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }
}

/// How loud a layer is over time. Times are in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Envelope {
    /// Attack to 1, decay to `sustain`, hold until `release` before the
    /// end of the layer, then fall to 0 at its end.
    Adsr {
        attack: f32,
        decay: f32,
        sustain: f32,
        release: f32,
    },
    /// Linear attack to 1, then an exponential decay with time constant
    /// `tau` (the level falls by 8.7 dB every `tau`).
    ExpDecay { attack: f32, tau: f32 },
}

impl Envelope {
    /// The level at `t` seconds into a layer `length` seconds long, in
    /// 0..=1. 0 outside the layer.
    pub fn at(self, t: f32, length: f32) -> f32 {
        if t < 0.0 || t >= length {
            return 0.0;
        }
        match self {
            Envelope::Adsr {
                attack,
                decay,
                sustain,
                release,
            } => {
                let body = if t < attack {
                    t / attack
                } else if t < attack + decay {
                    1.0 - (1.0 - sustain) * (t - attack) / decay
                } else {
                    sustain
                };
                // The release scales whatever the body is doing, so a
                // layer shorter than its attack and decay still ends at 0.
                let left = length - t;
                if release > 0.0 && left < release {
                    body * left / release
                } else {
                    body
                }
            }
            Envelope::ExpDecay { attack, tau } => {
                if t < attack {
                    t / attack
                } else {
                    (-(t - attack) / tau.max(1e-6)).exp()
                }
            }
        }
    }
}

/// A frequency that moves from `from` to `to` (Hz) over the layer,
/// exponentially (a straight line in pitch). `curve` bends the path: 1 is
/// even, above 1 stays near `from` longer, below 1 leaves it sooner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sweep {
    pub from: f32,
    pub to: f32,
    pub curve: f32,
}

impl Sweep {
    /// A steady frequency.
    pub const fn fixed(hz: f32) -> Self {
        Self {
            from: hz,
            to: hz,
            curve: 1.0,
        }
    }

    /// An even sweep in pitch.
    pub const fn new(from: f32, to: f32) -> Self {
        Self {
            from,
            to,
            curve: 1.0,
        }
    }

    /// The frequency at `x` (0 at the start of the layer, 1 at its end).
    pub fn at(self, x: f32) -> f32 {
        if self.from == self.to {
            return self.from;
        }
        let x = x.clamp(0.0, 1.0).powf(self.curve);
        self.from * (self.to / self.from).powf(x)
    }
}

/// A one-pole filter on a layer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Filter {
    /// Keeps what is below the cutoff (Hz); 6 dB per octave above it.
    LowPass(f32),
    /// Keeps what is above the cutoff (Hz); 6 dB per octave below it.
    HighPass(f32),
}

/// The state of a one-pole low-pass (and, by subtraction, high-pass).
#[derive(Debug, Clone)]
pub struct OnePole {
    a: f32,
    low: f32,
}

impl OnePole {
    pub fn new(cutoff_hz: f32, sample_rate: u32) -> Self {
        let a = 1.0 - (-TAU * cutoff_hz.max(0.0) / sample_rate as f32).exp();
        Self { a, low: 0.0 }
    }

    /// The low-passed sample.
    pub fn low_pass(&mut self, x: f32) -> f32 {
        self.low += self.a * (x - self.low);
        self.low
    }

    /// The high-passed sample (the input less its low-passed part).
    pub fn high_pass(&mut self, x: f32) -> f32 {
        x - self.low_pass(x)
    }
}

/// Filter a whole buffer in place.
pub fn apply_filter(samples: &mut [f32], filter: Filter, sample_rate: u32) {
    match filter {
        Filter::LowPass(hz) => {
            let mut f = OnePole::new(hz, sample_rate);
            samples.iter_mut().for_each(|s| *s = f.low_pass(*s));
        }
        Filter::HighPass(hz) => {
            let mut f = OnePole::new(hz, sample_rate);
            samples.iter_mut().for_each(|s| *s = f.high_pass(*s));
        }
    }
}

/// One voice of a sound: an oscillator with its pitch, envelope, level
/// and an optional filter, starting `delay` seconds into the sound and
/// lasting `length` seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub wave: Wave,
    pub freq: Sweep,
    pub env: Envelope,
    /// Linear level of the layer in the mix.
    pub gain: f32,
    pub delay: f32,
    pub length: f32,
    pub filter: Option<Filter>,
}

impl Layer {
    /// A layer at full level from the start of the sound.
    pub fn new(wave: Wave, freq: Sweep, env: Envelope, length: f32) -> Self {
        Self {
            wave,
            freq,
            env,
            gain: 1.0,
            delay: 0.0,
            length,
            filter: None,
        }
    }

    pub fn gain(mut self, gain: f32) -> Self {
        self.gain = gain;
        self
    }

    pub fn delay(mut self, delay: f32) -> Self {
        self.delay = delay;
        self
    }

    pub fn filter(mut self, filter: Filter) -> Self {
        self.filter = Some(filter);
        self
    }

    /// The layer alone, `length` seconds of it (without its delay or
    /// gain).
    pub fn render(&self, sample_rate: u32) -> Vec<f32> {
        let n = frames(self.length, sample_rate);
        let sr = sample_rate as f32;
        let mut noise = match self.wave {
            Wave::Noise { seed } => Some(Noise::new(seed)),
            _ => None,
        };
        let mut phase = 0.0f32;
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let raw = match &mut noise {
                Some(noise) => noise.next_sample(),
                None => {
                    let x = i as f32 / n.max(1) as f32;
                    let value = self.wave.at(phase);
                    phase += self.freq.at(x) / sr;
                    phase -= phase.floor();
                    value
                }
            };
            out.push(raw);
        }
        if let Some(filter) = self.filter {
            apply_filter(&mut out, filter, sample_rate);
        }
        for (i, s) in out.iter_mut().enumerate() {
            *s *= self.env.at(i as f32 / sr, self.length);
        }
        out
    }
}

/// A whole sound: layers mixed together, then scaled by `gain`.
#[derive(Debug, Clone, PartialEq)]
pub struct SoundSpec {
    pub layers: Vec<Layer>,
    /// Linear level of the whole sound. The rendered peak never exceeds
    /// 1: a mix that would is scaled down to exactly 1 (see [`render`]).
    pub gain: f32,
    /// For a sound that loops: the seconds at the end of the layers that
    /// are folded onto the start by a crossfade (see [`render`]). 0 for
    /// an ordinary sound.
    pub loop_overlap: f32,
}

impl SoundSpec {
    pub fn new(layers: Vec<Layer>) -> Self {
        Self {
            layers,
            gain: 1.0,
            loop_overlap: 0.0,
        }
    }

    /// Make the sound loop without a seam: the last `overlap` seconds of
    /// the layers are crossfaded onto the first `overlap` seconds and cut
    /// off, so the buffer is `overlap` shorter than the layers and its
    /// last sample flows into its first. Layers should be steady (no
    /// attack or release), and tones should hold a whole number of cycles
    /// over the final length, so the crossfade joins like with like.
    pub fn looped(mut self, overlap: f32) -> Self {
        self.loop_overlap = overlap;
        self
    }

    pub fn gain(mut self, gain: f32) -> Self {
        self.gain = gain;
        self
    }

    /// The length of the sound, in seconds: the end of its last layer.
    pub fn duration(&self) -> f32 {
        self.layers
            .iter()
            .map(|l| l.delay + l.length)
            .fold(0.0, f32::max)
    }

    /// The length of the rendered buffer in seconds: [`Self::duration`]
    /// less the loop overlap.
    pub fn output_duration(&self) -> f32 {
        (self.duration() - self.loop_overlap.max(0.0)).max(0.0)
    }
}

/// The number of frames in `seconds` at `sample_rate`.
pub fn frames(seconds: f32, sample_rate: u32) -> usize {
    (seconds.max(0.0) * sample_rate as f32).round() as usize
}

/// Add `src`, scaled by `gain`, into `dst` from frame `at` on (what does
/// not fit is dropped).
pub fn mix_into(dst: &mut [f32], src: &[f32], at: usize, gain: f32) {
    for (d, s) in dst.iter_mut().skip(at).zip(src) {
        *d += s * gain;
    }
}

/// The largest absolute sample.
pub fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |m, s| m.max(s.abs()))
}

/// Render `spec` to mono samples at `sample_rate`.
///
/// The result is finite, its peak is at most 1 (a louder mix is scaled
/// down, never clipped), and it fades to exactly 0 over its last
/// [`TAIL_FADE`] seconds.
pub fn render(spec: &SoundSpec, sample_rate: u32) -> Vec<f32> {
    let n = frames(spec.duration(), sample_rate);
    // Noise and tones are kept apart so a loop can join each the right
    // way: noise at one place is unlike noise at another (equal power),
    // a steady tone is the same tone (linear).
    let mut tones = vec![0.0f32; n];
    let mut noise = vec![0.0f32; n];
    for layer in &spec.layers {
        let samples = layer.render(sample_rate);
        let dst = if matches!(layer.wave, Wave::Noise { .. }) {
            &mut noise
        } else {
            &mut tones
        };
        mix_into(
            dst,
            &samples,
            frames(layer.delay, sample_rate),
            layer.gain * spec.gain,
        );
    }
    let overlap = frames(spec.loop_overlap, sample_rate).min(n / 2);
    if overlap > 0 {
        // Fold the tail onto the head and drop it: the last sample is
        // followed by what came after it.
        let keep = n - overlap;
        for i in 0..overlap {
            let w = i as f32 / overlap as f32;
            tones[i] = tones[i] * w + tones[keep + i] * (1.0 - w);
            noise[i] = noise[i] * w.sqrt() + noise[keep + i] * (1.0 - w).sqrt();
        }
        tones.truncate(keep);
        noise.truncate(keep);
    }
    let mut out: Vec<f32> = tones.iter().zip(&noise).map(|(a, b)| a + b).collect();
    for s in &mut out {
        if !s.is_finite() {
            *s = 0.0;
        }
    }
    let peak = peak(&out);
    if peak > 1.0 {
        out.iter_mut().for_each(|s| *s /= peak);
    }
    if overlap > 0 {
        return out;
    }
    let fade = frames(TAIL_FADE, sample_rate).min(out.len());
    let n = out.len();
    for i in 0..fade {
        out[n - 1 - i] *= i as f32 / fade as f32;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: u32 = SAMPLE_RATE;

    fn tone(wave: Wave, hz: f32, length: f32) -> Layer {
        Layer::new(
            wave,
            Sweep::fixed(hz),
            Envelope::Adsr {
                attack: 0.0,
                decay: 0.0,
                sustain: 1.0,
                release: 0.0,
            },
            length,
        )
    }

    /// Sign changes per second, halved: the frequency of a simple tone.
    fn zero_crossing_hz(samples: &[f32], sample_rate: u32) -> f32 {
        let crossings = samples
            .windows(2)
            .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
            .count();
        crossings as f32 / 2.0 * sample_rate as f32 / samples.len() as f32
    }

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
    }

    #[test]
    fn oscillators_have_their_shapes() {
        for (wave, quarter, three_quarters) in [
            (Wave::Sine, 1.0, -1.0),
            (Wave::Triangle, 1.0, -1.0),
            (Wave::Square, 1.0, -1.0),
        ] {
            assert!((wave.at(0.25) - quarter).abs() < 1e-5, "{wave:?}");
            assert!((wave.at(0.75) - three_quarters).abs() < 1e-5, "{wave:?}");
            // Periodic, and defined for negative phases.
            assert!((wave.at(1.25) - wave.at(0.25)).abs() < 1e-5);
            assert!((wave.at(-0.75) - wave.at(0.25)).abs() < 1e-5);
            for i in 0..1000 {
                let v = wave.at(i as f32 / 1000.0);
                assert!((-1.0..=1.0).contains(&v));
            }
        }
        assert!(Wave::Sine.at(0.0).abs() < 1e-6);
        assert!(Wave::Triangle.at(0.0).abs() < 1e-6);
        assert!((Wave::Triangle.at(0.125) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_tone_has_the_requested_frequency_and_length() {
        for wave in [Wave::Sine, Wave::Triangle, Wave::Square] {
            for hz in [110.0, 440.0, 1000.0, 3520.0] {
                let samples = tone(wave, hz, 0.5).render(SR);
                assert_eq!(samples.len(), 22_050);
                let measured = zero_crossing_hz(&samples, SR);
                assert!(
                    (measured - hz).abs() < hz * 0.01 + 2.0,
                    "{wave:?} at {hz} Hz: {measured}"
                );
            }
        }
    }

    #[test]
    fn rms_matches_the_wave_shape() {
        let level = |wave| rms(&tone(wave, 441.0, 1.0).render(SR));
        assert!((level(Wave::Sine) - 0.5f32.sqrt()).abs() < 0.01);
        assert!((level(Wave::Triangle) - (1.0f32 / 3.0).sqrt()).abs() < 0.01);
        assert!((level(Wave::Square) - 1.0).abs() < 0.01);
        // Uniform noise in -1..1: 1/sqrt(3), with no DC.
        let noise = tone(Wave::Noise { seed: 7 }, 0.0, 1.0).render(SR);
        assert!((rms(&noise) - (1.0f32 / 3.0).sqrt()).abs() < 0.01);
        let mean = noise.iter().sum::<f32>() / noise.len() as f32;
        assert!(mean.abs() < 0.01, "{mean}");
    }

    #[test]
    fn noise_is_seeded() {
        let a = tone(Wave::Noise { seed: 1 }, 0.0, 0.1).render(SR);
        let b = tone(Wave::Noise { seed: 1 }, 0.0, 0.1).render(SR);
        let c = tone(Wave::Noise { seed: 2 }, 0.0, 0.1).render(SR);
        assert_eq!(a, b);
        assert_ne!(a, c);
        // Seed 0 is not stuck at zero.
        let z = tone(Wave::Noise { seed: 0 }, 0.0, 0.1).render(SR);
        assert!(rms(&z) > 0.4);
        let mut n = Noise::new(3);
        for _ in 0..10_000 {
            assert!((-1.0..1.0).contains(&n.next_sample()));
            assert!((0.0..1.0).contains(&n.next_unit()));
        }
    }

    #[test]
    fn adsr_follows_its_stages() {
        let env = Envelope::Adsr {
            attack: 0.1,
            decay: 0.1,
            sustain: 0.5,
            release: 0.2,
        };
        let at = |t| env.at(t, 1.0);
        assert_eq!(at(0.0), 0.0);
        assert!((at(0.05) - 0.5).abs() < 1e-5);
        assert!((at(0.1) - 1.0).abs() < 1e-5);
        assert!((at(0.15) - 0.75).abs() < 1e-5);
        assert!((at(0.5) - 0.5).abs() < 1e-5);
        assert!((at(0.9) - 0.25).abs() < 1e-5);
        assert_eq!(at(1.0), 0.0);
        assert_eq!(at(-0.1), 0.0);
        // Shorter than its attack and decay: it still ends near 0.
        assert!(env.at(0.0499, 0.05) < 0.01);
        for i in 0..=1000 {
            let v = at(i as f32 / 1000.0);
            assert!((0.0..=1.0).contains(&v));
        }
    }

    #[test]
    fn exp_decay_falls_by_e_every_tau() {
        let env = Envelope::ExpDecay {
            attack: 0.01,
            tau: 0.05,
        };
        assert!((env.at(0.005, 1.0) - 0.5).abs() < 1e-5);
        assert!((env.at(0.01, 1.0) - 1.0).abs() < 1e-5);
        let e = std::f32::consts::E;
        assert!((env.at(0.06, 1.0) - 1.0 / e).abs() < 1e-4);
        assert!((env.at(0.11, 1.0) - 1.0 / (e * e)).abs() < 1e-4);
        // Monotonic after the attack.
        let mut last = 1.0;
        for i in 10..1000 {
            let v = env.at(i as f32 / 1000.0, 1.0);
            assert!(v <= last);
            last = v;
        }
    }

    #[test]
    fn a_sweep_moves_evenly_in_pitch() {
        let sweep = Sweep::new(220.0, 880.0);
        assert_eq!(sweep.at(0.0), 220.0);
        assert!((sweep.at(0.5) - 440.0).abs() < 0.01);
        assert!((sweep.at(1.0) - 880.0).abs() < 0.01);
        assert_eq!(Sweep::fixed(300.0).at(0.7), 300.0);
        // The rendered tone: the first tenth is near 220 Hz, the last
        // near 880 Hz.
        let samples = tone(Wave::Sine, 0.0, 1.0);
        let samples = Layer {
            freq: sweep,
            ..samples
        }
        .render(SR);
        let n = samples.len() / 10;
        let start = zero_crossing_hz(&samples[..n], SR);
        let end = zero_crossing_hz(&samples[samples.len() - n..], SR);
        assert!((205.0..260.0).contains(&start), "{start}");
        assert!((780.0..900.0).contains(&end), "{end}");
        // A curve above 1 stays low longer.
        let late = Sweep {
            curve: 2.0,
            ..sweep
        };
        assert!(late.at(0.5) < sweep.at(0.5));
    }

    #[test]
    fn one_pole_filters_pass_and_stop() {
        let level = |hz: f32, filter| {
            let mut samples = tone(Wave::Sine, hz, 0.5).render(SR);
            apply_filter(&mut samples, filter, SR);
            // Skip the filter's settling.
            rms(&samples[4410..]) / 0.5f32.sqrt()
        };
        // Low-pass at 1 kHz: 100 Hz passes, 1 kHz is about -3 dB, 10 kHz
        // is well down.
        assert!(level(100.0, Filter::LowPass(1000.0)) > 0.97);
        let at_cutoff = level(1000.0, Filter::LowPass(1000.0));
        assert!((0.6..0.8).contains(&at_cutoff), "{at_cutoff}");
        assert!(level(10_000.0, Filter::LowPass(1000.0)) < 0.2);
        // High-pass at 1 kHz: the mirror image.
        assert!(level(100.0, Filter::HighPass(1000.0)) < 0.15);
        assert!(level(10_000.0, Filter::HighPass(1000.0)) > 0.9);
        // A high-pass removes DC.
        let mut dc = vec![1.0f32; 44_100];
        apply_filter(&mut dc, Filter::HighPass(100.0), SR);
        assert!(dc[44_099].abs() < 1e-3);
    }

    #[test]
    fn mixing_adds_at_an_offset() {
        let mut dst = vec![0.0; 6];
        mix_into(&mut dst, &[1.0, 1.0], 1, 0.5);
        mix_into(&mut dst, &[1.0, 1.0, 1.0], 4, 1.0);
        assert_eq!(dst, [0.0, 0.5, 0.5, 0.0, 1.0, 1.0]);
        mix_into(&mut dst, &[1.0], 9, 1.0);
        assert_eq!(dst.len(), 6);
    }

    fn two_layer_spec() -> SoundSpec {
        SoundSpec::new(vec![
            Layer::new(
                Wave::Sine,
                Sweep::new(600.0, 900.0),
                Envelope::ExpDecay {
                    attack: 0.002,
                    tau: 0.04,
                },
                0.2,
            ),
            Layer::new(
                Wave::Noise { seed: 5 },
                Sweep::fixed(0.0),
                Envelope::ExpDecay {
                    attack: 0.001,
                    tau: 0.01,
                },
                0.05,
            )
            .gain(0.4)
            .delay(0.1)
            .filter(Filter::HighPass(2000.0)),
        ])
    }

    #[test]
    fn rendering_is_deterministic_bounded_and_ends_at_zero() {
        let spec = two_layer_spec();
        assert!((spec.duration() - 0.2).abs() < 1e-6);
        let a = render(&spec, SR);
        let b = render(&spec, SR);
        assert_eq!(a, b);
        assert_eq!(a.len(), 8820);
        assert!(a.iter().all(|s| s.is_finite()));
        assert!(peak(&a) <= 1.0);
        assert!(peak(&a) > 0.3);
        assert_eq!(*a.last().unwrap(), 0.0);
        assert!(a[0].abs() < 0.05, "starts near zero: {}", a[0]);
        // The second layer is silent before its delay: the mix equals
        // the first layer there.
        let first = spec.layers[0].render(SR);
        assert_eq!(&a[..4000], &first[..4000]);
        assert_ne!(&a[4410..5000], &first[4410..5000]);
    }

    #[test]
    fn a_mix_louder_than_full_scale_is_scaled_not_clipped() {
        let loud = SoundSpec::new(vec![
            tone(Wave::Square, 200.0, 0.1),
            tone(Wave::Square, 200.0, 0.1),
        ])
        .gain(3.0);
        let samples = render(&loud, SR);
        assert!((peak(&samples) - 1.0).abs() < 1e-6);
        // Still a square wave: the samples away from the tail are +-1.
        assert!(samples[..4000].iter().all(|s| (s.abs() - 1.0).abs() < 1e-6));
        // The gain scales a quiet sound.
        let quiet = SoundSpec::new(vec![tone(Wave::Sine, 200.0, 0.1)]).gain(0.25);
        assert!((peak(&render(&quiet, SR)) - 0.25).abs() < 0.01);
        // The envelope shapes the output: a decaying layer is louder in
        // its first half than its second.
        let decaying = render(&two_layer_spec(), SR);
        assert!(rms(&decaying[..1000]) > 4.0 * rms(&decaying[7000..]));
        // Nothing to render: an empty buffer.
        assert!(render(&SoundSpec::new(vec![]), SR).is_empty());
    }
}
