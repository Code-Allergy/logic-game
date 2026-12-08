//! The sounds of the game: their ids ([`SoundId`]) and what each is
//! ([`SoundDef`]: where its samples come from, its bus, class and
//! anti-fatigue limits).
//!
//! The game plays files: `assets/audio/<class>/<name>.wav`
//! ([`SoundId::asset_path`]), kept in Git LFS. A sound with a spec
//! ([`SoundSource::Spec`]) has its file baked from the spec by
//! `cargo run --example sound_report -- --bake`, and a test keeps the two
//! the same; a [`SoundSource::File`] sound is a recorded or hand-made
//! file with no spec. A bed ([`SoundSource::Bed`]) is played live from
//! its recipe (`bed`); its file is a preview, baked the same way.
//!
//! Most sounds are a candidate that was picked ([`SoundId::pick`]): the
//! candidates (`candidates`) hold every variant, and swapping one is a
//! one-line change there and a bake.
//!
//! To add a sound: its line in `sound_ids!`, its pick and its bus and
//! limits ([`SoundId::pick`], `SoundId::mix`) or an arm of
//! [`SoundId::def`], and its file (see `docs/audio.md`).

use super::bed::{BedRecipe, PREVIEW_SECONDS, render_preview};
use super::synth::{Envelope, Filter, Layer, SAMPLE_RATE, SoundSpec, Sweep, Wave, render};
use super::wav::Pcm;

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
    /// Speakers in the player's circuits (the Speaker part): what a
    /// running console or beeper plays. Its own slider and mute, so a
    /// loud machine can be turned down without losing the editing sounds.
    Speakers,
}

impl Bus {
    /// How many buses there are.
    pub const COUNT: usize = 6;

