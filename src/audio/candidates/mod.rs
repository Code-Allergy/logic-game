//! Candidate sounds: named specs a sound designer is trying out, not
//! (yet) part of the game.
//!
//! The sound report renders them with `--candidates`, puts the variants
//! of one sound side by side on the audition page (a candidate named
//! `<sound>.<label>` is a variant of `<sound>`), and compares any of them
//! with `--compare`. Once one is chosen, copy its spec into
//! [`SoundId::def`](crate::audio::sounds::SoundId::def), bake, and delete the
//! candidates that lost. See `docs/audio.md`.

mod interface;
mod parts;
mod wiring;

use crate::audio::sounds::SoundClass;
use crate::audio::synth::{Envelope, Filter, Layer, SoundSpec, Sweep, Wave};

/// A spec under consideration.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    /// `<sound>.<label>`: the registered sound it would replace (or the
    /// name it would get), and what tells this variant from the others.
    pub name: &'static str,
    pub class: SoundClass,
    pub spec: SoundSpec,
}

impl Candidate {
    /// The sound this is a variant of: the name up to the first `.`.
    pub fn group(&self) -> &'static str {
        self.name.split('.').next().unwrap_or(self.name)
    }

    /// What tells it from the other variants: the name after the first
    /// `.` (empty when there is none).
    pub fn label(&self) -> &'static str {
        self.name.split_once('.').map_or("", |(_, label)| label)
    }
}

/// The candidates of the moment. These two show the mechanism: softer
/// and brighter takes on the placeholder click.
pub fn candidates() -> Vec<Candidate> {
    let click = |from: f32, to: f32, tau: f32, wave: Wave, cutoff: f32| {
        SoundSpec::new(vec![
            Layer::new(
                wave,
                Sweep::new(from, to),
                Envelope::ExpDecay { attack: 0.001, tau },
                0.045,
            )
            .gain(0.5)
            .filter(Filter::LowPass(cutoff)),
        ])
        .gain(0.3)
    };
    let mut all = vec![
        Candidate {
            name: "ui_click.soft",
            class: SoundClass::UiTick,
            spec: click(900.0, 600.0, 0.010, Wave::Sine, 4000.0),
        },
        Candidate {
            name: "ui_click.bright",
            class: SoundClass::UiTick,
            spec: click(2400.0, 1700.0, 0.006, Wave::Triangle, 9000.0),
        },
    ];
    all.extend(wiring::candidates());
    all.extend(parts::candidates());
    all.extend(interface::candidates());
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::synth::{SAMPLE_RATE, peak, render};

    #[test]
    fn candidates_are_named_and_render() {
        let all = candidates();
        let mut names: Vec<_> = all.iter().map(|c| c.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all.len(), "names are unique");
        for c in &all {
            assert!(!c.group().is_empty() && !c.label().is_empty(), "{}", c.name);
            assert!(
                c.name
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '.'),
                "{} is a file name",
                c.name
            );
            let samples = render(&c.spec, SAMPLE_RATE);
            assert!(!samples.is_empty() && peak(&samples) <= 1.0);
        }
        assert_eq!(all[0].group(), "ui_click");
        assert_eq!(all[0].label(), "soft");
    }
}
