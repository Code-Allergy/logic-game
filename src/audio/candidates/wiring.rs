//! Candidates for the wiring and simulation-control sounds of the circuit
//! editor: starting, snapping, cancelling, refusing and deleting a wire,
//! run / pause / step / reset, and toggling an input part.
//!
//! Each sound has a clean electronic variant (sines, soft chirps, small
//! two-note figures) and at least one tactile one (filtered noise bursts,
//! relay-like clicks, low thumps). They are all short and quiet: they fire
//! often. Pairs (`sim_run` / `sim_pause`, `input_on` / `input_off`) share
//! their materials and differ in direction or pitch.

use super::Candidate;
use crate::audio::sounds::SoundClass;
use crate::audio::synth::{Envelope, Filter, Layer, SoundSpec, Sweep, Wave};

/// A tone with a pluck envelope (2 ms attack) and a sweep.
fn tone(wave: Wave, from: f32, to: f32, tau: f32, len: f32, gain: f32) -> Layer {
    Layer::new(
        wave,
        Sweep::new(from, to),
        Envelope::ExpDecay { attack: 0.002, tau },
        len,
    )
    .gain(gain)
}

/// A tone with a soft attack and release (a swell).
fn swell(wave: Wave, from: f32, to: f32, attack: f32, len: f32, gain: f32) -> Layer {
    Layer::new(
        wave,
        Sweep::new(from, to),
        Envelope::Adsr {
            attack,
            decay: len - attack,
            sustain: 0.0,
            release: 0.0,
        },
        len,
    )
    .gain(gain)
}

/// A noise burst, filtered, with a fast decay.
fn burst(seed: u32, filter: Filter, tau: f32, len: f32, gain: f32) -> Layer {
    Layer::new(
        Wave::Noise { seed },
        Sweep::fixed(1.0),
        Envelope::ExpDecay {
            attack: 0.0008,
            tau,
        },
        len,
    )
    .gain(gain)
    .filter(filter)
}

fn c(name: &'static str, class: SoundClass, gain: f32, layers: Vec<Layer>) -> Candidate {
    Candidate {
        name,
        class,
        spec: SoundSpec::new(layers).gain(gain),
    }
}