    pub const ALL: [Bus; Bus::COUNT] = [
        Bus::Master,
        Bus::Interface,
        Bus::Circuit,
        Bus::Ambient,
        Bus::Music,
        Bus::Speakers,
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
            Bus::Speakers => "speakers",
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
            Bus::Speakers => "Speakers",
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
    /// The longest a sound of the class should be, in seconds (for a
    /// bed, the longest its preview file should be).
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
            // A bed has no end: its file is a preview (`bed::PREVIEW_SECONDS`).
            SoundClass::Ambient => (-38.0, 30.0, false),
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
    /// A bed, played live by `bed::BedGen` (it never repeats). Its file
    /// is a preview of the generator (`bed::render_preview`), baked like
    /// a spec's, for the report and the audition page; the game does not
    /// load it.
    Bed(BedRecipe),
    /// A recorded or hand-made file: there is nothing to bake.
    File,
}

impl SoundSource {
    /// What its file is baked from: a spec's render (mono) or a bed's
    /// preview (stereo), at [`SAMPLE_RATE`]; `None` for a file-only sound.
    pub fn render(&self) -> Option<Pcm> {
        match self {
            SoundSource::Spec(spec) => Some(Pcm::mono(render(spec, SAMPLE_RATE), SAMPLE_RATE)),
            SoundSource::Bed(recipe) => Some(Pcm {
                channels: 2,
                sample_rate: SAMPLE_RATE,
                samples: render_preview(recipe, PREVIEW_SECONDS),
            }),
            SoundSource::File => None,
        }
    }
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

/// Declares [`SoundId`]: each sound and its name (the name of its file
/// and of its group of candidates).
macro_rules! sound_ids {
    ($($(#[$doc:meta])* $id:ident => $name:literal,)*) => {
        /// The sounds the game can play. `docs/audio.md` has the table of
        /// what triggers each.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum SoundId {
            $($(#[$doc])* $id,)*
        }

        impl SoundId {
            /// How many sounds there are.
            pub const COUNT: usize = [$(SoundId::$id),*].len();

            pub const ALL: [SoundId; SoundId::COUNT] = [$(SoundId::$id),*];

            /// The name in the sound report and its files.
            pub const fn name(self) -> &'static str {
                match self {
                    $(SoundId::$id => $name,)*
                }
            }
        }
    };
}

sound_ids! {
    /// A placeholder tick: nothing in the game plays it (the tests and
    /// the report's examples do).
    UiClick => "ui_click",
    /// A placeholder confirmation, as `UiClick`.
    Confirm => "confirm",
    /// A placeholder refusal, as `UiClick`.
    Error => "error",
    /// The tone a volume slider plays when it is let go.
    Preview => "preview",

    // Wiring.
    /// A wire is dragged out of a pin, or the wire tool takes its source.
    WireStart => "wire_start",
    /// A wire was made.
    WireSnap => "wire_snap",
    /// A wire in hand was dropped on nothing, or cancelled.
    WireCancel => "wire_cancel",
    /// A wire was refused (the pins do not fit).
    WireRefused => "wire_refused",
    /// A wire was deleted.
    WireDelete => "wire_delete",

    // The simulation's transport.
    SimRun => "sim_run",
    SimPause => "sim_pause",
    SimStep => "sim_step",
    SimReset => "sim_reset",
    /// The player switched an input on (or set a bus to a non-zero value).
    InputOn => "input_on",
    /// The player switched an input off.
    InputOff => "input_off",

    // Parts and the selection.
    PartPlace => "part_place",
    /// A part starts to move under the pointer.
    PartPickup => "part_pickup",
    /// A moved part is let go.
    PartDrop => "part_drop",
    PartDelete => "part_delete",
    /// One hit of the short cascade several parts deleted at once make
    /// (`cues::Sfx::parts_deleted`).
    PartDeleteMany => "part_delete_many",
    Select => "select",
    /// A selection box took parts.
    BoxSelect => "box_select",
    /// Not triggered: the game has no clipboard yet.
    Copy => "copy",
    /// Not triggered: the game has no clipboard yet.
    Paste => "paste",
    Undo => "undo",
    Redo => "redo",
    /// Undo or redo with nothing left to undo or redo.
    UndoEmpty => "undo_empty",

    // The interface.
    /// A button that makes no sound of its own.
    ButtonClick => "button_click",
    ButtonHover => "button_hover",
    /// The Library drawer opens.
    PanelOpen => "panel_open",
    PanelClose => "panel_close",
    SaveOk => "save_ok",
    /// A toast that says something was refused or failed.
    ToastError => "toast_error",
    /// A toast that is a notice.
    ToastWarning => "toast_warning",
    /// The title screen appears.
    TitleAppear => "title_appear",
    MenuHover => "menu_hover",
    MenuClick => "menu_click",
    MenuBack => "menu_back",
    /// From the title into the game.
    StartTransition => "start_transition",
    /// A slider or a number box changed.
    SliderTick => "slider_tick",
    ToggleOn => "toggle_on",
    ToggleOff => "toggle_off",

    // The circuit at work and a check's result.
    /// A tick of the running simulation at a low rate (`clock`).
    ClockTick => "clock_tick",
    /// The tick after a tick: the same click, duller.
    ClockTock => "clock_tock",
    /// One grain of the relay chatter heard above about 15 ticks a second.
    RelayChatter => "relay_chatter",
    /// The player's check of a challenge passed.
    CheckPass => "check_pass",
    /// The player's check of a challenge did not pass.
    CheckFail => "check_fail",

    // Beds: generated live, played by `ambience` (not by `PlaySound`).
    TitleAmbience => "title_ambience",
    EditorRoomTone => "editor_room_tone",
}

impl SoundId {
    pub const fn index(self) -> usize {
        self as usize
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|id| id.name() == name)
    }

    /// The candidate the sound is baked from (`<sound>.<label>`, in
    /// `candidates`); `None` for a sound whose spec is written out in
    /// [`SoundId::def`].
    ///
    /// **To try another variant, change its label here and bake**
    /// (`cargo run --example sound_report -- --bake`): the file is
    /// rewritten in place, nothing else changes.
    pub const fn pick(self) -> Option<&'static str> {
        Some(match self {
            SoundId::UiClick | SoundId::Confirm | SoundId::Error | SoundId::Preview => return None,
            SoundId::WireStart => "wire_start.chirp",
            SoundId::WireSnap => "wire_snap.pair",
            SoundId::WireCancel => "wire_cancel.fall",
            SoundId::WireRefused => "wire_refused.dull",
            SoundId::WireDelete => "wire_delete.swish",
            SoundId::SimRun => "sim_run.rise",
            SoundId::SimPause => "sim_pause.settle",
            SoundId::SimStep => "sim_step.tock",
            SoundId::SimReset => "sim_reset.drop",
            SoundId::InputOn => "input_on.click",
            SoundId::InputOff => "input_off.click",
            SoundId::PartPlace => "part_place.tock",
            SoundId::PartPickup => "part_pickup.pluck",
            SoundId::PartDrop => "part_drop.pluck",
            SoundId::PartDelete => "part_delete.crumple",
            SoundId::PartDeleteMany => "part_delete_many.hit",
            SoundId::Select => "select.tick",
            SoundId::BoxSelect => "box_select.sweep",
            SoundId::Copy => "copy.blips",
            SoundId::Paste => "paste.blips",
            SoundId::Undo => "undo.sweep",
            SoundId::Redo => "redo.sweep",
            SoundId::UndoEmpty => "undo_empty.dull",
            SoundId::ButtonClick => "button_click.knock",
            SoundId::ButtonHover => "button_hover.sine",
            SoundId::PanelOpen => "panel_open.whoosh",
            SoundId::PanelClose => "panel_close.whoosh",
            SoundId::SaveOk => "save_ok.warm",
            SoundId::ToastError => "toast_error.minor",
            SoundId::ToastWarning => "toast_warning.tap",
            SoundId::TitleAppear => "title_appear.bloom",
            SoundId::MenuHover => "menu_hover.sine",
            SoundId::MenuClick => "menu_click.wood",
            SoundId::MenuBack => "menu_back.wood",
            SoundId::StartTransition => "start_transition.sweep",
            SoundId::SliderTick => "slider_tick.tick",
            SoundId::ToggleOn => "toggle_on.knock",
            SoundId::ToggleOff => "toggle_off.knock",
            SoundId::ClockTick => "clock_tick.relay",
            SoundId::ClockTock => "clock_tock.relay",
            SoundId::RelayChatter => "relay_chatter.relay",
            SoundId::CheckPass => "check_pass.chime",
            SoundId::CheckFail => "check_fail.settle",
            SoundId::TitleAmbience => "title_ambience.drone",
            SoundId::EditorRoomTone => "editor_room_tone.hvac",
        })
    }

    /// The bus and the anti-fatigue limits of a picked sound: how much
    /// each play varies, how many play at once and how soon it may play
    /// again, by how often the thing it marks happens.
    fn mix(self) -> (Bus, Fatigue) {
        // (pitch in semitones, gain in dB, voices, seconds between plays)
        let limits = |pitch_semitones, gain_db, max_voices, min_interval| Fatigue {
            pitch_semitones,
            gain_db,
            max_voices,
            min_interval,
            steal: Steal::Oldest,
        };
        match self {
            // Wiring: often, a few in a row.
            SoundId::WireStart => (Bus::Circuit, limits(0.5, 1.5, 2, 0.05)),
            SoundId::WireSnap => (Bus::Circuit, limits(0.4, 1.0, 3, 0.04)),
            SoundId::WireCancel => (Bus::Circuit, limits(0.4, 1.5, 2, 0.06)),
            SoundId::WireRefused => (Bus::Circuit, limits(0.2, 0.5, 1, 0.15)),
            SoundId::WireDelete => (Bus::Circuit, limits(0.6, 1.5, 2, 0.05)),
            // The transport: one at a time, the same each time; Step may
            // be clicked fast.
            SoundId::SimRun | SoundId::SimPause => (Bus::Circuit, limits(0.0, 0.5, 1, 0.1)),
            SoundId::SimStep => (Bus::Circuit, limits(0.3, 1.0, 2, 0.03)),
            SoundId::SimReset => (Bus::Circuit, limits(0.0, 0.5, 1, 0.15)),
            // Inputs: keys bound to inputs can be played like a keyboard.
            SoundId::InputOn | SoundId::InputOff => (Bus::Circuit, limits(0.3, 1.0, 3, 0.02)),
            // Parts.
            SoundId::PartPlace => (Bus::Circuit, limits(0.5, 1.5, 3, 0.04)),
            SoundId::PartPickup | SoundId::PartDrop => (Bus::Circuit, limits(0.5, 1.5, 2, 0.05)),
            SoundId::PartDelete => (Bus::Circuit, limits(0.4, 1.0, 2, 0.05)),
            // The cascade sets each hit's pitch and gain itself.
            SoundId::PartDeleteMany => (Bus::Circuit, limits(0.25, 0.5, 5, 0.02)),
            SoundId::Select => (Bus::Circuit, limits(0.6, 2.0, 2, 0.03)),
            SoundId::BoxSelect => (Bus::Circuit, limits(0.3, 1.0, 1, 0.1)),
            SoundId::Copy | SoundId::Paste => (Bus::Circuit, limits(0.2, 1.0, 1, 0.1)),
            SoundId::Undo | SoundId::Redo => (Bus::Circuit, limits(0.3, 1.0, 2, 0.05)),
            SoundId::UndoEmpty => (Bus::Circuit, limits(0.2, 0.5, 1, 0.12)),
            // The interface. Clicks and hovers are the most frequent
            // sounds of all: the widest variation.
            SoundId::ButtonClick => (Bus::Interface, limits(0.6, 2.0, 2, 0.04)),
            SoundId::ButtonHover | SoundId::MenuHover => {
                (Bus::Interface, limits(0.8, 3.0, 1, 0.07))
            }
            SoundId::PanelOpen | SoundId::PanelClose => (Bus::Interface, limits(0.3, 1.0, 1, 0.1)),
            SoundId::SaveOk => (Bus::Interface, limits(0.15, 0.5, 1, 0.2)),
            SoundId::ToastError => (Bus::Interface, limits(0.0, 0.0, 1, 0.25)),
            SoundId::ToastWarning => (Bus::Interface, limits(0.2, 0.5, 1, 0.2)),
            SoundId::TitleAppear => (Bus::Interface, limits(0.0, 0.0, 1, 1.0)),
            SoundId::MenuClick | SoundId::MenuBack => (Bus::Interface, limits(0.3, 1.0, 2, 0.05)),
            SoundId::StartTransition => (Bus::Interface, limits(0.0, 0.0, 1, 0.5)),
            // A dragged slider changes every frame: a tick about every
            // 50 ms.
            SoundId::SliderTick => (Bus::Interface, limits(0.8, 2.5, 2, 0.05)),
            SoundId::ToggleOn | SoundId::ToggleOff => (Bus::Interface, limits(0.4, 1.5, 2, 0.04)),
            // The clock's sounds are played by `clock::ClockGen`, which
            // varies them itself; the limits are for a request by hand.
            SoundId::ClockTick | SoundId::ClockTock => (Bus::Circuit, limits(0.4, 1.5, 4, 0.0)),
            SoundId::RelayChatter => (Bus::Circuit, limits(1.0, 3.0, 8, 0.0)),
            // A check is clicked a few times a minute at most.
            SoundId::CheckPass => (Bus::Interface, limits(0.0, 0.0, 1, 0.5)),
            SoundId::CheckFail => (Bus::Interface, limits(0.0, 0.0, 1, 0.5)),
            // Beds are played by `ambience`, one at a time, unvaried.
            SoundId::TitleAmbience | SoundId::EditorRoomTone => (
                Bus::Ambient,
                Fatigue {
                    max_voices: 1,
                    ..Fatigue::NONE
                },
            ),
            SoundId::UiClick | SoundId::Confirm | SoundId::Error | SoundId::Preview => {
                (Bus::Interface, Fatigue::NONE)
            }
        }
    }

    /// Whether the sound is a bed: played live by the ambience
    /// (`bed::BedGen`), not a one-shot.
    pub fn is_bed(self) -> bool {
        matches!(self, SoundId::TitleAmbience | SoundId::EditorRoomTone)
    }

    /// The definition of the sound: a picked candidate's spec and class
    /// with the sound's bus and limits ([`SoundId::pick`]), or, for the
    /// placeholders and the preview, a spec written out here.
    pub fn def(self) -> SoundDef {
        if let Some(name) = self.pick() {
            let candidate = super::candidates::find(name)
                .unwrap_or_else(|| panic!("{self:?} picks {name}, which is not a candidate"));
            let (bus, fatigue) = self.mix();
            return SoundDef {
                source: candidate.source.clone(),
                class: candidate.class,
                bus,
                fatigue,
            };
        }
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
            _ => unreachable!("{self:?} is neither picked nor written out"),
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
            SoundSource::Bed(_) | SoundSource::File => None,
        }
    }

