//! The "Studio Workshop" look: colour tokens for day and night, and the
//! [`Theme`] resource every colour in the app is read from.
//!
//! The canvas (`crate::sim::art`, `crate::sim::visuals`) and the egui
//! panels (`crate::ui_style`) follow `Theme` when it changes; nothing else
//! hard-codes a colour. Toggle with [`Theme::toggle`] (the `T` key and the
//! Day/Night card do this).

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
    /// A pin whose signal is off.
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
    /// Buttons and inputs inside panels.
    pub raised: Color,
    pub hover: Color,
    /// Rules between groups in panels.
    pub divider: Color,
    /// Inset wells inside cards.
    pub well: Color,
    /// The halo behind a selected part.
    pub halo: Color,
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
        raised: hex(0xFFFFFF),
        hover: hex(0xF3F6FA),
        divider: hex(0xE1E6EE),
        well: hex(0xE4EAF1),
        halo: hex(0xFFFFFF),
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
        pin_off: hex(0x36405A),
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
        raised: hex(0x36405A),
        hover: hex(0x404B66),
        divider: hex(0x3C4762),
        well: hex(0x222A3C),
        halo: hex(0xE8ECF4),
    };

    /// This palette with its signal colours (on, off, buses, faults and
    /// their text) replaced by ones that stay apart under protanopia,
    /// deuteranopia and tritanopia (checked by a test that simulates
    /// them). `night` picks the set made for the dark bench.
    pub fn colour_blind_safe(self, night: bool) -> Palette {
        if night {
            Palette {
                on: hex(0xFFB627),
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
                off: hex(0xA3AEC0),
                bus: hex(0x1E5AA8),
                bus_zero: hex(0xB5CFEA),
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
            Family::Logic => self.tile,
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

/// The active theme. Change it with [`Theme::set`] or [`Theme::toggle`];
/// the canvas and egui restyle when it changes.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    pub mode: ThemeMode,
    /// The signal colours (a setting, kept across day and night).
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
        Self::with(ThemeMode::Day, SignalColors::Standard)
    }

    pub fn night() -> Self {
        Self::with(ThemeMode::Night, SignalColors::Standard)
    }

    pub fn of(mode: ThemeMode) -> Self {
        Self::with(mode, SignalColors::Standard)
    }

    /// `mode` with the signal colours `signals`.
    pub fn with(mode: ThemeMode, signals: SignalColors) -> Self {
        let base = match mode {
            ThemeMode::Day => Palette::DAY,
            ThemeMode::Night => Palette::NIGHT,
        };
        let palette = match signals {
            SignalColors::Standard => base,
            SignalColors::ColourBlindSafe => base.colour_blind_safe(mode == ThemeMode::Night),
        };
        Self {
            mode,
            signals,
            palette,
        }
    }

    /// Switch the signal colours, keeping day or night.
    pub fn set_signals(&mut self, signals: SignalColors) {
        *self = Self::with(self.mode, signals);
    }

    pub fn is_night(&self) -> bool {
        self.mode == ThemeMode::Night
    }

    /// Switch day or night, keeping the signal colours.
    pub fn set(&mut self, mode: ThemeMode) {
        *self = Self::with(mode, self.signals);
    }

    pub fn toggle(&mut self) {
        self.set(match self.mode {
            ThemeMode::Day => ThemeMode::Night,
            ThemeMode::Night => ThemeMode::Day,
        });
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

/// `T` toggles day and night (unless a text field has the keyboard).
pub fn toggle_theme_key_system(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    egui_input: Option<Res<bevy_egui::input::EguiWantsInput>>,
    mut theme: ResMut<Theme>,
) {
    let Some(keys) = keys else { return };
    if egui_input.is_some_and(|i| i.wants_any_keyboard_input()) {
        return;
    }
    if keys.just_pressed(KeyCode::KeyT) {
        theme.toggle();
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

    /// The colour-blind-safe signal colours stay clearly apart under
    /// every common colour-vision deficiency, by much more than the
    /// workshop's own colours do.
    #[test]
    fn colour_blind_safe_signals_stay_apart() {
        for night in [false, true] {
            let mode = if night {
                ThemeMode::Night
            } else {
                ThemeMode::Day
            };
            let standard = Theme::of(mode).palette;
            let safe = Theme::with(mode, SignalColors::ColourBlindSafe).palette;
            let (std_worst, _) = worst_signal_difference(&standard);
            let (worst, pair) = worst_signal_difference(&safe);
            assert!(worst >= 30.0, "night {night}: {pair} only {worst:.1} apart");
            assert!(
                worst > std_worst + 10.0,
                "night {night}: {worst:.1} vs {std_worst:.1}"
            );
            // Only the signal colours change.
            assert_eq!(safe.tile, standard.tile);
            assert_eq!(safe.text, standard.text);
            assert_eq!(safe.state, standard.state);
            // Their text still reads on cards, and values on bus pills.
            for text in [safe.bus_text, safe.fault_text, safe.on_text] {
                assert!(contrast(text, safe.tile) >= 4.5);
            }
            assert!(contrast(safe.tile, safe.bus) >= 4.5);
            assert!(contrast(safe.text, safe.bus_zero) >= 4.5);
            assert!(contrast(safe.on_ink, safe.on) >= 4.5);
        }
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

    /// Text on the HUD's surfaces is readable in both themes: main text
    /// and family names well above 4.5:1, secondary text (captions, key
    /// numbers, hints) at least 4.5:1 on cards and 4:1 on buttons and
    /// wells (not hovered), faint text (placeholders, zero values) at least 3:1 on
    /// cards.
    #[test]
    fn text_contrast_is_readable_day_and_night() {
        for p in [Palette::DAY, Palette::NIGHT] {
            for surface in [p.tile, p.raised, p.well, p.hover] {
                assert!(contrast(p.text, surface) >= 7.0);
            }
            for surface in [p.tile, p.raised, p.well] {
                assert!(contrast(p.text_secondary, surface) >= 4.0);
            }
            assert!(contrast(p.text_secondary, p.tile) >= 4.5);
            assert!(contrast(p.text_faint, p.tile) >= 3.0);
            assert!(contrast(p.state_text, p.state_tint) >= 4.5);
            assert!(contrast(p.text, p.io_tint) >= 4.5);
            assert!(contrast(p.bus_text, p.tile) >= 4.5);
            assert!(contrast(p.on_ink, p.on) >= 4.5);
            // Coloured notes on cards: warnings, information, failures.
            for note in [p.on_text, p.io_text, p.fault_text] {
                assert!(
                    contrast(note, p.tile) >= 4.5,
                    "{:.2}",
                    contrast(note, p.tile)
                );
            }
        }
    }
}
