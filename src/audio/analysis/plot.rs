//! The sound report's pictures: for each sound a waveform (with its
//! envelope) above a log-frequency spectrogram, with labelled axes.
//!
//! [`sheet`] draws one or more sounds side by side on the same scales
//! (one for a sound's own image, several for `--compare`), into an
//! indexed-colour [`Canvas`] that [`Canvas::to_png`] writes out.

use super::fft::{hann, power_spectrum};
use super::metrics::power_db;
use super::png;

/// Palette indices.
pub mod ink {
    pub const BACKGROUND: u8 = 0;
    pub const PANEL: u8 = 1;
    pub const GRID: u8 = 2;
    pub const TEXT: u8 = 3;
    pub const WAVE: u8 = 4;
    pub const ENVELOPE: u8 = 5;
    pub const ZERO: u8 = 6;
    /// The first of the [`super::HEAT_STEPS`] spectrogram colours.
    pub const HEAT: u8 = 16;
}

/// The number of spectrogram colours.
pub const HEAT_STEPS: u8 = 64;
/// The level the spectrogram's darkest colour stands for, in dBFS; the
/// brightest is 0.
pub const HEAT_FLOOR_DB: f32 = -90.0;

/// The image's palette.
pub fn palette() -> Vec<[u8; 3]> {
    let mut p = vec![[0u8; 3]; usize::from(ink::HEAT) + usize::from(HEAT_STEPS)];
    p[usize::from(ink::BACKGROUND)] = [16, 20, 26];
    p[usize::from(ink::PANEL)] = [8, 10, 14];
    p[usize::from(ink::GRID)] = [52, 60, 72];
    p[usize::from(ink::TEXT)] = [214, 220, 228];
    p[usize::from(ink::WAVE)] = [86, 190, 232];
    p[usize::from(ink::ENVELOPE)] = [255, 168, 60];
    p[usize::from(ink::ZERO)] = [96, 106, 120];
    // Black, violet, red, orange, pale yellow.
    const STOPS: [[f32; 3]; 5] = [
        [0.0, 0.0, 4.0],
        [80.0, 18.0, 123.0],
        [182.0, 54.0, 121.0],
        [251.0, 136.0, 97.0],
        [252.0, 253.0, 191.0],
    ];
    for i in 0..HEAT_STEPS {
        let x = f32::from(i) / f32::from(HEAT_STEPS - 1) * (STOPS.len() - 1) as f32;
        let k = (x.floor() as usize).min(STOPS.len() - 2);
        let t = x - k as f32;
        let mut rgb = [0u8; 3];
        for (c, value) in rgb.iter_mut().enumerate() {
            *value = (STOPS[k][c] + (STOPS[k + 1][c] - STOPS[k][c]) * t).round() as u8;
        }
        p[usize::from(ink::HEAT + i)] = rgb;
    }
    p
}

/// The palette index of a level in dBFS.
pub fn heat(db: f32) -> u8 {
    let x = ((db - HEAT_FLOOR_DB) / -HEAT_FLOOR_DB).clamp(0.0, 1.0);
    ink::HEAT + (x * f32::from(HEAT_STEPS - 1)).round() as u8
}

