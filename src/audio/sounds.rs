//! The sounds of the game: their ids ([`SoundId`]) and what each is
//! ([`SoundDef`]: where its samples come from, its bus, class and
//! anti-fatigue limits).
//!
//! The game plays files: `assets/audio/<class>/<name>.wav`
//! ([`SoundId::asset_path`]), kept in Git LFS. A sound with a spec
//! ([`SoundSource::Spec`]) has its file baked from the spec by
//! `cargo run --example sound_report -- --bake`, and a test keeps the two
//! the same; a [`SoundSource::File`] sound is a recorded or hand-made
//! file with no spec.
//!
//! To add a sound: a variant of [`SoundId`] (and its entry in
//! [`SoundId::ALL`] and [`SoundId::name`]), an arm of [`SoundId::def`],
//! and its file (see `docs/audio.md`).

use super::synth::{Envelope, Filter, Layer, SAMPLE_RATE, SoundSpec, Sweep, Wave, render};

/// A volume bus. Every sound plays on one; [`Bus::Master`] scales them
/// all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bus {
    /// Scales every other bus. A sound played directly on it (the Master
    /// slider's preview) is scaled by the master volume alone.
    Master,
    /// Buttons, panels, confirmations and errors.
    Interface,
    /// The circuit: parts, wires, signals.
    Circuit,
    /// Background beds.
    Ambient,
    /// Background music. Nothing plays on it yet; it has its slider so
    /// the setting is there when music arrives.
    Music,
}

impl Bus {
    /// How many buses there are.
    pub const COUNT: usize = 5;

    pub const ALL: [Bus; Bus::COUNT] = [
        Bus::Master,
        Bus::Interface,
        Bus::Circuit,
        Bus::Ambient,
        Bus::Music,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    /// The name in the settings file and the report.
    pub const fn name(self) -> &'static str {
        match self {
            Bus::Master => "master",
            Bus::Interface => "interface",
            Bus::Circuit => "circuit",
            Bus::Ambient => "ambient",
            Bus::Music => "music",
        }
    }

    /// The label in the settings panel.
    pub const fn label(self) -> &'static str {
        match self {
            Bus::Master => "Master",
            Bus::Interface => "Interface",
            Bus::Circuit => "Circuit",
            Bus::Ambient => "Ambient",
            Bus::Music => "Music",
        }
    }
}

/// What kind of sound it is. The class decides whether "Reduce sound"
/// keeps it ([`SoundClass::essential`]) and what loudness and length the
/// sound report expects of it ([`SoundClass::target`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SoundClass {
    /// A button, a toggle, a hover: frequent and tiny.
    UiTick,
    /// Something the player did took effect (saved, placed, applied).
    UiConfirm,
    /// Something the player did was refused or failed.
    Error,
    /// A level solved, a goal met.
    Reward,
    /// The circuit at work (driven from `SimActivity`).
    Circuit,
    /// A background bed.
    Ambient,
}

/// What the sound report expects of a class (and what a sound designer
/// aims for). The one table of loudness and length targets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClassTarget {
    /// The A-weighted loudness to aim for, in dBFS, of the sound as
    /// rendered (before any bus volume): see
    /// `analysis::metrics::Metrics::loudness_db`.
    pub loudness_db: f32,
    /// How far from `loudness_db` a sound may be before the report warns.
    pub tolerance_db: f32,
    /// The longest a sound of the class should be, in seconds.
    pub max_seconds: f32,
    /// Kept when "Reduce sound" is on.
    pub essential: bool,
}

impl SoundClass {
    pub const ALL: [SoundClass; 6] = [
        SoundClass::UiTick,
        SoundClass::UiConfirm,
        SoundClass::Error,
        SoundClass::Reward,
        SoundClass::Circuit,
        SoundClass::Ambient,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            SoundClass::UiTick => "ui_tick",
            SoundClass::UiConfirm => "ui_confirm",
            SoundClass::Error => "error",
            SoundClass::Reward => "reward",
            SoundClass::Circuit => "circuit",
            SoundClass::Ambient => "ambient",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.name() == name)
    }

    /// The class's targets: the table the report's warnings and the
    /// "Reduce sound" filter read.
    pub const fn target(self) -> ClassTarget {
        let (loudness_db, max_seconds, essential) = match self {
            SoundClass::UiTick => (-30.0, 0.08, false),
            SoundClass::UiConfirm => (-24.0, 0.35, true),
            SoundClass::Error => (-22.0, 0.45, true),
            SoundClass::Reward => (-20.0, 1.5, false),
            SoundClass::Circuit => (-32.0, 0.25, false),
            SoundClass::Ambient => (-38.0, 10.0, false),
        };
        ClassTarget {
            loudness_db,
            tolerance_db: 3.0,
            max_seconds,
            essential,
        }
    }

    /// Kept when "Reduce sound" is on.
    pub const fn essential(self) -> bool {
        self.target().essential
    }
}

