//! Candidates for the sounds of the circuit at work and of a result: the
//! clock's click (and its second half, the tock, and the grain of relay
//! chatter), and what a check says when it passes or fails.
//!
//! The clock's sounds are played by `clock::ClockGen`, live, at the
//! simulation's rate: a tick and a tock take turns, each a little
//! different from the one before. Three timbres each (`relay`, `clock`,
//! `wood`); a tock is the same timbre a little duller and lower, so the
//! pair reads as one mechanism. The chatter's grain is much shorter and
//! quieter than a tick: dozens of them a second make a texture, not a
//! rhythm.

use super::Candidate;
use crate::audio::sounds::SoundClass;
use crate::audio::synth::{Envelope, Filter, Layer, SoundSpec, Sweep, Wave};

fn decay(attack: f32, tau: f32) -> Envelope {
    Envelope::ExpDecay { attack, tau }
}

/// A burst of filtered noise: the body of a mechanical click (a high-pass
/// for a bright one, a low-pass for a dull one).
fn click_noise(seed: u32, filter: Filter, tau: f32, len: f32, gain: f32) -> Layer {
    Layer::new(
        Wave::Noise { seed },
        Sweep::fixed(1.0),
        decay(0.0004, tau),
        len,
    )
    .gain(gain)
    .filter(filter)
}

fn tone(wave: Wave, from: f32, to: f32, tau: f32, len: f32, gain: f32) -> Layer {
    Layer::new(wave, Sweep::new(from, to), decay(0.0008, tau), len).gain(gain)
}

fn cand(name: &'static str, class: SoundClass, gain: f32, layers: Vec<Layer>) -> Candidate {
    Candidate::spec(name, class, SoundSpec::new(layers).gain(gain))
}

pub fn candidates() -> Vec<Candidate> {
    use SoundClass::{Circuit, Reward};
    let (sine, tri) = (Wave::Sine, Wave::Triangle);
    // A reward note: a soft attack, a long ring, a sine and its octave.
    let note = |hz: f32, delay: f32, tau: f32, len: f32, gain: f32| {
        vec![
            Layer::new(sine, Sweep::fixed(hz), decay(0.006, tau), len)
                .gain(gain)
                .delay(delay),
            Layer::new(sine, Sweep::fixed(hz * 2.0), decay(0.006, tau * 0.5), len)
                .gain(gain * 0.25)
                .delay(delay),
        ]
    };
    let chord = |notes: &[(f32, f32)], tau: f32, len: f32| -> Vec<Layer> {
        notes
            .iter()
            .flat_map(|(hz, delay)| note(*hz, *delay, tau, len, 0.6))
            .collect()
    };
    vec![
        // ---- clock_tick: the first click of a pair (the sim's tick).
        // A relay: a sharp noise click on a short, low "clack" body.
        cand(
            "clock_tick.relay",
            Circuit,
            0.25,
            vec![
                click_noise(11, Filter::LowPass(3500.0), 0.0035, 0.03, 1.0),
                tone(tri, 420.0, 300.0, 0.010, 0.04, 0.55),
            ],
        ),
        // A soft clock: a rounded sine tick, like a wristwatch in a room.
        cand(
            "clock_tick.clock",
            Circuit,
            0.25,
            vec![
                tone(sine, 1900.0, 1500.0, 0.0045, 0.035, 0.9),
                click_noise(12, Filter::LowPass(3000.0), 0.0015, 0.012, 0.35),
            ],
        ),
        // A wooden tick: a dull, short knock.
        cand(
            "clock_tick.wood",
            Circuit,
            0.25,
            vec![
                tone(tri, 700.0, 430.0, 0.006, 0.04, 1.0),
                click_noise(13, Filter::LowPass(2600.0), 0.002, 0.02, 0.45),
            ],
        ),
        // ---- clock_tock: the second of a pair; the same, duller and lower.
        cand(
            "clock_tock.relay",
            Circuit,
            0.25,
            vec![
                click_noise(21, Filter::LowPass(2600.0), 0.0035, 0.03, 0.9),
                tone(tri, 340.0, 250.0, 0.011, 0.04, 0.6),
            ],
        ),
        cand(
            "clock_tock.clock",
            Circuit,
            0.25,
            vec![
                tone(sine, 1550.0, 1250.0, 0.005, 0.035, 0.9),
                click_noise(22, Filter::LowPass(2600.0), 0.0015, 0.012, 0.3),
            ],
        ),
        cand(
            "clock_tock.wood",
            Circuit,
            0.25,
            vec![
                tone(tri, 560.0, 350.0, 0.0065, 0.04, 1.0),
                click_noise(23, Filter::LowPass(2100.0), 0.002, 0.02, 0.4),
            ],
        ),
        // ---- relay_chatter: one grain of the texture above ~15 Hz.
        cand(
            "relay_chatter.relay",
            Circuit,
            0.25,
            vec![
                click_noise(31, Filter::LowPass(3500.0), 0.0012, 0.012, 1.0),
                tone(tri, 520.0, 380.0, 0.004, 0.014, 0.4),
            ],
        ),
        cand(
            "relay_chatter.dry",
            Circuit,
            0.25,
            vec![click_noise(32, Filter::LowPass(4000.0), 0.0009, 0.01, 1.0)],
        ),
        // ---- check_pass: a challenge's check passed. Rising and warm.
        cand(
            "check_pass.chime",
            Reward,
            0.48,
            chord(&[(523.25, 0.0), (659.25, 0.11), (783.99, 0.22)], 0.16, 0.7),
        ),
        cand(
            "check_pass.rise",
            Reward,
            0.4,
            chord(
                &[(392.0, 0.0), (587.33, 0.10), (783.99, 0.20), (1174.7, 0.30)],
                0.12,
                0.8,
            ),
        ),
        cand(
            "check_pass.fifth",
            Reward,
            0.4,
            chord(&[(440.0, 0.0), (659.25, 0.0), (880.0, 0.14)], 0.2, 0.9),
        ),
        // ---- check_fail: the check ran and the circuit is not there yet.
        // Gentle: a soft pair that settles, never a buzzer.
        cand(
            "check_fail.settle",
            Reward,
            0.74,
            chord(&[(392.0, 0.0), (329.63, 0.12)], 0.1, 0.45),
        ),
        cand(
            "check_fail.hum",
            Reward,
            0.74,
            chord(&[(330.0, 0.0), (277.18, 0.14)], 0.12, 0.5),
        ),
    ]
}
