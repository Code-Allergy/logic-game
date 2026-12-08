//! Candidates for the parts and selection sounds of the circuit editor:
//! placing, picking up, dropping and deleting parts, selecting, copy and
//! paste, undo and redo.
//!
//! Every sound has a clean, electronic variant (sines, soft chirps) and a
//! tactile one (filtered noise, low thumps, wood or plastic clicks). The
//! pairs mirror each other: pickup rises and drop falls, undo falls and
//! redo rises, copy is two light ticks going up and paste lands low.
//! The sounds fire very often, so they are short and soft with no high
//! end; the final `.gain()` of each is set from the report so that it
//! sits on its class's loudness target.

use super::Candidate;
use crate::audio::sounds::SoundClass;
use crate::audio::synth::{Envelope, Filter, Layer, SoundSpec, Sweep, Wave};

/// A tone with a short attack and an exponential decay.
fn tone(wave: Wave, from: f32, to: f32, tau: f32, len: f32, gain: f32) -> Layer {
    Layer::new(
        wave,
        Sweep::new(from, to),
        Envelope::ExpDecay { attack: 0.002, tau },
        len,
    )
    .gain(gain)
}

/// A burst of low-passed noise.
fn burst(seed: u32, cutoff: f32, attack: f32, tau: f32, len: f32, gain: f32) -> Layer {
    Layer::new(
        Wave::Noise { seed },
        Sweep::fixed(1.0),
        Envelope::ExpDecay { attack, tau },
        len,
    )
    .gain(gain)
    .filter(Filter::LowPass(cutoff))
}

/// A noise tick with the low end taken off (a dry plastic click).
fn plastic(seed: u32, cutoff: f32, tau: f32, len: f32, gain: f32) -> Layer {
    Layer::new(
        Wave::Noise { seed },
        Sweep::fixed(1.0),
        Envelope::ExpDecay {
            attack: 0.0005,
            tau,
        },
        len,
    )
    .gain(gain)
    .filter(Filter::HighPass(cutoff))
}

fn cand(name: &'static str, class: SoundClass, gain: f32, layers: Vec<Layer>) -> Candidate {
    Candidate {
        name,
        class,
        spec: SoundSpec::new(layers).gain(gain),
    }
}

