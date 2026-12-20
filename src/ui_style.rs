//! The Workshop look for egui: bundled fonts (Nunito, JetBrains Mono),
//! a [`egui::Style`] built from the [`Theme`], chunky buttons and chips
//! with a solid bottom edge, floating HUD cards, and the [`HudLayout`]
//! that places the cards over the canvas.

use std::sync::Arc;

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};
use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Response, Sense,
    Shadow, Stroke, StrokeKind, TextStyle, Ui, Vec2 as EVec2, WidgetText,
};

use crate::fonts;
use crate::settings::{Settings, effective_ui_scale};
use crate::theme::{Palette, Theme, ThemeFonts, ThemeId, ThemeMode, UiFont};

/// The heavy face (Nunito ExtraBold), for titles, names and buttons.
pub const HEAVY: &str = "heavy";

/// A Bevy colour as an egui colour.
pub fn egui_color(color: Color) -> Color32 {
    let c = color.to_srgba();
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(byte(c.red), byte(c.green), byte(c.blue), byte(c.alpha))
}

/// Nunito ExtraBold at `size`. Only valid once [`workshop_fonts`] are
/// installed; widgets use [`TextStyle::Button`] and [`TextStyle::Heading`],
/// which name this family once the Workshop style is applied.
pub fn heavy(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(HEAVY.into()))
}

/// Whether the Workshop fonts are installed in `ctx` yet. egui takes new
/// fonts at the start of the next pass, so for the first frame or two
/// [`heavy`] text would panic; the HUD systems wait for this.
pub fn workshop_fonts_ready(ctx: &egui::Context) -> bool {
    ctx.fonts(|f| {
        f.definitions()
            .families
            .contains_key(&FontFamily::Name(HEAVY.into()))
    })
}

/// egui's default fonts with Nunito SemiBold first for proportional text,
/// JetBrains Mono Bold first for monospace, and the heavy family (the
/// Workshop's fonts: [`theme_fonts`] of Workshop day).
pub fn workshop_fonts() -> FontDefinitions {
    theme_fonts(ThemeId::Day.fonts())
}

/// egui's fonts for a theme: its body face first for proportional text,
/// its heavy face for the heavy family, JetBrains Mono Bold for
/// monospace; egui's defaults stay as fallbacks for symbols and emoji.
/// Every bundled face is registered, so switching themes only reorders
/// the families.
pub fn theme_fonts(theme: ThemeFonts) -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    for font in UiFont::ALL {
        defs.font_data.insert(
            font.name().into(),
            Arc::new(FontData::from_static(font.bytes())),
        );
    }
    defs.font_data.insert(
        "JetBrainsMono-Bold".into(),
        Arc::new(FontData::from_static(fonts::JETBRAINS_MONO_BOLD)),
    );
    let fallbacks = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let proportional = defs.families.entry(FontFamily::Proportional).or_default();
    proportional.insert(0, theme.body.name().into());
    // A face cut to Latin falls back to Nunito before egui's defaults.
    proportional.insert(1, UiFont::NunitoSemiBold.name().into());
    defs.families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "JetBrainsMono-Bold".into());
    let mut heavy = vec![
        theme.heavy.name().to_string(),
        UiFont::NunitoExtraBold.name().to_string(),
    ];
    heavy.extend(fallbacks);
    defs.families.insert(FontFamily::Name(HEAVY.into()), heavy);
    defs
}

/// An egui stroke of width `width`.
pub fn stroke(width: f32, color: Color32) -> Stroke {
    Stroke::new(width, color)
}

fn shadow(ink: Color32, drop: i8) -> Shadow {
    Shadow {
        offset: [0, drop],
        blur: 0,
        spread: 0,
        color: ink,
    }
}

/// A card's shadow in theme `p`: its colour, drop and blur (a hard ink
/// drop in the Workshop).
fn card_shadow(p: &Palette) -> Shadow {
    Shadow {
        offset: [0, p.shadow_drop.round() as i8],
        blur: p.shadow_blur.round() as u8,
        spread: 0,
        color: egui_color(p.shadow),
    }
}

/// The egui style of a theme: white (or night) cards with a 2.5 ink
/// border, radius 14 and a solid 4-unit bottom shadow; ink-outlined
/// widgets; Nunito and JetBrains Mono.
pub fn workshop_style(theme: &Theme) -> egui::Style {
    let p = &theme.palette;
    let c = egui_color;
    let ink = c(p.ink);
    let text = c(p.text);
    let mut style = egui::Style::default();
    let mut v = if theme.is_night() {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.override_text_color = Some(text);
    v.weak_text_color = Some(c(p.text_secondary));
    v.panel_fill = c(p.tile);
    v.window_fill = c(p.tile);
    v.window_stroke = stroke(p.outline, ink);
    v.window_corner_radius = CornerRadius::same(14);
    v.window_shadow = card_shadow(p);
    v.popup_shadow = shadow(c(p.shadow), 3);
    v.menu_corner_radius = CornerRadius::same(10);
    v.faint_bg_color = c(p.well);
    v.extreme_bg_color = c(p.raised);
    v.text_edit_bg_color = Some(c(p.raised));
    v.code_bg_color = c(p.well);
    v.hyperlink_color = c(p.io_text);
    v.warn_fg_color = c(p.on_text);
    v.error_fg_color = c(p.fault_text);
    v.selection.bg_fill = c(p.on);
    v.selection.stroke = stroke(2.0, c(p.on_ink));
    v.slider_trailing_fill = true;

    let widget = |fill: Color, outline: Stroke, expansion: f32| egui::style::WidgetVisuals {
        bg_fill: c(fill),
        weak_bg_fill: c(fill),
        bg_stroke: outline,
        corner_radius: CornerRadius::same(10),
        fg_stroke: stroke(1.5, text),
        expansion,
    };
    v.widgets.noninteractive = widget(p.tile, stroke(2.0, c(p.divider)), 0.0);
    v.widgets.inactive = widget(p.raised, stroke(2.0, ink), 0.0);
    v.widgets.hovered = widget(p.hover, stroke(2.0, ink), 1.0);
    v.widgets.active = widget(p.hover, stroke(2.5, ink), 0.0);
    v.widgets.open = widget(p.hover, stroke(2.0, ink), 0.0);
    style.visuals = v;

    style.spacing.item_spacing = EVec2::new(8.0, 7.0);
    style.spacing.button_padding = EVec2::new(12.0, 5.0);
    style.spacing.window_margin = Margin::same(14);
    style.spacing.menu_margin = Margin::same(8);
    style.spacing.interact_size.y = 26.0;
    // The fade is painted in the parent's colour, not the card's.
    style.spacing.scroll.fade.strength = 0.0;

    let prop = |size| FontId::new(size, FontFamily::Proportional);
    style.text_styles = [
        (TextStyle::Heading, heavy(20.0)),
        (TextStyle::Body, prop(14.0)),
        (TextStyle::Button, heavy(14.0)),
        (TextStyle::Small, prop(13.0)),
        (TextStyle::Monospace, FontId::monospace(13.0)),
    ]
    .into();
    style
}

/// A floating HUD card frame.
pub fn card(palette: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(egui_color(palette.tile))
        .stroke(stroke(palette.outline, egui_color(palette.ink)))
        .corner_radius(CornerRadius::same(16))
        .shadow(card_shadow(palette))
        .inner_margin(Margin::symmetric(12, 10))
}

/// Height of a chunky button's bottom edge.
const BUTTON_EDGE: f32 = 3.0;

/// A chunky button: ink outline, a solid bottom edge that the button
/// loses while pressed, marigold when `primary`.
pub fn chunky_button(
    ui: &mut Ui,
    palette: &Palette,
    label: impl Into<WidgetText>,
    primary: bool,
) -> Response {
    let galley = button_galley(ui, label);
    let width = chunky_width(&galley);
    chunky_button_with(ui, palette, width, primary, |painter, face, colour| {
        painter.galley_with_override_text_color(
            face.center() - galley.size() * 0.5,
            galley,
            colour,
        );
    })
}

fn button_galley(ui: &Ui, label: impl Into<WidgetText>) -> std::sync::Arc<egui::Galley> {
    label.into().into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        TextStyle::Button,
    )
}

fn chunky_width(galley: &egui::Galley) -> f32 {
    (galley.size().x + 28.0).max(40.0)
}

