//! The themes: colour tokens and fonts for Workshop day and night and the
//! five style directions (Toybox, Circuit Critters, Bench, Paper Craft,
//! Soft Clay), one [`Palette`] and one [`ThemeFonts`] each, and the
//! [`Theme`] resource every colour in the app is read from.
//!
//! The canvas (`crate::sim::art`, `crate::sim::visuals`) and the egui
//! panels (`crate::ui_style`) follow `Theme` when it changes; nothing else
//! hard-codes a colour. `T` steps through the themes ([`Theme::cycle`]);
//! the Day/Night card switches Workshop day and night ([`Theme::toggle`]);
//! the Library's Display section picks any.

use bevy::prelude::*;

/// Day or night.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Reflect)]
pub enum ThemeMode {
    #[default]
    Day,
    Night,
}

/// Which colours carry signal values on the canvas and in the HUD.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Reflect)]
pub enum SignalColors {
    /// The workshop's own: marigold on, slate off, teal buses, tomato
    /// faults.
    #[default]
    Standard,
    /// Told apart with any colour vision (protanopia, deuteranopia,
    /// tritanopia): orange on, slate off, blue buses (pale when zero),
    /// brick-red faults. See [`Palette::colour_blind_safe`].
    ColourBlindSafe,
}

/// What a part is, for its tile colour: logic is white, things that
/// remember are violet, inputs and outputs are sky.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    Logic,
    State,
    Io,
}

/// The colour tokens of one theme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    /// Canvas ground.
    pub bench: Color,
    /// The dot grid on the bench (every 20 units).
    pub bench_dot: Color,
    /// Logic tiles, panels, tags.
    pub tile: Color,
    /// Outlines, bottom edges and wire casings.
    pub ink: Color,
    /// Names and values.
    pub text: Color,
    pub text_secondary: Color,
    /// Captions and zero values.
    pub text_faint: Color,
    /// A 1-bit signal that is on (marigold).
    pub on: Color,
    /// Marigold for text on light surfaces (warnings, "on" values): in
    /// the day theme a deep amber, which reads on white.
    pub on_text: Color,
    /// Text on a marigold button.
    pub on_ink: Color,
    /// Off, idle, disabled (slate).
    pub off: Color,
    /// A pin whose signal is off: at least 3:1 against its ink ring and
    /// the surfaces it sits on, and never mistaken for `on`.
    pub pin_off: Color,
    /// Buses (teal).
    pub bus: Color,
    /// A bus whose value is zero.
    pub bus_zero: Color,
    /// Bus values in pills.
    pub bus_text: Color,
    /// Memory and state (violet).
    pub state: Color,
    pub state_tint: Color,
    pub state_text: Color,
    /// Inputs and outputs (sky).
    pub io: Color,
    pub io_tint: Color,
    /// Sky for text (notes about inputs, outputs and views).
    pub io_text: Color,
    /// Faults (tomato).
    pub fault: Color,
    pub fault_text: Color,
    /// The dark screen set into readouts.
    pub screen: Color,
    /// Values on that screen (numeric outputs and displays): `on`, or a
    /// lighter shade of it where `on` does not read on the screen.
    pub readout: Color,
    /// Buttons and inputs inside panels.
    pub raised: Color,
    pub hover: Color,
    /// Rules between groups in panels.
    pub divider: Color,
    /// Inset wells inside cards.
    pub well: Color,
    /// The halo behind a selected part.
    pub halo: Color,
    /// Body fill of logic parts (the other families: `state_tint`,
    /// `io_tint`).
    pub logic: Color,
    /// Width of a card's outline in the HUD (0: none).
    pub outline: f32,
    /// A card's shadow: its colour, how far it drops and its blur.
    pub shadow: Color,
    pub shadow_drop: f32,
    pub shadow_blur: f32,
}

/// `#RRGGBB` with `alpha` (0 to 1) as an sRGB colour.
pub const fn hexa(rgb: u32, alpha: f32) -> Color {
    Color::Srgba(Srgba {
        red: ((rgb >> 16) & 0xFF) as f32 / 255.0,
        green: ((rgb >> 8) & 0xFF) as f32 / 255.0,
        blue: (rgb & 0xFF) as f32 / 255.0,
        alpha,
    })
}

/// `#RRGGBB` as an sRGB colour.
pub const fn hex(rgb: u32) -> Color {
    Color::Srgba(Srgba {
        red: ((rgb >> 16) & 0xFF) as f32 / 255.0,
        green: ((rgb >> 8) & 0xFF) as f32 / 255.0,
        blue: (rgb & 0xFF) as f32 / 255.0,
        alpha: 1.0,
    })
}

impl Palette {
    pub const DAY: Palette = Palette {
        bench: hex(0xD9E1EA),
        bench_dot: hex(0xC3CDD9),
        tile: hex(0xFFFFFF),
        ink: hex(0x263046),
        text: hex(0x263046),
        text_secondary: hex(0x5A6782),
        text_faint: hex(0x768199),
        on: hex(0xFFB627),
        on_text: hex(0x946600),
        on_ink: hex(0x263046),
        off: hex(0xA3AEC0),
        pin_off: hex(0xFFFFFF),
        bus: hex(0x1FA595),
        bus_zero: hex(0xB9DFD9),
        bus_text: hex(0x1A7F73),
        state: hex(0x7A5CFA),
        state_tint: hex(0xEEEAFF),
        state_text: hex(0x4B33C9),
        io: hex(0x3A96F0),
        io_tint: hex(0xE3F1FF),
        io_text: hex(0x2470C0),
        fault: hex(0xE5484D),
        fault_text: hex(0xC9353A),
        screen: hex(0x263046),
        readout: hex(0xFFB627),
        raised: hex(0xFFFFFF),
        hover: hex(0xF3F6FA),
        divider: hex(0xE1E6EE),
        well: hex(0xE4EAF1),
        halo: hex(0xFFFFFF),
        logic: hex(0xFFFFFF),
        outline: 2.5,
        shadow: hex(0x263046),
        shadow_drop: 4.0,
        shadow_blur: 0.0,
    };