pub fn candidates() -> Vec<Candidate> {
    use SoundClass::{UiConfirm, UiTick};
    let sine = Wave::Sine;
    let tri = Wave::Triangle;
    vec![
        // ---- part_place: a part set down. A settling, falling feel.
        cand(
            "part_place.chirp",
            UiConfirm,
            0.321,
            vec![
                tone(sine, 760.0, 480.0, 0.030, 0.10, 0.8),
                tone(sine, 1520.0, 960.0, 0.012, 0.05, 0.2),
            ],
        ),
        cand(
            "part_place.thunk",
            UiConfirm,
            0.447,
            vec![
                tone(sine, 220.0, 120.0, 0.035, 0.12, 1.0),
                tone(tri, 440.0, 240.0, 0.025, 0.09, 0.8),
                burst(11, 1400.0, 0.001, 0.010, 0.05, 0.3),
            ],
        ),
        cand(
            "part_place.tock",
            UiConfirm,
            0.426,
            vec![
                tone(tri, 520.0, 400.0, 0.014, 0.07, 0.9),
                tone(sine, 1100.0, 1000.0, 0.006, 0.03, 0.4),
                burst(12, 2500.0, 0.0005, 0.004, 0.03, 0.5),
            ],
        ),
        // ---- part_pickup / part_drop: start and end of a drag, mirrored.
        cand(
            "part_pickup.lift",
            UiTick,
            0.144,
            vec![tone(sine, 420.0, 680.0, 0.030, 0.07, 1.0)],
        ),
        cand(
            "part_pickup.pluck",
            UiTick,
            0.349,
            vec![
                burst(21, 1800.0, 0.004, 0.012, 0.06, 0.8),
                tone(sine, 260.0, 380.0, 0.020, 0.06, 0.6),
            ],
        ),
        cand(
            "part_pickup.snap",
            UiTick,
            0.225,
            vec![
                tone(tri, 600.0, 900.0, 0.012, 0.05, 0.8),
                plastic(22, 2500.0, 0.003, 0.03, 0.15),
            ],
        ),
        cand(
            "part_drop.lift",
            UiTick,
            0.120,
            vec![tone(sine, 680.0, 420.0, 0.030, 0.07, 1.0)],
        ),
        cand(
            "part_drop.pluck",
            UiTick,
            0.299,
            vec![
                burst(23, 1500.0, 0.001, 0.012, 0.06, 0.8),
                tone(sine, 330.0, 190.0, 0.022, 0.06, 0.7),
            ],
        ),
        cand(
            "part_drop.snap",
            UiTick,
            0.195,
            vec![
                tone(tri, 900.0, 600.0, 0.012, 0.05, 0.8),
                plastic(24, 2500.0, 0.003, 0.03, 0.15),
            ],
        ),
        // ---- part_delete: one part removed. Falling, a little crumple.
        cand(
            "part_delete.fall",
            UiConfirm,
            0.277,
            vec![tone(sine, 700.0, 260.0, 0.040, 0.12, 1.0)],
        ),
        cand(
            "part_delete.crumple",
            UiConfirm,
            0.656,
            vec![
                burst(31, 2200.0, 0.004, 0.045, 0.13, 0.9),
                tone(sine, 200.0, 110.0, 0.030, 0.10, 0.5),
            ],
        ),
        cand(
            "part_delete.pop",
            UiConfirm,
            0.387,
            vec![
                tone(tri, 900.0, 300.0, 0.015, 0.07, 0.9),
                burst(32, 1800.0, 0.001, 0.008, 0.04, 0.5),
            ],
        ),
        // ---- part_delete_many: a single short file to retrigger with
        // pitch variation (.hit), and a built-in cascade of falling hits.
        cand(
            "part_delete_many.hit",
            UiTick,
            0.308,
            vec![
                burst(41, 2000.0, 0.001, 0.014, 0.05, 0.8),
                tone(sine, 330.0, 170.0, 0.016, 0.05, 0.6),
            ],
        ),
        cand("part_delete_many.cascade", UiConfirm, 0.632, cascade(false)),
        cand(
            "part_delete_many.cascade_clean",
            UiConfirm,
            0.360,
            cascade(true),
        ),
        // ---- select: one part clicked. A tiny tick.
        cand(
            "select.tick",
            UiTick,
            0.118,
            vec![tone(sine, 1300.0, 1150.0, 0.008, 0.04, 1.0)],
        ),
        cand(
            "select.tap",
            UiTick,
            0.343,
            vec![
                tone(sine, 280.0, 220.0, 0.010, 0.05, 0.9),
                burst(51, 3000.0, 0.0005, 0.004, 0.03, 0.5),
            ],
        ),
        cand(
            "select.click",
            UiTick,
            0.221,
            vec![
                tone(tri, 1700.0, 1500.0, 0.005, 0.03, 0.6),
                plastic(52, 2000.0, 0.003, 0.03, 0.3),
            ],
        ),
        // ---- box_select: the box is done. A soft sweep up with a tick.
        cand(
            "box_select.sweep",
            UiConfirm,
            0.312,
            vec![
                tone(sine, 500.0, 1000.0, 0.040, 0.10, 0.8),
                tone(sine, 1000.0, 1000.0, 0.012, 0.05, 0.3).delay(0.05),
            ],
        ),
        cand(
            "box_select.swish",
            UiConfirm,
            0.707,
            vec![
                Layer::new(
                    Wave::Noise { seed: 61 },
                    Sweep::fixed(1.0),
                    Envelope::Adsr {
                        attack: 0.03,
                        decay: 0.03,
                        sustain: 0.3,
                        release: 0.04,
                    },
                    0.12,
                )
                .filter(Filter::LowPass(2200.0))
                .gain(0.7),
                tone(sine, 330.0, 330.0, 0.020, 0.06, 0.5).delay(0.06),
            ],
        ),
        cand(
            "box_select.chime",
            UiConfirm,
            0.287,
            vec![
                tone(sine, 700.0, 700.0, 0.030, 0.10, 0.7),
                tone(sine, 1050.0, 1050.0, 0.030, 0.10, 0.7).delay(0.04),
            ],
        ),
        // ---- copy / paste: mirrored. Copy is two light ticks going up,
        // paste is two going down and landing softer and lower.
        cand(
            "copy.blips",
            UiConfirm,
            0.265,
            vec![
                tone(sine, 700.0, 700.0, 0.016, 0.06, 0.9),
                tone(sine, 1050.0, 1050.0, 0.016, 0.06, 0.9).delay(0.05),
            ],
        ),
        cand(
            "copy.ticks",
            UiConfirm,
            0.595,
            vec![
                tone(sine, 330.0, 300.0, 0.012, 0.05, 0.7),
                burst(71, 2800.0, 0.0005, 0.005, 0.03, 0.5),
                tone(sine, 420.0, 380.0, 0.012, 0.05, 0.7).delay(0.045),
                burst(72, 3200.0, 0.0005, 0.005, 0.03, 0.5).delay(0.045),
            ],
        ),
        cand(
            "copy.snap",
            UiConfirm,
            0.434,
            vec![
                tone(tri, 880.0, 880.0, 0.010, 0.05, 0.7),
                plastic(73, 2200.0, 0.003, 0.03, 0.2),
                tone(tri, 1320.0, 1320.0, 0.010, 0.05, 0.7).delay(0.045),
            ],
        ),
        cand(
            "paste.blips",
            UiConfirm,
            0.270,
            vec![
                tone(sine, 1050.0, 1050.0, 0.016, 0.06, 0.9),
                tone(sine, 700.0, 700.0, 0.022, 0.08, 0.9).delay(0.05),
            ],
        ),
        cand(
            "paste.thump",
            UiConfirm,
            0.495,
            vec![
                tone(sine, 420.0, 380.0, 0.012, 0.05, 0.7),
                burst(81, 2800.0, 0.0005, 0.005, 0.03, 0.5),
                tone(sine, 200.0, 120.0, 0.030, 0.10, 1.0).delay(0.045),
                tone(tri, 400.0, 240.0, 0.022, 0.08, 0.6).delay(0.045),
                burst(82, 1500.0, 0.001, 0.008, 0.04, 0.25).delay(0.045),
            ],
        ),
        cand(
            "paste.snap",
            UiConfirm,
            0.399,
            vec![
                tone(tri, 1320.0, 1320.0, 0.010, 0.05, 0.7),
                plastic(83, 2200.0, 0.003, 0.03, 0.2),
                tone(tri, 880.0, 880.0, 0.014, 0.06, 0.8).delay(0.045),
            ],
        ),
        // ---- undo / redo: mirrored sweeps, down and up.
        cand(
            "undo.sweep",
            UiConfirm,
            0.227,
            vec![tone(sine, 900.0, 520.0, 0.035, 0.10, 1.0)],
        ),
        cand(
            "undo.whoosh",
            UiConfirm,
            0.543,
            vec![
                Layer::new(
                    Wave::Noise { seed: 91 },
                    Sweep::fixed(1.0),
                    Envelope::Adsr {
                        attack: 0.015,
                        decay: 0.03,
                        sustain: 0.2,
                        release: 0.03,
                    },
                    0.09,
                )
                .filter(Filter::LowPass(1800.0))
                .gain(0.7),
                tone(sine, 400.0, 250.0, 0.030, 0.09, 0.6),
            ],
        ),
        cand(
            "undo.steps",
            UiConfirm,
            0.433,
            vec![
                tone(tri, 760.0, 760.0, 0.012, 0.05, 0.8),
                tone(tri, 570.0, 570.0, 0.016, 0.06, 0.8).delay(0.045),
            ],
        ),
        cand(
            "redo.sweep",
            UiConfirm,
            0.276,
            vec![tone(sine, 520.0, 900.0, 0.035, 0.10, 1.0)],
        ),
        cand(
            "redo.whoosh",
            UiConfirm,
            0.656,
            vec![
                Layer::new(
                    Wave::Noise { seed: 92 },
                    Sweep::fixed(1.0),
                    Envelope::Adsr {
                        attack: 0.03,
                        decay: 0.02,
                        sustain: 0.3,
                        release: 0.025,
                    },
                    0.09,
                )
                .filter(Filter::LowPass(1800.0))
                .gain(0.7),
                tone(sine, 250.0, 400.0, 0.030, 0.09, 0.6),
            ],
        ),
        cand(
            "redo.steps",
            UiConfirm,
            0.424,
            vec![
                tone(tri, 570.0, 570.0, 0.012, 0.05, 0.8),
                tone(tri, 760.0, 760.0, 0.016, 0.06, 0.8).delay(0.045),
            ],
        ),
        // ---- undo_empty: nothing to undo. Dull and soft, no alarm.
        cand(
            "undo_empty.dull",
            UiTick,
            0.467,
            vec![
                tone(sine, 150.0, 110.0, 0.022, 0.07, 1.0),
                tone(tri, 300.0, 220.0, 0.016, 0.05, 0.5),
                burst(101, 700.0, 0.001, 0.010, 0.04, 0.4),
            ],
        ),
        cand(
            "undo_empty.bump",
            UiTick,
            0.379,
            vec![
                tone(sine, 240.0, 200.0, 0.014, 0.06, 0.9),
                tone(sine, 200.0, 170.0, 0.012, 0.045, 0.6).delay(0.03),
            ],
        ),
        cand(
            "undo_empty.muffled",
            UiTick,
            0.576,
            vec![
                burst(102, 900.0, 0.003, 0.016, 0.07, 1.0),
                tone(sine, 180.0, 150.0, 0.020, 0.07, 0.4),
            ],
        ),
    ]
}

/// Five quick hits that fall in pitch, one part after another. `clean`
/// uses sine blips, otherwise noise crumples over a low sine.
fn cascade(clean: bool) -> Vec<Layer> {
    let mut layers = Vec::new();
    for i in 0..5u32 {
        let at = 0.035 * i as f32;
        let k = 0.88f32.powi(i as i32);
        let level = 0.9 - 0.12 * i as f32;
        if clean {
            layers.push(tone(Wave::Sine, 700.0 * k, 420.0 * k, 0.018, 0.06, level).delay(at));
        } else {
            layers.push(burst(110 + i, 2000.0 * k, 0.002, 0.020, 0.06, level * 0.5).delay(at));
            layers.push(tone(Wave::Sine, 300.0 * k, 160.0 * k, 0.016, 0.05, level).delay(at));
        }
    }
    layers
}