/// The 5 x 7 glyph of a character (rows top to bottom, the high bit of
/// the five on the left). Upper case is drawn as lower; an unknown
/// character is a blank.
fn glyph(c: char) -> [u8; 7] {
    match c.to_ascii_lowercase() {
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        'a' => [0x00, 0x00, 0x0E, 0x01, 0x0F, 0x11, 0x0F],
        'b' => [0x10, 0x10, 0x16, 0x19, 0x11, 0x11, 0x1E],
        'c' => [0x00, 0x00, 0x0E, 0x10, 0x10, 0x11, 0x0E],
        'd' => [0x01, 0x01, 0x0D, 0x13, 0x11, 0x11, 0x0F],
        'e' => [0x00, 0x00, 0x0E, 0x11, 0x1F, 0x10, 0x0E],
        'f' => [0x06, 0x09, 0x08, 0x1C, 0x08, 0x08, 0x08],
        'g' => [0x00, 0x0F, 0x11, 0x11, 0x0F, 0x01, 0x0E],
        'h' => [0x10, 0x10, 0x16, 0x19, 0x11, 0x11, 0x11],
        'i' => [0x04, 0x00, 0x0C, 0x04, 0x04, 0x04, 0x0E],
        'j' => [0x02, 0x00, 0x06, 0x02, 0x02, 0x12, 0x0C],
        'k' => [0x10, 0x10, 0x12, 0x14, 0x18, 0x14, 0x12],
        'l' => [0x0C, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'm' => [0x00, 0x00, 0x1A, 0x15, 0x15, 0x11, 0x11],
        'n' => [0x00, 0x00, 0x16, 0x19, 0x11, 0x11, 0x11],
        'o' => [0x00, 0x00, 0x0E, 0x11, 0x11, 0x11, 0x0E],
        'p' => [0x00, 0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10],
        'q' => [0x00, 0x0D, 0x13, 0x11, 0x0F, 0x01, 0x01],
        'r' => [0x00, 0x00, 0x16, 0x19, 0x10, 0x10, 0x10],
        's' => [0x00, 0x00, 0x0E, 0x10, 0x0E, 0x01, 0x1E],
        't' => [0x08, 0x08, 0x1C, 0x08, 0x08, 0x09, 0x06],
        'u' => [0x00, 0x00, 0x11, 0x11, 0x11, 0x13, 0x0D],
        'v' => [0x00, 0x00, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'w' => [0x00, 0x00, 0x11, 0x11, 0x15, 0x15, 0x0A],
        'x' => [0x00, 0x00, 0x11, 0x0A, 0x04, 0x0A, 0x11],
        'y' => [0x00, 0x11, 0x11, 0x0F, 0x01, 0x01, 0x0E],
        'z' => [0x00, 0x00, 0x1F, 0x02, 0x04, 0x08, 0x1F],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        ',' => [0x00, 0x00, 0x00, 0x00, 0x0C, 0x04, 0x08],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1F],
        '/' => [0x01, 0x01, 0x02, 0x04, 0x08, 0x10, 0x10],
        '%' => [0x18, 0x19, 0x02, 0x04, 0x08, 0x13, 0x03],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        _ => [0; 7],
    }
}

/// The width of `text` drawn at `scale`, in pixels.
pub fn text_width(text: &str, scale: usize) -> usize {
    (text.chars().count() * 6).saturating_sub(1) * scale
}

/// An image of palette indices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl Canvas {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![ink::BACKGROUND; width * height],
        }
    }

    pub fn set(&mut self, x: usize, y: usize, color: u8) {
        if x < self.width && y < self.height {
            self.pixels[y * self.width + x] = color;
        }
    }

    pub fn get(&self, x: usize, y: usize) -> u8 {
        self.pixels[y * self.width + x]
    }

    pub fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, color: u8) {
        for yy in y..(y + h).min(self.height) {
            for xx in x..(x + w).min(self.width) {
                self.pixels[yy * self.width + xx] = color;
            }
        }
    }

    pub fn hline(&mut self, x: usize, y: usize, w: usize, color: u8) {
        self.fill(x, y, w, 1, color);
    }

    pub fn vline(&mut self, x: usize, y: usize, h: usize, color: u8) {
        self.fill(x, y, 1, h, color);
    }

    /// Draw `text` with its top left at (x, y), each font pixel `scale`
    /// pixels wide.
    pub fn text(&mut self, x: usize, y: usize, text: &str, scale: usize, color: u8) {
        for (i, c) in text.chars().enumerate() {
            for (row, bits) in glyph(c).into_iter().enumerate() {
                for col in 0..5 {
                    if bits & (0x10 >> col) != 0 {
                        self.fill(
                            x + (i * 6 + col) * scale,
                            y + row * scale,
                            scale,
                            scale,
                            color,
                        );
                    }
                }
            }
        }
    }

    /// `text` ending at `x_right`.
    pub fn text_right(&mut self, x_right: usize, y: usize, text: &str, scale: usize, color: u8) {
        self.text(
            x_right.saturating_sub(text_width(text, scale)),
            y,
            text,
            scale,
            color,
        );
    }

    pub fn to_png(&self) -> Vec<u8> {
        png::encode_indexed(
            self.width as u32,
            self.height as u32,
            &palette(),
            &self.pixels,
        )
    }
}

/// One sound on a sheet.
pub struct Trace<'a> {
    pub title: &'a str,
    /// Mono samples.
    pub samples: &'a [f32],
    pub sample_rate: u32,
}

/// How a sheet was laid out, for the report.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SheetInfo {
    pub width: usize,
    pub height: usize,
    /// The time one pixel column stands for, in milliseconds.
    pub ms_per_px: f32,
    /// The amplitude at the top of the waveform panel.
    pub amplitude_scale: f32,
}

