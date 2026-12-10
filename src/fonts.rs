//! The bundled fonts, embedded so native and web builds need no font
//! files at run time. Licences: `assets/fonts/OFL-*.txt` (SIL Open Font
//! License 1.1).
//!
//! - Nunito SemiBold: egui body text.
//! - Nunito ExtraBold: names, titles, buttons, and canvas labels.
//! - JetBrains Mono Bold: values (egui monospace, canvas values).
//! - The themes' faces ([`crate::theme::ThemeId::fonts`]), one each:
//!   Fredoka SemiBold (Toybox), Baloo 2 Bold (Circuit Critters), IBM Plex
//!   Sans SemiBold (Bench), Patrick Hand (Paper Craft). Fredoka and Baloo
//!   2 are their variable fonts fixed at that weight, and they and Patrick
//!   Hand are cut to Latin (`pyftsubset`; their licences reserve no
//!   name); IBM Plex Sans is IBM's own static file, unmodified (its
//!   licence reserves the name "Plex").

pub const NUNITO_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Nunito-SemiBold.ttf");
pub const NUNITO_EXTRABOLD: &[u8] = include_bytes!("../assets/fonts/Nunito-ExtraBold.ttf");
pub const JETBRAINS_MONO_BOLD: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf");
pub const FREDOKA_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Fredoka-SemiBold.ttf");
pub const BALOO2_BOLD: &[u8] = include_bytes!("../assets/fonts/Baloo2-Bold.ttf");
pub const PLEX_SANS_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.ttf");
pub const PATRICK_HAND: &[u8] = include_bytes!("../assets/fonts/PatrickHand-Regular.ttf");
