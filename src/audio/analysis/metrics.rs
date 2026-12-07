//! What a sound measures as: the numbers of the sound report.
//!
//! Every level is in dBFS (0 dB is full scale: a sample of 1.0); a sine
//! of amplitude 1 has a peak of 0 dB and an RMS of -3.01 dB.

use super::fft::{Complex, fft, hann, power_spectrum};
use crate::audio::sounds::SoundClass;
use crate::audio::wav::Pcm;

/// Levels below this are reported as this (silence), in dB.
pub const FLOOR_DB: f32 = -120.0;

/// A linear amplitude in dB.
pub fn db(amplitude: f32) -> f32 {
    if amplitude > 0.0 {
        (20.0 * amplitude.log10()).max(FLOOR_DB)
    } else {
        FLOOR_DB
    }
}

/// A power (squared amplitude) in dB.
pub fn power_db(power: f32) -> f32 {
    if power > 0.0 {
        (10.0 * power.log10()).max(FLOOR_DB)
    } else {
        FLOOR_DB
    }
}

/// The A-weighting of a frequency, as a linear gain on amplitude (1.0 at
/// 1 kHz; IEC 61672).
pub fn a_weight(hz: f32) -> f32 {
    let f2 = f64::from(hz) * f64::from(hz);
    let ra = 12194.0f64.powi(2) * f2 * f2
        / ((f2 + 20.6f64.powi(2))
            * ((f2 + 107.7f64.powi(2)) * (f2 + 737.9f64.powi(2))).sqrt()
            * (f2 + 12194.0f64.powi(2)));
    (ra * 1.258_925_4) as f32
}

/// The nearest note of a frequency (`A4`, `C#6`), with A4 at 440 Hz.
pub fn note_name(hz: f32) -> String {
    if !(hz > 8.0 && hz < 30_000.0) {
        return "-".into();
    }
    let midi = (69.0 + 12.0 * (hz / 440.0).log2()).round() as i32;
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!(
        "{}{}",
        NAMES[midi.rem_euclid(12) as usize],
        midi.div_euclid(12) - 1
    )
}

/// The spectrum of one part of a sound.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Spectral {
    /// The centre of the part, in seconds from the start of the sound.
    pub at_s: f32,
    /// The centre of mass of the spectrum, in Hz: how bright it is.
    pub centroid_hz: f32,
    /// The frequency below which 85% of the energy lies.
    pub rolloff_hz: f32,
    /// 0 for a pure tone, towards 1 for noise (the geometric mean of the
    /// spectrum over its arithmetic mean).
    pub flatness: f32,
    /// The strongest frequency, in Hz (0 for silence).
    pub dominant_hz: f32,
}

/// The measurements of a sound.
#[derive(Debug, Clone, PartialEq)]
pub struct Metrics {
    pub seconds: f32,
    pub sample_rate: u32,
    pub channels: u16,
    pub frames: usize,
    pub peak_db: f32,
    pub rms_db: f32,
    /// The loudness estimate: the A-weighted RMS, in dBFS, over the
    /// active part of the sound (from the first to the last sample within
    /// 40 dB of the peak). Not LUFS: K-weighting and gating are made for
    /// programme material, and these sounds are shorter than one gating
    /// block. A 1 kHz sine reads its plain RMS.
    pub loudness_db: f32,
    /// Peak over RMS, in dB: 3 for a sine, more for something spiky.
    pub crest_db: f32,
    /// The time the level takes to rise from 10% to 90% of its peak, in
    /// milliseconds.
    pub attack_ms: f32,
    /// The time from the peak until the level is last within 20 dB of
    /// it, in milliseconds; `None` when the sound ends before that.
    pub decay_20_ms: Option<f32>,
    /// The same for 60 dB.
    pub decay_60_ms: Option<f32>,
    /// The mean of the samples.
    pub dc_offset: f32,
    pub first_sample: f32,
    pub last_sample: f32,
    /// Samples at full scale.
    pub clipped: usize,
    /// Sign changes per second.
    pub zero_crossings_per_s: f32,
    /// The spectrum of the first, middle and last third of the active
    /// part.
    pub spectral: [Spectral; 3],
    /// The share of the energy above 12 kHz, 0..=1.
    pub above_12k: f32,
    /// The share of the energy below 60 Hz, 0..=1.
    pub below_60: f32,
}