/// Which playing voice gives way when a sound is already at its limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Steal {
    /// The one that started first.
    Oldest,
    /// The one played at the lowest gain (the oldest of equals).
    Quietest,
}

/// The anti-fatigue limits of a sound (applied by `policy::VoicePolicy`
/// and the player).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fatigue {
    /// Each play is shifted in pitch by a random amount within this many
    /// semitones, up or down.
    pub pitch_semitones: f32,
    /// Each play is made quieter by a random amount up to this many dB
    /// (never louder).
    pub gain_db: f32,
    /// How many of this sound may play at once; one more steals a voice.
    pub max_voices: u8,
    /// A request sooner than this many seconds after the last one played
    /// is dropped.
    pub min_interval: f32,
    pub steal: Steal,
}

impl Fatigue {
    /// No variation, four voices, no retrigger limit.
    pub const NONE: Fatigue = Fatigue {
        pitch_semitones: 0.0,
        gain_db: 0.0,
        max_voices: 4,
        min_interval: 0.0,
        steal: Steal::Oldest,
    };
}

/// Where a sound's file comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum SoundSource {
    /// Baked from this spec (`sound_report --bake`); the committed file
    /// must equal a fresh render.
    Spec(SoundSpec),
    /// A recorded or hand-made file: there is nothing to bake.
    File,
}

/// Everything about one sound.
#[derive(Debug, Clone, PartialEq)]
pub struct SoundDef {
    pub source: SoundSource,
    pub class: SoundClass,
    /// The bus it plays on unless the request names another.
    pub bus: Bus,
    pub fatigue: Fatigue,
}

/// The sounds the game can play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SoundId {
    /// A button or toggle.
    UiClick,
    /// An action took effect.
    Confirm,
    /// An action was refused.
    Error,
    /// The tone a volume slider plays when it is let go.
    Preview,
}

impl SoundId {
    pub const ALL: [SoundId; 4] = [
        SoundId::UiClick,
        SoundId::Confirm,
        SoundId::Error,
        SoundId::Preview,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    /// The name in the sound report and its files.
    pub const fn name(self) -> &'static str {
        match self {
            SoundId::UiClick => "ui_click",
            SoundId::Confirm => "confirm",
            SoundId::Error => "error",
            SoundId::Preview => "preview",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|id| id.name() == name)
    }

    /// The definition of the sound. These four are placeholders: they
    /// exist to exercise the plumbing and will be tuned by ear.
    pub fn def(self) -> SoundDef {
        match self {
            SoundId::UiClick => SoundDef {
                source: SoundSource::Spec(
                    SoundSpec::new(vec![
                        Layer::new(
                            Wave::Triangle,
                            Sweep::new(1500.0, 950.0),
                            Envelope::ExpDecay {
                                attack: 0.001,
                                tau: 0.008,
                            },
                            0.045,
                        )
                        .gain(0.5),
                        Layer::new(
                            Wave::Noise { seed: 11 },
                            Sweep::fixed(0.0),
                            Envelope::ExpDecay {
                                attack: 0.0005,
                                tau: 0.002,
                            },
                            0.012,
                        )
                        .gain(0.12)
                        .filter(Filter::LowPass(6000.0)),
                    ])
                    .gain(0.3),
                ),
                class: SoundClass::UiTick,
                bus: Bus::Interface,
                fatigue: Fatigue {
                    pitch_semitones: 0.6,
                    gain_db: 2.0,
                    max_voices: 2,
                    min_interval: 0.04,
                    steal: Steal::Oldest,
                },
            },
            SoundId::Confirm => SoundDef {
                // Two rising notes, a fifth apart.
                source: SoundSource::Spec(
                    SoundSpec::new(vec![
                        note(Wave::Sine, 660.0, 0.0, 0.16, 0.045),
                        note(Wave::Triangle, 660.0, 0.0, 0.16, 0.045).gain(0.25),
                        note(Wave::Sine, 990.0, 0.085, 0.22, 0.06),
                        note(Wave::Triangle, 990.0, 0.085, 0.22, 0.06).gain(0.25),
                    ])
                    .gain(0.2),
                ),
                class: SoundClass::UiConfirm,
                bus: Bus::Interface,
                fatigue: Fatigue {
                    pitch_semitones: 0.15,
                    gain_db: 1.0,
                    max_voices: 2,
                    min_interval: 0.12,
                    steal: Steal::Oldest,
                },
            },
            SoundId::Error => SoundDef {
                // Two low falling notes, softened.
                source: SoundSource::Spec(
                    SoundSpec::new(vec![
                        Layer::new(
                            Wave::Square,
                            Sweep::new(233.0, 220.0),
                            Envelope::ExpDecay {
                                attack: 0.004,
                                tau: 0.05,
                            },
                            0.15,
                        )
                        .gain(0.5)
                        .filter(Filter::LowPass(1400.0)),
                        Layer::new(
                            Wave::Square,
                            Sweep::new(185.0, 165.0),
                            Envelope::ExpDecay {
                                attack: 0.004,
                                tau: 0.07,
                            },
                            0.22,
                        )
                        .gain(0.5)
                        .delay(0.13)
                        .filter(Filter::LowPass(1400.0)),
                    ])
                    .gain(0.95),
                ),
                class: SoundClass::Error,
                bus: Bus::Interface,
                fatigue: Fatigue {
                    pitch_semitones: 0.0,
                    gain_db: 0.0,
                    max_voices: 1,
                    min_interval: 0.25,
                    steal: Steal::Oldest,
                },
            },
            SoundId::Preview => SoundDef {
                source: SoundSource::Spec(
                    SoundSpec::new(vec![
                        note(Wave::Sine, 880.0, 0.0, 0.22, 0.06),
                        note(Wave::Triangle, 880.0, 0.0, 0.22, 0.06).gain(0.2),
                    ])
                    .gain(0.22),
                ),
                // A confirmation of the setting: "Reduce sound" keeps it,
                // or the sliders would have nothing to show.
                class: SoundClass::UiConfirm,
                bus: Bus::Interface,
                fatigue: Fatigue {
                    max_voices: 1,
                    min_interval: 0.05,
                    ..Fatigue::NONE
                },
            },
        }
    }
}

