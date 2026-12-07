//! Candidates for the interface and the title screen: buttons, panels,
//! toasts, the menu, sliders, toggles, the title's arrival and the two
//! looping beds. Each sound has a clean electronic variant (sines, small
//! intervals) and a tactile one (filtered noise, soft knocks).
//!
//! The key is A (A3 220, E4 330, A4 440, C#5 554, E5 659, A5 880), so the
//! sounds that fire together do not fight.

use super::Candidate;
use crate::audio::sounds::SoundClass;
use crate::audio::synth::{Envelope, Filter, Layer, SoundSpec, Sweep, Wave};

fn decay(attack: f32, tau: f32) -> Envelope {
    Envelope::ExpDecay { attack, tau }
}

/// A swell: up over `attack`, then down to 0 over the rest.
fn swell(attack: f32, len: f32) -> Envelope {
    Envelope::Adsr {
        attack,
        decay: len - attack,
        sustain: 0.0,
        release: 0.0,
    }
}

fn sine(from: f32, to: f32, attack: f32, tau: f32, len: f32, gain: f32) -> Layer {
    Layer::new(Wave::Sine, Sweep::new(from, to), decay(attack, tau), len).gain(gain)
}

fn tri(from: f32, to: f32, attack: f32, tau: f32, len: f32, gain: f32, lp: f32) -> Layer {
    Layer::new(
        Wave::Triangle,
        Sweep::new(from, to),
        decay(attack, tau),
        len,
    )
    .gain(gain)
    .filter(Filter::LowPass(lp))
}

/// Low-passed noise with a decaying envelope: a soft tap.
fn tap(seed: u32, cutoff: f32, tau: f32, len: f32, gain: f32) -> Layer {
    Layer::new(
        Wave::Noise { seed },
        Sweep::fixed(1.0),
        decay(0.0008, tau),
        len,
    )
    .gain(gain)
    .filter(Filter::LowPass(cutoff))
}

/// Low-passed noise with a swell: a whoosh.
fn whoosh(seed: u32, cutoff: f32, attack: f32, len: f32, gain: f32) -> Layer {
    Layer::new(
        Wave::Noise { seed },
        Sweep::fixed(1.0),
        swell(attack, len),
        len,
    )
    .gain(gain)
    .filter(Filter::LowPass(cutoff))
}

fn spec(gain: f32, layers: Vec<Layer>) -> SoundSpec {
    SoundSpec::new(layers).gain(gain)
}

/// A steady bed layer for a loop: full level all the way (no attack or
/// release), so the loop crossfade joins like with like.
fn bed_noise(seed: u32, cutoff: f32, len: f32, gain: f32) -> Layer {
    Layer::new(
        Wave::Noise { seed },
        Sweep::fixed(1.0),
        Envelope::Adsr {
            attack: 0.0,
            decay: 0.0,
            sustain: 1.0,
            release: 0.0,
        },
        len,
    )
    .gain(gain)
    .filter(Filter::LowPass(cutoff))
}

fn bed_tone(hz: f32, len: f32, gain: f32) -> Layer {
    Layer::new(
        Wave::Sine,
        Sweep::fixed(hz),
        Envelope::Adsr {
            attack: 0.0,
            decay: 0.0,
            sustain: 1.0,
            release: 0.0,
        },
        len,
    )
    .gain(gain)
}

/// Beds: `KEEP` seconds of loop, plus `OVERLAP` that is folded onto the
/// start. Every tone is a whole number of cycles in `KEEP`.
const KEEP: f32 = 6.0;
const OVERLAP: f32 = 0.5;
const BED: f32 = KEEP + OVERLAP;