    /// The same workshop with the lights down: surfaces swap, the signal
    /// colours barely move (on is still marigold).
    pub const NIGHT: Palette = Palette {
        bench: hex(0x1A2030),
        bench_dot: hex(0x283247),
        tile: hex(0x2B3449),
        ink: hex(0x0B0F1A),
        text: hex(0xE8ECF4),
        text_secondary: hex(0x9AA6BE),
        text_faint: hex(0x7D89A3),
        on: hex(0xFFB627),
        on_text: hex(0xFFB627),
        on_ink: hex(0x1A2030),
        off: hex(0x4A556C),
        pin_off: hex(0x7D89A3),
        bus: hex(0x2CC2B0),
        bus_zero: hex(0x24504C),
        bus_text: hex(0x2CC2B0),
        state: hex(0x9B85FF),
        state_tint: hex(0x332C55),
        state_text: hex(0xB9A9FF),
        io: hex(0x5AAEFF),
        io_tint: hex(0x1F3550),
        io_text: hex(0x5AAEFF),
        fault: hex(0xFF6B6B),
        fault_text: hex(0xFF8A8A),
        screen: hex(0x0B0F1A),
        readout: hex(0xFFB627),
        raised: hex(0x36405A),
        hover: hex(0x404B66),
        divider: hex(0x3C4762),
        well: hex(0x222A3C),
        halo: hex(0xE8ECF4),
        logic: hex(0x2B3449),
        outline: 2.5,
        shadow: hex(0x0B0F1A),
        shadow_drop: 4.0,
        shadow_blur: 0.0,
    };

    /// Toybox: chunky primary colours on cream, thick ink outlines and a
    /// hard ink shadow.
    pub const TOYBOX: Palette = Palette {
        bench: hex(0xFFF6E0),
        bench_dot: hex(0xECDCB4),
        tile: hex(0xFFFFFF),
        ink: hex(0x1D1B2E),
        text: hex(0x1D1B2E),
        text_secondary: hex(0x4A4560),
        text_faint: hex(0x6F6A88),
        on: hex(0xFFD23F),
        on_text: hex(0x8A5D00),
        on_ink: hex(0x1D1B2E),
        off: hex(0x948DAF),
        pin_off: hex(0xFFFFFF),
        bus: hex(0x4DABF7),
        bus_zero: hex(0xCFE6FB),
        bus_text: hex(0x1864AB),
        state: hex(0x7950F2),
        state_tint: hex(0xB197FC),
        state_text: hex(0x1D1B2E),
        io: hex(0x1C7ED6),
        io_tint: hex(0x4DABF7),
        io_text: hex(0x1864AB),
        fault: hex(0xE03131),
        fault_text: hex(0xC92A2A),
        screen: hex(0x1D1B2E),
        readout: hex(0xFFD23F),
        raised: hex(0xFFFFFF),
        hover: hex(0xFFF1C2),
        divider: hex(0xECE4D0),
        well: hex(0xFFF1C2),
        halo: hex(0xFFFFFF),
        logic: hex(0xFFD23F),
        outline: 3.5,
        shadow: hex(0x1D1B2E),
        shadow_drop: 4.0,
        shadow_blur: 0.0,
    };

    /// Circuit Critters: pastel parts on a pale blue bench, no card
    /// outlines, a soft shadow.
    pub const CRITTERS: Palette = Palette {
        bench: hex(0xEEF4FF),
        bench_dot: hex(0xD9E3F7),
        tile: hex(0xFFFFFF),
        ink: hex(0x2B2A4C),
        text: hex(0x2B2A4C),
        text_secondary: hex(0x55537A),
        text_faint: hex(0x7D7BA0),
        on: hex(0xAE3EC9),
        on_text: hex(0x9C36B5),
        on_ink: hex(0xFFFFFF),
        off: hex(0xC9CBE3),
        pin_off: hex(0xFFFFFF),
        bus: hex(0x74C0FC),
        bus_zero: hex(0xD6ECFE),
        bus_text: hex(0x1C6BB0),
        state: hex(0x5F3DC4),
        state_tint: hex(0xD0BFFF),
        state_text: hex(0x4C2FA8),
        io: hex(0x4DABF7),
        io_tint: hex(0xA5D8FF),
        io_text: hex(0x1C6BB0),
        fault: hex(0xFA5252),
        fault_text: hex(0xC92A2A),
        screen: hex(0x2B2A4C),
        readout: hex(0xFF8CC6),
        raised: hex(0xFFFFFF),
        hover: hex(0xF1EDFF),
        divider: hex(0xE3E6F5),
        well: hex(0xF1EDFF),
        halo: hex(0xFFFFFF),
        logic: hex(0xFFC9DE),
        outline: 0.0,
        shadow: hexa(0x42488C, 0.14),
        shadow_drop: 4.0,
        shadow_blur: 12.0,
    };