/// The mono samples the metrics are taken from: the file's one channel,
/// or the loudest channel of a file with several. The channels are not
/// averaged: channels out of phase with each other would cancel, and
/// the report would call an audible file silent.
pub fn analysis_samples(pcm: &Pcm) -> Vec<f32> {
    let n = usize::from(pcm.channels.max(1));
    if n == 1 {
        return pcm.samples.clone();
    }
    let energy = |ch: usize| -> f64 {
        pcm.samples
            .chunks_exact(n)
            .map(|frame| f64::from(frame[ch]) * f64::from(frame[ch]))
            .sum()
    };
    let loudest = (0..n)
        .max_by(|a, b| energy(*a).total_cmp(&energy(*b)).then(b.cmp(a)))
        .unwrap_or(0);
    pcm.samples
        .chunks_exact(n)
        .map(|frame| frame[loudest])
        .collect()
}

/// The first and one past the last frame within 40 dB of the peak.
pub fn active_span(samples: &[f32]) -> (usize, usize) {
    let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if peak <= 0.0 {
        return (0, 0);
    }
    let threshold = peak * 0.01;
    let first = samples
        .iter()
        .position(|s| s.abs() >= threshold)
        .unwrap_or(0);
    let last = samples
        .iter()
        .rposition(|s| s.abs() >= threshold)
        .unwrap_or(0);
    (first, last + 1)
}

fn spectral(samples: &[f32], sample_rate: u32, at_s: f32) -> Spectral {
    let mut out = Spectral {
        at_s,
        ..Spectral::default()
    };
    if samples.len() < 8 {
        return out;
    }
    let len = samples.len().next_power_of_two().max(4096);
    let spectrum = power_spectrum(samples, len, Some(&hann(samples.len())));
    let hz = |bin: usize| bin as f32 * sample_rate as f32 / len as f32;
    // Skip DC and the window's skirt around it.
    let low = ((20.0 * len as f32 / sample_rate as f32).ceil() as usize).max(1);
    let bins = &spectrum[low..];
    let total: f32 = bins.iter().sum();
    if total <= 1e-12 {
        return out;
    }
    out.centroid_hz = bins
        .iter()
        .enumerate()
        .map(|(i, p)| hz(i + low) * p)
        .sum::<f32>()
        / total;
    let mut running = 0.0;
    for (i, p) in bins.iter().enumerate() {
        running += p;
        if running >= 0.85 * total {
            out.rolloff_hz = hz(i + low);
            break;
        }
    }
    let mean = total / bins.len() as f32;
    let log_mean = bins.iter().map(|p| (p + 1e-12).ln()).sum::<f32>() / bins.len() as f32;
    out.flatness = (log_mean.exp() / mean).clamp(0.0, 1.0);
    let peak = (0..bins.len())
        .max_by(|a, b| bins[*a].total_cmp(&bins[*b]))
        .unwrap_or(0)
        + low;
    // Parabolic interpolation between the bins around the peak.
    let offset = if peak > 0 && peak + 1 < spectrum.len() {
        let (a, b, c) = (
            power_db(spectrum[peak - 1]),
            power_db(spectrum[peak]),
            power_db(spectrum[peak + 1]),
        );
        let d = a - 2.0 * b + c;
        if d.abs() > 1e-6 {
            (0.5 * (a - c) / d).clamp(-0.5, 0.5)
        } else {
            0.0
        }
    } else {
        0.0
    };
    out.dominant_hz = (peak as f32 + offset) * sample_rate as f32 / len as f32;
    out
}