pub fn candidates() -> Vec<Candidate> {
    use SoundClass::{Circuit, UiConfirm, UiTick};
    use Wave::{Sine, Triangle};
    let lp = Filter::LowPass;
    let hp = Filter::HighPass;
    vec![
        // ---- wire_start: a wire is begun from a pin -------------------
        c(
            "wire_start.chirp",
            UiTick,
            0.147,
            vec![tone(Sine, 520.0, 760.0, 0.022, 0.07, 1.0)],
        ),
        c(
            "wire_start.tick",
            UiTick,
            0.344,
            vec![
                burst(11, lp(1800.0), 0.006, 0.04, 1.0),
                tone(Sine, 260.0, 200.0, 0.012, 0.05, 0.8),
            ],
        ),
        c(
            "wire_start.pluck",
            UiTick,
            0.205,
            vec![
                tone(Triangle, 440.0, 440.0, 0.016, 0.06, 1.0),
                tone(Sine, 880.0, 880.0, 0.01, 0.05, 0.3),
            ],
        ),
        // ---- wire_snap: the wire clicks into a pin --------------------
        c(
            "wire_snap.pair",
            UiConfirm,
            0.241,
            vec![
                tone(Sine, 784.0, 784.0, 0.025, 0.12, 0.9),
                tone(Sine, 1175.0, 1175.0, 0.035, 0.14, 0.9).delay(0.045),
            ],
        ),
        c(
            "wire_snap.click",
            UiConfirm,
            0.329,
            vec![
                burst(21, hp(1500.0), 0.004, 0.04, 0.6),
                tone(Triangle, 320.0, 240.0, 0.02, 0.09, 1.0),
                tone(Sine, 1100.0, 1100.0, 0.02, 0.08, 0.4).delay(0.004),
            ],
        ),
        c(
            "wire_snap.latch",
            UiConfirm,
            0.475,
            vec![
                tone(Triangle, 1500.0, 1000.0, 0.012, 0.07, 0.8),
                burst(22, lp(5000.0), 0.003, 0.03, 0.5),
                tone(Sine, 523.0, 523.0, 0.04, 0.16, 0.5).delay(0.02),
            ],
        ),
        // ---- wire_cancel: dropped in empty space ----------------------
        c(
            "wire_cancel.fall",
            UiTick,
            0.134,
            vec![tone(Sine, 640.0, 400.0, 0.025, 0.07, 1.0)],
        ),
        c(
            "wire_cancel.puff",
            UiTick,
            0.798,
            vec![burst(31, lp(900.0), 0.014, 0.07, 1.0)],
        ),
        c(
            "wire_cancel.slack",
            UiTick,
            0.293,
            vec![
                tone(Triangle, 330.0, 220.0, 0.02, 0.07, 1.0),
                burst(32, lp(1200.0), 0.006, 0.04, 0.4),
            ],
        ),
        // ---- wire_refused: not allowed (soft, dull) ------------------
        c(
            "wire_refused.dull",
            UiConfirm,
            0.481,
            vec![
                tone(Sine, 196.0, 185.0, 0.05, 0.16, 1.0),
                tone(Sine, 392.0, 370.0, 0.03, 0.12, 0.5),
            ],
        ),
        c(
            "wire_refused.thud",
            UiConfirm,
            0.665,
            vec![
                tone(Triangle, 230.0, 150.0, 0.035, 0.14, 1.0),
                burst(41, lp(900.0), 0.012, 0.06, 0.5),
            ],
        ),
        c(
            "wire_refused.bump",
            UiConfirm,
            0.619,
            vec![
                tone(Triangle, 247.0, 247.0, 0.025, 0.1, 1.0),
                tone(Triangle, 208.0, 208.0, 0.035, 0.14, 1.0).delay(0.07),
            ],
        ),
        // ---- wire_delete ---------------------------------------------
        c(
            "wire_delete.sweep",
            Circuit,
            0.092,
            vec![tone(Sine, 900.0, 300.0, 0.05, 0.13, 1.0)],
        ),
        c(
            "wire_delete.swish",
            Circuit,
            0.277,
            vec![
                burst(51, lp(2800.0), 0.03, 0.14, 1.0),
                tone(Sine, 160.0, 110.0, 0.03, 0.1, 0.5),
            ],
        ),
        c(
            "wire_delete.snip",
            Circuit,
            0.140,
            vec![
                burst(52, hp(1800.0), 0.004, 0.04, 0.5),
                tone(Triangle, 700.0, 350.0, 0.02, 0.07, 1.0),
                tone(Sine, 160.0, 120.0, 0.025, 0.08, 0.6),
            ],
        ),
        // ---- sim_run / sim_pause: energy up / settling down ----------
        c(
            "sim_run.rise",
            UiConfirm,
            0.247,
            vec![
                swell(Sine, 261.0, 523.0, 0.2, 0.3, 1.0),
                swell(Sine, 392.0, 784.0, 0.2, 0.3, 0.3),
            ],
        ),
        c(
            "sim_pause.settle",
            UiConfirm,
            0.314,
            vec![
                tone(Sine, 523.0, 261.0, 0.1, 0.3, 1.0),
                tone(Sine, 784.0, 392.0, 0.07, 0.3, 0.3),
            ],
        ),
        c(
            "sim_run.relay",
            UiConfirm,
            0.559,
            vec![
                burst(61, hp(1200.0), 0.004, 0.04, 0.5),
                tone(Triangle, 240.0, 200.0, 0.03, 0.1, 0.9),
                swell(Triangle, 165.0, 330.0, 0.14, 0.25, 0.6).delay(0.03),
            ],
        ),
        c(
            "sim_pause.relay",
            UiConfirm,
            0.620,
            vec![
                burst(62, hp(1200.0), 0.004, 0.04, 0.5),
                tone(Triangle, 220.0, 180.0, 0.03, 0.1, 0.9),
                tone(Triangle, 330.0, 165.0, 0.09, 0.25, 0.6).delay(0.03),
            ],
        ),
        c(
            "sim_run.chime",
            UiConfirm,
            0.258,
            vec![
                tone(Sine, 392.0, 392.0, 0.04, 0.16, 0.9),
                tone(Sine, 523.0, 523.0, 0.05, 0.2, 0.9).delay(0.04),
                tone(Sine, 784.0, 784.0, 0.06, 0.22, 0.9).delay(0.08),
            ],
        ),
        c(
            "sim_pause.chime",
            UiConfirm,
            0.273,
            vec![
                tone(Sine, 784.0, 784.0, 0.04, 0.16, 0.9),
                tone(Sine, 523.0, 523.0, 0.05, 0.2, 0.9).delay(0.04),
                tone(Sine, 392.0, 392.0, 0.06, 0.22, 0.9).delay(0.08),
            ],
        ),
        // ---- sim_step: one tick, tiny and mechanical ------------------
        c(
            "sim_step.blip",
            UiTick,
            0.119,
            vec![tone(Sine, 1000.0, 1000.0, 0.008, 0.035, 1.0)],
        ),
        c(
            "sim_step.tock",
            UiTick,
            0.386,
            vec![
                burst(71, hp(1500.0), 0.003, 0.03, 0.6),
                tone(Sine, 170.0, 140.0, 0.01, 0.04, 1.0),
            ],
        ),
        c(
            "sim_step.ratchet",
            UiTick,
            0.215,
            vec![
                tone(Triangle, 700.0, 700.0, 0.005, 0.03, 0.8),
                burst(72, lp(4000.0), 0.002, 0.02, 0.5),
            ],
        ),
        // ---- sim_reset: back to the start ----------------------------
        c(
            "sim_reset.drop",
            UiConfirm,
            0.307,
            vec![tone(Sine, 660.0, 165.0, 0.09, 0.28, 1.0)],
        ),
        c(
            "sim_reset.thunk",
            UiConfirm,
            0.540,
            vec![
                tone(Triangle, 260.0, 150.0, 0.05, 0.2, 1.0),
                burst(81, lp(1500.0), 0.02, 0.1, 0.6),
                tone(Sine, 330.0, 330.0, 0.03, 0.1, 0.4).delay(0.09),
            ],
        ),
        c(
            "sim_reset.twin",
            UiConfirm,
            0.400,
            vec![
                tone(Sine, 523.0, 523.0, 0.04, 0.16, 0.9),
                tone(Sine, 349.0, 349.0, 0.06, 0.22, 0.9).delay(0.08),
            ],
        ),
        // ---- input_on / input_off: a switch is flipped ----------------
        c(
            "input_on.blip",
            UiTick,
            0.131,
            vec![
                tone(Sine, 740.0, 740.0, 0.012, 0.06, 1.0),
                tone(Sine, 1109.0, 1109.0, 0.015, 0.05, 0.6).delay(0.022),
            ],
        ),
        c(
            "input_off.blip",
            UiTick,
            0.163,
            vec![
                tone(Sine, 622.0, 622.0, 0.012, 0.06, 1.0),
                tone(Sine, 415.0, 415.0, 0.015, 0.05, 0.6).delay(0.022),
            ],
        ),
        c(
            "input_on.click",
            UiTick,
            0.314,
            vec![
                burst(91, hp(1800.0), 0.003, 0.03, 0.6),
                tone(Sine, 240.0, 200.0, 0.012, 0.05, 1.0),
            ],
        ),
        c(
            "input_off.click",
            UiTick,
            0.382,
            vec![
                burst(92, hp(1200.0), 0.003, 0.03, 0.6),
                tone(Sine, 190.0, 150.0, 0.012, 0.05, 1.0),
            ],
        ),
        c(
            "input_on.toggle",
            UiTick,
            0.203,
            vec![
                tone(Triangle, 900.0, 900.0, 0.006, 0.03, 0.8),
                tone(Triangle, 1350.0, 1350.0, 0.006, 0.035, 0.7).delay(0.03),
            ],
        ),
        c(
            "input_off.toggle",
            UiTick,
            0.247,
            vec![
                tone(Triangle, 760.0, 760.0, 0.006, 0.03, 0.8),
                tone(Triangle, 560.0, 560.0, 0.006, 0.035, 0.7).delay(0.03),
            ],
        ),
    ]
}