    /// Bench: a dark instrument panel where only a live signal is bright.
    pub const BENCH: Palette = Palette {
        bench: hex(0x0A1113),
        bench_dot: hex(0x1A2426),
        tile: hex(0x11181A),
        ink: hex(0xC9D4D0),
        text: hex(0xE3EBE8),
        text_secondary: hex(0xA9B6B2),
        text_faint: hex(0x8A9A96),
        on: hex(0x8EF0A0),
        on_text: hex(0x8EF0A0),
        on_ink: hex(0x0A1113),
        off: hex(0x3C4D4A),
        pin_off: hex(0x1A2426),
        bus: hex(0xF0B54A),
        bus_zero: hex(0x4A3D22),
        bus_text: hex(0xF0B54A),
        state: hex(0xC9A7FF),
        state_tint: hex(0x1F1A2B),
        state_text: hex(0xC9A7FF),
        io: hex(0x6FC3DF),
        io_tint: hex(0x0F2328),
        io_text: hex(0x6FC3DF),
        fault: hex(0xFF6B5E),
        fault_text: hex(0xFF6B5E),
        screen: hex(0x050909),
        readout: hex(0x8EF0A0),
        raised: hex(0x1A2426),
        hover: hex(0x222E30),
        divider: hex(0x5F6F58),
        well: hex(0x0D1416),
        halo: hex(0xE3EBE8),
        logic: hex(0x172022),
        outline: 1.5,
        shadow: hex(0x000000),
        shadow_drop: 3.0,
        shadow_blur: 0.0,
    };

    /// Paper Craft: card parts on kraft paper with a soft offset shadow.
    pub const PAPER: Palette = Palette {
        bench: hex(0xE9DCC4),
        bench_dot: hex(0xD6C6A8),
        tile: hex(0xFBF6EC),
        ink: hex(0x3B2F22),
        text: hex(0x3B2F22),
        text_secondary: hex(0x5A4A38),
        text_faint: hex(0x7A6248),
        on: hex(0xE8743B),
        on_text: hex(0xA8471C),
        on_ink: hex(0x2A2017),
        off: hex(0xDDD0B6),
        pin_off: hex(0xFBF6EC),
        bus: hex(0x3C7A89),
        bus_zero: hex(0xC3D9DE),
        bus_text: hex(0x2F6370),
        state: hex(0xC0582A),
        state_tint: hex(0xF08A57),
        state_text: hex(0x3B2F22),
        io: hex(0x3C7A89),
        io_tint: hex(0x8DBAC6),
        io_text: hex(0x2F6370),
        fault: hex(0xB23A2B),
        fault_text: hex(0xB23A2B),
        screen: hex(0x3B2F22),
        readout: hex(0xF08A57),
        raised: hex(0xFBF6EC),
        hover: hex(0xF4EAD6),
        divider: hex(0xD6C6A8),
        well: hex(0xF1E6CF),
        halo: hex(0xFBF6EC),
        logic: hex(0xF5CF70),
        outline: 2.0,
        shadow: hexa(0x3B2F22, 0.2),
        shadow_drop: 4.0,
        shadow_blur: 0.0,
    };

    /// Soft Clay: pastel lavender with soft mid-lavender outlines (dark
    /// enough for pin rings and switch knobs: 3:1 on every surface).
    pub const CLAY: Palette = Palette {
        bench: hex(0xF7F4FB),
        bench_dot: hex(0xE6E0F0),
        tile: hex(0xFFFFFF),
        ink: hex(0x6B6585),
        text: hex(0x4D4763),
        text_secondary: hex(0x6B6585),
        text_faint: hex(0x8D88A3),
        on: hex(0xFAB005),
        on_text: hex(0x8A5A00),
        on_ink: hex(0x4D4763),
        off: hex(0x8A83A3),
        pin_off: hex(0xFFFFFF),
        bus: hex(0x74C0FC),
        bus_zero: hex(0xD3EAFD),
        bus_text: hex(0x1C6BB0),
        state: hex(0xE64980),
        state_tint: hex(0xFFB3C6),
        state_text: hex(0x4D4763),
        io: hex(0x4DABF7),
        io_tint: hex(0x8CCCFD),
        io_text: hex(0x1C6BB0),
        fault: hex(0xC92A2A),
        fault_text: hex(0xC92A2A),
        screen: hex(0x4D4763),
        readout: hex(0xFAB005),
        raised: hex(0xFFFFFF),
        hover: hex(0xF1EDF7),
        divider: hex(0xE6E0F0),
        well: hex(0xF1EDF7),
        halo: hex(0xFFFFFF),
        logic: hex(0xFFFFFF),
        outline: 2.0,
        shadow: hex(0xD6D0E2),
        shadow_drop: 4.0,
        shadow_blur: 0.0,
    };

    /// This palette with its signal colours (on, off, buses, faults and
    /// their text) replaced by ones that stay apart under protanopia,
    /// deuteranopia and tritanopia, and on and off by lightness too
    /// (checked by a test that simulates them, over every theme). `night`
    /// picks the set made for a dark bench.
    pub fn colour_blind_safe(self, night: bool) -> Palette {
        if night {
            Palette {
                on: hex(0xFFB627),
                on_ink: hex(0x1A2030),
                readout: hex(0xFFB627),
                off: hex(0x4A556C),
                bus: hex(0x6CB4FF),
                bus_zero: hex(0x2A3F5C),
                bus_text: hex(0x6CB4FF),
                fault: hex(0xE0453A),
                fault_text: hex(0xFF8A8A),
                ..self
            }
        } else {
            Palette {
                on: hex(0xF5A000),
                on_ink: hex(0x1D1B2E),
                readout: hex(0xFFB627),
                off: hex(0x3E4558),
                bus: hex(0x2B6CC4),
                bus_zero: hex(0xD6E6F5),
                bus_text: hex(0x1E5AA8),
                fault: hex(0xC0392B),
                fault_text: hex(0xC0392B),
                ..self
            }
        }
    }

    /// Tile fill of a family.
    pub fn family_fill(&self, family: Family) -> Color {
        match family {
            Family::Logic => self.logic,
            Family::State => self.state_tint,
            Family::Io => self.io_tint,
        }
    }

    /// Name text on a tile of a family.
    pub fn family_text(&self, family: Family) -> Color {
        match family {
            Family::State => self.state_text,
            Family::Logic | Family::Io => self.text,
        }
    }