const SCALE: usize = 2;
const LEFT: usize = 64;
const RIGHT: usize = 14;
const TOP: usize = 26;
const WAVE_H: usize = 170;
const GAP: usize = 30;
const SPEC_H: usize = 264;
const BOTTOM: usize = 42;
/// The spectrogram's frequency range, in Hz.
const F_LOW: f32 = 50.0;
const F_HIGH: f32 = 20_000.0;

/// The width of a single sound's plot area, in pixels.
pub const SINGLE_PLOT_WIDTH: usize = 820;
/// The width of each sound's plot area on a comparison sheet.
pub const COMPARE_PLOT_WIDTH: usize = 420;

/// A "nice" step (1, 2 or 5 times a power of ten) giving at most
/// `max_ticks` ticks over `span`.
pub fn nice_step(span: f32, max_ticks: usize) -> f32 {
    if span.is_nan() || span <= 0.0 {
        return 1.0;
    }
    let raw = span / max_ticks.max(1) as f32;
    let power = 10f32.powf(raw.log10().floor());
    for m in [1.0, 2.0, 5.0, 10.0] {
        if power * m >= raw * 0.999 {
            return power * m;
        }
    }
    power * 10.0
}

fn tick_label(value: f32, step: f32) -> String {
    if step >= 1.0 {
        format!("{value:.0}")
    } else if step >= 0.1 {
        format!("{value:.1}")
    } else {
        format!("{value:.2}")
    }
}

/// The peak of |samples| around each frame (within `half` frames).
fn envelope(samples: &[f32], half: usize) -> Vec<f32> {
    // Block maxima, then the maximum over the blocks a window touches.
    let block = half.max(1);
    let blocks: Vec<f32> = samples
        .chunks(block)
        .map(|c| c.iter().fold(0.0f32, |m, s| m.max(s.abs())))
        .collect();
    (0..samples.len())
        .map(|i| {
            let b = i / block;
            let lo = b.saturating_sub(1);
            let hi = (b + 1).min(blocks.len() - 1);
            blocks[lo..=hi].iter().fold(0.0f32, |m, v| m.max(*v))
        })
        .collect()
}