/// A plucked note: a short attack and an exponential decay.
fn note(wave: Wave, hz: f32, delay: f32, length: f32, tau: f32) -> Layer {
    Layer::new(
        wave,
        Sweep::fixed(hz),
        Envelope::ExpDecay { attack: 0.004, tau },
        length,
    )
    .delay(delay)
}

impl SoundDef {
    /// The spec the file is baked from, if there is one.
    pub fn spec(&self) -> Option<&SoundSpec> {
        match &self.source {
            SoundSource::Spec(spec) => Some(spec),
            SoundSource::File => None,
        }
    }

    /// A fresh render of the spec (mono, [`SAMPLE_RATE`]); `None` for a
    /// file-only sound.
    pub fn render(&self) -> Option<Vec<f32>> {
        self.spec().map(|spec| render(spec, SAMPLE_RATE))
    }
}

/// The folder of the sound files, inside the assets folder.
pub const AUDIO_DIR: &str = "audio";

/// The path of a sound's file inside the assets folder:
/// `audio/<class>/<name>.wav`.
pub fn asset_path(class: SoundClass, name: &str) -> String {
    format!("{AUDIO_DIR}/{}/{name}.wav", class.name())
}

impl SoundId {
    /// The sound's file, inside the assets folder.
    pub fn asset_path(self) -> String {
        asset_path(self.def().class, self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::synth::peak;

    #[test]
    fn ids_and_names_line_up() {
        for (i, id) in SoundId::ALL.into_iter().enumerate() {
            assert_eq!(id.index(), i);
            assert_eq!(SoundId::from_name(id.name()), Some(id));
        }
        for (i, bus) in Bus::ALL.into_iter().enumerate() {
            assert_eq!(bus.index(), i);
        }
        for class in SoundClass::ALL {
            assert_eq!(SoundClass::from_name(class.name()), Some(class));
        }
        assert_eq!(SoundId::from_name("nope"), None);
        assert_eq!(SoundId::UiClick.asset_path(), "audio/ui_tick/ui_click.wav");
        assert_eq!(SoundId::Error.asset_path(), "audio/error/error.wav");
    }

    #[test]
    fn every_spec_renders_cleanly() {
        for id in SoundId::ALL {
            let def = id.def();
            let Some(s) = def.render() else { continue };
            assert_eq!(def.render().as_ref(), Some(&s), "{id:?} is deterministic");
            assert!(!s.is_empty(), "{id:?}");
            assert!(s.iter().all(|v| v.is_finite()), "{id:?}");
            let peak = peak(&s);
            assert!(peak <= 1.0 && peak > 0.02, "{id:?}: peak {peak}");
            assert_eq!(*s.last().unwrap(), 0.0, "{id:?} ends at zero");
            assert!(s[0].abs() < 0.02, "{id:?} starts near zero");
            let target = def.class.target();
            let seconds = s.len() as f32 / SAMPLE_RATE as f32;
            assert!(
                seconds <= target.max_seconds,
                "{id:?} is {seconds} s, its class allows {}",
                target.max_seconds
            );
            assert!(def.fatigue.max_voices >= 1, "{id:?}");
            assert_ne!(def.bus, Bus::Master, "{id:?}: a sound belongs to a bus");
        }
    }

    #[test]
    fn reduce_sound_keeps_confirmations_and_errors() {
        let essential: Vec<_> = SoundClass::ALL
            .into_iter()
            .filter(|c| c.essential())
            .collect();
        assert_eq!(essential, [SoundClass::UiConfirm, SoundClass::Error]);
        let kept: Vec<_> = SoundId::ALL
            .into_iter()
            .filter(|id| id.def().class.essential())
            .collect();
        assert_eq!(kept, [SoundId::Confirm, SoundId::Error, SoundId::Preview]);
    }
}
