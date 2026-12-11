//! The volume buses: the player's settings ([`AudioSettings`]), the gain
//! each bus comes to ([`AudioSettings::bus_gain`]), and the live values
//! the playing voices read ([`LiveMix`]).
//!
//! A voice multiplies every sample by its bus's gain in [`LiveMix`] and by
//! the focus gain, each smoothed over a few milliseconds
//! ([`GainSmoother`]). So a slider, a mute, or the window losing focus
//! changes sounds that are already playing, and never with a click.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use super::sounds::Bus;

/// The sound settings, kept with the other settings
/// ([`crate::settings::Settings::audio`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioSettings {
    /// The slider of each bus, 0..=1, by [`Bus::index`].
    pub volume: [f32; Bus::COUNT],
    /// The mute of each bus. A muted bus keeps its slider.
    pub muted: [bool; Bus::COUNT],
    /// "Reduce sound": only the essential classes play
    /// ([`super::sounds::SoundClass::essential`]).
    pub reduce: bool,
    /// "Clock ticks": the clicks and chatter of the running circuit
    /// ([`super::clock`]). On by default; "Reduce sound" silences them
    /// whatever this says.
    pub clock_ticks: bool,
    /// The speed below which a speaker in a circuit goes quiet, as a
    /// fraction of real time (0.5: half speed). See
    /// [`super::speaker`].
    pub speaker_floor: f32,
}

/// The default of [`AudioSettings::speaker_floor`].
pub const DEFAULT_SPEAKER_FLOOR: f32 = 0.5;

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            // Master, Interface, Circuit, Ambient, Music, Speakers.
            volume: [0.8, 1.0, 0.8, 0.6, 0.6, 0.6],
            muted: [false; Bus::COUNT],
            reduce: false,
            clock_ticks: true,
            speaker_floor: DEFAULT_SPEAKER_FLOOR,
        }
    }
}

/// The gain of a slider position: its square, so the lower half of the
/// slider is not nearly as loud as the upper half (0.5 is -12 dB).
pub fn slider_gain(volume: f32) -> f32 {
    let v = if volume.is_finite() { volume } else { 0.0 };
    let v = v.clamp(0.0, 1.0);
    v * v
}

impl AudioSettings {
    pub fn volume(&self, bus: Bus) -> f32 {
        self.volume[bus.index()]
    }

    pub fn is_muted(&self, bus: Bus) -> bool {
        self.muted[bus.index()]
    }

    /// The linear gain of a sound on `bus`: the bus's slider times the
    /// master's (the master's alone for [`Bus::Master`]), and 0 when the
    /// bus or the master is muted.
    pub fn bus_gain(&self, bus: Bus) -> f32 {
        if self.is_muted(Bus::Master) || self.is_muted(bus) {
            return 0.0;
        }
        let master = slider_gain(self.volume(Bus::Master));
        match bus {
            Bus::Master => master,
            _ => master * slider_gain(self.volume(bus)),
        }
    }

    /// The settings with every volume in 0..=1 (a hand-edited file).
    pub fn sanitized(mut self) -> Self {
        for v in &mut self.volume {
            *v = if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
        self.speaker_floor = if self.speaker_floor.is_finite() {
            self.speaker_floor.clamp(0.05, 0.95)
        } else {
            DEFAULT_SPEAKER_FLOOR
        };
        self
    }
}

/// The gains the playing voices read, written by the main thread (and,
/// on the web, by the page's visibility handler). Shared by `Arc`.
#[derive(Debug)]
pub struct LiveMix {
    bus: [AtomicU32; Bus::COUNT],
    /// The window has the focus and the page is visible.
    focused: AtomicBool,
}

impl Default for LiveMix {
    fn default() -> Self {
        Self {
            bus: std::array::from_fn(|_| AtomicU32::new(1.0f32.to_bits())),
            focused: AtomicBool::new(true),
        }
    }
}

impl LiveMix {
    pub fn shared() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Publish the gains of `settings`.
    pub fn apply(&self, settings: &AudioSettings) {
        for bus in Bus::ALL {
            self.bus[bus.index()].store(settings.bus_gain(bus).to_bits(), Ordering::Relaxed);
        }
    }

    pub fn bus_gain(&self, bus: Bus) -> f32 {
        f32::from_bits(self.bus[bus.index()].load(Ordering::Relaxed))
    }

    pub fn set_focused(&self, focused: bool) {
        self.focused.store(focused, Ordering::Relaxed);
    }

    pub fn is_focused(&self) -> bool {
        self.focused.load(Ordering::Relaxed)
    }

    /// The gain a voice on `bus` moves towards: the bus's, or 0 without
    /// the focus.
    pub fn target(&self, bus: Bus) -> f32 {
        if self.is_focused() {
            self.bus_gain(bus)
        } else {
            0.0
        }
    }
}

/// The time constant of gain changes, in seconds: a mute or a loss of
/// focus is 95% done in three of these (24 ms) and inaudible in about 50.
pub const GAIN_SMOOTHING: f32 = 0.008;

/// A gain that follows its target without jumping (one-pole).
#[derive(Debug, Clone)]
pub struct GainSmoother {
    value: f32,
    step: f32,
}

impl GainSmoother {
    /// Starts at `value` (a new voice starts at its bus's gain: the
    /// sound's own attack is its fade-in).
    pub fn new(value: f32, sample_rate: u32) -> Self {
        Self {
            value,
            step: 1.0 - (-1.0 / (GAIN_SMOOTHING * sample_rate as f32)).exp(),
        }
    }