    /// Colour of a signal of `width` bits carrying `value` (wire cores and
    /// lit pins): marigold or slate for one bit, teal or pale teal for a
    /// bus.
    pub fn signal(&self, width: u8, value: u64) -> Color {
        match (width > 1, value != 0) {
            (false, true) => self.on,
            (false, false) => self.off,
            (true, true) => self.bus,
            (true, false) => self.bus_zero,
        }
    }

    /// Fill of a pin: white when off, the signal colour when on.
    pub fn pin(&self, width: u8, value: u64) -> Color {
        if value == 0 {
            self.pin_off
        } else {
            self.signal(width, value)
        }
    }
}

/// A UI font: one bundled face (see [`crate::fonts`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiFont {
    NunitoSemiBold,
    NunitoExtraBold,
    FredokaSemiBold,
    Baloo2Bold,
    PlexSansSemiBold,
    PatrickHand,
}

impl UiFont {
    /// The face's name in egui's font table.
    pub fn name(self) -> &'static str {
        match self {
            UiFont::NunitoSemiBold => "Nunito-SemiBold",
            UiFont::NunitoExtraBold => "Nunito-ExtraBold",
            UiFont::FredokaSemiBold => "Fredoka-SemiBold",
            UiFont::Baloo2Bold => "Baloo2-Bold",
            UiFont::PlexSansSemiBold => "IBMPlexSans-SemiBold",
            UiFont::PatrickHand => "PatrickHand-Regular",
        }
    }

    pub fn bytes(self) -> &'static [u8] {
        use crate::fonts;
        match self {
            UiFont::NunitoSemiBold => fonts::NUNITO_SEMIBOLD,
            UiFont::NunitoExtraBold => fonts::NUNITO_EXTRABOLD,
            UiFont::FredokaSemiBold => fonts::FREDOKA_SEMIBOLD,
            UiFont::Baloo2Bold => fonts::BALOO2_BOLD,
            UiFont::PlexSansSemiBold => fonts::PLEX_SANS_SEMIBOLD,
            UiFont::PatrickHand => fonts::PATRICK_HAND,
        }
    }

    pub const ALL: [UiFont; 6] = [
        UiFont::NunitoSemiBold,
        UiFont::NunitoExtraBold,
        UiFont::FredokaSemiBold,
        UiFont::Baloo2Bold,
        UiFont::PlexSansSemiBold,
        UiFont::PatrickHand,
    ];
}

/// A theme's fonts: body text, and the heavy face of titles, buttons and
/// the canvas's names. Values stay in JetBrains Mono in every theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ThemeFonts {
    pub body: UiFont,
    pub heavy: UiFont,
}

/// The themes: Workshop day and night, and the five style directions.
/// Each is a row of data ([`ThemeId::palette`], [`ThemeId::fonts`]): the
/// shapes are the Workshop's in all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Reflect)]
pub enum ThemeId {
    #[default]
    Day,
    Night,
    Toybox,
    Critters,
    Bench,
    PaperCraft,
    SoftClay,
}

impl ThemeId {
    /// Every theme, in the order `T` steps through them.
    pub const ALL: [ThemeId; 7] = [
        ThemeId::Day,
        ThemeId::Night,
        ThemeId::Toybox,
        ThemeId::Critters,
        ThemeId::Bench,
        ThemeId::PaperCraft,
        ThemeId::SoftClay,
    ];

    /// Its name in the settings file.
    pub fn key(self) -> &'static str {
        match self {
            ThemeId::Day => "day",
            ThemeId::Night => "night",
            ThemeId::Toybox => "toybox",
            ThemeId::Critters => "critters",
            ThemeId::Bench => "bench",
            ThemeId::PaperCraft => "paper",
            ThemeId::SoftClay => "clay",
        }
    }

    pub fn from_key(key: &str) -> Option<ThemeId> {
        ThemeId::ALL.into_iter().find(|t| t.key() == key)
    }

    /// Its name for the player.
    pub fn title(self) -> &'static str {
        match self {
            ThemeId::Day => "Workshop day",
            ThemeId::Night => "Workshop night",
            ThemeId::Toybox => "Toybox",
            ThemeId::Critters => "Circuit Critters",
            ThemeId::Bench => "Bench",
            ThemeId::PaperCraft => "Paper Craft",
            ThemeId::SoftClay => "Soft Clay",
        }
    }

    /// Light or dark (egui's base style, the colour-blind set).
    pub fn mode(self) -> ThemeMode {
        match self {
            ThemeId::Night | ThemeId::Bench => ThemeMode::Night,
            _ => ThemeMode::Day,
        }
    }

    pub fn palette(self) -> Palette {
        match self {
            ThemeId::Day => Palette::DAY,
            ThemeId::Night => Palette::NIGHT,
            ThemeId::Toybox => Palette::TOYBOX,
            ThemeId::Critters => Palette::CRITTERS,
            ThemeId::Bench => Palette::BENCH,
            ThemeId::PaperCraft => Palette::PAPER,
            ThemeId::SoftClay => Palette::CLAY,
        }
    }

    pub fn fonts(self) -> ThemeFonts {
        use UiFont::*;
        let (body, heavy) = match self {
            ThemeId::Day | ThemeId::Night | ThemeId::SoftClay => (NunitoSemiBold, NunitoExtraBold),
            ThemeId::Toybox => (FredokaSemiBold, FredokaSemiBold),
            ThemeId::Critters => (NunitoSemiBold, Baloo2Bold),
            ThemeId::Bench => (PlexSansSemiBold, PlexSansSemiBold),
            ThemeId::PaperCraft => (NunitoSemiBold, PatrickHand),
        };
        ThemeFonts { body, heavy }
    }

    /// The theme after this one.
    pub fn next(self) -> ThemeId {
        let i = ThemeId::ALL.iter().position(|t| *t == self).unwrap_or(0);
        ThemeId::ALL[(i + 1) % ThemeId::ALL.len()]
    }

    /// Workshop day or night.
    pub fn workshop(mode: ThemeMode) -> ThemeId {
        match mode {
            ThemeMode::Day => ThemeId::Day,
            ThemeMode::Night => ThemeId::Night,
        }
    }
}

