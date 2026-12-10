//! Summary statistics of a scene's repetitions, and the noise-aware
//! comparison of two summaries.

use serde_json::{Value, json};

/// Median, spread and range of the repetitions of one scene.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub n: usize,
    pub median: f64,
    pub min: f64,
    pub max: f64,
    /// Median absolute deviation, unscaled.
    pub mad: f64,
}

pub fn median(sorted: &[f64]) -> f64 {
    let n = sorted.len();
    match n {
        0 => f64::NAN,
        _ if n % 2 == 1 => sorted[n / 2],
        _ => (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0,
    }
}

pub fn median_of(values: &[f64]) -> f64 {
    let mut s = values.to_vec();
    s.sort_by(f64::total_cmp);
    median(&s)
}

pub fn summarize(samples: &[f64]) -> Summary {
    let mut s: Vec<f64> = samples.iter().copied().filter(|v| v.is_finite()).collect();
    s.sort_by(f64::total_cmp);
    let med = median(&s);
    let mut dev: Vec<f64> = s.iter().map(|v| (v - med).abs()).collect();
    dev.sort_by(f64::total_cmp);
    Summary {
        n: s.len(),
        median: med,
        min: s.first().copied().unwrap_or(f64::NAN),
        max: s.last().copied().unwrap_or(f64::NAN),
        mad: median(&dev),
    }
}

impl Summary {
    /// Half the range relative to the median: the noise this scene showed.
    pub fn half_range(&self) -> f64 {
        if self.median == 0.0 || self.n < 2 {
            return 0.0;
        }
        (self.max - self.min) / (2.0 * self.median)
    }
    /// The spread as a robust relative standard deviation (MAD scaled).
    pub fn rel_sigma(&self) -> f64 {
        if self.median == 0.0 {
            return 0.0;
        }
        1.4826 * self.mad / self.median
    }
    pub fn to_json(&self) -> Value {
        json!({"n": self.n, "median": self.median, "min": self.min, "max": self.max, "mad": self.mad})
    }
}

/// What a comparison found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Faster,
    Slower,
    /// Within the noise.
    Same,
}

#[derive(Debug, Clone, Copy)]
pub struct Change {
    /// Head against base, as a signed fraction of the base median where a
    /// positive number is *better* (higher throughput, lower time).
    pub gain: f64,
    /// The noise band used: changes within it are `Same`.
    pub band: f64,
    pub verdict: Verdict,
}

/// Compare `head` with `base`. The change counts only when it is beyond
/// the measured noise band, `max(floor, hypot(range_base, range_head))`
/// with each range half the min-to-max spread over the median, *and* the
/// two ranges do not overlap (with at least three repetitions each).
pub fn compare(base: &Summary, head: &Summary, higher_better: bool, floor: f64) -> Change {
    let raw = (head.median - base.median) / base.median;
    let gain = if higher_better { raw } else { -raw };
    let band = floor.max(base.half_range().hypot(head.half_range()));
    let disjoint = if base.n >= 3 && head.n >= 3 {
        head.max < base.min || head.min > base.max
    } else {
        true
    };
    let verdict = if gain.abs() > band && disjoint {
        if gain > 0.0 {
            Verdict::Faster
        } else {
            Verdict::Slower
        }
    } else {
        Verdict::Same
    };
    Change {
        gain,
        band,
        verdict,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary() {
        let s = summarize(&[5.0, 1.0, 3.0, 100.0, 2.0]);
        assert_eq!(s.median, 3.0);
        assert_eq!((s.min, s.max, s.mad), (1.0, 100.0, 2.0));
    }

    #[test]
    fn noise_is_not_a_change() {
        let base = summarize(&[100.0, 98.0, 103.0, 99.0, 101.0]);
        let head = summarize(&[99.0, 102.0, 97.0, 100.0, 101.0]);
        assert_eq!(compare(&base, &head, true, 0.03).verdict, Verdict::Same);
    }

    #[test]
    fn a_real_change_is_flagged_both_ways() {
        let base = summarize(&[100.0, 101.0, 99.0, 100.0, 100.5]);
        let slow = summarize(&[80.0, 81.0, 79.5, 80.0, 80.5]);
        assert_eq!(compare(&base, &slow, true, 0.03).verdict, Verdict::Slower);
        // For a time, lower is better.
        assert_eq!(compare(&base, &slow, false, 0.03).verdict, Verdict::Faster);
    }

    #[test]
    fn overlapping_ranges_are_not_a_change() {
        let base = summarize(&[100.0, 100.1, 100.2, 99.9, 118.0]);
        let head = summarize(&[110.0, 110.1, 110.2, 109.9, 90.0]);
        // The medians differ by 10% but the ranges cross: noise.
        assert_eq!(compare(&base, &head, true, 0.03).verdict, Verdict::Same);
    }
}