/// How wide [`chunky_button`] makes a button labelled `label`.
pub fn chunky_button_width(ui: &Ui, label: impl Into<WidgetText>) -> f32 {
    chunky_width(&button_galley(ui, label))
}

/// Width of a [`chunky_icon_button`].
pub const ICON_BUTTON_WIDTH: f32 = 40.0;

/// Icons the HUD paints itself (the bundled fonts lack these glyphs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudIcon {
    Pause,
    Sun,
    Moon,
    /// A folded map (the demo map).
    Map,
    /// An arrow pointing left (back to the parent circuit).
    Back,
    /// An arrow pointing left to a bar (back to the root circuit).
    BackToRoot,
    /// A hooked arrow back (undo) or forward (redo).
    Undo,
    Redo,
}

/// A square chunky button with a painted icon.
pub fn chunky_icon_button(
    ui: &mut Ui,
    palette: &Palette,
    icon: HudIcon,
    primary: bool,
) -> Response {
    let fill = palette;
    chunky_button_with(
        ui,
        palette,
        ICON_BUTTON_WIDTH,
        primary,
        |painter, face, colour| {
            paint_icon(painter, face.center(), icon, colour, fill);
        },
    )
}

/// Paint `icon` centred at `c` in `colour`.
pub fn paint_icon(
    painter: &egui::Painter,
    c: egui::Pos2,
    icon: HudIcon,
    colour: Color32,
    palette: &Palette,
) {
    match icon {
        HudIcon::Pause => {
            for dx in [-4.0, 4.0] {
                painter.rect_filled(
                    egui::Rect::from_center_size(c + EVec2::new(dx, 0.0), EVec2::new(4.5, 14.0)),
                    CornerRadius::same(1),
                    colour,
                );
            }
        }
        HudIcon::Sun => {
            painter.circle(c, 4.5, egui_color(palette.on), stroke(2.0, colour));
            for i in 0..8 {
                let a = std::f32::consts::TAU * i as f32 / 8.0;
                let d = EVec2::new(a.cos(), a.sin());
                painter.line_segment([c + d * 7.5, c + d * 10.0], stroke(2.0, colour));
            }
        }
        HudIcon::Moon => {
            painter.circle_filled(c, 8.0, colour);
            painter.circle_filled(c + EVec2::new(4.0, -3.0), 7.0, egui_color(palette.raised));
        }
        HudIcon::Map => {
            let p = |x: f32, y: f32| c + EVec2::new(x, y);
            let outline = vec![
                p(-9.0, -6.0),
                p(-3.0, -9.0),
                p(3.0, -6.0),
                p(9.0, -9.0),
                p(9.0, 6.0),
                p(3.0, 9.0),
                p(-3.0, 6.0),
                p(-9.0, 9.0),
            ];
            painter.add(egui::Shape::convex_polygon(
                vec![p(3.0, -6.0), p(9.0, -9.0), p(9.0, 6.0), p(3.0, 9.0)],
                egui_color(palette.on),
                Stroke::NONE,
            ));
            painter.add(egui::Shape::closed_line(outline, stroke(2.0, colour)));
            painter.line_segment([p(-3.0, -9.0), p(-3.0, 6.0)], stroke(2.0, colour));
            painter.line_segment([p(3.0, -6.0), p(3.0, 9.0)], stroke(2.0, colour));
        }
        HudIcon::Back | HudIcon::BackToRoot => {
            // A bold arrow; the root arrow is shifted right of its bar.
            let dx = if icon == HudIcon::BackToRoot {
                2.5
            } else {
                0.0
            };
            let p = |x: f32, y: f32| c + EVec2::new(x + dx, y);
            let line = stroke(2.5, colour);
            painter.line_segment([p(-6.5, 0.0), p(7.0, 0.0)], line);
            painter.add(egui::Shape::line(
                vec![p(-1.0, -6.0), p(-7.0, 0.0), p(-1.0, 6.0)],
                line,
            ));
            if icon == HudIcon::BackToRoot {
                painter.line_segment([p(-10.5, -7.0), p(-10.5, 7.0)], line);
            }
        }
        HudIcon::Undo | HudIcon::Redo => {
            // Undo: an arrowhead pointing left at the top, the shaft
            // hooking round to the right and back; redo is its mirror.
            let sx = if icon == HudIcon::Undo { 1.0 } else { -1.0 };
            let p = |x: f32, y: f32| c + EVec2::new(sx * x, y);
            let mut shaft = vec![p(-5.0, -4.0), p(2.0, -4.0)];
            shaft.extend((1..=12).map(|i| {
                let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / 12.0;
                p(2.0 + 5.0 * a.cos(), 1.0 + 5.0 * a.sin())
            }));
            shaft.push(p(-4.0, 6.0));
            painter.add(egui::Shape::line(shaft, stroke(2.5, colour)));
            painter.add(egui::Shape::convex_polygon(
                vec![p(-10.0, -4.0), p(-4.0, -9.0), p(-4.0, 1.0)],
                colour,
                Stroke::NONE,
            ));
        }
    }
}

/// A chunky button `width` wide whose face content `paint` draws (given
/// the face rectangle and the text colour). Every chunky button is made
/// here, so this is where they get their sounds (a click, and a hover as
/// the pointer comes on: `audio::ui_sounds`).
pub fn chunky_button_with(
    ui: &mut Ui,
    palette: &Palette,
    width: f32,
    primary: bool,
    paint: impl FnOnce(&egui::Painter, egui::Rect, Color32),
) -> Response {
    let body = EVec2::new(width, 34.0);
    let (rect, response) =
        ui.allocate_exact_size(body + EVec2::new(0.0, BUTTON_EDGE), Sense::click());
    crate::audio::ui_sounds::button(&response);
    if ui.is_rect_visible(rect) {
        let ink = egui_color(palette.ink);
        let pressed = response.is_pointer_button_down_on();
        let top = rect.min + EVec2::new(0.0, if pressed { BUTTON_EDGE } else { 0.0 });
        let face = egui::Rect::from_min_size(top, body);
        let painter = ui.painter();
        let radius = CornerRadius::same(10);
        if !pressed {
            painter.rect_filled(face.translate(EVec2::new(0.0, BUTTON_EDGE)), radius, ink);
        }
        let fill = if primary {
            palette.on
        } else if response.hovered() {
            palette.hover
        } else {
            palette.raised
        };
        painter.rect(
            face,
            radius,
            egui_color(fill),
            stroke(2.5, ink),
            StrokeKind::Inside,
        );
        let colour = egui_color(if primary {
            palette.on_ink
        } else {
            palette.text
        });
        paint(painter, face, colour);
    }
    response
}

/// A small uppercase caption (`TICK`, `SPEED`).
pub fn caption(palette: &Palette, text: &str) -> egui::RichText {
    egui::RichText::new(text.to_uppercase())
        .text_style(TextStyle::Button)
        .size(12.0)
        .color(egui_color(palette.text_secondary))
}

/// The UI scale in effect for a window of `window` logical pixels: the
/// player's [`Settings`] limited to what the HUD layout has room for
/// ([`effective_ui_scale`]), 100% without settings (tools, tests).
pub fn ui_scale_for(settings: Option<&Settings>, window: Vec2) -> f32 {
    settings.map_or(1.0, |s| effective_ui_scale(s.ui_scale, window))
}