    /// The recipe of a bed.
    pub fn bed(&self) -> Option<&BedRecipe> {
        match &self.source {
            SoundSource::Bed(recipe) => Some(recipe),
            SoundSource::Spec(_) | SoundSource::File => None,
        }
    }

    /// What the file is baked from, rendered now ([`SoundSource::render`]);
    /// `None` for a file-only sound.
    pub fn render(&self) -> Option<Pcm> {
        self.source.render()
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
            let Some(pcm) = def.render() else { continue };
            assert_eq!(def.render().as_ref(), Some(&pcm), "{id:?} is deterministic");
            let s = &pcm.samples;
            assert!(!s.is_empty(), "{id:?}");
            assert!(s.iter().all(|v| v.is_finite()), "{id:?}");
            let peak = peak(s);
            assert!(peak <= 1.0 && peak > 0.02, "{id:?}: peak {peak}");
            // A bed is generated live; its file is a stereo preview. Every
            // other sound is a mono one-shot. Either way it starts near
            // zero and ends at zero (a bed's preview is faded).
            assert_eq!(id.is_bed(), def.bed().is_some(), "{id:?}");
            assert_eq!(pcm.channels, if id.is_bed() { 2 } else { 1 }, "{id:?}");
            assert_eq!(pcm.sample_rate, SAMPLE_RATE);
            assert!(
                def.spec().is_none_or(|spec| spec.loop_overlap == 0.0),
                "{id:?}: no sound of the game is a looped clip"
            );
            for side in s.iter().take(usize::from(pcm.channels)) {
                assert!(side.abs() < 0.02, "{id:?} starts near zero");
            }
            for side in s.iter().rev().take(usize::from(pcm.channels)) {
                assert_eq!(*side, 0.0, "{id:?} ends at zero");
            }
            let target = def.class.target();
            let seconds = pcm.seconds();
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
        for id in [
            SoundId::Confirm,
            SoundId::Error,
            SoundId::Preview,
            SoundId::SaveOk,
            SoundId::ToastError,
            SoundId::WireRefused,
        ] {
            assert!(kept.contains(&id), "{id:?} is kept");
        }
        // The frequent small sounds and the beds are what it takes away.
        for id in [
            SoundId::UiClick,
            SoundId::ButtonClick,
            SoundId::ButtonHover,
            SoundId::MenuHover,
            SoundId::SliderTick,
            SoundId::Select,
            SoundId::TitleAppear,
            SoundId::TitleAmbience,
            SoundId::EditorRoomTone,
        ] {
            assert!(!kept.contains(&id), "{id:?} is dropped");
        }
    }

    /// A picked sound is one of its own candidates, on a bus that suits
    /// it; the written-out ones are the placeholders and the preview.
    #[test]
    fn every_pick_is_a_candidate_of_its_sound() {
        let mut written_out = Vec::new();
        for id in SoundId::ALL {
            let Some(name) = id.pick() else {
                written_out.push(id);
                continue;
            };
            let candidate = crate::audio::candidates::find(name)
                .unwrap_or_else(|| panic!("{id:?} picks {name}, which is not a candidate"));
            assert_eq!(candidate.group(), id.name(), "{id:?} picks {name}");
            let def = id.def();
            assert_eq!(def.source, candidate.source);
            assert_eq!(def.class, candidate.class);
            assert_eq!(
                def.bus == Bus::Ambient,
                def.class == SoundClass::Ambient,
                "{id:?}: beds, and only beds, are on the Ambient bus"
            );
            assert_eq!(id.is_bed(), def.class == SoundClass::Ambient, "{id:?}");
        }
        assert_eq!(
            written_out,
            [
                SoundId::UiClick,
                SoundId::Confirm,
                SoundId::Error,
                SoundId::Preview
            ]
        );
    }
}