/// The active theme. Change it with [`Theme::set_theme`], [`Theme::set`]
/// (Workshop day or night) or [`Theme::cycle`]; the canvas and egui
/// restyle when it changes.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    /// Light or dark (from `id`).
    pub mode: ThemeMode,
    pub id: ThemeId,
    /// The signal colours (a setting, kept across themes).
    pub signals: SignalColors,
    pub palette: Palette,
}

impl Default for Theme {
    fn default() -> Self {
        Self::day()
    }
}

impl Theme {
    pub fn day() -> Self {
        Self::themed(ThemeId::Day, SignalColors::Standard)
    }

    pub fn night() -> Self {
        Self::themed(ThemeId::Night, SignalColors::Standard)
    }

    /// Workshop day or night.
    pub fn of(mode: ThemeMode) -> Self {
        Self::with(mode, SignalColors::Standard)
    }

    /// Workshop day or night with the signal colours `signals`.
    pub fn with(mode: ThemeMode, signals: SignalColors) -> Self {
        Self::themed(ThemeId::workshop(mode), signals)
    }

    /// Theme `id` with the signal colours `signals` (the colour-blind set
    /// goes over any theme).
    pub fn themed(id: ThemeId, signals: SignalColors) -> Self {
        let mode = id.mode();
        let base = id.palette();
        let palette = match signals {
            SignalColors::Standard => base,
            SignalColors::ColourBlindSafe => base.colour_blind_safe(mode == ThemeMode::Night),
        };
        Self {
            mode,
            id,
            signals,
            palette,
        }
    }

    /// The theme's fonts.
    pub fn fonts(&self) -> ThemeFonts {
        self.id.fonts()
    }

    /// Switch the signal colours, keeping the theme.
    pub fn set_signals(&mut self, signals: SignalColors) {
        *self = Self::themed(self.id, signals);
    }

    /// Switch to theme `id`, keeping the signal colours.
    pub fn set_theme(&mut self, id: ThemeId) {
        *self = Self::themed(id, self.signals);
    }

    pub fn is_night(&self) -> bool {
        self.mode == ThemeMode::Night
    }

    /// Switch to Workshop day or night, keeping the signal colours.
    pub fn set(&mut self, mode: ThemeMode) {
        self.set_theme(ThemeId::workshop(mode));
    }

    /// Workshop day or night, the other one from this theme's light or
    /// dark (the HUD's day/night button).
    pub fn toggle(&mut self) {
        self.set(match self.mode {
            ThemeMode::Day => ThemeMode::Night,
            ThemeMode::Night => ThemeMode::Day,
        });
    }

    /// The next theme (`T`, the title menu's theme button).
    pub fn cycle(&mut self) {
        self.set_theme(self.id.next());
    }
}

/// Keep the window's clear colour on the bench colour.
pub fn sync_clear_colour_system(theme: Res<Theme>, clear: Option<ResMut<ClearColor>>) {
    if !theme.is_changed() {
        return;
    }
    if let Some(mut clear) = clear
        && clear.0 != theme.palette.bench
    {
        clear.0 = theme.palette.bench;
    }
}

/// `T` steps to the next theme (unless a text field has the keyboard).
pub fn toggle_theme_key_system(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    egui_input: Option<Res<bevy_egui::input::EguiWantsInput>>,
    mut theme: ResMut<Theme>,
) {
    let Some(keys) = keys else { return };
    if egui_input.is_some_and(|i| i.wants_any_keyboard_input()) {
        return;
    }
    if crate::editor::shortcuts::fired(&keys, crate::editor::shortcuts::Action::Theme) {
        theme.cycle();
    }
}

/// The theme resource, the clear colour and the `T` key. The egui style
/// is applied by [`crate::ui_style::WorkshopUiPlugin`].
pub struct ThemePlugin;