/// Install the fonts once, the style whenever the theme changes, and the
/// UI scale (egui's zoom factor, so every card, text and the
/// [`HudLayout`], which is laid out in egui points, scale together). egui
/// takes new fonts at the start of the next pass, so the style (whose
/// text styles name the heavy family) is applied from the frame after.
pub fn apply_workshop_ui_system(
    mut contexts: EguiContexts,
    theme: Res<Theme>,
    settings: Option<Res<Settings>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut fonts_set: Local<Option<ThemeFonts>>,
    mut applied: Local<Option<ThemeId>>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    if fonts_set.is_none() {
        ctx.set_fonts(theme_fonts(theme.fonts()));
        // The scale is a setting: keep Ctrl +/- from changing it.
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        *fonts_set = Some(theme.fonts());
        return Ok(());
    }
    // Another theme's faces: egui takes them from the next pass (the
    // heavy family is always there, so nothing waits).
    if *fonts_set != Some(theme.fonts()) {
        ctx.set_fonts(theme_fonts(theme.fonts()));
        *fonts_set = Some(theme.fonts());
    }
    if let Ok(window) = windows.single() {
        let scale = ui_scale_for(settings.as_deref(), window.size());
        if (ctx.zoom_factor() - scale).abs() > 1e-4 {
            ctx.set_zoom_factor(scale);
        }
    }
    if *applied != Some(theme.id) || theme.is_changed() {
        let style = workshop_style(&theme);
        ctx.set_theme(if theme.is_night() {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        ctx.all_styles_mut(|s| *s = style.clone());
        *applied = Some(theme.id);
    }
    // "Reduce motion": egui opens, closes and fades at once.
    let animation = animation_time(settings.as_deref());
    if ctx.global_style().animation_time != animation {
        ctx.all_styles_mut(|s| s.animation_time = animation);
    }
    Ok(())
}

/// How long egui's animations (opening a section, fading) take: none with
/// "Reduce motion".
pub fn animation_time(settings: Option<&Settings>) -> f32 {
    if settings.is_some_and(|s| s.reduce_motion) {
        0.0
    } else {
        egui::Style::default().animation_time
    }
}

/// A compact Day/Night switch: one chunky button showing the other
/// mode's icon. Returns the mode to switch to when clicked.
pub fn day_night_button(ui: &mut Ui, theme: &Theme) -> Option<ThemeMode> {
    let (icon, other, tip) = if theme.is_night() {
        (HudIcon::Sun, ThemeMode::Day, "Workshop day")
    } else {
        (HudIcon::Moon, ThemeMode::Night, "Workshop night")
    };
    chunky_icon_button(ui, &theme.palette, icon, false)
        .on_hover_text(tip)
        .clicked()
        .then_some(other)
}

/// A small chip that is one of a choice (speed, width, tabs): ink-filled
/// when `on`, the chosen one. Choosing it makes the toggle sound;
/// clicking the chosen one again is silent. For a chip that switches
/// something on and off, see [`toggle_chip`].
pub fn chip(ui: &mut Ui, palette: &Palette, text: impl Into<String>, on: bool) -> Response {
    chip_sized(ui, palette, text, on, None)
}

/// A chip at least `min_width` wide (equal-width chip rows).
pub fn chip_sized(
    ui: &mut Ui,
    palette: &Palette,
    text: impl Into<String>,
    on: bool,
    min_width: Option<f32>,
) -> Response {
    let response = paint_chip(ui, palette, text, on, min_width);
    crate::audio::ui_sounds::choice(&response, on);
    response
}

/// A chip that switches something on (`on`, ink-filled) and off: a mute,
/// a bit. It looks like [`chip`] and sounds on and off.
pub fn toggle_chip(ui: &mut Ui, palette: &Palette, text: impl Into<String>, on: bool) -> Response {
    let response = paint_chip(ui, palette, text, on, None);
    crate::audio::ui_sounds::toggle(&response, on);
    response
}

fn paint_chip(
    ui: &mut Ui,
    palette: &Palette,
    text: impl Into<String>,
    on: bool,
    min_width: Option<f32>,
) -> Response {
    let text: String = text.into();
    let galley = ui.painter().layout_no_wrap(
        text,
        heavy(13.0),
        egui_color(if on { palette.tile } else { palette.text }),
    );
    let width = (galley.size().x + 22.0).max(min_width.unwrap_or(0.0));
    let (rect, response) = ui.allocate_exact_size(EVec2::new(width, CHIP_HEIGHT), Sense::click());
    if ui.is_rect_visible(rect) {
        // A disabled UI paints faded; the chosen chip of a disabled row
        // (a read-only inspector) is painted solid, so the current choice
        // stays readable, in the night theme too.
        let mut painter = ui.painter().clone();
        if on && !ui.is_enabled() {
            let undone = painter.opacity() / ui.visuals().disabled_alpha().max(0.01);
            painter.set_opacity(undone);
        }
        let fill = if on {
            palette.text
        } else if response.hovered() {
            palette.hover
        } else {
            palette.raised
        };
        painter.rect(
            rect,
            CornerRadius::same(9),
            egui_color(fill),
            stroke(2.0, egui_color(palette.ink)),
            StrokeKind::Inside,
        );
        painter.galley(
            rect.center() - galley.size() * 0.5,
            galley,
            Color32::PLACEHOLDER,
        );
    }
    response
}

/// Height of a [`chip`].
pub const CHIP_HEIGHT: f32 = 28.0;

/// A thin vertical rule between groups in a card row.
pub fn rule(ui: &mut Ui, palette: &Palette, height: f32) {
    let (rect, _) = ui.allocate_exact_size(EVec2::new(2.0, height), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(1), egui_color(palette.divider));
}

/// A live value as the HUD shows it: `on`/`off` for one bit, otherwise
/// hex and decimal (`0x2A · 42`).
pub fn format_live_value(width: u8, value: u64) -> String {
    if width <= 1 {
        if value != 0 { "on" } else { "off" }.to_string()
    } else {
        let digits = usize::from(width).div_ceil(4);
        format!("0x{value:0digits$X} · {value}")
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// HUD layout
// ─────────────────────────────────────────────────────────────────────────────

/// Height of the top row of cards (file, transport, build status).
pub const TOP_CARD_HEIGHT: f32 = 60.0;
/// The zoom row beside the minimap: `−`, the percentage, `+`.
pub const ZOOM_ROW: Vec2 = Vec2::new(176.0, 43.0);
/// Slots in the parts bar: nine numbered parts and the wire tool.
pub const PART_SLOTS: usize = 10;
/// Space between slots, and the extra space before the wire tool.
pub const SLOT_GAP: f32 = 8.0;
pub const TOOL_GAP: f32 = 14.0;

/// The transport card's width (top row) in the full and compact layouts.
/// Its contents are fixed except the tick, which
/// [`crate::sim::systems::tick_label`] keeps to a fixed number of
/// characters.
pub const TRANSPORT_WIDTH: f32 = 730.0;
pub const TRANSPORT_WIDTH_COMPACT: f32 = 628.0;
/// The most the build status card (top right) takes.
pub const STATUS_WIDTH: f32 = 200.0;
/// The least room the file card (top left) gets: the badge, a readable
/// title and its buttons, with both back buttons of a nested view.
pub const FILE_MIN_WIDTH: f32 = 396.0;

/// The window width from which a landscape phone puts the transport and
/// file cards in one row.
const ONE_TOP_ROW_FROM: f32 = 720.0;
/// The Undo and Redo buttons with the space before each: what the file
/// card needs on top of [`FILE_MIN_WIDTH`] to hold them.
pub const UNDO_BUTTONS_WIDTH: f32 = 2.0 * (ICON_BUTTON_WIDTH + 8.0);
/// The Undo and Redo buttons' own card, when the file card has no room
/// for them: two icon buttons (40 x 34 with a 3 px edge) 8 px apart, 8
/// px padding and the 2.5 px outline.
pub const UNDO_CARD: Vec2 = Vec2::new(
    2.0 * ICON_BUTTON_WIDTH + 8.0 + 2.0 * (8.0 + 2.5),
    34.0 + BUTTON_EDGE + 2.0 * (8.0 + 2.5),
);
/// The height of the touch tools' row of buttons (Move, Wire, Select).
pub const TOUCH_TOOLS_HEIGHT: f32 = 44.0;
/// The width of the touch tools' row of buttons.
pub const TOUCH_TOOLS_WIDTH: f32 = 224.0;
/// The exact-rate popover under the transport card.
pub const TRANSPORT_MORE_SIZE: Vec2 = Vec2::new(280.0, 244.0);

/// Where the floating HUD cards sit for a window size (logical pixels,
/// y down): the canvas fills the window and the cards float over it,
/// anchored to its edges. Below 1600 x 900 the layout is compact
/// (smaller margins, slots, minimap and signals card).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HudLayout {
    pub screen: Vec2,
    pub compact: bool,
    /// A phone-sized window ([`is_phone_sized`]): the cards are stacked
    /// full width, the minimap is left out and the panels (library,
    /// inspector) cover the canvas as sheets instead of sitting in columns.
    pub phone: bool,
    /// Distance of the cards from the window edges.
    pub margin: f32,
    /// Space between neighbouring cards.
    pub gap: f32,
    pub inspector_width: f32,
    pub library_width: f32,
    pub minimap: Vec2,
    /// The zoom row sits beside the minimap when there is room, else
    /// above it.
    pub zoom_beside_minimap: bool,
    /// Side of a part slot.
    pub slot: f32,
    pub parts: Vec2,
    pub signals: Vec2,
    /// The transport card (fixed size).
    pub transport: Vec2,
}

/// The narrowest canvas area a circuit is fitted into beside the left
/// column ([`HudLayout::free_area_beside_left_column`]).
pub const MIN_FIT_WIDTH: f32 = 320.0;

/// A window narrower or shorter than this (logical points) gets the phone
/// layout (also tablets held upright): the one-row card layout needs
/// 1280 x 720 points, and the scale never goes below 90%.
pub const PHONE_UNDER: Vec2 = Vec2::new(1100.0, 540.0);

/// Whether a window of `size` (logical pixels or points) is phone sized.
pub fn is_phone_sized(size: Vec2) -> bool {
    size.x < PHONE_UNDER.x || size.y < PHONE_UNDER.y
}

impl HudLayout {
    /// The phone layout: from the top the transport card, the file card,
    /// the panels (full width, over the canvas); from the bottom the
    /// parts bar (it scrolls sideways), a row with the zoom buttons and
    /// the Undo and Redo card, and the signals card.
    fn phone(screen: Vec2) -> Self {
        let margin = 6.0;
        let gap = 6.0;
        let width = (screen.x - 2.0 * margin).max(200.0);
        // A wide (landscape) phone: the bottom cards take the left half and
        // the panels the right half.
        let wide = screen.x >= 600.0 && screen.y < 520.0;
        // Room for the transport card beside the file card.
        let one_row = wide && screen.x >= ONE_TOP_ROW_FROM;
        let stack = if wide {
            // Half the window, but room for the zoom buttons and the touch
            // tools side by side.
            (screen.x * 0.5 - margin - gap * 0.5).max(ZOOM_ROW.x + gap + TOUCH_TOOLS_WIDTH)
        } else {
            width
        };
        // A short (landscape) phone gets smaller slots.
        let slot = if screen.y < 460.0 { 40.0 } else { 48.0 };
        // The tab row, the slots with their number and edge, and the
        // sideways scroll bar.
        let parts = Vec2::new(stack, slot + 3.0 + CHIP_HEIGHT + 10.0 + 24.0 + 6.0 + 8.0);
        Self {
            screen,
            compact: true,
            phone: true,
            margin,
            gap,
            inspector_width: width,
            library_width: width,
            minimap: Vec2::ZERO,
            zoom_beside_minimap: true,
            slot,
            parts,
            signals: Vec2::new(stack.min(420.0), 176.0),
            transport: Vec2::new(
                if one_row {
                    // Beside the file card, which keeps room for its Undo
                    // and Redo buttons; the transport card scrolls.
                    (width - gap - FILE_MIN_WIDTH - UNDO_BUTTONS_WIDTH).max(200.0)
                } else {
                    width
                },
                TOP_CARD_HEIGHT,
            ),
        }
    }

    /// The row of the zoom buttons and the Undo and Redo card, phone
    /// layout: just above the parts bar.
    fn phone_row_top(&self) -> f32 {
        let height = if self.wide_phone() {
            // Undo and Redo are in the file card; the touch tools share
            // the row with the zoom buttons.
            ZOOM_ROW.y.max(TOUCH_TOOLS_HEIGHT)
        } else {
            UNDO_CARD.y.max(ZOOM_ROW.y)
        };
        self.parts_rect().min.y - self.gap - height
    }

    /// A phone held sideways: the bottom cards take the left half of the
    /// window, the panels and the signals card the right half.
    pub fn wide_phone(&self) -> bool {
        self.phone && self.screen.x >= 600.0 && self.screen.y < 520.0
    }

    /// A phone held sideways and wide enough for the transport card and
    /// the file card (with Undo and Redo) side by side.
    pub fn one_top_row(&self) -> bool {
        self.wide_phone() && self.screen.x >= ONE_TOP_ROW_FROM
    }

    /// Where the bottom of a message toast sits (y down): above the
    /// bottom cards of the phone layout.
    pub fn phone_toast_bottom(&self) -> f32 {
        if self.wide_phone() {
            self.phone_row_top() - self.gap
        } else {
            self.signals_rect().max.y - 52.0 - self.gap
        }
    }

    pub fn new(screen: Vec2) -> Self {
        if is_phone_sized(screen) {
            return Self::phone(screen);
        }
        let compact = screen.x < 1600.0 || screen.y < 900.0;
        let (margin, gap, inspector_width, library_width, minimap, slot, signals_h) = if compact {
            (
                16.0,
                12.0,
                296.0,
                330.0,
                Vec2::new(200.0, 128.0),
                52.0,
                176.0,
            )
        } else {
            (
                24.0,
                16.0,
                320.0,
                360.0,
                Vec2::new(250.0, 168.0),
                64.0,
                250.0,
            )
        };
        let slots = PART_SLOTS as f32;
        // Card padding 14 a side; tab row 28, a 10 gap, the slot with its
        // 3-unit edge, padding 10 above and 14 below.
        let parts = Vec2::new(
            slots * slot + (slots - 1.0) * SLOT_GAP + TOOL_GAP + 28.0,
            slot + 3.0 + CHIP_HEIGHT + 10.0 + 24.0 + 6.0,
        );
        let room = (screen.x - margin) - (screen.x + parts.x) * 0.5 - gap;
        let signals = Vec2::new(room.clamp(240.0, 560.0), signals_h);
        let zoom_beside_minimap =
            margin + minimap.x + gap + ZOOM_ROW.x + gap <= (screen.x - parts.x) * 0.5;
        Self {
            screen,
            compact,
            phone: false,
            margin,
            gap,
            inspector_width,
            library_width,
            minimap,
            zoom_beside_minimap,
            slot,
            parts,
            signals,
            transport: Vec2::new(
                if compact {
                    TRANSPORT_WIDTH_COMPACT
                } else {
                    TRANSPORT_WIDTH
                },
                TOP_CARD_HEIGHT,
            ),
        }
    }

    /// The transport card: centred, unless the file card or the build
    /// status would not get their room beside it.
    pub fn transport_rect(&self) -> Rect {
        if self.phone {
            let min = Vec2::splat(self.margin);
            return Rect::from_corners(min, min + self.transport);
        }
        let w = self.transport.x;
        let lo = self.margin + FILE_MIN_WIDTH + self.gap;
        let hi = self.screen.x - self.margin - STATUS_WIDTH - self.gap - w;
        let x = ((self.screen.x - w) * 0.5).min(hi).max(lo);
        Rect::new(x, self.margin, x + w, self.margin + self.transport.y)
    }

    /// The room for the file card, top left: up to the transport card.
    /// The card is as wide as its contents, at most this.
    pub fn file_rect(&self) -> Rect {
        if self.one_top_row() {
            // Beside the transport card: one row of cards on top.
            return Rect::new(
                self.transport_rect().max.x + self.gap,
                self.margin,
                self.screen.x - self.margin,
                self.margin + TOP_CARD_HEIGHT,
            );
        }
        if self.phone {
            let y = self.margin + TOP_CARD_HEIGHT + self.gap;
            return Rect::new(
                self.margin,
                y,
                self.screen.x - self.margin,
                y + TOP_CARD_HEIGHT,
            );
        }
        Rect::new(
            self.margin,
            self.margin,
            self.transport_rect().min.x - self.gap,
            self.margin + TOP_CARD_HEIGHT,
        )
    }

    /// The room for the build status card, top right: from the transport
    /// card to the edge.
    pub fn status_rect(&self) -> Rect {
        if self.phone {
            // No room beside the transport card: the status is not shown.
            let p = Vec2::new(self.screen.x - self.margin, self.margin);
            return Rect::from_corners(p, p);
        }
        Rect::new(
            self.transport_rect().max.x + self.gap,
            self.margin,
            self.screen.x - self.margin,
            self.margin + TOP_CARD_HEIGHT,
        )
    }

    /// The build error details: beside the inspector column (which may
    /// be open below the status card), clear of the library drawer, down
    /// to the bottom row at most.
    pub fn build_details_rect(&self) -> Rect {
        if self.phone {
            return Rect::new(
                self.margin,
                self.top_band(),
                self.screen.x - self.margin,
                self.bottom_band() - self.gap,
            );
        }
        let right = self.inspector_rect().min.x - self.gap;
        let left = (right - self.inspector_width).max(self.margin + self.library_width + self.gap);
        Rect::new(left, self.top_band(), right, self.bottom_band() - self.gap)
    }

    /// The exact-rate popover: under the transport card, between the
    /// library drawer and the build error details.
    pub fn transport_more_rect(&self) -> Rect {
        if self.phone {
            let min = Vec2::new(self.margin, self.margin + TOP_CARD_HEIGHT + self.gap);
            return Rect::from_corners(min, min + TRANSPORT_MORE_SIZE);
        }
        let w = TRANSPORT_MORE_SIZE.x;
        let lo = self.margin + self.library_width + self.gap;
        let hi = self.build_details_rect().min.x - self.gap - w;
        let x = self.transport_rect().min.x.min(hi).max(lo);
        let min = Vec2::new(x, self.top_band());
        Rect::from_corners(min, min + TRANSPORT_MORE_SIZE)
    }

    /// Below the top row of cards.
    pub fn top_band(&self) -> f32 {
        let rows = if self.phone && !self.one_top_row() {
            2.0
        } else {
            1.0
        };
        self.margin + rows * (TOP_CARD_HEIGHT + self.gap)
    }

    pub fn minimap_rect(&self) -> Rect {
        let min = Vec2::new(self.margin, self.screen.y - self.margin - self.minimap.y);
        Rect::from_corners(min, min + self.minimap)
    }

    pub fn zoom_rect(&self) -> Rect {
        if self.phone {
            let min = Vec2::new(self.margin, self.parts_rect().min.y - self.gap - ZOOM_ROW.y);
            return Rect::from_corners(min, min + ZOOM_ROW);
        }
        let map = self.minimap_rect();
        let min = if self.zoom_beside_minimap {
            Vec2::new(
                map.max.x + self.gap,
                self.screen.y - self.margin - ZOOM_ROW.y,
            )
        } else {
            Vec2::new(self.margin, map.min.y - self.gap * 0.5 - ZOOM_ROW.y)
        };
        Rect::from_corners(min, min + ZOOM_ROW)
    }

    pub fn parts_rect(&self) -> Rect {
        let min = Vec2::new(
            if self.phone {
                self.margin
            } else {
                (self.screen.x - self.parts.x) * 0.5
            },
            self.screen.y - self.margin - self.parts.y,
        );
        Rect::from_corners(min, min + self.parts)
    }

    pub fn signals_rect(&self) -> Rect {
        if self.wide_phone() {
            let left = self.margin + self.parts.x + self.gap;
            let max = self.screen - Vec2::splat(self.margin);
            return Rect::from_corners(Vec2::new(left, max.y - self.signals.y), max);
        }
        if self.phone {
            // Above the touch tools, which are above the zoom row.
            let max = Vec2::new(
                self.margin + self.parts.x,
                self.phone_row_top() - self.gap - TOUCH_TOOLS_HEIGHT - self.gap,
            );
            return Rect::from_corners(max - self.signals, max);
        }
        let min = self.screen - Vec2::splat(self.margin) - self.signals;
        Rect::from_corners(min, min + self.signals)
    }

    /// The inspector column: right edge, from below the top row down to
    /// just above the signals card (the card is as tall as its content,
    /// up to this).
    pub fn inspector_rect(&self) -> Rect {
        if self.phone {
            return self.phone_sheet();
        }
        let x = self.screen.x - self.margin - self.inspector_width;
        Rect::new(
            x,
            self.top_band(),
            x + self.inspector_width,
            self.signals_rect().min.y - self.gap,
        )
    }

    /// Whether the Undo and Redo buttons fit in the file card: its room
    /// holds them and still [`FILE_MIN_WIDTH`]. Else they get a card of
    /// their own ([`Self::undo_rect`]).
    pub fn undo_in_file_card(&self) -> bool {
        (!self.phone || self.wide_phone())
            && self.file_rect().width() >= FILE_MIN_WIDTH + UNDO_BUTTONS_WIDTH
    }

    /// The Undo and Redo card: left edge, below the file card (shown
    /// when [`Self::undo_in_file_card`] is false).
    pub fn undo_rect(&self) -> Rect {
        if self.phone {
            let zoom = self.zoom_rect();
            let min = Vec2::new(
                zoom.max.x + self.gap,
                self.parts_rect().min.y - self.gap - UNDO_CARD.y,
            );
            return Rect::from_corners(min, min + UNDO_CARD);
        }
        let min = Vec2::new(self.margin, self.top_band());
        Rect::from_corners(min, min + UNDO_CARD)
    }

    /// The left column below the top row, for the library drawer or the
    /// challenge card: [`Self::library_rect`], starting below the Undo
    /// and Redo card when `undo_card` (that card is shown).
    pub fn left_column_rect(&self, undo_card: bool) -> Rect {
        let mut rect = self.library_rect();
        if undo_card && !self.phone {
            rect.min.y = self.undo_rect().max.y + self.gap;
        }
        rect
    }

    /// The library drawer: left edge, below the file card, down to just
    /// above the minimap stack.
    pub fn library_rect(&self) -> Rect {
        if self.phone {
            return self.phone_sheet();
        }
        let bottom = self.minimap_rect().min.y.min(self.zoom_rect().min.y) - self.gap;
        Rect::new(
            self.margin,
            self.top_band(),
            self.margin + self.library_width,
            bottom,
        )
    }

    /// The panels (library, challenge, inspector), phone layout: full
    /// width below the top rows, down to just above the bottom cards but
    /// at most two thirds of the room, so some canvas stays visible.
    fn phone_sheet(&self) -> Rect {
        let top = self.top_band();
        if self.wide_phone() {
            // Down to the signals card (shut: one bar) at the bottom right.
            let left = self.margin + self.parts.x + self.gap;
            let bottom = self.screen.y - self.margin - 52.0 - self.gap;
            return Rect::new(
                left,
                top,
                self.screen.x - self.margin,
                bottom.max(top + 80.0),
            );
        }
        // Down to above the signals card (shut: one bar).
        let bottom = self.signals_rect().max.y - 52.0 - self.gap;
        let height = ((bottom - top) * 0.66)
            .max(160.0)
            .min((bottom - top).max(0.0));
        Rect::new(self.margin, top, self.screen.x - self.margin, top + height)
    }

    /// The touch tools' buttons (Move, Wire, Select): at the top of the
    /// canvas right of the left column on a full-size layout; on a phone
    /// in the bottom stack, so no panel covers them.
    pub fn touch_tools_rect(&self) -> Rect {
        if self.wide_phone() {
            let zoom = self.zoom_rect();
            let min = Vec2::new(zoom.max.x + self.gap, zoom.max.y - TOUCH_TOOLS_HEIGHT);
            return Rect::from_corners(min, Vec2::new(self.margin + self.parts.x, zoom.max.y));
        }
        if self.phone {
            let bottom = self.phone_row_top() - self.gap;
            let min = Vec2::new(self.margin, bottom - TOUCH_TOOLS_HEIGHT);
            return Rect::from_corners(min, Vec2::new(self.screen.x - self.margin, bottom));
        }
        // Not a card the free area gives room to: the canvas runs under
        // it, right of the left column (library or challenge card).
        let min = Vec2::new(self.library_rect().max.x + self.gap, self.top_band());
        Rect::from_corners(min, min + Vec2::new(0.0, TOUCH_TOOLS_HEIGHT))
    }

    /// Top of the bottom row of cards.
    pub fn bottom_band(&self) -> f32 {
        [
            if self.phone {
                self.touch_tools_rect().min.y
            } else {
                f32::INFINITY
            },
            self.minimap_rect().min.y,
            self.zoom_rect().min.y,
            self.parts_rect().min.y,
            if self.wide_phone() {
                f32::INFINITY
            } else {
                self.signals_rect().min.y
            },
        ]
        .into_iter()
        .fold(f32::INFINITY, f32::min)
    }

    /// The layout of a window `window` logical pixels large at UI scale
    /// `scale`: the cards are laid out in egui points, `window / scale`.
    pub fn scaled(window: Vec2, scale: f32) -> Self {
        Self::new(window / scale.max(0.1))
    }

    /// [`Self::free_area`] in the window's logical pixels (the canvas
    /// camera's units) at UI scale `scale`.
    pub fn free_area_in_window(&self, scale: f32) -> Rect {
        let free = self.free_area();
        Rect::from_corners(free.min * scale, free.max * scale)
    }

    /// [`Self::free_area_beside_left_column`] in the window's logical
    /// pixels at UI scale `scale`.
    pub fn free_area_beside_left_column_in_window(&self, scale: f32) -> Rect {
        let free = self.free_area_beside_left_column();
        Rect::from_corners(free.min * scale, free.max * scale)
    }

    /// [`Self::free_area`] right of the left column, for a circuit shown
    /// beside a card there (the challenge card), so the card covers none
    /// of it; the whole free area when that would leave less than
    /// [`MIN_FIT_WIDTH`].
    pub fn free_area_beside_left_column(&self) -> Rect {
        let mut free = self.free_area();
        let left = self.left_column_rect(false).max.x + self.gap;
        if free.max.x - left >= MIN_FIT_WIDTH {
            free.min.x = left;
        }
        free
    }

    /// The canvas area no card covers: between the top and bottom rows,
    /// left of the inspector column. The camera fits circuits into it.
    pub fn free_area(&self) -> Rect {
        if self.phone {
            // Beside the panels' half of a wide phone.
            let right = if self.wide_phone() {
                self.margin + self.parts.x
            } else {
                self.screen.x - self.margin
            };
            return Rect::new(
                self.margin,
                self.top_band(),
                right,
                self.bottom_band() - self.gap,
            );
        }
        Rect::new(
            self.margin,
            self.top_band(),
            self.inspector_rect().min.x - self.gap,
            self.bottom_band() - self.gap,
        )
    }
}

/// A bevy rectangle as an egui one (both logical pixels, y down).
pub fn egui_rect(r: Rect) -> egui::Rect {
    egui::Rect::from_min_max(egui::pos2(r.min.x, r.min.y), egui::pos2(r.max.x, r.max.y))
}

/// A window position (logical pixels, y down: the cursor, a world point
/// on screen) in egui points, which the UI scale (egui's `zoom_factor`)
/// makes larger than a logical pixel.
pub fn window_to_egui(pos: Vec2, zoom_factor: f32) -> egui::Pos2 {
    let z = if zoom_factor > 0.0 { zoom_factor } else { 1.0 };
    egui::pos2(pos.x / z, pos.y / z)
}

/// The egui half of the theme: fonts and style.
/// Expects bevy_egui's plugin and [`crate::theme::ThemePlugin`].
pub struct WorkshopUiPlugin;

impl Plugin for WorkshopUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(EguiPrimaryContextPass, apply_workshop_ui_system);
    }
}

/// Laying out HUD cards in a headless egui context, to measure them.
#[cfg(test)]
pub(crate) mod test_ui {
    use super::*;

    /// Run one egui frame with no renderer behind it. The font atlas
    /// uploads it returns are dropped on purpose: egui asserts that a
    /// texture delta is not dropped unapplied.
    pub fn run(
        ctx: &egui::Context,
        input: egui::RawInput,
        ui: impl FnMut(&mut Ui),
    ) -> egui::FullOutput {
        let mut out = ctx.run_ui(input, ui);
        out.textures_delta.clear();
        out
    }

    /// A context with `theme`'s fonts and style.
    pub fn ctx(theme: &Theme) -> egui::Context {
        let ctx = egui::Context::default();
        ctx.set_fonts(theme_fonts(theme.fonts()));
        for _ in 0..2 {
            run(&ctx, screen(), |_| {});
        }
        assert!(workshop_fonts_ready(&ctx));
        ctx.all_styles_mut(|s| *s = workshop_style(theme));
        ctx
    }

    fn screen() -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(4000.0, 2000.0),
            )),
            ..Default::default()
        }
    }

    /// The rectangle a card drawn by `card` takes in an area at the
    /// origin (after egui's sizing pass).
    pub fn measure(ctx: &egui::Context, mut card: impl FnMut(&mut Ui)) -> egui::Rect {
        let mut rect = egui::Rect::NOTHING;
        for _ in 0..3 {
            run(ctx, screen(), |ui| {
                rect = egui::Area::new(egui::Id::new("measured"))
                    .fixed_pos(egui::Pos2::ZERO)
                    .show(ui.ctx(), |ui| card(ui))
                    .response
                    .rect;
            });
        }
        rect
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One egui frame with the pointer at `at` (if any), pressed or
    /// released there, drawing `ui`; the interface cues it noted.
    fn frame(
        ctx: &egui::Context,
        at: Option<egui::Pos2>,
        button: Option<bool>,
        mut ui: impl FnMut(&mut Ui),
    ) -> Vec<crate::audio::ui_sounds::UiCue> {
        let mut events = Vec::new();
        match at {
            Some(pos) => {
                events.push(egui::Event::PointerMoved(pos));
                if let Some(pressed) = button {
                    events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
            }
            None => events.push(egui::Event::PointerGone),
        }
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            events,
            ..Default::default()
        };
        test_ui::run(ctx, input, |root| {
            egui::Area::new(egui::Id::new("sounds"))
                .fixed_pos(egui::Pos2::ZERO)
                .show(root.ctx(), |area| ui(area));
        });
        crate::audio::ui_sounds::take_noted(ctx)
    }

    /// The shared widgets note their own sounds: a hover once as the
    /// pointer comes on (not while it stays, again when it comes back),
    /// a click when clicked; a choice chip knocks when chosen, a toggle
    /// chip on and off.
    #[test]
    fn the_shared_widgets_note_their_sounds() {
        use crate::audio::ui_sounds::UiCue;
        let theme = Theme::default();
        let palette = theme.palette;
        let ctx = test_ui::ctx(&theme);
        let rects = std::cell::Cell::new([egui::Rect::NOTHING; 2]);
        let clicks = std::cell::Cell::new(0);
        let mut draw = |ui: &mut Ui| {
            ui.horizontal(|ui| {
                let a = chunky_button(ui, &palette, "Step", false);
                let b = chunky_icon_button(ui, &palette, HudIcon::Pause, false);
                clicks.set(clicks.get() + usize::from(a.clicked()));
                rects.set([a.rect, b.rect]);
            });
        };
        assert_eq!(frame(&ctx, None, None, &mut draw), []);
        let (a, b) = (rects.get()[0].center(), rects.get()[1].center());
        let away = egui::pos2(700.0, 500.0);
        // Onto the button: one hover (egui may take a frame to see the
        // pointer on it), and none while the pointer stays or moves
        // about on it.
        let mut cues = frame(&ctx, Some(a), None, &mut draw);
        cues.extend(frame(&ctx, Some(a), None, &mut draw));
        assert_eq!(cues, [UiCue::Hover]);
        for _ in 0..10 {
            assert_eq!(frame(&ctx, Some(a), None, &mut draw), []);
        }
        let nudge = a + egui::vec2(3.0, 2.0);
        assert_eq!(frame(&ctx, Some(nudge), None, &mut draw), []);
        assert_eq!(frame(&ctx, Some(nudge), None, &mut draw), []);
        // Pressed and released on it: one click (and no new hover).
        assert_eq!(frame(&ctx, Some(a), Some(true), &mut draw), []);
        assert_eq!(frame(&ctx, Some(a), Some(false), &mut draw), [UiCue::Click]);
        assert_eq!(clicks.get(), 1);
        assert_eq!(frame(&ctx, Some(a), None, &mut draw), []);
        // Onto its neighbour: a hover for that one.
        let mut cues = frame(&ctx, Some(b), None, &mut draw);
        cues.extend(frame(&ctx, Some(b), None, &mut draw));
        cues.extend(frame(&ctx, Some(b), None, &mut draw));
        assert_eq!(cues, [UiCue::Hover]);
        // Away and back: a hover again.
        frame(&ctx, Some(away), None, &mut draw);
        assert_eq!(frame(&ctx, Some(away), None, &mut draw), []);
        let mut cues = frame(&ctx, Some(b), None, &mut draw);
        cues.extend(frame(&ctx, Some(b), None, &mut draw));
        cues.extend(frame(&ctx, Some(b), None, &mut draw));
        assert_eq!(cues, [UiCue::Hover]);
        frame(&ctx, Some(away), None, &mut draw);
        frame(&ctx, Some(away), None, &mut draw);

        // Chips: a choice knocks when chosen and is silent when it is
        // the chosen one already; a toggle knocks on and off.
        for (toggle, on, want) in [
            (false, false, Some(UiCue::ToggleOn)),
            (false, true, None),
            (true, false, Some(UiCue::ToggleOn)),
            (true, true, Some(UiCue::ToggleOff)),
        ] {
            let rect = std::cell::Cell::new(egui::Rect::NOTHING);
            let mut draw = |ui: &mut Ui| {
                rect.set(if toggle {
                    toggle_chip(ui, &palette, "Mute", on).rect
                } else {
                    chip(ui, &palette, "60 Hz", on).rect
                });
            };
            frame(&ctx, Some(away), None, &mut draw);
            let at = rect.get().center();
            let mut cues = Vec::new();
            for button in [None, None, Some(true), Some(false), None] {
                cues.extend(frame(&ctx, Some(at), button, &mut draw));
            }
            let mut expected = vec![UiCue::Hover];
            expected.extend(want);
            assert_eq!(cues, expected, "toggle {toggle}, on {on}");
            frame(&ctx, Some(away), None, &mut draw);
            frame(&ctx, Some(away), None, &mut draw);
        }
    }

    /// A window position lands on the same physical spot in egui points
    /// at any UI scale: points times the zoom factor give it back.
    #[test]
    fn window_positions_become_egui_points_at_any_ui_scale() {
        let cursor = Vec2::new(920.0, 460.0);
        for zoom in [1.0, 1.15, 1.3] {
            let p = window_to_egui(cursor, zoom);
            assert!((p.x * zoom - cursor.x).abs() < 1e-3, "{zoom}");
            assert!((p.y * zoom - cursor.y).abs() < 1e-3, "{zoom}");
        }
        assert_eq!(window_to_egui(cursor, 1.0), egui::pos2(920.0, 460.0));
        assert_eq!(
            window_to_egui(cursor, 1.15).round(),
            egui::pos2(800.0, 400.0)
        );
        assert_eq!(window_to_egui(cursor, 0.0), egui::pos2(920.0, 460.0));
    }

    #[test]
    fn fonts_put_nunito_and_jetbrains_first() {
        let defs = workshop_fonts();
        assert_eq!(
            defs.families[&FontFamily::Proportional][0],
            "Nunito-SemiBold"
        );
        assert_eq!(
            defs.families[&FontFamily::Monospace][0],
            "JetBrainsMono-Bold"
        );
        let heavy = &defs.families[&FontFamily::Name(HEAVY.into())];
        assert_eq!(heavy[0], "Nunito-ExtraBold");
        assert!(heavy.len() > 1, "symbol fallbacks kept");
        assert!(defs.font_data.contains_key("Nunito-ExtraBold"));
    }

    /// The fill of each chip painted by `add` (a row of chips), as
    /// painted: `(on, alpha)` in paint order.
    fn chip_fills(enabled: bool, chips: &[bool]) -> Vec<u8> {
        let theme = Theme::night();
        let ctx = egui::Context::default();
        ctx.set_fonts(workshop_fonts());
        ctx.set_global_style(workshop_style(&theme));
        let mut out = None;
        for _ in 0..3 {
            out = Some(test_ui::run(&ctx, egui::RawInput::default(), |ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    for (i, on) in chips.iter().enumerate() {
                        chip(ui, &theme.palette, format!("{i}"), *on);
                    }
                });
            }));
        }
        out.unwrap()
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(r) if r.corner_radius == CornerRadius::same(9) => {
                    Some(r.fill.a())
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_disabled_row_keeps_its_chosen_chip_solid() {
        let enabled = chip_fills(true, &[false, true, false]);
        assert_eq!(enabled, [255, 255, 255]);
        // Disabled (a read-only inspector): the others fade, the chosen
        // one does not, so the current mode or size reads at a glance.
        let disabled = chip_fills(false, &[false, true, false]);
        assert_eq!(disabled.len(), 3);
        assert!(disabled[0] < 255 && disabled[2] < 255, "{disabled:?}");
        assert_eq!(disabled[1], 255, "{disabled:?}");
    }

    #[test]
    fn style_uses_the_theme_tokens() {
        for theme in [Theme::day(), Theme::night()] {
            let style = workshop_style(&theme);
            let v = &style.visuals;
            assert_eq!(v.window_fill, egui_color(theme.palette.tile));
            assert_eq!(v.window_stroke, stroke(2.5, egui_color(theme.palette.ink)));
            assert_eq!(v.window_shadow.offset, [0, 4]);
            assert_eq!(v.window_shadow.blur, 0);
            assert_eq!(v.window_corner_radius, CornerRadius::same(14));
            assert_eq!(v.dark_mode, theme.is_night());
            assert_eq!(
                v.widgets.inactive.bg_stroke.color,
                egui_color(theme.palette.ink)
            );
            assert_eq!(style.text_styles[&TextStyle::Heading], heavy(20.0));
        }
        assert_eq!(
            egui_color(crate::theme::hex(0xFFB627)),
            Color32::from_rgb(0xFF, 0xB6, 0x27)
        );
    }

    #[test]
    fn live_values_read_like_the_inspector() {
        assert_eq!(format_live_value(1, 0), "off");
        assert_eq!(format_live_value(1, 1), "on");
        assert_eq!(format_live_value(8, 42), "0x2A · 42");
        assert_eq!(format_live_value(12, 5), "0x005 · 5");
    }

    fn overlaps(a: Rect, b: Rect) -> bool {
        !a.intersect(b).is_empty()
    }

    /// The named sizes (common laptop and desktop windows) and a sweep
    /// between 1280 x 720 and 2560 x 1440.
    fn hud_test_sizes() -> Vec<(f32, f32)> {
        let mut sizes = vec![
            (1280.0, 720.0),
            (1366.0, 768.0),
            (1440.0, 900.0),
            (1536.0, 864.0),
            (1600.0, 900.0),
            (1600.0, 1000.0),
            (1920.0, 1080.0),
            (2560.0, 1440.0),
        ];
        for w in (1280..=2560).step_by(16) {
            for h in [720, 768, 800, 864, 900, 1000, 1080, 1200, 1440] {
                sizes.push((w as f32, h as f32));
            }
        }
        sizes
    }

    #[test]
    fn hud_cards_fit_and_do_not_overlap_from_720p_to_1440p() {
        for (w, h) in hud_test_sizes() {
            assert_hud_fits(HudLayout::new(Vec2::new(w, h)), "");
        }
        // The full-size layout keeps the mockup's sizes.
        let l = HudLayout::new(Vec2::new(1920.0, 1080.0));
        assert_eq!((l.margin, l.inspector_width, l.slot), (24.0, 320.0, 64.0));
        assert!(l.zoom_beside_minimap);
        assert!(l.signals.x > 500.0);
        assert!(l.undo_in_file_card(), "room for Undo and Redo at 1080p");
        assert!(!HudLayout::new(Vec2::new(1280.0, 720.0)).undo_in_file_card());
    }

    /// At every UI scale (and Auto) the cards, laid out in egui points,
    /// still fit and do not overlap, and the free canvas area maps back
    /// into the window.
    #[test]
    fn hud_cards_fit_at_every_ui_scale() {
        use crate::settings::{UiScale, effective_ui_scale};
        for (w, h) in hud_test_sizes() {
            let window = Vec2::new(w, h);
            for choice in UiScale::choices() {
                let scale = effective_ui_scale(choice, window);
                let l = HudLayout::scaled(window, scale);
                assert_hud_fits(l, &format!(" ({} = {scale})", choice.label()));
                let free = l.free_area_in_window(scale);
                let whole = Rect::from_corners(Vec2::ZERO, window);
                assert!(
                    whole.contains(free.min) && whole.contains(free.max),
                    "free area at {w}x{h}, {scale}"
                );
            }
        }
        // 130% really is larger where there is room for it.
        let l = HudLayout::scaled(Vec2::new(1920.0, 1080.0), 1.3);
        assert!(l.screen.x < 1480.0 && l.compact);
    }

    /// The cards of `l` are inside its screen, apart, and leave the free
    /// area its share. `what` names the case in failures.
    fn assert_hud_fits(l: HudLayout, what: &str) {
        let screen = l.screen;
        let (w, h) = (screen.x, screen.y);
        let window = Rect::from_corners(Vec2::ZERO, screen);
        let top = [
            ("file", l.file_rect()),
            ("transport", l.transport_rect()),
            ("status", l.status_rect()),
        ];
        let bottom = [
            ("minimap", l.minimap_rect()),
            ("zoom", l.zoom_rect()),
            ("parts", l.parts_rect()),
            ("signals", l.signals_rect()),
        ];
        // With the Undo and Redo buttons in a card of their own, the left
        // column (library drawer or challenge card) starts below.
        let undo_card = !l.undo_in_file_card();
        let side = [
            ("inspector", l.inspector_rect()),
            ("library or challenge", l.left_column_rect(undo_card)),
            ("build details", l.build_details_rect()),
            ("exact rate", l.transport_more_rect()),
        ];
        let undo = undo_card.then(|| ("undo", l.undo_rect()));
        let all: Vec<_> = top
            .iter()
            .chain(&bottom)
            .chain(&side)
            .chain(undo.as_ref())
            .collect();
        for (name, r) in &all {
            assert!(
                window.contains(r.min) && window.contains(r.max),
                "{name} at {w}x{h}{what}"
            );
        }
        for (i, (a, ra)) in all.iter().enumerate() {
            for (b, rb) in &all[i + 1..] {
                assert!(!overlaps(*ra, *rb), "{a} overlaps {b} at {w}x{h}{what}");
            }
        }
        assert!(
            l.file_rect().width() >= FILE_MIN_WIDTH,
            "file card room at {w}x{h}{what}"
        );
        assert!(
            l.status_rect().width() >= STATUS_WIDTH,
            "status room at {w}x{h}{what}"
        );
        let details = l.build_details_rect();
        assert!(
            details.width() >= 250.0 && details.height() >= 200.0,
            "build details at {w}x{h}{what}: {details:?}"
        );
        let free = l.free_area();
        assert!(
            free.width() > 0.45 * w && free.height() > 0.5 * h,
            "free area at {w}x{h}{what}"
        );
        assert!(free.min.y >= l.top_band() && free.max.y < l.bottom_band());
        for (name, r) in bottom.iter().chain([&("inspector", l.inspector_rect())]) {
            assert!(
                !overlaps(free, *r),
                "free area overlaps {name} at {w}x{h}{what}"
            );
        }
        let inspector = l.inspector_rect();
        assert!(inspector.height() > 300.0, "inspector at {w}x{h}{what}");
        let library = l.left_column_rect(undo_card);
        assert!(library.height() > 250.0, "library at {w}x{h}{what}");
        assert_eq!(
            l.undo_in_file_card(),
            l.file_rect().width() >= FILE_MIN_WIDTH + UNDO_BUTTONS_WIDTH
        );
        assert_eq!(l.compact, w < 1600.0 || h < 900.0);
    }

    /// The phone layout: from a small phone to a tablet held upright, and
    /// sideways, nothing sticks out of the window, the cards that are
    /// shown together do not overlap, and some canvas is left.
    #[test]
    fn phone_cards_fit_and_do_not_overlap() {
        let sizes = [
            (360.0, 640.0),
            (400.0, 711.0),
            (412.0, 915.0),
            (430.0, 932.0),
            (600.0, 1024.0),
            (820.0, 1180.0),
            (1000.0, 700.0),
            (640.0, 360.0),
            (740.0, 360.0),
            (915.0, 412.0),
            (1000.0, 500.0),
        ];
        for (w, h) in sizes {
            let l = HudLayout::new(Vec2::new(w, h));
            assert!(l.phone, "{w}x{h} is a phone layout");
            let window = Rect::from_corners(Vec2::ZERO, l.screen);
            // Cards that are always shown, the two panels that open over
            // the canvas (library or challenge, and the inspector) apart.
            let mut shown = vec![
                ("transport", l.transport_rect()),
                ("file", l.file_rect()),
                ("zoom", l.zoom_rect()),
                ("parts", l.parts_rect()),
                ("touch tools", l.touch_tools_rect()),
                ("library", l.library_rect()),
            ];
            if !l.undo_in_file_card() {
                shown.push(("undo", l.undo_rect()));
            }
            // The signals card, shut (one bar at its bottom edge).
            let mut signals = l.signals_rect();
            signals.min.y = signals.max.y - 52.0;
            shown.push(("signals", signals));
            for (name, r) in &shown {
                assert!(
                    window.contains(r.min) && window.contains(r.max),
                    "{name} inside {w}x{h}: {r:?}"
                );
            }
            for (i, (a, ra)) in shown.iter().enumerate() {
                for (b, rb) in &shown[i + 1..] {
                    assert!(!overlaps(*ra, *rb), "{a} overlaps {b} at {w}x{h}");
                }
            }
            let free = l.free_area();
            assert!(
                free.width() > 0.4 * w && free.height() >= 40.0,
                "canvas room at {w}x{h}: {free:?}"
            );
            assert!(free.max.y < l.bottom_band() || l.bottom_band() > free.max.y - 1.0);
        }
        // The scale a phone gets keeps the points at or above the
        // phone minimum.
        for (w, h) in sizes {
            let window = Vec2::new(w, h);
            let scale = crate::settings::effective_ui_scale(crate::settings::UiScale::Auto, window);
            let points = window / scale;
            assert!(
                points.x >= 355.0 && points.y >= 355.0,
                "{w}x{h} at {scale}: {points}"
            );
            assert!(HudLayout::scaled(window, scale).phone);
        }
    }

    /// The non-ASCII characters in the string literals of the app's
    /// source (not tests or comments): what the HUD may draw.
    fn non_ascii_in_ui_strings() -> std::collections::BTreeMap<char, String> {
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    if path.file_name().is_some_and(|n| n != "tests") {
                        walk(&path, out);
                    }
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push(path);
                }
            }
        }
        let mut files = Vec::new();
        walk(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut files,
        );
        let mut found = std::collections::BTreeMap::new();
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap();
            // Stop at the unit tests.
            let code = text.split("#[cfg(test)]").next().unwrap_or_default();
            for (n, line) in code.lines().enumerate() {
                if line.trim_start().starts_with("//") {
                    continue;
                }
                for (i, literal) in line.split('"').enumerate() {
                    if i % 2 == 1 {
                        for c in literal.chars().filter(|c| !c.is_ascii()) {
                            found
                                .entry(c)
                                .or_insert_with(|| format!("{}:{}", file.display(), n + 1));
                        }
                    }
                }
            }
        }
        found
    }

    /// Whether `c` is drawn with its own glyph in `font`, not egui's
    /// replacement box.
    ///
    /// egui 0.36's `has_glyph` compares font faces: it answers false for
    /// every character of the face that also holds the replacement glyph
    /// `◻`, though such a character is drawn fine (`▶` is one). So a
    /// character `has_glyph` turns down is checked once more: it is
    /// missing only if it is drawn as the replacement glyph itself.
    fn draws(ctx: &egui::Context, font: &FontId, c: char) -> bool {
        ctx.fonts_mut(|f| {
            if f.has_glyph(font, c) {
                return true;
            }
            let mut atlas_rect = |c: char| {
                let galley = f.layout_no_wrap(c.to_string(), font.clone(), egui::Color32::WHITE);
                let uv = galley.rows[0].row.glyphs[0].uv_rect;
                (uv.min, uv.max)
            };
            atlas_rect(c) != atlas_rect('◻')
        })
    }

    /// Every non-ASCII character the UI writes is in the bundled fonts or
    /// egui's fallbacks for the family it is drawn in (a missing glyph is
    /// drawn as an empty box). Arrows are only in the monospace fonts, so
    /// proportional text uses painted [`HudIcon`]s or `‹` `«` instead.
    #[test]
    fn ui_glyphs_are_in_the_fonts() {
        let ctx = test_ui::ctx(&Theme::day());
        // Only written in monospace text (the inspector's wire list).
        let mono_only = ['←', '→'];
        let families = [
            FontId::proportional(14.0),
            heavy(14.0),
            FontId::monospace(13.0),
        ];
        // The check can fail: the back arrow was an empty box.
        assert!(!draws(&ctx, &families[1], '←'));
        let found = non_ascii_in_ui_strings();
        assert!(found.contains_key(&'·') && found.contains_key(&'›'));
        for (c, place) in found {
            let fonts: &[FontId] = if mono_only.contains(&c) {
                &families[2..]
            } else {
                &families[..2]
            };
            for font in fonts {
                assert!(
                    draws(&ctx, font, c),
                    "{c:?} ({place}) is not in {:?}",
                    font.family
                );
            }
        }
    }
}