/// Measure a sound.
pub fn analyze(pcm: &Pcm) -> Metrics {
    let samples = analysis_samples(pcm);
    let n = samples.len();
    let rate = pcm.sample_rate.max(1);
    let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    let mean_square = if n > 0 {
        samples.iter().map(|s| s * s).sum::<f32>() / n as f32
    } else {
        0.0
    };
    let rms = mean_square.sqrt();
    let (first, end) = active_span(&samples);
    let ms = |frames: usize| frames as f32 * 1000.0 / rate as f32;

    // Attack: the running maximum's rise from 10% to 90% of the peak.
    let at_level = |level: f32| samples.iter().position(|s| s.abs() >= level);
    let attack_ms = match (at_level(0.1 * peak), at_level(0.9 * peak)) {
        (Some(a), Some(b)) if peak > 0.0 => ms(b.saturating_sub(a)),
        _ => 0.0,
    };
    // Decay: from the peak to the last sample within 20 (60) dB of it;
    // unknown when that is the end of the file (it was cut short).
    let peak_at = samples.iter().position(|s| s.abs() >= peak).unwrap_or(0);
    let tail = (rate as usize / 1000).max(1);
    let decay = |ratio: f32| {
        let last = samples.iter().rposition(|s| s.abs() >= peak * ratio)?;
        (peak > 0.0 && last + tail < n).then(|| ms(last.saturating_sub(peak_at)))
    };

    // The whole spectrum, for the weighted loudness and the band shares.
    let mut loudness_db = FLOOR_DB;
    let (mut above_12k, mut below_60) = (0.0, 0.0);
    if n > 0 && peak > 0.0 {
        let len = n.next_power_of_two();
        let mut data = vec![Complex::default(); len];
        for (d, s) in data.iter_mut().zip(&samples) {
            d.re = *s;
        }
        fft(&mut data);
        let (mut total, mut weighted, mut high, mut low) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        for (k, c) in data.iter().enumerate().take(len / 2 + 1) {
            let hz = k as f32 * rate as f32 / len as f32;
            // Both halves of the spectrum, except DC and Nyquist.
            let sides = if k == 0 || k == len / 2 { 1.0 } else { 2.0 };
            let p = f64::from(c.power()) * sides;
            total += p;
            let a = f64::from(a_weight(hz));
            weighted += p * a * a;
            if hz > 12_000.0 {
                high += p;
            }
            if hz < 60.0 {
                low += p;
            }
        }
        if total > 0.0 {
            above_12k = (high / total) as f32;
            below_60 = (low / total) as f32;
        }
        // Parseval: the sum of the squared samples is the spectrum's sum
        // over the length; averaged over the active part.
        let active = (end - first).max(1);
        loudness_db = power_db((weighted / len as f64 / active as f64) as f32);
    }

    let third = (end - first) / 3;
    let part = |i: usize| {
        let (a, b) = if third < 64 {
            (first, end)
        } else {
            (first + i * third, first + (i + 1) * third)
        };
        spectral(&samples[a..b], rate, (a + b) as f32 / 2.0 / rate as f32)
    };
    let crossings = samples
        .windows(2)
        .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
        .count();
    Metrics {
        seconds: n as f32 / rate as f32,
        sample_rate: rate,
        channels: pcm.channels,
        frames: n,
        peak_db: db(peak),
        rms_db: db(rms),
        loudness_db,
        crest_db: if rms > 0.0 { db(peak) - db(rms) } else { 0.0 },
        attack_ms,
        decay_20_ms: decay(0.1),
        decay_60_ms: decay(0.001),
        dc_offset: if n > 0 {
            samples.iter().sum::<f32>() / n as f32
        } else {
            0.0
        },
        first_sample: samples.first().copied().unwrap_or(0.0),
        last_sample: samples.last().copied().unwrap_or(0.0),
        clipped: pcm.samples.iter().filter(|s| s.abs() >= 0.9999).count(),
        zero_crossings_per_s: if n > 1 {
            crossings as f32 * rate as f32 / n as f32
        } else {
            0.0
        },
        spectral: [part(0), part(1), part(2)],
        above_12k,
        below_60,
    }
}