pub fn candidates() -> Vec<Candidate> {
    use SoundClass::*;
    let c =
        |name: &'static str, class: SoundClass, spec: SoundSpec| Candidate { name, class, spec };
    vec![
        // ---- buttons ----
        c(
            "button_click.sine",
            UiTick,
            spec(0.124, vec![sine(1300.0, 950.0, 0.001, 0.009, 0.05, 1.0)]),
        ),
        c(
            "button_click.knock",
            UiTick,
            spec(
                0.388,
                vec![
                    tap(11, 2500.0, 0.004, 0.05, 1.0),
                    sine(200.0, 150.0, 0.001, 0.012, 0.05, 0.9),
                ],
            ),
        ),
        c(
            "button_click.chirp",
            UiTick,
            spec(
                0.184,
                vec![tri(700.0, 1250.0, 0.002, 0.012, 0.06, 1.0, 3500.0)],
            ),
        ),
        c(
            "button_hover.sine",
            UiTick,
            spec(0.0692, vec![sine(1800.0, 1800.0, 0.006, 0.012, 0.045, 1.0)]),
        ),
        c(
            "button_hover.air",
            UiTick,
            spec(
                0.191,
                vec![
                    Layer::new(
                        Wave::Noise { seed: 21 },
                        Sweep::fixed(1.0),
                        swell(0.01, 0.05),
                        0.05,
                    )
                    .filter(Filter::LowPass(2200.0)),
                ],
            ),
        ),
        // ---- panels ----
        c(
            "panel_open.whoosh",
            UiConfirm,
            spec(
                0.515,
                vec![
                    whoosh(31, 1400.0, 0.07, 0.2, 1.0),
                    sine(350.0, 700.0, 0.03, 0.05, 0.2, 0.4),
                ],
            ),
        ),
        c(
            "panel_open.tick2",
            UiTick,
            spec(
                0.173,
                vec![
                    tap(32, 3000.0, 0.004, 0.025, 0.8),
                    sine(900.0, 900.0, 0.001, 0.006, 0.025, 0.7),
                    tap(33, 3000.0, 0.004, 0.025, 0.9).delay(0.04),
                    sine(1350.0, 1350.0, 0.001, 0.006, 0.025, 0.8).delay(0.04),
                ],
            ),
        ),
        c(
            "panel_open.glide",
            UiConfirm,
            spec(0.293, vec![sine(450.0, 900.0, 0.02, 0.06, 0.2, 1.0)]),
        ),
        c(
            "panel_close.whoosh",
            UiConfirm,
            spec(
                0.498,
                vec![
                    whoosh(34, 1400.0, 0.03, 0.2, 1.0),
                    sine(700.0, 350.0, 0.01, 0.05, 0.2, 0.4),
                ],
            ),
        ),
        c(
            "panel_close.tick2",
            UiTick,
            spec(
                0.167,
                vec![
                    tap(35, 3000.0, 0.004, 0.025, 0.9),
                    sine(1350.0, 1350.0, 0.001, 0.006, 0.025, 0.8),
                    tap(36, 3000.0, 0.004, 0.025, 0.8).delay(0.04),
                    sine(900.0, 900.0, 0.001, 0.006, 0.025, 0.7).delay(0.04),
                ],
            ),
        ),
        c(
            "panel_close.glide",
            UiConfirm,
            spec(0.241, vec![sine(900.0, 450.0, 0.01, 0.06, 0.2, 1.0)]),
        ),
        // ---- toasts ----
        c(
            "save_ok.chime",
            UiConfirm,
            spec(
                0.222,
                vec![
                    sine(880.0, 880.0, 0.003, 0.07, 0.27, 1.0),
                    sine(1318.5, 1318.5, 0.003, 0.09, 0.26, 0.7).delay(0.07),
                ],
            ),
        ),
        c(
            "save_ok.warm",
            UiConfirm,
            spec(
                0.424,
                vec![
                    tri(440.0, 440.0, 0.006, 0.06, 0.26, 1.0, 1800.0),
                    tri(554.4, 554.4, 0.006, 0.08, 0.26, 0.8, 1800.0).delay(0.08),
                ],
            ),
        ),
        c(
            "save_ok.pat",
            UiConfirm,
            spec(
                0.598,
                vec![
                    tap(41, 900.0, 0.012, 0.15, 1.0),
                    sine(330.0, 300.0, 0.002, 0.04, 0.15, 0.8),
                    sine(660.0, 660.0, 0.003, 0.08, 0.3, 0.4).delay(0.05),
                ],
            ),
        ),
        c(
            "toast_error.double",
            Error,
            spec(
                0.656,
                vec![
                    sine(330.0, 294.0, 0.004, 0.05, 0.14, 1.0),
                    sine(294.0, 247.0, 0.004, 0.07, 0.3, 1.0).delay(0.13),
                ],
            ),
        ),
        c(
            "toast_error.thud",
            Error,
            spec(
                1.59,
                vec![
                    tap(42, 1300.0, 0.03, 0.25, 0.5),
                    tri(260.0, 160.0, 0.002, 0.06, 0.25, 0.6, 900.0),
                ],
            ),
        ),
        c(
            "toast_error.minor",
            Error,
            spec(
                0.504,
                vec![
                    sine(440.0, 349.2, 0.004, 0.1, 0.4, 1.0),
                    sine(880.0, 698.0, 0.004, 0.05, 0.4, 0.2),
                ],
            ),
        ),
        c(
            "toast_warning.ping",
            UiConfirm,
            spec(
                0.291,
                vec![
                    sine(660.0, 660.0, 0.003, 0.04, 0.12, 1.0),
                    sine(660.0, 660.0, 0.003, 0.05, 0.23, 1.0).delay(0.11),
                ],
            ),
        ),
        c(
            "toast_warning.tap",
            UiConfirm,
            spec(
                0.439,
                vec![
                    tap(43, 1800.0, 0.008, 0.1, 1.0),
                    sine(440.0, 420.0, 0.002, 0.03, 0.1, 0.8),
                    tap(44, 1800.0, 0.008, 0.1, 1.0).delay(0.11),
                    sine(440.0, 420.0, 0.002, 0.03, 0.1, 0.8).delay(0.11),
                ],
            ),
        ),
        c(
            "toast_warning.tri",
            UiConfirm,
            spec(
                0.402,
                vec![
                    tri(523.3, 523.3, 0.005, 0.06, 0.22, 1.0, 1500.0),
                    tri(466.2, 466.2, 0.005, 0.08, 0.22, 1.0, 1500.0).delay(0.12),
                ],
            ),
        ),
        // ---- title ----
        c(
            "title_appear.bloom",
            Reward,
            spec(
                0.592,
                vec![
                    sine(220.0, 220.0, 0.12, 0.35, 1.45, 1.0),
                    sine(329.6, 329.6, 0.15, 0.3, 1.3, 0.7).delay(0.12),
                    sine(440.0, 440.0, 0.18, 0.3, 1.15, 0.55).delay(0.3),
                    sine(554.4, 554.4, 0.2, 0.25, 0.95, 0.35).delay(0.5),
                    whoosh(51, 900.0, 0.5, 1.0, 0.05),
                ],
            ),
        ),
        c(
            "title_appear.relay",
            Reward,
            spec(
                1.0,
                vec![
                    tap(52, 1500.0, 0.01, 0.1, 0.15),
                    sine(110.0, 90.0, 0.002, 0.03, 0.1, 0.25),
                    sine(329.6, 440.0, 0.04, 0.2, 1.2, 0.6).delay(0.15),
                    sine(659.3, 880.0, 0.06, 0.25, 1.2, 0.2).delay(0.15),
                    sine(220.0, 220.0, 0.15, 0.4, 1.3, 0.4).delay(0.15),
                ],
            ),
        ),
        c(
            "title_appear.rise",
            Reward,
            spec(
                0.62,
                vec![
                    Layer::new(Wave::Sine, Sweep::new(165.0, 330.0), swell(0.8, 1.2), 1.2)
                        .gain(0.9),
                    Layer::new(Wave::Sine, Sweep::new(330.0, 660.0), swell(0.8, 1.2), 1.2)
                        .gain(0.3),
                    sine(880.0, 880.0, 0.005, 0.2, 0.6, 0.35).delay(0.8),
                    sine(1318.5, 1318.5, 0.005, 0.25, 0.6, 0.15).delay(0.85),
                ],
            ),
        ),
        // ---- menu ----
        c(
            "menu_hover.sine",
            UiTick,
            spec(0.075, vec![sine(1500.0, 1500.0, 0.006, 0.012, 0.05, 1.0)]),
        ),
        c(
            "menu_hover.air",
            UiTick,
            spec(
                0.214,
                vec![
                    Layer::new(
                        Wave::Noise { seed: 61 },
                        Sweep::fixed(1.0),
                        swell(0.012, 0.06),
                        0.06,
                    )
                    .filter(Filter::LowPass(1800.0)),
                ],
            ),
        ),
        c(
            "menu_click.sine",
            UiTick,
            spec(
                0.148,
                vec![
                    sine(660.0, 990.0, 0.002, 0.012, 0.07, 1.0),
                    sine(1320.0, 1320.0, 0.002, 0.01, 0.07, 0.3),
                ],
            ),
        ),
        c(
            "menu_click.wood",
            UiTick,
            spec(
                0.319,
                vec![
                    tap(62, 1600.0, 0.006, 0.07, 0.8),
                    tri(330.0, 260.0, 0.001, 0.015, 0.07, 1.0, 1200.0),
                ],
            ),
        ),
        c(
            "menu_click.soft",
            UiTick,
            spec(
                0.218,
                vec![tri(520.0, 780.0, 0.004, 0.015, 0.075, 1.0, 2200.0)],
            ),
        ),
        c(
            "menu_back.sine",
            UiTick,
            spec(0.146, vec![sine(800.0, 500.0, 0.002, 0.012, 0.07, 1.0)]),
        ),
        c(
            "menu_back.wood",
            UiTick,
            spec(
                0.393,
                vec![
                    tap(63, 1300.0, 0.006, 0.07, 0.8),
                    tri(260.0, 190.0, 0.001, 0.015, 0.07, 1.0, 1000.0),
                ],
            ),
        ),
        c(
            "menu_back.soft",
            UiTick,
            spec(
                0.199,
                vec![tri(700.0, 450.0, 0.004, 0.015, 0.075, 1.0, 2000.0)],
            ),
        ),
        c(
            "start_transition.sweep",
            Reward,
            spec(
                0.386,
                vec![
                    Layer::new(
                        Wave::Sine,
                        Sweep {
                            from: 220.0,
                            to: 880.0,
                            curve: 1.6,
                        },
                        swell(0.6, 0.8),
                        0.8,
                    )
                    .gain(1.0),
                    whoosh(71, 1800.0, 0.55, 0.8, 0.12),
                ],
            ),
        ),
        c(
            "start_transition.steps",
            Reward,
            spec(
                0.509,
                vec![
                    sine(329.6, 329.6, 0.004, 0.06, 0.4, 0.8),
                    sine(440.0, 440.0, 0.004, 0.07, 0.5, 0.8).delay(0.14),
                    sine(659.3, 659.3, 0.004, 0.12, 0.6, 0.8).delay(0.28),
                    sine(880.0, 880.0, 0.004, 0.2, 0.4, 0.5).delay(0.4),
                    whoosh(72, 1500.0, 0.5, 0.8, 0.08),
                ],
            ),
        ),
        c(
            "start_transition.whoosh",
            Reward,
            spec(
                0.745,
                vec![
                    whoosh(73, 2500.0, 0.55, 0.8, 1.0),
                    tap(74, 1800.0, 0.015, 0.1, 0.5).delay(0.5),
                    sine(440.0, 440.0, 0.003, 0.05, 0.3, 0.3).delay(0.5),
                ],
            ),
        ),
        // ---- sliders and toggles ----
        c(
            "slider_tick.sine",
            UiTick,
            spec(0.0975, vec![sine(1900.0, 1700.0, 0.0008, 0.004, 0.02, 1.0)]),
        ),
        c(
            "slider_tick.tick",
            UiTick,
            spec(0.308, vec![tap(81, 3500.0, 0.0025, 0.02, 1.0)]),
        ),
        c(
            "toggle_on.sine",
            UiTick,
            spec(
                0.0964,
                vec![
                    sine(880.0, 880.0, 0.002, 0.012, 0.035, 1.0),
                    sine(1318.5, 1318.5, 0.002, 0.012, 0.035, 1.0).delay(0.03),
                ],
            ),
        ),
        c(
            "toggle_on.knock",
            UiTick,
            spec(
                0.298,
                vec![
                    tap(82, 2200.0, 0.005, 0.05, 0.8),
                    tri(300.0, 420.0, 0.001, 0.012, 0.05, 1.0, 1400.0),
                ],
            ),
        ),
        c(
            "toggle_off.sine",
            UiTick,
            spec(
                0.0964,
                vec![
                    sine(1318.5, 1318.5, 0.002, 0.012, 0.035, 1.0),
                    sine(880.0, 880.0, 0.002, 0.012, 0.035, 1.0).delay(0.03),
                ],
            ),
        ),
        c(
            "toggle_off.knock",
            UiTick,
            spec(
                0.242,
                vec![
                    tap(83, 2200.0, 0.005, 0.05, 0.8),
                    tri(420.0, 300.0, 0.001, 0.012, 0.05, 1.0, 1400.0),
                ],
            ),
        ),
        // ---- beds ----
        c(
            "title_ambience.air",
            Ambient,
            spec(
                0.127,
                vec![
                    bed_noise(91, 500.0, BED, 1.0),
                    bed_noise(92, 2500.0, BED, 0.25),
                ],
            )
            .looped(OVERLAP),
        ),
        c(
            "title_ambience.hum",
            Ambient,
            spec(
                0.132,
                vec![
                    bed_noise(93, 300.0, BED, 0.5),
                    bed_tone(100.0, BED, 0.8),
                    bed_tone(150.0, BED, 0.4),
                    bed_tone(200.0, BED, 0.15),
                ],
            )
            .looped(OVERLAP),
        ),
        c(
            "title_ambience.drift",
            Ambient,
            spec(
                0.129,
                vec![
                    bed_noise(94, 400.0, BED, 0.5),
                    bed_tone(110.0, BED, 0.8),
                    bed_tone(110.5, BED, 0.3),
                    bed_tone(165.0, BED, 0.3),
                    bed_tone(165.5, BED, 0.1),
                ],
            )
            .looped(OVERLAP),
        ),
        c(
            "editor_room_tone.fan",
            Ambient,
            spec(
                0.117,
                vec![
                    bed_noise(95, 700.0, BED, 1.0),
                    bed_noise(96, 150.0, BED, 1.0),
                ],
            )
            .looped(OVERLAP),
        ),
        c(
            "editor_room_tone.hum",
            Ambient,
            spec(
                0.112,
                vec![
                    bed_noise(97, 250.0, BED, 0.3),
                    bed_tone(120.0, BED, 0.8),
                    bed_tone(240.0, BED, 0.25),
                    bed_tone(360.0, BED, 0.08),
                ],
            )
            .looped(OVERLAP),
        ),
        c(
            "editor_room_tone.air",
            Ambient,
            spec(
                0.101,
                vec![
                    bed_noise(98, 1500.0, BED, 0.7),
                    bed_noise(99, 200.0, BED, 0.8),
                    bed_tone(100.0, BED, 0.08),
                ],
            )
            .looped(OVERLAP),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::synth::{SAMPLE_RATE, render};

    #[test]
    fn beds_loop_without_a_seam() {
        for cand in candidates()
            .into_iter()
            .filter(|c| c.class == SoundClass::Ambient)
        {
            let x = render(&cand.spec, SAMPLE_RATE);
            let seconds = x.len() as f32 / SAMPLE_RATE as f32;
            assert!((4.0..=8.0).contains(&seconds), "{}: {seconds}s", cand.name);
            // The step from the last sample to the first (the seam) is
            // no bigger than the steps inside the bed.
            let steps: Vec<f32> = x.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
            let biggest = steps.iter().cloned().fold(0.0, f32::max);
            let seam = (x[0] - x[x.len() - 1]).abs();
            assert!(
                seam <= biggest,
                "{}: seam {seam}, biggest step {biggest}",
                cand.name
            );
            // And the level just before the seam is that just after it.
            let rms = |s: &[f32]| (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt();
            let k = SAMPLE_RATE as usize / 4;
            let (end, start) = (rms(&x[x.len() - k..]), rms(&x[..k]));
            assert!(
                (end / start).ln().abs() < 0.2,
                "{}: level before the seam {end}, after {start}",
                cand.name
            );
        }
    }
}