    /// Move one sample towards `target`; the gain for this sample.
    pub fn next(&mut self, target: f32) -> f32 {
        self.value += (target - self.value) * self.step;
        self.value
    }

    pub fn value(&self) -> f32 {
        self.value
    }
}

/// The left and right gains of a pan (-1 left, 0 centre, 1 right): equal
/// power, so a sound is as loud at the sides as in the middle, and unity
/// on both sides at the centre.
pub fn pan_gains(pan: f32) -> (f32, f32) {
    let pan = if pan.is_finite() { pan } else { 0.0 };
    let angle = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
    let scale = std::f32::consts::SQRT_2;
    (angle.cos() * scale, angle.sin() * scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bus_gain_is_the_bus_times_the_master() {
        let mut s = AudioSettings {
            volume: [0.5, 1.0, 0.5, 0.0, 1.0, 1.0],
            ..AudioSettings::default()
        };
        assert_eq!(s.bus_gain(Bus::Master), 0.25);
        assert_eq!(s.bus_gain(Bus::Interface), 0.25);
        assert_eq!(s.bus_gain(Bus::Circuit), 0.0625);
        assert_eq!(s.bus_gain(Bus::Ambient), 0.0);
        // A muted bus is silent and keeps its slider; the others play.
        s.muted[Bus::Circuit.index()] = true;
        assert_eq!(s.bus_gain(Bus::Circuit), 0.0);
        assert_eq!(s.volume(Bus::Circuit), 0.5);
        assert_eq!(s.bus_gain(Bus::Interface), 0.25);
        // A muted master silences everything.
        s.muted = [true, false, false, false, false, false];
        for bus in Bus::ALL {
            assert_eq!(s.bus_gain(bus), 0.0, "{bus:?}");
        }
        // Full sliders are unity.
        let full = AudioSettings {
            volume: [1.0; Bus::COUNT],
            ..AudioSettings::default()
        };
        for bus in Bus::ALL {
            assert_eq!(full.bus_gain(bus), 1.0);
        }
    }

    #[test]
    fn slider_gain_is_bounded_and_monotonic() {
        assert_eq!(slider_gain(0.0), 0.0);
        assert_eq!(slider_gain(1.0), 1.0);
        assert_eq!(slider_gain(0.5), 0.25);
        assert_eq!(slider_gain(7.0), 1.0);
        assert_eq!(slider_gain(-1.0), 0.0);
        assert_eq!(slider_gain(f32::NAN), 0.0);
        let mut last = 0.0;
        for i in 0..=100 {
            let g = slider_gain(i as f32 / 100.0);
            assert!(g >= last);
            last = g;
        }
        let odd = AudioSettings {
            volume: [2.0, -1.0, f32::NAN, 0.4, 0.4, 0.4],
            ..AudioSettings::default()
        }
        .sanitized();
        assert_eq!(odd.volume, [1.0, 0.0, 0.0, 0.4, 0.4, 0.4]);
    }

    #[test]
    fn the_live_mix_publishes_the_settings_and_the_focus() {
        let live = LiveMix::default();
        assert_eq!(live.target(Bus::Circuit), 1.0);
        let settings = AudioSettings {
            volume: [0.5, 1.0, 0.5, 1.0, 1.0, 1.0],
            ..AudioSettings::default()
        };
        live.apply(&settings);
        for bus in Bus::ALL {
            assert_eq!(live.bus_gain(bus), settings.bus_gain(bus));
            assert_eq!(live.target(bus), settings.bus_gain(bus));
        }
        live.set_focused(false);
        for bus in Bus::ALL {
            assert_eq!(live.target(bus), 0.0);
            assert_eq!(live.bus_gain(bus), settings.bus_gain(bus), "kept");
        }
        live.set_focused(true);
        assert_eq!(live.target(Bus::Interface), 0.25);
    }

    #[test]
    fn the_smoother_fades_fast_and_without_a_jump() {
        let sr = 44_100;
        let mut g = GainSmoother::new(1.0, sr);
        let mut last = 1.0;
        let mut at_25ms = 0.0;
        let mut at_60ms = 0.0;
        for i in 0..sr / 10 {
            let v = g.next(0.0);
            // No step larger than 0.3% of full scale: no click.
            assert!(last - v < 0.003 && v <= last);
            last = v;
            if i == sr / 40 {
                at_25ms = v;
            }
            if i == sr * 6 / 100 {
                at_60ms = v;
            }
        }
        assert!(at_25ms < 0.05, "{at_25ms}");
        assert!(at_60ms < 0.001, "{at_60ms}");
        // And back up.
        for _ in 0..sr / 10 {
            g.next(0.7);
        }
        assert!((g.value() - 0.7).abs() < 0.001);
    }

    #[test]
    fn pan_is_equal_power_and_unity_at_the_centre() {
        let (l, r) = pan_gains(0.0);
        assert!((l - 1.0).abs() < 1e-6 && (r - 1.0).abs() < 1e-6);
        let (l, r) = pan_gains(-1.0);
        assert!((l - std::f32::consts::SQRT_2).abs() < 1e-6 && r.abs() < 1e-6);
        let (l, r) = pan_gains(1.0);
        assert!(l.abs() < 1e-6 && (r - std::f32::consts::SQRT_2).abs() < 1e-6);
        for i in -10..=10 {
            let (l, r) = pan_gains(i as f32 / 10.0);
            assert!((l * l + r * r - 2.0).abs() < 1e-5);
        }
        assert_eq!(pan_gains(5.0), pan_gains(1.0));
        assert_eq!(pan_gains(f32::NAN), pan_gains(0.0));
    }
}