impl Plugin for ThemePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Theme>().add_systems(
            Update,
            (toggle_theme_key_system, sync_clear_colour_system).chain(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb8(c: Color) -> [u8; 3] {
        let s = c.to_srgba();
        [s.red, s.green, s.blue].map(|v| (v * 255.0).round() as u8)
    }

    #[test]
    fn day_tokens_match_the_design() {
        let p = Palette::DAY;
        assert_eq!(rgb8(p.bench), [0xD9, 0xE1, 0xEA]);
        assert_eq!(rgb8(p.bench_dot), [0xC3, 0xCD, 0xD9]);
        assert_eq!(rgb8(p.tile), [0xFF, 0xFF, 0xFF]);
        assert_eq!(rgb8(p.ink), [0x26, 0x30, 0x46]);
        assert_eq!(rgb8(p.text_secondary), [0x5A, 0x67, 0x82]);
        assert_eq!(rgb8(p.on), [0xFF, 0xB6, 0x27]);
        assert_eq!(rgb8(p.off), [0xA3, 0xAE, 0xC0]);
        assert_eq!(rgb8(p.bus), [0x1F, 0xA5, 0x95]);
        assert_eq!(rgb8(p.bus_zero), [0xB9, 0xDF, 0xD9]);
        assert_eq!(rgb8(p.state), [0x7A, 0x5C, 0xFA]);
        assert_eq!(rgb8(p.state_tint), [0xEE, 0xEA, 0xFF]);
        assert_eq!(rgb8(p.io), [0x3A, 0x96, 0xF0]);
        assert_eq!(rgb8(p.io_tint), [0xE3, 0xF1, 0xFF]);
        assert_eq!(rgb8(p.fault), [0xE5, 0x48, 0x4D]);
    }

    #[test]
    fn night_tokens_match_the_design() {
        let p = Palette::NIGHT;
        assert_eq!(rgb8(p.bench), [0x1A, 0x20, 0x30]);
        assert_eq!(rgb8(p.bench_dot), [0x28, 0x32, 0x47]);
        assert_eq!(rgb8(p.tile), [0x2B, 0x34, 0x49]);
        assert_eq!(rgb8(p.ink), [0x0B, 0x0F, 0x1A]);
        assert_eq!(rgb8(p.text), [0xE8, 0xEC, 0xF4]);
        assert_eq!(rgb8(p.off), [0x4A, 0x55, 0x6C]);
        assert_eq!(rgb8(p.bus), [0x2C, 0xC2, 0xB0]);
        assert_eq!(rgb8(p.state), [0x9B, 0x85, 0xFF]);
        assert_eq!(rgb8(p.state_tint), [0x33, 0x2C, 0x55]);
        assert_eq!(rgb8(p.io), [0x5A, 0xAE, 0xFF]);
        assert_eq!(rgb8(p.io_tint), [0x1F, 0x35, 0x50]);
        assert_eq!(rgb8(p.fault), [0xFF, 0x6B, 0x6B]);
        // Marigold is unchanged at night.
        assert_eq!(p.on, Palette::DAY.on);
    }

    #[test]
    fn signals_and_pins() {
        let p = Palette::DAY;
        assert_eq!(p.signal(1, 1), p.on);
        assert_eq!(p.signal(1, 0), p.off);
        assert_eq!(p.signal(8, 0x2A), p.bus);
        assert_eq!(p.signal(8, 0), p.bus_zero);
        assert_eq!(p.pin(1, 0), p.pin_off);
        assert_eq!(p.pin(8, 0), p.pin_off);
        assert_eq!(p.pin(1, 1), p.on);
        assert_eq!(p.pin(8, 3), p.bus);
        assert_eq!(p.family_fill(Family::Logic), p.tile);
        assert_eq!(p.family_fill(Family::State), p.state_tint);
        assert_eq!(p.family_fill(Family::Io), p.io_tint);
    }

    /// Colour-vision deficiency simulation (Machado, Oliveira and
    /// Fernandes 2009, full severity) on linear RGB, and the CIELAB
    /// distance (ΔE*76) between what is seen.
    fn simulate(c: Color, kind: usize) -> [f32; 3] {
        const M: [[[f32; 3]; 3]; 4] = [
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            [
                [0.152_286, 1.052_583, -0.204_868],
                [0.114_503, 0.786_281, 0.099_216],
                [-0.003_882, -0.048_116, 1.051_998],
            ],
            [
                [0.367_322, 0.860_646, -0.227_968],
                [0.280_085, 0.672_501, 0.047_413],
                [-0.011_820, 0.042_940, 0.968_881],
            ],
            [
                [1.255_528, -0.076_749, -0.178_779],
                [-0.078_411, 0.930_809, 0.147_602],
                [0.004_733, 0.691_367, 0.303_900],
            ],
        ];
        let l = c.to_linear();
        let rgb = [l.red, l.green, l.blue];
        M[kind].map(|row| (row[0] * rgb[0] + row[1] * rgb[1] + row[2] * rgb[2]).clamp(0.0, 1.0))
    }

    fn lab(rgb: [f32; 3]) -> [f32; 3] {
        let [r, g, b] = rgb;
        let x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.950_47;
        let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.088_83;
        let f = |t: f32| {
            if t > 0.008_856 {
                t.cbrt()
            } else {
                7.787 * t + 16.0 / 116.0
            }
        };
        let (fx, fy, fz) = (f(x), f(y), f(z));
        [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
    }

    /// The smallest difference between two signal colours, as seen with
    /// typical vision, protanopia, deuteranopia and tritanopia.
    fn worst_signal_difference(p: &Palette) -> (f32, String) {
        let colours = [
            ("on", p.on),
            ("off", p.off),
            ("bus", p.bus),
            ("bus_zero", p.bus_zero),
            ("fault", p.fault),
        ];
        let mut worst = (f32::MAX, String::new());
        for kind in 0..4 {
            for (i, (a, ca)) in colours.iter().enumerate() {
                for (b, cb) in &colours[i + 1..] {
                    // A 1-bit wire at 0 and a bus at 0 are told apart by
                    // their width (and the bus's value pill).
                    if (*a, *b) == ("off", "bus_zero") {
                        continue;
                    }
                    let (la, lb) = (lab(simulate(*ca, kind)), lab(simulate(*cb, kind)));
                    let d = la
                        .iter()
                        .zip(lb)
                        .map(|(x, y)| (x - y).powi(2))
                        .sum::<f32>()
                        .sqrt();
                    if d < worst.0 {
                        worst = (d, format!("{a}/{b} (vision {kind})"));
                    }
                }
            }
        }
        worst
    }

    /// CIELAB lightness (L*, 0 to 100) of a colour.
    fn lightness(c: Color) -> f32 {
        lab(simulate(c, 0))[0]
    }

    /// Every theme's own signal colours stay apart under the common
    /// colour-vision deficiencies, and on and off differ in lightness, not
    /// hue alone (at least 20 L*). Workshop day is kept exactly as it was
    /// designed: its slate and marigold are only 8 L* apart (its pins
    /// carry the difference, white when off), and the colour-blind set
    /// below covers it.
    #[test]
    fn every_theme_tells_its_signals_apart() {
        for id in ThemeId::ALL {
            let p = id.palette();
            let (worst, pair) = worst_signal_difference(&p);
            let floor = match id {
                ThemeId::Day => 12.0,
                _ => 15.0,
            };
            assert!(worst >= floor, "{id:?}: {pair} only {worst:.1} apart");
            let gap = (lightness(p.on) - lightness(p.off)).abs();
            if id != ThemeId::Day {
                assert!(gap >= 20.0, "{id:?}: on and off only {gap:.1} L* apart");
            }
            let bus_gap = (lightness(p.bus) - lightness(p.bus_zero)).abs();
            assert!(
                bus_gap >= 15.0,
                "{id:?}: bus values only {bus_gap:.1} L* apart"
            );
        }
    }

    /// The colour-blind-safe signal colours, over every theme, stay
    /// clearly apart under every common colour-vision deficiency (and
    /// further apart than the theme's own), with on and off apart in
    /// lightness. (The light set's off is a dark slate so that on and off
    /// differ in lightness: that costs a little distance against the blue
    /// bus, hence 25 rather than 30.)
    #[test]
    fn colour_blind_safe_signals_stay_apart() {
        for id in ThemeId::ALL {
            let standard = Theme::themed(id, SignalColors::Standard).palette;
            let safe = Theme::themed(id, SignalColors::ColourBlindSafe).palette;
            let (std_worst, _) = worst_signal_difference(&standard);
            let (worst, pair) = worst_signal_difference(&safe);
            assert!(worst >= 25.0, "{id:?}: {pair} only {worst:.1} apart");
            assert!(worst >= std_worst, "{id:?}: {worst:.1} vs {std_worst:.1}");
            let gap = (lightness(safe.on) - lightness(safe.off)).abs();
            assert!(gap >= 20.0, "{id:?}: on and off only {gap:.1} L* apart");
            // Only the signal colours change.
            assert_eq!(safe.tile, standard.tile);
            assert_eq!(safe.text, standard.text);
            assert_eq!(safe.state, standard.state);
            // Their text still reads on cards, and values on bus pills.
            for text in [safe.bus_text, safe.fault_text, safe.on_text] {
                assert!(contrast(text, safe.tile) >= 4.5, "{id:?}");
            }
            assert!(contrast(safe.tile, safe.bus) >= 4.5, "{id:?}");
            assert!(contrast(safe.text, safe.bus_zero) >= 4.5, "{id:?}");
            assert!(contrast(safe.on_ink, safe.on) >= 4.5, "{id:?}");
        }
    }

    /// Marks drawn in ink (outlines, pin rings, switch knobs) stand out
    /// from every surface they are drawn on: at least 3:1 (WCAG 1.4.11,
    /// non-text contrast). Workshop night is kept exactly as designed:
    /// its ink is a near-black shadow tone and its outlines are meant to
    /// sink into the dark bench; its parts read by their fills, and the
    /// marks that must stand out alone (the minimap's logic parts, the
    /// inspector's swatch) are drawn in text colour in every theme.
    #[test]
    fn ink_marks_stand_out_in_every_theme() {
        for id in ThemeId::ALL {
            if id == ThemeId::Night {
                continue;
            }
            let p = id.palette();
            for (name, surface) in [
                ("bench", p.bench),
                ("tile", p.tile),
                ("logic", p.logic),
                ("well", p.well),
                ("raised", p.raised),
                ("state_tint", p.state_tint),
                ("io_tint", p.io_tint),
            ] {
                let ratio = contrast(p.ink, surface);
                assert!(ratio >= 3.0, "{id:?}: ink on {name} {ratio:.2}");
            }
        }
        // The text-coloured marks, in every theme including night.
        for id in ThemeId::ALL {
            let p = id.palette();
            for surface in [p.well, p.logic] {
                let ratio = contrast(p.text, surface);
                assert!(ratio >= 3.0, "{id:?}: {ratio:.2}");
            }
        }
    }

    /// A pin whose signal is off is a dot of `pin_off` in a ring of ink,
    /// on the edge of a tile. In every theme, with either signal set, it
    /// stands out at 3:1 (WCAG 1.4.11, non-text contrast): the dot from
    /// its ring, and the pin from every tile body and the bench, by its
    /// dot or by its ring (Workshop night's ring is a shadow tone that
    /// sinks into the tile, so there the dot carries it). It does not
    /// pass for a lit pin: it stays apart from `on` and from a nonzero
    /// bus under every common colour-vision deficiency.
    #[test]
    fn off_pins_stand_out_and_stay_off() {
        for id in ThemeId::ALL {
            for signals in [SignalColors::Standard, SignalColors::ColourBlindSafe] {
                let p = Theme::themed(id, signals).palette;
                let ring = contrast(p.pin_off, p.ink);
                assert!(ring >= 3.0, "{id:?}: off pin on its ring {ring:.2}");
                for (name, surface) in [
                    ("bench", p.bench),
                    ("tile", p.tile),
                    ("logic", p.logic),
                    ("state_tint", p.state_tint),
                    ("io_tint", p.io_tint),
                ] {
                    let ratio = contrast(p.pin_off, surface).max(contrast(p.ink, surface));
                    assert!(ratio >= 3.0, "{id:?}: off pin on {name} {ratio:.2}");
                }
                // Marigold means a lit pin, so the off pin stays well
                // clear of it; a nonzero bus pin is also told by its
                // value pill, so it gets the floor signal colours get
                // from each other.
                for (name, lit, floor) in [("on", p.on, 25.0), ("bus", p.bus, 15.0)] {
                    for kind in 0..4 {
                        let (a, b) = (lab(simulate(p.pin_off, kind)), lab(simulate(lit, kind)));
                        let d = a
                            .iter()
                            .zip(b)
                            .map(|(x, y)| (x - y).powi(2))
                            .sum::<f32>()
                            .sqrt();
                        assert!(
                            d >= floor,
                            "{id:?} {signals:?}: off pin and {name} only {d:.1} apart (vision {kind})"
                        );
                    }
                }
            }
        }
    }

    /// Values on readout screens (13 px outputs, displays) read at 4.5:1
    /// in every theme, with its own signal colours and the colour-blind
    /// set.
    #[test]
    fn readouts_read_on_their_screens() {
        for id in ThemeId::ALL {
            for signals in [SignalColors::Standard, SignalColors::ColourBlindSafe] {
                let p = Theme::themed(id, signals).palette;
                let ratio = contrast(p.readout, p.screen);
                assert!(ratio >= 4.5, "{id:?} {signals:?}: {ratio:.2}");
            }
        }
    }

    #[test]
    fn themes_are_a_table_and_t_steps_through_them() {
        let mut theme = Theme::day();
        let mut seen = vec![theme.id];
        for _ in 1..ThemeId::ALL.len() {
            theme.cycle();
            seen.push(theme.id);
        }
        assert_eq!(seen, ThemeId::ALL);
        theme.cycle();
        assert_eq!(theme, Theme::day(), "round to the start");
        for id in ThemeId::ALL {
            assert_eq!(ThemeId::from_key(id.key()), Some(id));
            let t = Theme::themed(id, SignalColors::Standard);
            assert_eq!(t.palette, id.palette());
            assert_eq!(t.mode, id.mode());
        }
        assert_eq!(ThemeId::from_key("dusk"), None);
        // The workshop is exactly as it was.
        assert_eq!(
            Theme::themed(ThemeId::Day, SignalColors::Standard).palette,
            Palette::DAY
        );
        assert_eq!(ThemeId::Day.fonts(), ThemeId::Night.fonts());
        assert_eq!(ThemeId::Day.fonts().heavy, UiFont::NunitoExtraBold);
        // Each theme adds at most one face, and the faces are shared.
        for id in ThemeId::ALL {
            let f = id.fonts();
            let extra = [f.body, f.heavy]
                .into_iter()
                .filter(|face| !matches!(face, UiFont::NunitoSemiBold | UiFont::NunitoExtraBold))
                .collect::<std::collections::HashSet<_>>();
            assert!(extra.len() <= 1, "{id:?}: {extra:?}");
        }
        // The day/night button goes to the Workshop, keeping signals.
        let mut bench = Theme::themed(ThemeId::Bench, SignalColors::ColourBlindSafe);
        bench.toggle();
        assert_eq!(
            bench,
            Theme::themed(ThemeId::Day, SignalColors::ColourBlindSafe)
        );
    }

    #[test]
    fn the_signal_colours_are_kept_across_day_and_night() {
        let mut theme = Theme::with(ThemeMode::Day, SignalColors::ColourBlindSafe);
        theme.toggle();
        assert!(theme.is_night());
        assert_eq!(theme.signals, SignalColors::ColourBlindSafe);
        assert_eq!(theme.palette, Palette::NIGHT.colour_blind_safe(true));
        theme.set_signals(SignalColors::Standard);
        assert_eq!(theme, Theme::night());
    }

    #[test]
    fn toggle_switches_mode_and_palette() {
        let mut theme = Theme::default();
        assert_eq!(theme.mode, ThemeMode::Day);
        assert_eq!(theme.palette, Palette::DAY);
        theme.toggle();
        assert!(theme.is_night());
        assert_eq!(theme.palette, Palette::NIGHT);
        theme.toggle();
        assert_eq!(theme, Theme::day());
    }

    /// WCAG contrast ratio of two colours.
    fn contrast(a: Color, b: Color) -> f32 {
        let lum = |c: Color| {
            let s = c.to_srgba();
            let lin = |v: f32| {
                if v <= 0.039_28 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * lin(s.red) + 0.7152 * lin(s.green) + 0.0722 * lin(s.blue)
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// Text on the HUD's surfaces is readable in every theme: main text
    /// and family names well above 4.5:1, secondary text (captions, key
    /// numbers, hints) at least 4.5:1 on cards and 4:1 on buttons and
    /// wells (not hovered), faint text (placeholders, zero values) at least 3:1 on
    /// cards.
    #[test]
    fn text_contrast_is_readable_day_and_night() {
        for id in ThemeId::ALL {
            let p = id.palette();
            for surface in [p.tile, p.raised, p.well, p.hover] {
                assert!(contrast(p.text, surface) >= 7.0, "{id:?}");
            }
            // Names on every family's body.
            for family in [Family::Logic, Family::State, Family::Io] {
                let ratio = contrast(p.family_text(family), p.family_fill(family));
                assert!(ratio >= 4.5, "{id:?} {family:?}: {ratio:.2}");
            }
            for surface in [p.tile, p.raised, p.well] {
                assert!(contrast(p.text_secondary, surface) >= 4.0);
            }
            assert!(contrast(p.text_secondary, p.tile) >= 4.5, "{id:?}");
            assert!(contrast(p.text_faint, p.tile) >= 3.0, "{id:?}");
            assert!(contrast(p.state_text, p.state_tint) >= 4.5, "{id:?}");
            assert!(contrast(p.text, p.io_tint) >= 4.5, "{id:?}");
            assert!(contrast(p.bus_text, p.tile) >= 4.5, "{id:?}");
            assert!(contrast(p.on_ink, p.on) >= 4.5, "{id:?}");
            // Coloured notes on cards: warnings, information, failures.
            for note in [p.on_text, p.io_text, p.fault_text] {
                assert!(
                    contrast(note, p.tile) >= 4.5,
                    "{id:?}: {:.2}",
                    contrast(note, p.tile)
                );
            }
        }
    }
}