/// Draw `traces` side by side: each a waveform (light blue, with its
/// envelope in orange) above a spectrogram (log frequency, colour by
/// level from -90 to 0 dBFS). All share the time scale (the longest
/// sound fills the width) and the amplitude scale.
pub fn sheet(traces: &[Trace<'_>], plot_width: usize) -> (Canvas, SheetInfo) {
    let count = traces.len().max(1);
    let cell = LEFT + plot_width + RIGHT;
    let legend = 62;
    let width = cell * count + legend;
    let height = TOP + WAVE_H + GAP + SPEC_H + BOTTOM;
    let mut canvas = Canvas::new(width, height);
    let seconds = traces
        .iter()
        .map(|t| t.samples.len() as f32 / t.sample_rate.max(1) as f32)
        .fold(0.0f32, f32::max)
        .max(0.001);
    let peak = traces
        .iter()
        .flat_map(|t| t.samples.iter())
        .fold(0.0f32, |m, s| m.max(s.abs()));
    let amplitude_scale = [0.05, 0.1, 0.2, 0.5, 1.0]
        .into_iter()
        .find(|s| *s >= peak)
        .unwrap_or(1.0);
    let ms_per_px = seconds * 1000.0 / plot_width as f32;
    for (i, trace) in traces.iter().enumerate() {
        draw_trace(
            &mut canvas,
            i * cell + LEFT,
            plot_width,
            trace,
            seconds,
            amplitude_scale,
        );
    }
    // The colour scale, right of the last spectrogram.
    let x = cell * count + 4;
    let top = TOP + WAVE_H + GAP;
    for y in 0..SPEC_H {
        let db = HEAT_FLOOR_DB * y as f32 / (SPEC_H - 1) as f32;
        canvas.hline(x, top + y, 10, heat(db));
    }
    for db in [0.0, -30.0, -60.0, -90.0f32] {
        let y = top + ((db / HEAT_FLOOR_DB) * (SPEC_H - 1) as f32) as usize;
        let label = format!("{db:.0}");
        canvas.text(
            x + 14,
            y.saturating_sub(3).min(top + SPEC_H - 7),
            &label,
            1,
            ink::TEXT,
        );
    }
    canvas.text(x, top + SPEC_H + 6, "dbfs", 1, ink::TEXT);
    (
        canvas,
        SheetInfo {
            width,
            height,
            ms_per_px,
            amplitude_scale,
        },
    )
}

fn draw_trace(
    canvas: &mut Canvas,
    x0: usize,
    w: usize,
    trace: &Trace<'_>,
    seconds: f32,
    amplitude_scale: f32,
) {
    let rate = trace.sample_rate.max(1) as f32;
    let samples = trace.samples;
    // The frames one column stands for.
    let frames_per_px = seconds * rate / w as f32;
    canvas.text(x0, 6, trace.title, SCALE, ink::TEXT);

    // ── Waveform ───────────────────────────────────────────────────────
    let top = TOP;
    let mid = top + WAVE_H / 2;
    let half = (WAVE_H / 2 - 2) as f32;
    canvas.fill(x0, top, w, WAVE_H, ink::PANEL);
    for frac in [-0.5f32, 0.5] {
        let y = (mid as f32 - frac * half) as usize;
        canvas.hline(x0, y, w, ink::GRID);
    }
    let y_of =
        |v: f32| (mid as f32 - (v / amplitude_scale).clamp(-1.0, 1.0) * half).round() as usize;
    let env = if samples.is_empty() {
        Vec::new()
    } else {
        // 2.5 ms either side, but never wider than a few columns.
        let half_window = ((0.0025 * rate) as usize).min((frames_per_px * 4.0) as usize);
        envelope(samples, half_window.max(1))
    };
    let mut last_env: Option<(usize, usize)> = None;
    for px in 0..w {
        let a = (px as f32 * frames_per_px) as usize;
        let b = (((px + 1) as f32 * frames_per_px) as usize).max(a + 1);
        if a >= samples.len() {
            break;
        }
        let b = b.min(samples.len());
        let (lo, hi) = samples[a..b]
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), s| (lo.min(*s), hi.max(*s)));
        // Join to the next column so a steep wave is a line, not dots.
        let next = samples.get(b).copied().unwrap_or(0.0);
        let (lo, hi) = (lo.min(next), hi.max(next));
        let (y_hi, y_lo) = (y_of(hi), y_of(lo));
        canvas.vline(x0 + px, y_hi, y_lo - y_hi + 1, ink::WAVE);
        let e = env[a..b].iter().fold(0.0f32, |m, v| m.max(*v));
        let (up, down) = (y_of(e), y_of(-e));
        for y in [up, down] {
            canvas.set(x0 + px, y, ink::ENVELOPE);
        }
        if let Some((prev_up, prev_down)) = last_env {
            let (a, b) = (prev_up.min(up), prev_up.max(up));
            canvas.vline(x0 + px, a, b - a + 1, ink::ENVELOPE);
            let (a, b) = (prev_down.min(down), prev_down.max(down));
            canvas.vline(x0 + px, a, b - a + 1, ink::ENVELOPE);
        }
        last_env = Some((up, down));
    }
    canvas.hline(x0, mid, w, ink::ZERO);
    for (frac, text) in [
        (1.0f32, format!("{amplitude_scale}")),
        (0.0, "0".to_string()),
        (-1.0, format!("-{amplitude_scale}")),
    ] {
        let y = (mid as f32 - frac * half) as usize;
        canvas.text_right(
            x0 - 6,
            y.saturating_sub(7).clamp(top, top + WAVE_H - 14),
            &text,
            SCALE,
            ink::TEXT,
        );
    }

    // ── Spectrogram ────────────────────────────────────────────────────
    let top = TOP + WAVE_H + GAP;
    canvas.fill(x0, top, w, SPEC_H, heat(HEAT_FLOOR_DB));
    let total = samples.len();
    let window_len = match total as f32 / rate {
        // A short window for a short sound: time detail over pitch.
        s if s < 0.1 => 256,
        s if s < 0.25 => 512,
        s if s < 1.5 => 1024,
        _ => 2048,
    };
    let fft_len = 4096;
    let window = hann(window_len);
    let nyquist = rate / 2.0;
    let f_high = F_HIGH.min(nyquist);
    let hz_of_row = |row: f32| f_high * (F_LOW / f_high).powf(row / (SPEC_H - 1) as f32);
    for px in 0..w {
        let centre = ((px as f32 + 0.5) * frames_per_px) as isize;
        if centre as usize >= total + window_len / 2 || total == 0 {
            break;
        }
        // The frame around the column, silence outside the sound.
        let start = centre - (window_len / 2) as isize;
        let frame: Vec<f32> = (0..window_len as isize)
            .map(|i| {
                let at = start + i;
                if at >= 0 && (at as usize) < total {
                    samples[at as usize]
                } else {
                    0.0
                }
            })
            .collect();
        let spectrum = power_spectrum(&frame, fft_len, Some(&window));
        for row in 0..SPEC_H {
            // The strongest bin within the row's band.
            let f_top = hz_of_row(row as f32 - 0.5);
            let f_bottom = hz_of_row(row as f32 + 0.5);
            let to_bin = |hz: f32| hz * fft_len as f32 / rate;
            let lo = (to_bin(f_bottom).floor() as usize).min(spectrum.len() - 1);
            let hi = (to_bin(f_top).ceil() as usize).clamp(lo, spectrum.len() - 1);
            let power = spectrum[lo..=hi].iter().fold(0.0f32, |m, p| m.max(*p));
            canvas.set(x0 + px, top + row, heat(power_db(power)));
        }
    }
    for (hz, label) in [(100.0f32, "100"), (1000.0, "1k"), (10_000.0, "10k")] {
        if hz >= f_high {
            continue;
        }
        let row = (SPEC_H - 1) as f32 * (hz / f_high).ln() / (F_LOW / f_high).ln();
        let y = top + row.round() as usize;
        // A dotted line, so the picture stays readable under it.
        for x in (x0..x0 + w).step_by(4) {
            canvas.set(x, y, ink::GRID);
        }
        canvas.text_right(x0 - 6, y.saturating_sub(7), label, SCALE, ink::TEXT);
    }
    canvas.text_right(x0 - 6, top + SPEC_H - 14, "hz", SCALE, ink::TEXT);

    // ── Time axis (shared by both panels) ──────────────────────────────
    let total_ms = seconds * 1000.0;
    let step = nice_step(total_ms, (w / 90).max(2));
    let y = top + SPEC_H;
    let mut t = 0.0f32;
    while t <= total_ms * 1.0001 {
        let x = x0 + ((t / total_ms) * (w - 1) as f32).round() as usize;
        canvas.vline(x, y, 5, ink::TEXT);
        canvas.vline(x, TOP + WAVE_H, 4, ink::TEXT);
        let label = tick_label(t, step);
        let lx = x
            .saturating_sub(text_width(&label, SCALE) / 2)
            .clamp(x0, (x0 + w).saturating_sub(text_width(&label, SCALE)));
        canvas.text(lx, y + 8, &label, SCALE, ink::TEXT);
        t += step;
    }
    canvas.text(x0, y + 26, "ms", SCALE, ink::TEXT);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn tone(hz: f32, seconds: f32, amplitude: f32) -> Vec<f32> {
        (0..(seconds * 44_100.0) as usize)
            .map(|i| amplitude * (TAU * hz * i as f32 / 44_100.0).sin())
            .collect()
    }

    #[test]
    fn steps_are_nice() {
        assert_eq!(nice_step(45.0, 9), 5.0);
        assert_eq!(nice_step(220.0, 9), 50.0);
        assert_eq!(nice_step(1000.0, 4), 500.0);
        assert!((nice_step(3.0, 9) - 0.5).abs() < 1e-6);
        assert_eq!(nice_step(0.0, 9), 1.0);
        assert_eq!(tick_label(50.0, 10.0), "50");
        assert_eq!(tick_label(1.5, 0.5), "1.5");
    }

    #[test]
    fn text_is_drawn_and_measured() {
        let mut c = Canvas::new(40, 10);
        c.text(1, 1, "1k", 1, ink::TEXT);
        assert_eq!(text_width("1k", 1), 11);
        assert_eq!(text_width("", 2), 0);
        let lit = c.pixels.iter().filter(|p| **p == ink::TEXT).count();
        assert!(lit > 15 && lit < 40, "{lit}");
        // Every character the report uses has a glyph.
        for ch in "0123456789abcdefghijklmnopqrstuvwxyz.,:-+_/%()".chars() {
            assert_ne!(glyph(ch), [0; 7], "{ch}");
        }
        assert_eq!(glyph('A'), glyph('a'));
        assert_eq!(glyph(' '), [0; 7]);
        // Off the edge: clipped, not a panic.
        c.text(36, 6, "wide", 3, ink::TEXT);
        c.text_right(3, 0, "long text", 1, ink::TEXT);
    }

    #[test]
    fn the_heat_scale_spans_the_palette() {
        let p = palette();
        assert_eq!(p.len(), 80);
        assert_eq!(heat(-200.0), ink::HEAT);
        assert_eq!(heat(HEAT_FLOOR_DB), ink::HEAT);
        assert_eq!(heat(0.0), ink::HEAT + HEAT_STEPS - 1);
        assert_eq!(heat(6.0), ink::HEAT + HEAT_STEPS - 1);
        assert!(heat(-45.0) > ink::HEAT + 28 && heat(-45.0) < ink::HEAT + 36);
        // Brighter means louder: the colours get lighter along the scale.
        let light = |c: [u8; 3]| u32::from(c[0]) + u32::from(c[1]) + u32::from(c[2]);
        let first = light(p[usize::from(ink::HEAT)]);
        let last = light(p[usize::from(ink::HEAT + HEAT_STEPS - 1)]);
        assert!(first < 10 && last > 600);
    }

    #[test]
    fn a_tone_shows_as_a_band_at_its_frequency() {
        let samples = tone(1000.0, 0.2, 0.8);
        let trace = Trace {
            title: "tone 1k",
            samples: &samples,
            sample_rate: 44_100,
        };
        let (canvas, info) = sheet(&[trace], SINGLE_PLOT_WIDTH);
        assert_eq!((canvas.width, canvas.height), (info.width, info.height));
        assert_eq!(info.amplitude_scale, 1.0);
        assert!((info.ms_per_px - 200.0 / 820.0).abs() < 1e-4);
        // The middle column of the spectrogram: the brightest row is the
        // one for 1 kHz.
        let x = LEFT + SINGLE_PLOT_WIDTH / 2 + 1;
        let top = TOP + WAVE_H + GAP;
        let brightest = (0..SPEC_H)
            .max_by_key(|row| canvas.get(x, top + row))
            .unwrap();
        let f_high = 20_000.0f32;
        let want = (SPEC_H - 1) as f32 * (1000.0 / f_high).ln() / (F_LOW / f_high).ln();
        assert!(
            (brightest as f32 - want).abs() <= 3.0,
            "{brightest} vs {want}"
        );
        assert!(canvas.get(x, top + brightest) >= heat(-6.0));
        // Far from the tone it is dark.
        assert!(canvas.get(x, top + 5) <= heat(-70.0));
        // The waveform panel holds wave and envelope pixels.
        let count = |ink| canvas.pixels.iter().filter(|p| **p == ink).count();
        assert!(count(ink::WAVE) > 5000);
        assert!(count(ink::ENVELOPE) > 800);
        // It encodes to a PNG of the stated size.
        let info_png = png::inspect(&canvas.to_png()).unwrap();
        assert_eq!(
            (info_png.width as usize, info_png.height as usize),
            (info.width, info.height)
        );
    }

    #[test]
    fn a_comparison_shares_its_scales() {
        let short = tone(500.0, 0.05, 0.1);
        let long = tone(2000.0, 0.1, 0.18);
        let traces = [
            Trace {
                title: "a",
                samples: &short,
                sample_rate: 44_100,
            },
            Trace {
                title: "b",
                samples: &long,
                sample_rate: 44_100,
            },
        ];
        let (canvas, info) = sheet(&traces, COMPARE_PLOT_WIDTH);
        // The longer sound fills its plot; the scale fits the louder.
        assert!((info.ms_per_px - 100.0 / 420.0).abs() < 1e-4);
        assert_eq!(info.amplitude_scale, 0.2);
        assert_eq!(canvas.width, 2 * (LEFT + COMPARE_PLOT_WIDTH + RIGHT) + 62);
        // The short one draws nothing in the second half of its plot.
        let x = LEFT + COMPARE_PLOT_WIDTH * 3 / 4;
        let wave_rows = TOP..TOP + WAVE_H;
        assert!(wave_rows.clone().all(|y| canvas.get(x, y) != ink::WAVE));
        let x2 = (LEFT + COMPARE_PLOT_WIDTH + RIGHT) + LEFT + COMPARE_PLOT_WIDTH * 3 / 4;
        assert!(
            wave_rows
                .into_iter()
                .any(|y| canvas.get(x2, y) == ink::WAVE)
        );
        // Nothing to draw: still an image.
        let (empty, _) = sheet(
            &[Trace {
                title: "empty",
                samples: &[],
                sample_rate: 44_100,
            }],
            100,
        );
        assert!(png::inspect(&empty.to_png()).is_ok());
    }
}