/// What the report warns about. `class` adds the checks against the
/// class's targets ([`SoundClass::target`]).
pub fn warnings(m: &Metrics, class: Option<SoundClass>) -> Vec<String> {
    let mut out = Vec::new();
    if m.frames == 0 || m.peak_db <= FLOOR_DB {
        out.push("silent: there is nothing to hear".to_string());
        return out;
    }
    if m.clipped > 0 {
        out.push(format!("clipping: {} samples at full scale", m.clipped));
    }
    if m.dc_offset.abs() > 0.01 {
        out.push(format!("DC offset of {:+.3}", m.dc_offset));
    }
    if m.first_sample.abs() > 0.02 {
        out.push(format!(
            "abrupt start: the first sample is {:+.3} (click risk)",
            m.first_sample
        ));
    }
    // A bed loops, so its last sample is not meant to be 0 (the seam is
    // checked where the bed is made).
    if m.last_sample.abs() > 0.005 && class != Some(SoundClass::Ambient) {
        out.push(format!(
            "abrupt end: the last sample is {:+.3} (click risk)",
            m.last_sample
        ));
    }
    // A bed is a loop: it is meant to end as loud as it began.
    if m.decay_20_ms.is_none() && class != Some(SoundClass::Ambient) {
        out.push("cut off: it ends within 20 dB of its peak".to_string());
    }
    if m.above_12k > 0.10 {
        out.push(format!(
            "{:.0}% of the energy is above 12 kHz (harsh, and lost on small speakers)",
            m.above_12k * 100.0
        ));
    }
    if m.below_60 > 0.10 {
        out.push(format!(
            "{:.0}% of the energy is below 60 Hz (inaudible on most speakers, eats headroom)",
            m.below_60 * 100.0
        ));
    }
    if let Some(class) = class {
        let target = class.target();
        if m.seconds > target.max_seconds {
            out.push(format!(
                "too long for {}: {:.0} ms, at most {:.0} ms",
                class.name(),
                m.seconds * 1000.0,
                target.max_seconds * 1000.0
            ));
        }
        let off = m.loudness_db - target.loudness_db;
        if off.abs() > target.tolerance_db {
            out.push(format!(
                "{} for {}: {:.1} dB, target {:.0} dB (+-{:.0})",
                if off > 0.0 { "too loud" } else { "too quiet" },
                class.name(),
                m.loudness_db,
                target.loudness_db,
                target.tolerance_db
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const RATE: u32 = 44_100;

    /// A sine with a linear attack and release.
    fn tone(hz: f32, amplitude: f32, seconds: f32, attack: f32, release: f32) -> Pcm {
        let n = (seconds * RATE as f32) as usize;
        let samples = (0..n)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                let env = (t / attack.max(1e-6))
                    .min(1.0)
                    .min((seconds - t) / release.max(1e-6));
                amplitude * env * (TAU * hz * t).sin()
            })
            .collect();
        Pcm::mono(samples, RATE)
    }

    /// A stereo file whose channels are out of phase is as loud as one
    /// of them, not silent: both channels are played.
    #[test]
    fn out_of_phase_channels_do_not_cancel() {
        let mono = tone(1000.0, 0.5, 1.0, 0.0, 0.0);
        let stereo = Pcm {
            channels: 2,
            sample_rate: RATE,
            samples: mono.samples.iter().flat_map(|s| [*s, -*s]).collect(),
        };
        let (m, s) = (analyze(&mono), analyze(&stereo));
        assert!((s.peak_db - m.peak_db).abs() < 0.01, "{}", s.peak_db);
        assert!((s.rms_db - m.rms_db).abs() < 0.01, "{}", s.rms_db);
        assert!((s.loudness_db - m.loudness_db).abs() < 0.01);
        // The louder channel is the one measured.
        let uneven = Pcm {
            channels: 2,
            sample_rate: RATE,
            samples: mono.samples.iter().flat_map(|s| [*s * 0.1, *s]).collect(),
        };
        assert!((analyze(&uneven).peak_db - m.peak_db).abs() < 0.01);
    }

    #[test]
    fn a_known_tone_measures_as_expected() {
        let m = analyze(&tone(1000.0, 0.5, 1.0, 0.0, 0.0));
        assert_eq!((m.frames, m.sample_rate, m.channels), (44_100, RATE, 1));
        assert!((m.seconds - 1.0).abs() < 1e-6);
        assert!((m.peak_db - -6.02).abs() < 0.05, "{}", m.peak_db);
        assert!((m.rms_db - -9.03).abs() < 0.05, "{}", m.rms_db);
        assert!((m.crest_db - 3.01).abs() < 0.05, "{}", m.crest_db);
        // A-weighting is 0 dB at 1 kHz: the loudness is the RMS.
        assert!((m.loudness_db - -9.03).abs() < 0.15, "{}", m.loudness_db);
        assert!(m.dc_offset.abs() < 1e-3);
        assert_eq!(m.clipped, 0);
        assert!((m.zero_crossings_per_s - 2000.0).abs() < 4.0);
        for part in m.spectral {
            assert!(
                (part.dominant_hz - 1000.0).abs() < 3.0,
                "{}",
                part.dominant_hz
            );
            assert!(
                (part.centroid_hz - 1000.0).abs() < 40.0,
                "{}",
                part.centroid_hz
            );
            assert!(part.rolloff_hz > 900.0 && part.rolloff_hz < 1100.0);
            assert!(part.flatness < 0.01, "{}", part.flatness);
        }
        assert!(m.spectral[0].at_s < m.spectral[1].at_s);
        assert!(m.above_12k < 1e-4 && m.below_60 < 1e-4);
        // A steady tone cut at the end: no decay to report.
        assert_eq!(m.decay_20_ms, None);
    }

    #[test]
    fn attack_and_decay_are_timed() {
        // 20 ms linear attack: 10% at 2 ms, 90% at 18 ms.
        let mut pcm = tone(2000.0, 0.8, 0.5, 0.020, 0.100);
        pcm.samples.extend(std::iter::repeat_n(0.0, 2205));
        let m = analyze(&pcm);
        assert!((m.attack_ms - 16.0).abs() < 1.0, "{}", m.attack_ms);
        // 100 ms linear release from 0.4 s: -20 dB (10%) 90 ms into it,
        // -60 dB (0.1%) 99.9 ms into it (then 50 ms of silence). The
        // peak is anywhere on the sustain, so measure from the end.
        let peak_ms = 500.0 - m.decay_60_ms.unwrap();
        let d20 = m.decay_20_ms.unwrap() + peak_ms;
        assert!((d20 - 490.0).abs() < 1.5, "{d20}");
        assert!(m.decay_60_ms.unwrap() > m.decay_20_ms.unwrap());
        // No attack at all.
        let hard = analyze(&tone(2000.0, 0.8, 0.2, 0.0, 0.05));
        assert!(hard.attack_ms < 0.2, "{}", hard.attack_ms);
    }

    #[test]
    fn a_weighting_follows_the_standard_curve() {
        for (hz, want_db) in [
            (1000.0, 0.0),
            (100.0, -19.1),
            (10_000.0, -2.5),
            (50.0, -30.2),
            (2500.0, 1.3),
        ] {
            let got = db(a_weight(hz));
            assert!(
                (got - want_db).abs() < 0.15,
                "{hz} Hz: {got}, want {want_db}"
            );
        }
        // Low tones read quieter than their RMS.
        let low = analyze(&tone(100.0, 0.5, 1.0, 0.0, 0.0));
        assert!(
            (low.loudness_db - (-9.03 - 19.1)).abs() < 0.4,
            "{}",
            low.loudness_db
        );
        assert!((low.rms_db - -9.03).abs() < 0.05);
        // Trailing silence does not make a sound quieter: the loudness
        // is over the active part.
        let mut padded = tone(1000.0, 0.5, 0.5, 0.0, 0.0);
        padded.samples.extend(std::iter::repeat_n(0.0, 44_100));
        let m = analyze(&padded);
        assert!((m.loudness_db - -9.03).abs() < 0.2, "{}", m.loudness_db);
        assert!(m.rms_db < -13.0);
    }

    #[test]
    fn notes_are_named() {
        assert_eq!(note_name(440.0), "A4");
        assert_eq!(note_name(261.63), "C4");
        assert_eq!(note_name(1000.0), "B5");
        assert_eq!(note_name(27.5), "A0");
        assert_eq!(note_name(466.16), "A#4");
        assert_eq!(note_name(0.0), "-");
        assert_eq!(note_name(f32::NAN), "-");
    }

    #[test]
    fn noise_is_flat_and_a_sweep_moves() {
        let mut noise = crate::audio::synth::Noise::new(3);
        let samples: Vec<f32> = (0..44_100).map(|_| noise.next_sample() * 0.5).collect();
        let m = analyze(&Pcm::mono(samples, RATE));
        assert!(m.spectral[1].flatness > 0.4, "{}", m.spectral[1].flatness);
        assert!((m.spectral[1].centroid_hz - 11_025.0).abs() < 1500.0);
        assert!(m.above_12k > 0.3);
        // A rising sweep: the dominant frequency rises part by part.
        let n = 44_100;
        let mut phase = 0.0f32;
        let sweep: Vec<f32> = (0..n)
            .map(|i| {
                let hz = 300.0 * 8.0f32.powf(i as f32 / n as f32);
                phase += hz / RATE as f32;
                0.5 * (TAU * phase).sin()
            })
            .collect();
        let m = analyze(&Pcm::mono(sweep, RATE));
        let [a, b, c] = m.spectral.map(|s| s.dominant_hz);
        assert!(a < b && b < c, "{a} {b} {c}");
        assert!(
            a > 280.0 && a < 620.0 && c > 1100.0 && c < 2500.0,
            "{a} {c}"
        );
    }

    #[test]
    fn faults_are_warned_about() {
        let clean = analyze(&tone(1000.0, 0.1, 0.2, 0.005, 0.05));
        assert_eq!(warnings(&clean, None), Vec::<String>::new());
        let has = |w: &[String], what: &str| w.iter().any(|w| w.contains(what));
        // Clipping, DC, abrupt ends.
        let mut bad = tone(1000.0, 1.5, 0.2, 0.0, 0.0);
        for s in &mut bad.samples {
            *s = (*s + 0.2).clamp(-1.0, 1.0);
        }
        let m = analyze(&bad);
        assert!(m.clipped > 100);
        let w = warnings(&m, None);
        assert!(has(&w, "clipping"), "{w:?}");
        assert!(has(&w, "DC offset"), "{w:?}");
        assert!(has(&w, "abrupt start"), "{w:?}");
        assert!(has(&w, "abrupt end"), "{w:?}");
        assert!(has(&w, "cut off"), "{w:?}");
        // The spectrum's ends.
        let w = warnings(&analyze(&tone(15_000.0, 0.3, 0.2, 0.01, 0.05)), None);
        assert!(has(&w, "above 12 kHz"), "{w:?}");
        let w = warnings(&analyze(&tone(40.0, 0.3, 1.0, 0.05, 0.3)), None);
        assert!(has(&w, "below 60 Hz"), "{w:?}");
        // Against a class: length and loudness.
        let long_loud = analyze(&tone(1000.0, 0.9, 0.5, 0.005, 0.1));
        let w = warnings(&long_loud, Some(SoundClass::UiTick));
        assert!(has(&w, "too long for ui_tick"), "{w:?}");
        assert!(has(&w, "too loud for ui_tick"), "{w:?}");
        let quiet = analyze(&tone(1000.0, 0.001, 0.05, 0.005, 0.02));
        let w = warnings(&quiet, Some(SoundClass::UiTick));
        assert!(has(&w, "too quiet"), "{w:?}");
        assert!(!has(&w, "too long"), "{w:?}");
        // Silence is its own warning.
        let silent = analyze(&Pcm::mono(vec![0.0; 100], RATE));
        assert_eq!(silent.peak_db, FLOOR_DB);
        assert!(has(&warnings(&silent, None), "silent"));
        assert_eq!(analyze(&Pcm::mono(vec![], RATE)).frames, 0);
    }

    #[test]
    fn stereo_is_measured_as_its_mix() {
        let mono = tone(1000.0, 0.5, 0.2, 0.0, 0.0);
        let stereo = Pcm {
            channels: 2,
            sample_rate: RATE,
            samples: mono.samples.iter().flat_map(|s| [*s, *s]).collect(),
        };
        let (a, b) = (analyze(&mono), analyze(&stereo));
        assert_eq!(b.channels, 2);
        assert_eq!(a.frames, b.frames);
        assert!((a.rms_db - b.rms_db).abs() < 1e-3);
    }
}
