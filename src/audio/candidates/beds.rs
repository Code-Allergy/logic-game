//! Candidates for the two beds: the title's and the editor's. Each is a
//! [`BedRecipe`] played live by `bed::BedGen` (never a loop): dark bands
//! of noise, wide (their own noise on each side), and at most a few soft
//! sines in the key of A (A2 110, C#3 138.6, E3 164.8, A3 220), every
//! layer's level wandering slowly at random (see `docs/audio.md`, "Beds").
//!
//! The recipes' `gain` sets each bed on the Ambient class's loudness
//! target (the report's A-weighted figure of the preview).

use super::Candidate;
use crate::audio::bed::{BedRecipe, NoiseBand, Tone};

/// A drone sine: its level wanders `db` either way and its pitch 0.25%
/// (a few cents), each at its own slow pace.
fn drone(hz: f32, gain: f32, db: f32, seconds: f32) -> Tone {
    Tone::new(hz, gain)
        .level_drift(db, seconds)
        .pitch_drift(0.0025, seconds * 0.8)
}

pub fn candidates() -> Vec<Candidate> {
    vec![
        // ---- the title: calm, a soft low drone with a little air ----
        // A2, E3 and A3 breathing against each other over a warm low
        // wash, and a very faint band of air on top.
        Candidate::bed(
            "title_ambience.drone",
            BedRecipe::new(
                0x7171,
                0.066,
                vec![
                    NoiseBand::new(45.0, 320.0, 0.55)
                        .level_drift(2.5, 9.0)
                        .cutoff_drift(0.15, 13.0),
                    NoiseBand::new(450.0, 1300.0, 0.05)
                        .level_drift(4.0, 7.0)
                        .cutoff_drift(0.15, 11.0),
                ],
                vec![
                    drone(110.0, 0.45, 3.0, 11.0),
                    drone(164.81, 0.2, 4.0, 13.0),
                    drone(220.0, 0.11, 4.0, 9.0),
                ],
            ),
        ),
        // Warmer and sweeter: A2, C#3, E3 (a major chord, low and soft)
        // over a darker wash, no air.
        Candidate::bed(
            "title_ambience.warm",
            BedRecipe::new(
                0x7172,
                0.0805,
                vec![
                    NoiseBand::new(55.0, 260.0, 0.9)
                        .level_drift(2.5, 10.0)
                        .cutoff_drift(0.15, 14.0),
                ],
                vec![
                    drone(110.0, 0.4, 3.0, 12.0),
                    drone(138.59, 0.18, 4.0, 10.0),
                    drone(164.81, 0.18, 4.0, 14.0),
                ],
            ),
        ),
        // Mostly air: a soft wash of noise with a little more on top, and
        // only a faint A3 under it.
        Candidate::bed(
            "title_ambience.air",
            BedRecipe::new(
                0x7173,
                0.052,
                vec![
                    NoiseBand::new(50.0, 450.0, 1.0)
                        .level_drift(3.0, 8.0)
                        .cutoff_drift(0.2, 12.0),
                    NoiseBand::new(400.0, 1400.0, 0.12)
                        .level_drift(4.0, 7.0)
                        .cutoff_drift(0.2, 10.0),
                ],
                vec![drone(220.0, 0.12, 4.0, 12.0)],
            ),
        ),
        // ---- the editor: a quiet room, distant air handling ----
        // A deep body of air with a softer band of the duct above it,
        // and the faintest electrical hum.
        Candidate::bed(
            "editor_room_tone.hvac",
            BedRecipe::new(
                0x5051,
                0.0455,
                vec![
                    NoiseBand::new(60.0, 240.0, 1.0)
                        .level_drift(2.5, 9.0)
                        .cutoff_drift(0.15, 13.0),
                    NoiseBand::new(120.0, 550.0, 0.35)
                        .level_drift(3.0, 7.0)
                        .cutoff_drift(0.2, 11.0),
                ],
                vec![
                    drone(110.0, 0.06, 3.0, 12.0),
                    drone(220.0, 0.025, 3.0, 15.0),
                ],
            ),
        ),
        // Further away: darker still, no hum at all.
        Candidate::bed(
            "editor_room_tone.distant",
            BedRecipe::new(
                0x5052,
                0.057,
                vec![
                    NoiseBand::new(60.0, 200.0, 1.0)
                        .level_drift(3.0, 10.0)
                        .cutoff_drift(0.2, 14.0),
                    NoiseBand::new(100.0, 380.0, 0.3)
                        .level_drift(3.0, 8.0)
                        .cutoff_drift(0.2, 12.0),
                ],
                vec![],
            ),
        ),
        // A warm electrical room: a soft hum (A2 with its octave and
        // fifth) over a quieter wash.
        Candidate::bed(
            "editor_room_tone.hum",
            BedRecipe::new(
                0x5053,
                0.0683,
                vec![
                    NoiseBand::new(60.0, 260.0, 0.6)
                        .level_drift(2.5, 9.0)
                        .cutoff_drift(0.15, 12.0),
                ],
                vec![
                    drone(110.0, 0.3, 2.5, 13.0),
                    drone(164.81, 0.08, 3.0, 11.0),
                    drone(220.0, 0.12, 3.0, 9.0),
                ],
            ),
        ),
    ]
}
