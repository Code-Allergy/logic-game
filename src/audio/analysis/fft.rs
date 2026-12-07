//! A radix-2 FFT, enough for the sound report's spectra.

use std::f32::consts::PI;

/// A complex number.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Complex {
    pub re: f32,
    pub im: f32,
}

impl Complex {
    pub const fn new(re: f32, im: f32) -> Self {
        Self { re, im }
    }

    /// The squared magnitude.
    pub fn power(self) -> f32 {
        self.re * self.re + self.im * self.im
    }
}

/// The transform of `data`, in place. The length must be a power of two
/// (it panics otherwise); bin `k` is the frequency `k * rate / len`.
pub fn fft(data: &mut [Complex]) {
    let n = data.len();
    assert!(n.is_power_of_two(), "the FFT length must be a power of two");
    if n < 2 {
        return;
    }
    // Bit-reversal permutation.
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if j > i {
            data.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let half = len / 2;
        // Twiddles in f64 for accuracy on long transforms.
        let step = -2.0 * std::f64::consts::PI / len as f64;
        let twiddles: Vec<Complex> = (0..half)
            .map(|k| {
                let a = step * k as f64;
                Complex::new(a.cos() as f32, a.sin() as f32)
            })
            .collect();
        for start in (0..n).step_by(len) {
            for (k, w) in twiddles.iter().enumerate() {
                let a = data[start + k];
                let b = data[start + k + half];
                let t = Complex::new(b.re * w.re - b.im * w.im, b.re * w.im + b.im * w.re);
                data[start + k] = Complex::new(a.re + t.re, a.im + t.im);
                data[start + k + half] = Complex::new(a.re - t.re, a.im - t.im);
            }
        }
        len *= 2;
    }
}

/// A Hann window of `n` points.
pub fn hann(n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / n as f32).cos())
        .collect()
}

/// The power spectrum of `samples` (bins 0..=len/2), zero-padded to
/// `len` (a power of two) and windowed with `window` when given (over
/// the samples, not the padding).
///
/// Scaled so that a full-scale sine filling the frame reads 1.0 (0 dB)
/// at its bin: by the window's sum, not the frame's length.
pub fn power_spectrum(samples: &[f32], len: usize, window: Option<&[f32]>) -> Vec<f32> {
    let mut data = vec![Complex::default(); len];
    let mut sum = 0.0f32;
    for (i, (d, s)) in data.iter_mut().zip(samples).enumerate() {
        let w = window.map_or(1.0, |w| w[i]);
        d.re = s * w;
        sum += w;
    }
    fft(&mut data);
    let scale = if sum > 0.0 { 2.0 / sum } else { 0.0 };
    data[..=len / 2]
        .iter()
        .map(|c| c.power() * scale * scale)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f32, rate: f32, n: usize, amplitude: f32) -> Vec<f32> {
        (0..n)
            .map(|i| amplitude * (2.0 * PI * hz * i as f32 / rate).sin())
            .collect()
    }

    #[test]
    fn a_sine_lands_in_its_bin() {
        let n = 1024;
        // Exactly 100 cycles in the frame: bin 100.
        let samples = sine(100.0, n as f32, n, 1.0);
        let mut data: Vec<Complex> = samples.iter().map(|s| Complex::new(*s, 0.0)).collect();
        fft(&mut data);
        let peak = (0..n / 2)
            .max_by(|a, b| data[*a].power().total_cmp(&data[*b].power()))
            .unwrap();
        assert_eq!(peak, 100);
        // Magnitude n/2 there, nothing elsewhere.
        assert!((data[100].power().sqrt() - 512.0).abs() < 0.5);
        for (k, c) in data.iter().enumerate().take(n / 2) {
            if k != 100 {
                assert!(c.power().sqrt() < 0.05, "bin {k}: {}", c.power().sqrt());
            }
        }
        // A sine is in the imaginary part, negative at the positive bin.
        assert!(data[100].im < -500.0 && data[100].re.abs() < 0.5);
    }

    #[test]
    fn dc_an_impulse_and_parseval() {
        let mut dc = vec![Complex::new(1.0, 0.0); 8];
        fft(&mut dc);
        assert!((dc[0].re - 8.0).abs() < 1e-5);
        assert!(dc[1..].iter().all(|c| c.power() < 1e-9));
        let mut impulse = vec![Complex::default(); 16];
        impulse[0].re = 1.0;
        fft(&mut impulse);
        assert!(
            impulse
                .iter()
                .all(|c| (c.re - 1.0).abs() < 1e-6 && c.im.abs() < 1e-6)
        );
        // Energy is kept: sum |x|^2 = (1/n) sum |X|^2.
        let samples: Vec<f32> = (0..256)
            .map(|i| ((i * 37 % 101) as f32 / 50.0) - 1.0)
            .collect();
        let time: f32 = samples.iter().map(|s| s * s).sum();
        let mut data: Vec<Complex> = samples.iter().map(|s| Complex::new(*s, 0.0)).collect();
        fft(&mut data);
        let freq: f32 = data.iter().map(|c| c.power()).sum::<f32>() / 256.0;
        assert!((time - freq).abs() < time * 1e-4, "{time} vs {freq}");
        // Lengths 1 and 2.
        let mut one = [Complex::new(3.0, 0.0)];
        fft(&mut one);
        assert_eq!(one[0].re, 3.0);
        let mut two = [Complex::new(1.0, 0.0), Complex::new(-1.0, 0.0)];
        fft(&mut two);
        assert_eq!((two[0].re, two[1].re), (0.0, 2.0));
    }

    #[test]
    fn the_power_spectrum_reads_a_sines_level_and_frequency() {
        let rate = 44_100.0;
        let n = 4096;
        for (hz, amplitude) in [(440.0, 1.0), (1000.0, 0.5), (5000.0, 0.1)] {
            let samples = sine(hz, rate, n, amplitude);
            let spectrum = power_spectrum(&samples, n, Some(&hann(n)));
            assert_eq!(spectrum.len(), n / 2 + 1);
            let peak = (0..spectrum.len())
                .max_by(|a, b| spectrum[*a].total_cmp(&spectrum[*b]))
                .unwrap();
            let found = peak as f32 * rate / n as f32;
            assert!((found - hz).abs() <= rate / n as f32, "{hz}: {found}");
            // Within 1.5 dB of the amplitude (the window's scalloping).
            let db = 10.0 * spectrum[peak].log10();
            let want = 20.0 * amplitude.log10();
            assert!((db - want).abs() < 1.5, "{hz}: {db} dB, want {want}");
        }
        // Zero-padded: a short frame still finds its tone.
        let short = sine(2000.0, rate, 512, 1.0);
        let spectrum = power_spectrum(&short, 4096, Some(&hann(512)));
        let peak = (0..spectrum.len())
            .max_by(|a, b| spectrum[*a].total_cmp(&spectrum[*b]))
            .unwrap();
        assert!((peak as f32 * rate / 4096.0 - 2000.0).abs() < 20.0);
        // Silence.
        assert!(power_spectrum(&[], 64, None).iter().all(|p| *p == 0.0));
    }

    #[test]
    #[should_panic(expected = "power of two")]
    fn an_odd_length_is_refused() {
        fft(&mut [Complex::default(); 12]);
    }
}
