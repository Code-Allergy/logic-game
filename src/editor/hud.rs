//! The floating HUD cards around the canvas, other than the file card and
//! Library drawer (in `ui`) and the transport and inspector (in
//! [`crate::sim::systems`]):
//!
//! - the parts bar (bottom centre): family tabs, number-key slots, the
//!   wire tool; click a slot to arm it and click the canvas, or drag it
//!   onto the canvas;
//! - the minimap (bottom left) and the zoom row;
//! - the build status pill (top right);
//! - the Signals card (bottom right): live values of the watched gates
//!   and of the open circuit's ports and registers;
//! - toasts for authoring feedback and workspace status;
//! - the editor's keys: `1`–`9`, `Esc`, `W`, `F`.
//!
//! Every card is placed by [`HudLayout`].

use std::sync::Arc;

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::{
    EguiContexts,
    egui::{self, Align2, Color32, CornerRadius, FontId, Order, Pos2, Sense, StrokeKind, Ui},
};
use uuid::Uuid;

use crate::camera::{FitView, MAX_WPP, MIN_WPP, scale_for_wpp, visible_world, world_per_pixel};
use crate::sim::systems::CanvasPointer;
use crate::sim::{
    ActiveCircuit, AuthoringFeedback, CircuitLibrary, CreateGate, Demo, FeedbackTone, GateIdentity,
    GateKind, GateLabel, GateType, GateValues, RegisterDefinitions, SelectedGate, SimDiagnostics,
    WorkspaceDocument, art, demos,
};
use crate::theme::{Family, Palette, Theme};
use crate::ui_style::{
    HudLayout, SLOT_GAP, TOOL_GAP, caption, card, chip, chunky_button, chunky_button_with,
    egui_color, egui_rect, format_live_value, heavy, stroke,
};
use crate::{GameState, MainCamera};

use super::EditorState;
use super::parts::{
    KEYED_SLOTS, PartTab, SLOT_KEYS, kind_blurb, kind_title, slot_for_key, slot_key_label,
    tab_kinds,
};
use super::workspace::read_workspace;

/// The HUD layout for the egui screen.
pub fn hud_layout(ctx: &egui::Context) -> HudLayout {
    let size = ctx.content_rect().size();
    HudLayout::new(Vec2::new(size.x, size.y))
}

/// A card whose outer edge is exactly `rect`; contents get the rest.
pub fn fixed_card<R>(
    ctx: &egui::Context,
    id: &str,
    rect: Rect,
    palette: &Palette,
    margin: i8,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let frame = card(palette).inner_margin(egui::Margin::same(margin));
    let inset = frame.total_margin().sum();
    let inner = egui::vec2(rect.width(), rect.height()) - inset;
    egui::Area::new(egui::Id::new(id))
        .fixed_pos(egui::pos2(rect.min.x, rect.min.y))
        .order(Order::Middle)
        .show(ctx, |ui| {
            frame
                .show(ui, |ui| {
                    ui.set_min_size(inner);
                    ui.set_max_size(inner);
                    add_contents(ui)
                })
                .inner
        })
}

// ─────────────────────────────────────────────────────────────────────────────
// Minimap
// ─────────────────────────────────────────────────────────────────────────────

/// Maps world positions (y up) into a minimap rectangle (screen, y down)
/// at one scale on both axes, the world bounds centred in the map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MinimapTransform {
    world_centre: Vec2,
    map_centre: Vec2,
    /// Map pixels per world unit.
    scale: f32,
}

impl MinimapTransform {
    pub fn new(world: Rect, map: Rect) -> Self {
        let size = world.size().max(Vec2::ONE);
        let scale = (map.width() / size.x).min(map.height() / size.y);
        Self {
            world_centre: world.center(),
            map_centre: map.center(),
            scale,
        }
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub fn to_map(&self, world: Vec2) -> Vec2 {
        let d = (world - self.world_centre) * self.scale;
        self.map_centre + Vec2::new(d.x, -d.y)
    }

    pub fn to_world(&self, map: Vec2) -> Vec2 {
        let d = (map - self.map_centre) / self.scale;
        self.world_centre + Vec2::new(d.x, -d.y)
    }

    /// A world rectangle in map space.
    pub fn rect_to_map(&self, world: Rect) -> Rect {
        Rect::from_corners(self.to_map(world.min), self.to_map(world.max))
    }
}

/// The world bounds the minimap shows: the circuit with a margin.
pub fn minimap_world(content: Rect) -> Rect {
    let pad = content.size().max_element() * 0.12 + 60.0;
    content.inflate(pad)
}

/// The world rectangle of the circuit's parts, if it has any.
fn content_bounds<'a>(parts: impl Iterator<Item = (&'a Transform, &'a GateType)>) -> Option<Rect> {
    parts
        .map(|(t, ty)| Rect::from_center_size(t.translation.truncate(), ty.size()))
        .reduce(|a, b| a.union(b))
}

fn family_colour(palette: &Palette, kind: &GateKind) -> Color32 {
    egui_color(match art::family(kind) {
        // Text colour: it reads on the minimap's well in every theme
        // (ink need not, e.g. at night).
        Family::Logic => palette.text,
        Family::State => palette.state,
        Family::Io => palette.io,
    })
}

type MinimapGate = (With<GateIdentity>, Without<MainCamera>);

/// The minimap card and the zoom row.
#[allow(clippy::too_many_arguments)]
pub fn minimap_system(
    mut contexts: EguiContexts,
    theme: Res<Theme>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut cameras: Query<(&mut Projection, &mut Transform), With<MainCamera>>,
    gates: Query<(&Transform, &GateType), MinimapGate>,
    mut fit: MessageWriter<FitView>,
    game_state: Res<State<GameState>>,
) -> Result {
    if game_state.get() != &GameState::Simulating {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?;
    if !crate::ui_style::workshop_fonts_ready(ctx) {
        return Ok(());
    }
    let (Ok(window), Ok((mut projection, mut camera))) = (windows.single(), cameras.single_mut())
    else {
        return Ok(());
    };
    let Projection::Orthographic(ortho) = projection.as_mut() else {
        return Ok(());
    };
    let palette = theme.palette;
    let layout = hud_layout(ctx);
    let screen = window.size();
    let wpp = world_per_pixel(ortho, screen.y);
    let centre = camera.translation.truncate();
    let content = content_bounds(gates.iter());

    let mut jump = None;
    if !layout.phone {
        fixed_card(
            ctx,
            "hud_minimap",
            layout.minimap_rect(),
            &palette,
            10,
            |ui| {
                ui.label(caption(&palette, "Map"));
                let (rect, response) =
                    ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, CornerRadius::same(9), egui_color(palette.well));
                let map = Rect::new(rect.min.x, rect.min.y, rect.max.x, rect.max.y).inflate(-6.0);
                let Some(content) = content else {
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        "empty",
                        FontId::proportional(13.0),
                        egui_color(palette.text_faint),
                    );
                    return;
                };
                let t = MinimapTransform::new(minimap_world(content), map);
                for (transform, ty) in &gates {
                    let r = t.rect_to_map(Rect::from_center_size(
                        transform.translation.truncate(),
                        ty.size(),
                    ));
                    let r = egui_rect(r).expand(0.5);
                    let r = egui::Rect::from_center_size(
                        r.center(),
                        r.size().max(egui::vec2(3.0, 3.0)),
                    );
                    painter.rect_filled(
                        r,
                        CornerRadius::same(2),
                        family_colour(&palette, &ty.kind),
                    );
                }
                let view = egui_rect(t.rect_to_map(visible_world(screen, centre, wpp)));
                painter.rect_stroke(
                    view.intersect(rect.shrink(1.5)),
                    CornerRadius::same(5),
                    stroke(2.5, egui_color(palette.on)),
                    StrokeKind::Inside,
                );
                if (response.clicked() || response.dragged())
                    && let Some(pos) = response.interact_pointer_pos()
                {
                    jump = Some(t.to_world(Vec2::new(pos.x, pos.y)));
                }
                response
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Click or drag to move the view");
            },
        );
    }
    if let Some(world) = jump {
        camera.translation.x = world.x;
        camera.translation.y = world.y;
    }

    // − 100% +
    let zoom = layout.zoom_rect();
    let mut new_wpp = None;
    egui::Area::new(egui::Id::new("hud_zoom"))
        .fixed_pos(egui::pos2(zoom.min.x, zoom.min.y))
        .order(Order::Middle)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if chunky_button(ui, &palette, "−", false)
                    .on_hover_text("Zoom out (mouse wheel)")
                    .clicked()
                {
                    new_wpp = Some(wpp * 1.25);
                }
                let percent = format!("{:.0}%", 100.0 / wpp);
                let text = egui::WidgetText::from(percent).into_galley(
                    ui,
                    Some(egui::TextWrapMode::Extend),
                    f32::INFINITY,
                    egui::TextStyle::Button,
                );
                if chunky_button_with(ui, &palette, 72.0, false, |painter, face, colour| {
                    painter.galley(face.center() - text.size() * 0.5, text, colour);
                })
                .on_hover_text("Fit the circuit (F)")
                .clicked()
                {
                    fit.write(FitView);
                }
                if chunky_button(ui, &palette, "+", false)
                    .on_hover_text("Zoom in (mouse wheel)")
                    .clicked()
                {
                    new_wpp = Some(wpp / 1.25);
                }
            });
        });
    if let Some(w) = new_wpp {
        ortho.scale = scale_for_wpp(ortho, screen.y, w.clamp(MIN_WPP, MAX_WPP));
    }
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// Parts bar
// ─────────────────────────────────────────────────────────────────────────────

/// What a slot of the parts bar places.
#[derive(Clone)]
enum SlotItem {
    Kind(GateKind),
    /// A saved workspace, placed as a cell.
    Saved(String),
    /// A demo or gallery item, placed as a cell.
    Demo(&'static Demo),
}

impl SlotItem {
    fn hover(&self) -> String {
        match self {
            SlotItem::Kind(kind) => format!("{}: {}", kind_title(kind), kind_blurb(kind)),
            SlotItem::Saved(name) => format!("{name}: your saved workspace, as a chip"),
            SlotItem::Demo(demo) => format!("{}: {}", demo.title, demo.description),
        }
    }

    /// Its palette key ([`super::palette`]).
    fn key(&self) -> String {
        match self {
            SlotItem::Kind(kind) => super::palette::kind_key(kind),
            SlotItem::Saved(name) => super::palette::saved_key(name),
            SlotItem::Demo(demo) => super::palette::demo_key(&demo.id),
        }
    }

    /// Its name, other name and category, for the search.
    fn search_terms(&self, tab: PartTab) -> (String, String, String) {
        match self {
            SlotItem::Kind(kind) => (
                kind_title(kind).to_owned(),
                kind.display_name().to_owned(),
                tab.title().to_owned(),
            ),
            SlotItem::Saved(name) => (name.clone(), String::new(), "Chips saved".into()),
            SlotItem::Demo(demo) => (
                demo.title.clone(),
                demo.id.clone(),
                format!("Chips {}", demo.category.as_deref().unwrap_or("demos")),
            ),
        }
    }

    fn is_armed(&self, state: &EditorState) -> bool {
        match (self, &state.selected_gate_type) {
            (SlotItem::Kind(k), Some(armed)) => k == armed,
            (SlotItem::Demo(d), Some(GateKind::SubCircuit { definition })) => {
                *definition == d.workspace.root.id
            }
            (SlotItem::Saved(name), Some(GateKind::SubCircuit { .. })) => {
                state.selected_gate_label.as_deref() == Some(name.as_str())
            }
            _ => false,
        }
    }
}

/// What the bar shows: the parts matching the search while it is not
/// blank, else the open shelf's parts (those still there), else the open
/// tab's.
fn shown_items(state: &EditorState, pinned: &[String], recent: &[String]) -> Vec<SlotItem> {
    let query = state.part_search.trim();
    let shelf = match state.part_shelf {
        _ if !query.is_empty() => None,
        Some(super::palette::PartShelf::Pinned) => Some(pinned),
        Some(super::palette::PartShelf::Recent) => Some(recent),
        None => return slot_items(state.part_tab, state),
    };
    let all: Vec<(SlotItem, PartTab)> = PartTab::ALL
        .into_iter()
        .flat_map(|tab| slot_items(tab, state).into_iter().map(move |i| (i, tab)))
        .collect();
    if let Some(keys) = shelf {
        return keys
            .iter()
            .filter_map(|key| all.iter().find(|(i, _)| i.key() == *key))
            .map(|(i, _)| i.clone())
            .collect();
    }
    let terms: Vec<(String, String, String)> =
        all.iter().map(|(i, tab)| i.search_terms(*tab)).collect();
    let parts: Vec<super::palette::Searchable> = terms
        .iter()
        .map(|(name, alias, category)| super::palette::Searchable {
            name,
            alias,
            category,
        })
        .collect();
    super::palette::search(query, &parts)
        .into_iter()
        .map(|i| all[i].0.clone())
        .collect()
}

/// The slots of a tab: its primitives, or saved workspaces, then demos,
/// then gallery items.
fn slot_items(tab: PartTab, state: &EditorState) -> Vec<SlotItem> {
    if tab != PartTab::Chips {
        return tab_kinds(tab, state.palette_width)
            .into_iter()
            .map(SlotItem::Kind)
            .collect();
    }
    let saved = state.saved_workspaces.iter().flatten().cloned();
    let demos = demos::catalog()
        .map(|c| c.demos.iter().chain(&c.gallery))
        .ok()
        .into_iter()
        .flatten();
    saved
        .map(SlotItem::Saved)
        .chain(demos.map(SlotItem::Demo))
        .collect()
}

/// Draw a gate glyph (AND, OR, XOR, NOT and their inversions) centred
/// at `c`, in a 34 x 26 box. Returns false for kinds without a glyph.
fn paint_gate_glyph(painter: &egui::Painter, c: Pos2, kind: &GateKind, ink: Color32) -> bool {
    use GateKind as G;
    let (base, bubble) = match kind {
        G::And { .. } => ("and", false),
        G::Nand { .. } => ("and", true),
        G::Or { .. } => ("or", false),
        G::Nor { .. } => ("or", true),
        G::Xor { .. } => ("xor", false),
        G::Xnor { .. } => ("xor", true),
        G::Not { .. } => ("not", true),
        _ => return false,
    };
    let origin = c - egui::vec2(17.0, 13.0);
    let p = |x: f32, y: f32| origin + egui::vec2(x, y);
    let quad = |a: Pos2, b: Pos2, d: Pos2, out: &mut Vec<Pos2>| {
        for i in 1..=10 {
            let t = i as f32 / 10.0;
            let u = 1.0 - t;
            out.push(Pos2::new(
                u * u * a.x + 2.0 * u * t * b.x + t * t * d.x,
                u * u * a.y + 2.0 * u * t * b.y + t * t * d.y,
            ));
        }
    };
    let s = stroke(2.5, ink);
    let shift = if bubble && base != "not" { -2.0 } else { 0.0 };
    let q = |x: f32, y: f32| p(x + shift, y);
    let mut points = Vec::new();
    let tip = match base {
        "and" => {
            points.push(q(5.0, 3.0));
            points.push(q(17.0, 3.0));
            for i in 1..=12 {
                let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / 12.0;
                points.push(q(17.0 + 10.0 * a.cos(), 13.0 + 10.0 * a.sin()));
            }
            points.push(q(5.0, 23.0));
            27.0
        }
        "or" | "xor" => {
            let dx = if base == "xor" { 4.0 } else { 0.0 };
            let r = |x: f32, y: f32| q(x + dx, y);
            points.push(r(4.0, 3.0));
            quad(r(4.0, 3.0), r(20.0, 3.0), r(28.0, 13.0), &mut points);
            quad(r(28.0, 13.0), r(20.0, 23.0), r(4.0, 23.0), &mut points);
            quad(r(4.0, 23.0), r(11.0, 13.0), r(4.0, 3.0), &mut points);
            if base == "xor" {
                let mut back = vec![q(1.0, 3.0)];
                quad(q(1.0, 3.0), q(8.0, 13.0), q(1.0, 23.0), &mut back);
                painter.add(egui::Shape::line(back, s));
            }
            28.0 + dx
        }
        _ => {
            points.extend([q(5.0, 3.0), q(23.0, 13.0), q(5.0, 23.0)]);
            23.0
        }
    };
    painter.add(egui::Shape::closed_line(points, s));
    if bubble {
        painter.circle_stroke(q(tip + 3.5, 13.0), 3.5, s);
    }
    true
}

/// The key number in a slot's top-left corner: its size and offset.
const KEY_HINT_SIZE: f32 = 12.0;
const KEY_HINT_AT: egui::Vec2 = egui::vec2(6.0, 3.0);

/// One parts-bar slot: a chunky tile with its key number, a glyph or
/// short name, lifting on hover and marigold while armed.
fn part_slot(
    ui: &mut Ui,
    palette: &Palette,
    side: f32,
    key: Option<String>,
    item: &SlotItem,
    armed: bool,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(side, side + 3.0), Sense::click_and_drag());
    crate::audio::ui_sounds::button(&response);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let painter = ui.painter();
    let ink = egui_color(palette.ink);
    let lift = if response.hovered() && !response.is_pointer_button_down_on() {
        2.0
    } else {
        0.0
    };
    let face = egui::Rect::from_min_size(rect.min - egui::vec2(0.0, lift), egui::vec2(side, side));
    let radius = CornerRadius::same(12);
    painter.rect_filled(face.translate(egui::vec2(0.0, 3.0 + lift)), radius, ink);
    let fill = match item {
        _ if armed => palette.on,
        SlotItem::Kind(kind) => match art::family(kind) {
            Family::Logic if kind_has_glyph(kind) => palette.raised,
            Family::Logic => palette.hover,
            Family::State => palette.state_tint,
            Family::Io => palette.io_tint,
        },
        _ => palette.state_tint,
    };
    painter.rect(
        face,
        radius,
        egui_color(fill),
        stroke(2.5, ink),
        StrokeKind::Inside,
    );
    let text_colour = egui_color(if armed { palette.on_ink } else { palette.text });
    if let Some(key) = key {
        painter.text(
            face.min + KEY_HINT_AT,
            Align2::LEFT_TOP,
            key,
            FontId::monospace(KEY_HINT_SIZE),
            egui_color(if armed {
                palette.on_ink
            } else {
                palette.text_secondary
            }),
        );
    }
    match item {
        SlotItem::Kind(kind) => {
            let c = face.center() + egui::vec2(0.0, 3.0);
            if !paint_gate_glyph(painter, c, kind, text_colour) {
                // The inspector's name for the kind, as large as fits.
                let (galley, _) =
                    slot_label(ui.ctx(), kind_title(kind), face.width() - SLOT_TEXT_PAD);
                // Centred rows are laid out about x = 0: centre the rect.
                let pos = c - galley.rect.center().to_vec2();
                painter.galley(pos, galley, text_colour);
            }
        }
        SlotItem::Saved(name) => chip_name(painter, face, name, text_colour),
        SlotItem::Demo(demo) => chip_name(painter, face, &demo.title, text_colour),
    }
    response
}

/// Room left and right of a slot's text, together.
const SLOT_TEXT_PAD: f32 = 8.0;

/// Font sizes a slot's text tries, largest first.
const SLOT_TEXT_SIZES: [f32; 6] = [13.0, 12.0, 11.0, 10.0, 9.0, 8.0];

/// Rows a chip's name may take.
const CHIP_TEXT_ROWS: usize = 3;

/// Font sizes a chip's name tries, largest first.
const CHIP_TEXT_SIZES: [f32; 6] = [9.5, 9.0, 8.5, 8.0, 7.5, 7.0];

/// `text` laid out centred for a slot face with `width` of room: at the
/// largest of [`SLOT_TEXT_SIZES`] where no word (or hyphenated part of
/// one) is wider than the room and
/// it takes at most two lines. Returns the galley and whether it fits (at
/// the smallest size otherwise).
fn slot_label(ctx: &egui::Context, text: &str, width: f32) -> (Arc<egui::Galley>, bool) {
    fit_label(ctx, text, width, f32::INFINITY, &SLOT_TEXT_SIZES, 2)
}

/// [`slot_label`] with a height limit, the sizes to try and the most rows
/// allowed.
fn fit_label(
    ctx: &egui::Context,
    text: &str,
    width: f32,
    height: f32,
    sizes: &[f32],
    max_rows: usize,
) -> (Arc<egui::Galley>, bool) {
    let layout = |size: f32, wrap: f32| {
        let mut job =
            egui::text::LayoutJob::simple(text.to_owned(), heavy(size), Color32::PLACEHOLDER, wrap);
        job.halign = egui::Align::Center;
        ctx.fonts_mut(|f| f.layout_job(job))
    };
    let mut last = None;
    for &size in sizes {
        // egui breaks rows at spaces and after hyphens.
        let words_fit = text
            .split_whitespace()
            .flat_map(|w| w.split_inclusive('-'))
            .all(|w| layout_word(ctx, w, size) <= width);
        let galley = layout(size, width);
        let fits = words_fit && galley.rows.len() <= max_rows && galley.size().y <= height;
        if fits {
            return (galley, true);
        }
        last = Some(galley);
    }
    (last.expect("at least one size"), false)
}

fn layout_word(ctx: &egui::Context, word: &str, size: f32) -> f32 {
    ctx.fonts_mut(|f| f.layout_no_wrap(word.to_owned(), heavy(size), Color32::PLACEHOLDER))
        .size()
        .x
}

fn kind_has_glyph(kind: &GateKind) -> bool {
    use GateKind as G;
    matches!(
        kind,
        G::And { .. }
            | G::Nand { .. }
            | G::Or { .. }
            | G::Nor { .. }
            | G::Xor { .. }
            | G::Xnor { .. }
            | G::Not { .. }
    )
}

/// A chip's name, wrapped small inside its slot.
fn chip_name(painter: &egui::Painter, face: egui::Rect, name: &str, colour: Color32) {
    // Below the key number, centred in the rest of the face.
    let area = egui::Rect::from_min_max(
        face.min + egui::vec2(3.0, 15.0),
        face.max - egui::vec2(3.0, 3.0),
    );
    let (galley, _) = fit_label(
        painter.ctx(),
        name,
        area.width() - 2.0,
        area.height(),
        &CHIP_TEXT_SIZES,
        CHIP_TEXT_ROWS,
    );
    // Centred rows are laid out about x = 0: centre the rect.
    let pos = egui::pos2(
        area.center().x - galley.rect.center().x,
        (area.center().y - galley.size().y * 0.5).max(area.min.y),
    );
    painter.with_clip_rect(area).galley(pos, galley, colour);
}

/// Register a workspace's root as a definition and return the cell kind.
fn cell_kind(
    register: &mut MessageWriter<RegisterDefinitions>,
    ws: &WorkspaceDocument,
) -> GateKind {
    let (registration, kind) = RegisterDefinitions::chip(ws);
    register.write(registration);
    kind
}

/// The kind and label a slot places (registering a chip's definition).
fn resolve_slot(
    item: &SlotItem,
    register: &mut MessageWriter<RegisterDefinitions>,
    status: &mut Option<String>,
) -> Option<(GateKind, Option<String>)> {
    match item {
        SlotItem::Kind(kind) => Some((kind.clone(), None)),
        SlotItem::Demo(demo) => Some((
            cell_kind(register, &demo.workspace),
            Some(demo.title.clone()),
        )),
        SlotItem::Saved(name) => match read_workspace(name) {
            Ok(ws) => Some((cell_kind(register, &ws), Some(name.clone()))),
            Err(err) => {
                warn!("Cannot place workspace {name}: {err}");
                *status = Some(err.to_string());
                None
            }
        },
    }
}

/// The first slot a challenge does not refuse (what `Enter` in the search
/// box takes: a refused part ranked first does not hide an allowed one).
fn first_allowed(refused: &[Option<String>]) -> Option<usize> {
    refused.iter().position(Option::is_none)
}

/// Put `key` first on the Recent shelf, touching the settings (and so
/// saving them) only when that changes them.
fn note_used(settings: &mut ResMut<crate::settings::Settings>, key: &str) {
    if settings.recent_parts.first().map(String::as_str) != Some(key) {
        settings.note_part_used(key);
    }
}

/// A pulsing marigold ring around `rect`: what the lesson points at.
fn pulse(ui: &Ui, palette: &Palette, rect: egui::Rect) {
    let t = ui.input(|i| i.time) as f32;
    let wave = 0.5 + 0.5 * (t * std::f32::consts::TAU / 1.4).sin();
    let colour = egui_color(palette.on).gamma_multiply(0.45 + 0.55 * wave);
    ui.painter().rect_stroke(
        rect.expand(3.0 + 2.0 * wave),
        egui::CornerRadius::same(10),
        egui::Stroke::new(3.0, colour),
        egui::StrokeKind::Outside,
    );
    ui.ctx().request_repaint();
}

/// The parts bar: family tabs, the palette width, nine numbered slots
/// (keys `1`–`9`) and the wire tool. Click a slot to arm it (then click
/// the canvas), or drag it onto the canvas.
#[allow(clippy::too_many_arguments)]
pub fn parts_bar_system(
    mut contexts: EguiContexts,
    mut state: ResMut<EditorState>,
    theme: Res<Theme>,
    keys: Res<ButtonInput<KeyCode>>,
    mut register: MessageWriter<RegisterDefinitions>,
    mut create: MessageWriter<CreateGate>,
    q_camera: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    active: Res<ActiveCircuit>,
    game_state: Res<State<GameState>>,
    challenge: Res<super::challenge::ActiveChallenge>,
    mut sfx: crate::audio::Sfx,
    lesson: Option<Res<super::challenge::PartsHint>>,
    mut settings: Option<ResMut<crate::settings::Settings>>,
) -> Result {
    use super::palette::PartShelf;
    if game_state.get() != &GameState::Simulating {
        state.dragging_part = None;
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?;
    if !crate::ui_style::workshop_fonts_ready(ctx) {
        return Ok(());
    }
    let palette = theme.palette;
    let layout = hud_layout(ctx);
    let (pinned, recent) = settings.as_deref().map_or_else(Default::default, |s| {
        (s.pinned_parts.clone(), s.recent_parts.clone())
    });
    let items = shown_items(&state, &pinned, &recent);
    let searching = !state.part_search.trim().is_empty();
    // While a challenge is open, parts outside its rules are greyed out.
    let open_challenge = challenge.challenge();
    let refused: Vec<Option<String>> = items
        .iter()
        .map(|item| {
            super::challenge::refusal(
                open_challenge,
                open_challenge.is_none_or(|c| match item {
                    SlotItem::Kind(kind) => c.allows_kind(kind),
                    SlotItem::Demo(demo) => c.allows_chip(&demo.workspace),
                    SlotItem::Saved(_) => true,
                }),
            )
        })
        .collect();

    let mut activate: Option<usize> = None;
    let mut drag: Option<usize> = None;
    let mut tab = state.part_tab;
    let mut shelf = state.part_shelf;
    let mut search = state.part_search.clone();
    let mut width = state.palette_width;
    let mut toggle_wire = false;
    let mut place_first = false;
    let mut focus_search = std::mem::take(&mut state.part_search_focus);
    let mut pin: Option<String> = None;
    fixed_card(ctx, "hud_parts", layout.parts_rect(), &palette, 12, |ui| {
        // The card is as wide as the phone's screen: its rows scroll sideways.
        let sideways = layout.phone;
        let mut rows = |ui: &mut Ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 10.0);
            ui.horizontal(|ui| {
                // The finder (search box, Pinned, Recent) takes the tabs'
                // place while it is open.
                if shelf.is_none() {
                    for t in PartTab::ALL {
                        let response = chip(ui, &palette, t.title(), t == tab);
                        // The lesson points at the tab to open.
                        if tab_pulse(lesson.as_ref().and_then(|h| h.tab), tab, false)
                            == Some(TabPulse::Tab(t))
                        {
                            pulse(ui, &palette, response.rect);
                        }
                        if response.clicked() {
                            tab = t;
                        }
                    }
                    if chip(ui, &palette, "Find", false)
                        .on_hover_text("Search the parts, or pick a pinned or recent one (/)")
                        .clicked()
                    {
                        shelf = Some(PartShelf::Recent);
                        focus_search = true;
                    }
                } else {
                    let field = egui::TextEdit::singleline(&mut search)
                        .hint_text("Find a part")
                        .desired_width(if layout.compact { 150.0 } else { 220.0 });
                    let response = ui
                        .add(field)
                        .on_hover_text("By name or category; Enter takes the first part found");
                    if focus_search {
                        response.request_focus();
                        focus_search = false;
                    }
                    if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        place_first = true;
                    }
                    for s in PartShelf::ALL {
                        let on = shelf == Some(s) && !searching;
                        if chip(ui, &palette, s.title(), on).clicked() {
                            shelf = Some(s);
                            search.clear();
                        }
                    }
                    let back = chip(ui, &palette, "Tabs", false);
                    // The lesson's tab is behind this chip.
                    if tab_pulse(lesson.as_ref().and_then(|h| h.tab), tab, true)
                        == Some(TabPulse::BackToTabs)
                    {
                        pulse(ui, &palette, back.rect);
                    }
                    if back.on_hover_text("Back to the part families").clicked() {
                        shelf = None;
                        search.clear();
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(
                        egui::DragValue::new(&mut width)
                            .range(1..=64)
                            .suffix(" bit"),
                    )
                    .on_hover_text("Width of the parts you place");
                    if !layout.compact && shelf.is_none() {
                        ui.label(
                            egui::RichText::new(if active.read_only {
                                "read-only demo"
                            } else {
                                "drag, or press a number"
                            })
                            .size(13.0)
                            .color(egui_color(palette.text_secondary)),
                        );
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = SLOT_GAP;
                let slots = layout.slot;
                let row = (slots + SLOT_GAP) * KEYED_SLOTS as f32 - SLOT_GAP;
                let mut slots_row = |ui: &mut Ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = SLOT_GAP;
                        for (i, item) in items.iter().enumerate() {
                            let response = ui
                                .add_enabled_ui(refused[i].is_none(), |ui| {
                                    part_slot(
                                        ui,
                                        &palette,
                                        slots,
                                        slot_key_label(i),
                                        item,
                                        item.is_armed(&state),
                                    )
                                })
                                .inner
                                .on_hover_text(item.hover())
                                .on_disabled_hover_text(format!(
                                    "{}\n\n{}",
                                    item.hover(),
                                    refused[i].as_deref().unwrap_or_default()
                                ));
                            // Right-click pins or unpins; a dot marks the
                            // pinned ones.
                            let key = item.key();
                            let pinned_now = pinned.contains(&key);
                            if pinned_now {
                                let r = response.rect;
                                ui.painter().circle_filled(
                                    r.right_top() + egui::vec2(-7.0, 7.0),
                                    3.5,
                                    egui_color(palette.on),
                                );
                            }
                            response.context_menu(|ui| {
                                let text = if pinned_now {
                                    "Unpin"
                                } else {
                                    "Pin to the Pinned shelf"
                                };
                                if ui.button(text).clicked() {
                                    pin = Some(key.clone());
                                    ui.close();
                                }
                            });
                            // The lesson points at the part to place.
                            if let SlotItem::Kind(kind) = item
                                && lesson.as_ref().is_some_and(|h| h.points_at(kind))
                            {
                                pulse(ui, &palette, response.rect);
                            }
                            if response.drag_started() {
                                drag = Some(i);
                            } else if response.clicked() {
                                activate = Some(i);
                            }
                        }
                        if items.is_empty() {
                            let query = search.trim();
                            ui.label(match shelf {
                                _ if !query.is_empty() => {
                                    format!("No part matches \"{query}\".")
                                }
                                Some(s) => s.empty_text().to_owned(),
                                None => "No chips yet: save a workspace to use it here.".into(),
                            });
                        }
                    });
                };
                if items.len() > KEYED_SLOTS {
                    egui::ScrollArea::horizontal()
                        .id_salt("parts_slots")
                        .max_width(row)
                        .auto_shrink([false, true])
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| slots_row(ui));
                } else {
                    ui.scope(|ui| {
                        ui.set_width(row);
                        slots_row(ui);
                    });
                }
                ui.add_space(TOOL_GAP - SLOT_GAP);
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(slots, slots + 3.0), Sense::click());
                let on = state.connection_mode;
                crate::audio::ui_sounds::toggle(&response, on);
                paint_tool_slot(ui, &palette, rect, &response, on);
                if response
                    .on_hover_text("Wire tool (W): click a source part, then a sink")
                    .clicked()
                {
                    toggle_wire = true;
                }
            });
        };
        if sideways {
            egui::ScrollArea::horizontal()
                .id_salt("hud_parts_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| rows(ui));
        } else {
            rows(ui);
        }
    });

    if tab != state.part_tab {
        state.part_tab = tab;
    }
    if shelf != state.part_shelf {
        state.part_shelf = shelf;
    }
    if search != state.part_search {
        state.part_search = search;
    }
    if focus_search {
        // Not drawn this frame (the card was not shown): next frame.
        state.part_search_focus = true;
    }
    // Enter in the search box takes the first part found.
    if place_first && searching {
        activate = first_allowed(&refused).or(activate);
    }
    if let (Some(key), Some(settings)) = (pin, settings.as_mut()) {
        settings.toggle_pinned_part(&key);
    }
    if width != state.palette_width {
        state.palette_width = width;
    }
    if toggle_wire {
        state.connection_mode = !state.connection_mode;
        state.selected_gate_type = None;
        state.clear_connection();
    }
    // Number keys pick a slot of the open tab.
    if !ctx.egui_wants_keyboard_input() {
        for key in SLOT_KEYS {
            if keys.just_pressed(key)
                && let Some(slot) = slot_for_key(key)
                && slot < items.len()
                && refused[slot].is_none()
            {
                activate = Some(slot);
            }
        }
    }
    // Only a failed slot writes a status: writing it back every frame
    // would mark the state changed and keep the toast up for good.
    let mut status = None;
    if let Some(i) = activate {
        let item = &items[i];
        if item.is_armed(&state) {
            state.selected_gate_type = None;
        } else if let Some((kind, label)) = resolve_slot(item, &mut register, &mut status) {
            state.arm(kind, label);
            if let Some(settings) = settings.as_mut() {
                note_used(settings, &item.key());
            }
        }
    }
    if let Some(i) = drag
        && let Some(pick) = resolve_slot(&items[i], &mut register, &mut status)
    {
        if let Some(settings) = settings.as_mut() {
            note_used(settings, &items[i].key());
        }
        state.dragging_part = Some(pick);
        sfx.play(crate::audio::SoundId::PartPickup);
    }
    if let Some(status) = status {
        state.fail(status);
    }

    // Drag and drop onto the canvas.
    if let Some((kind, label)) = state.dragging_part.clone() {
        // A touch ends with no pointer left (`latest_pos` is `None`), so the
        // drop point is where the touch was.
        let (pointer, drop_at, released) = ctx.input(|i| {
            (
                i.pointer.latest_pos(),
                i.pointer.interact_pos().or(i.pointer.latest_pos()),
                !i.pointer.primary_down(),
            )
        });
        if let Some(pos) = pointer {
            egui::Area::new(egui::Id::new("hud_drag_ghost"))
                .fixed_pos(pos + egui::vec2(12.0, 12.0))
                .order(Order::Tooltip)
                .interactable(false)
                .show(ctx, |ui| {
                    card(&palette).show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(label.as_deref().unwrap_or(kind_title(&kind)))
                                .font(heavy(14.0)),
                        );
                    });
                });
        }
        if released {
            state.dragging_part = None;
            if let Some(pos) = drop_at
                && over_canvas(ctx, pos)
                && let Ok((camera, transform)) = q_camera.single()
                && let Ok(world) = camera.viewport_to_world_2d(transform, Vec2::new(pos.x, pos.y))
            {
                create.write(CreateGate {
                    kind,
                    label,
                    position: world,
                });
            }
        }
    }
    Ok(())
}

/// Whether `pos` is over the bare canvas: no panel or card of the HUD is
/// there. egui's background layer (it lies under the whole window) is not
/// a HUD element, so it does not count; `layer_id_at` reports it for every
/// point, which made a drop from the parts bar create nothing.
pub fn over_canvas(ctx: &egui::Context, pos: egui::Pos2) -> bool {
    is_canvas_layer(ctx.layer_id_at(pos))
}

fn is_canvas_layer(layer: Option<egui::LayerId>) -> bool {
    layer.is_none_or(|l| l.order == Order::Background)
}

/// The wire tool slot: a cased wire between two pins.
fn paint_tool_slot(
    ui: &Ui,
    palette: &Palette,
    rect: egui::Rect,
    response: &egui::Response,
    on: bool,
) {
    let painter = ui.painter();
    let ink = egui_color(palette.ink);
    let side = rect.width();
    let lift = if response.hovered() { 2.0 } else { 0.0 };
    let face = egui::Rect::from_min_size(rect.min - egui::vec2(0.0, lift), egui::vec2(side, side));
    let radius = CornerRadius::same(12);
    painter.rect_filled(face.translate(egui::vec2(0.0, 3.0 + lift)), radius, ink);
    let fill = if on { palette.on } else { palette.raised };
    painter.rect(
        face,
        radius,
        egui_color(fill),
        stroke(2.5, ink),
        StrokeKind::Inside,
    );
    painter.text(
        face.min + KEY_HINT_AT,
        Align2::LEFT_TOP,
        "W",
        FontId::monospace(KEY_HINT_SIZE),
        egui_color(if on {
            palette.on_ink
        } else {
            palette.text_secondary
        }),
    );
    let c = face.center() + egui::vec2(0.0, 2.0);
    let a = c + egui::vec2(-side * 0.26, side * 0.12);
    let b = c + egui::vec2(side * 0.26, -side * 0.12);
    let mid = egui::pos2(c.x, a.y);
    let mid2 = egui::pos2(c.x, b.y);
    let path = vec![a, mid, mid2, b];
    painter.add(egui::Shape::line(path.clone(), stroke(8.0, ink)));
    painter.add(egui::Shape::line(
        path,
        stroke(4.0, egui_color(palette.bus)),
    ));
    for p in [a, b] {
        painter.circle(p, 4.0, egui_color(palette.tile), stroke(2.0, ink));
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Build status pill
// ─────────────────────────────────────────────────────────────────────────────

/// The build status card's contents: a dot, `text`, and the `note`
/// (`details`/`hide`) when there is an error. Clicking it toggles the
/// details. At most [`crate::ui_style::STATUS_WIDTH`] wide.
pub fn status_card(
    ui: &mut Ui,
    palette: &Palette,
    dot: Color,
    text: &str,
    note: Option<&str>,
) -> egui::Response {
    card(palette)
        .inner_margin(egui::Margin::symmetric(16, 0))
        .show(ui, |ui| {
            ui.set_height(crate::ui_style::TOP_CARD_HEIGHT - 5.0);
            ui.horizontal_centered(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), Sense::hover());
                ui.painter().circle(
                    r.center(),
                    6.0,
                    egui_color(dot),
                    stroke(2.0, egui_color(palette.ink)),
                );
                ui.label(egui::RichText::new(text).font(heavy(14.0)));
                if let Some(note) = note {
                    ui.label(caption(palette, note));
                }
            })
            .response
            .interact(Sense::click())
        })
        .inner
}

/// What the build status pill says: its dot, text and note, from the
/// build error (if any), the parts, and the counts of the diagnostics
/// (errors, warnings) of the newest report.
pub fn pill_text(
    palette: &Palette,
    error: Option<&crate::sim::CompileFailure>,
    building: bool,
    parts: usize,
    counts: Option<(usize, usize)>,
) -> (Color, String, Option<String>) {
    let (errors, warnings) = counts.unwrap_or((0, 0));
    // A count is shown up to 99: the pill is a fixed width.
    let counted = |n: usize, one: &str, many: &str| {
        let shown = if n > 99 {
            "99+".to_string()
        } else {
            n.to_string()
        };
        format!("{shown} {}", if n == 1 { one } else { many })
    };
    match error {
        Some(e) => {
            let text = if e.loops.iter().any(|l| !l.is_empty()) {
                "Loop error"
            } else {
                "Build error"
            };
            let note = (errors + warnings > 0).then(|| {
                let n = errors + warnings;
                format!(
                    "({})",
                    if n > 99 {
                        "99+".to_string()
                    } else {
                        n.to_string()
                    }
                )
            });
            (palette.fault, text.to_string(), note)
        }
        None if errors > 0 => (
            palette.fault,
            counted(errors, "error", "errors"),
            (warnings > 0).then(|| counted(warnings, "warn", "warn")),
        ),
        None if warnings > 0 => (palette.on, counted(warnings, "warning", "warnings"), None),
        None if building => (palette.on, "Building…".to_string(), None),
        None => (
            palette.bus,
            format!("Built · {parts} part{}", if parts == 1 { "" } else { "s" }),
            None,
        ),
    }
}

/// Top right: whether the circuit built, and how many errors and
/// warnings it has (click for the diagnostics, which also open by
/// themselves when a new build error appears; with nothing to report the
/// pill opens the stats).
#[allow(clippy::too_many_arguments)]
pub fn build_pill_system(
    mut contexts: EguiContexts,
    theme: Res<Theme>,
    diagnostics: Res<SimDiagnostics>,
    gates: Query<(), With<GateIdentity>>,
    game_state: Res<State<GameState>>,
    mut seen_error: Local<Option<u64>>,
    mut stats: ResMut<super::stats::StatsPanel>,
    mut panel: ResMut<super::diagnostics::DiagnosticsPanel>,
    challenge: Res<super::challenge::ActiveChallenge>,
) -> Result {
    if game_state.get() != &GameState::Simulating {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?;
    if !crate::ui_style::workshop_fonts_ready(ctx) {
        return Ok(());
    }
    let palette = theme.palette;
    let layout = hud_layout(ctx);
    let parts = gates.iter().count();
    let error = diagnostics.compile_error.as_ref();
    let error_rev = error.map(|e| e.revision);
    if error_rev != *seen_error {
        // A new build error opens the list.
        if error.is_some() {
            panel.open = true;
            stats.open = false;
        }
        *seen_error = error_rev;
    }
    let guided_unchecked =
        challenge.report.is_none() && challenge.challenge().is_some_and(|c| !c.guide.is_empty());
    let counts = super::diagnostics::counts_shown(panel.counts(), guided_unchecked);
    let (dot, text, note) = pill_text(
        &palette,
        error,
        diagnostics.running_revision.is_none() && parts > 0,
        parts,
        counts,
    );
    let hover = match diagnostics.running_revision {
        Some(rev) => format!(
            "{parts} part{} · running revision {rev}. Click for {}",
            if parts == 1 { "" } else { "s" },
            if counts.is_some_and(|(e, w)| e + w > 0) || error.is_some() {
                "the diagnostics"
            } else {
                "stats"
            }
        ),
        None => "Compiling…".to_string(),
    };
    let mut toggle = false;
    egui::Area::new(egui::Id::new("hud_build"))
        .anchor(Align2::RIGHT_TOP, [-layout.margin, layout.margin])
        .order(Order::Middle)
        .show(ctx, |ui| {
            if status_card(ui, &palette, dot, &text, note.as_deref())
                .on_hover_text(hover)
                .clicked()
            {
                toggle = true;
            }
        });
    if toggle {
        if error.is_some() || counts.is_some_and(|(e, w)| e + w > 0) {
            panel.toggle();
            if panel.open {
                stats.open = false;
            }
        } else {
            // Nothing to report: the pill opens the stats.
            stats.toggle();
            if stats.open {
                panel.open = false;
            }
        }
    }
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// Signals
// ─────────────────────────────────────────────────────────────────────────────

/// One row of the Signals card.
#[derive(Debug, Clone, PartialEq)]
pub struct SignalRow {
    pub entity: Entity,
    pub gate: Uuid,
    pub name: String,
    pub width: u8,
    pub value: u64,
    pub watched: bool,
}

/// Which gates the Signals card lists, in order: watched gates first (in
/// watch order), then the circuit's inputs and clocks, its registers and
/// latches, and its outputs and readouts, each group by name.
pub fn signal_order(kind: &GateKind, watched: Option<usize>) -> Option<(u8, usize)> {
    use GateKind as G;
    if let Some(i) = watched {
        return Some((0, i));
    }
    let group = match kind {
        G::Input { .. } | G::Clock { .. } => 1,
        G::Register { .. } | G::DLatch { .. } | G::SrLatch => 2,
        G::Output { .. } | G::Display { .. } => 3,
        _ => return None,
    };
    Some((group, 0))
}

/// The value a gate shows as a signal: its first output, or for a sink
/// (output port, readout) its first input.
fn signal_value(values: &GateValues) -> u64 {
    values
        .outputs
        .first()
        .or(values.inputs.first())
        .copied()
        .unwrap_or(0)
}

fn signal_width(library: &CircuitLibrary, kind: &GateKind) -> u8 {
    library
        .pins(kind)
        .and_then(|(ins, outs)| outs.first().or(ins.first()).copied())
        .unwrap_or(1)
}

/// Bottom right: live values of the watched gates and of the open
/// circuit's ports and registers. Click a name to select the part.
#[allow(clippy::too_many_arguments)]
pub fn signals_card_system(
    mut contexts: EguiContexts,
    theme: Res<Theme>,
    mut state: ResMut<EditorState>,
    mut selected: ResMut<SelectedGate>,
    library: Res<CircuitLibrary>,
    gates: Query<(Entity, &GateIdentity, &GateType, &GateLabel, &GateValues)>,
    game_state: Res<State<GameState>>,
    mut collapsed: Local<bool>,
    mut seen: Local<bool>,
) -> Result {
    if game_state.get() != &GameState::Simulating {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?;
    if !crate::ui_style::workshop_fonts_ready(ctx) {
        return Ok(());
    }
    let palette = theme.palette;
    let layout = hud_layout(ctx);
    if !*seen {
        // A phone starts with the card closed: it would cover the circuit.
        *seen = true;
        *collapsed = layout.phone;
    }
    let mut rows: Vec<((u8, usize), SignalRow)> = gates
        .iter()
        .filter_map(|(entity, id, ty, label, values)| {
            let watched = state.watched.iter().position(|g| *g == id.uuid);
            let order = signal_order(&ty.kind, watched)?;
            let name = if label.value.trim().is_empty() {
                kind_title(&ty.kind).to_string()
            } else {
                label.value.clone()
            };
            Some((
                order,
                SignalRow {
                    entity,
                    gate: id.uuid,
                    name,
                    width: signal_width(&library, &ty.kind),
                    value: signal_value(values),
                    watched: watched.is_some(),
                },
            ))
        })
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));

    let mut rect = layout.signals_rect();
    if *collapsed {
        rect.min.y = rect.max.y - 52.0;
    }
    let mut toggle_collapsed = false;
    let mut select = None;
    let mut unwatch = None;
    fixed_card(ctx, "hud_signals", rect, &palette, 12, |ui| {
        ui.horizontal(|ui| {
            let title = ui
                .add(
                    egui::Label::new(egui::RichText::new("Signals").font(heavy(15.0)))
                        .sense(Sense::click()),
                )
                .on_hover_text(if *collapsed { "Show" } else { "Hide" });
            crate::audio::ui_sounds::button(&title);
            if title.clicked() {
                toggle_collapsed = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button(if *collapsed { "show" } else { "hide" })
                    .clicked()
                {
                    toggle_collapsed = true;
                }
                if ui
                    .small_button("Waves")
                    .on_hover_text("Open the waveform viewer")
                    .clicked()
                {
                    state.waves_open = !state.waves_open;
                }
                ui.label(
                    egui::RichText::new("live")
                        .monospace()
                        .size(12.0)
                        .color(egui_color(palette.text_secondary)),
                );
            });
        });
        if *collapsed {
            return;
        }
        if rows.is_empty() {
            ui.label(
                egui::RichText::new("Watch a part from the inspector to list its value here.")
                    .color(egui_color(palette.text_secondary)),
            );
            return;
        }
        let row_h = 26.0;
        let fit = ((ui.available_height() - 4.0) / row_h).floor().max(1.0) as usize;
        let shown = if rows.len() > fit {
            fit - 1
        } else {
            rows.len()
        };
        let name_w = (ui.available_width() * 0.32).clamp(70.0, 140.0);
        for (_, row) in rows.iter().take(shown) {
            ui.horizontal(|ui| {
                ui.set_height(row_h - 6.0);
                let (name_rect, name_resp) =
                    ui.allocate_exact_size(egui::vec2(name_w, row_h - 6.0), Sense::click());
                crate::audio::ui_sounds::button(&name_resp);
                let galley = ui.painter().layout(
                    row.name.clone(),
                    FontId::monospace(13.0),
                    egui_color(palette.text),
                    f32::INFINITY,
                );
                ui.painter().with_clip_rect(name_rect).galley(
                    egui::pos2(
                        name_rect.min.x,
                        name_rect.center().y - galley.size().y * 0.5,
                    ),
                    galley,
                    egui_color(palette.text),
                );
                if name_resp
                    .on_hover_text(format!("{}: select it", row.name))
                    .clicked()
                {
                    select = Some(row.entity);
                }
                let avail = ui.available_width() - if row.watched { 26.0 } else { 0.0 };
                let (bar, _) = ui
                    .allocate_exact_size(egui::vec2(avail.max(40.0), row_h - 6.0), Sense::hover());
                paint_signal(ui, &palette, bar, row.width, row.value);
                if row.watched
                    && ui
                        .small_button("×")
                        .on_hover_text("Stop watching")
                        .clicked()
                {
                    unwatch = Some(row.gate);
                }
            });
        }
        if shown < rows.len() {
            ui.label(caption(&palette, &format!("+{} more", rows.len() - shown)));
        }
    });
    if toggle_collapsed {
        *collapsed = !*collapsed;
    }
    if let Some(entity) = select {
        selected.0 = Some(entity);
    }
    if let Some(gate) = unwatch {
        state.toggle_watch(gate);
    }
    Ok(())
}

/// A signal's value as the waveform lane would end: a marigold bar for
/// an on bit, a slate line for an off one, a teal pill for a bus.
fn paint_signal(ui: &Ui, palette: &Palette, rect: egui::Rect, width: u8, value: u64) {
    let painter = ui.painter();
    let ink = egui_color(palette.ink);
    if width <= 1 {
        if value != 0 {
            let bar = egui::Rect::from_min_max(
                egui::pos2(rect.min.x, rect.center().y - 8.0),
                egui::pos2(rect.max.x, rect.center().y + 8.0),
            );
            painter.rect(
                bar,
                CornerRadius::same(5),
                egui_color(palette.on),
                stroke(2.0, ink),
                StrokeKind::Inside,
            );
        } else {
            let y = rect.center().y + 6.0;
            painter.line_segment(
                [egui::pos2(rect.min.x, y), egui::pos2(rect.max.x, y)],
                stroke(3.0, egui_color(palette.off)),
            );
        }
        return;
    }
    let (fill, text) = if value != 0 {
        (palette.bus, palette.tile)
    } else {
        (palette.bus_zero, palette.text)
    };
    painter.rect(
        rect,
        CornerRadius::same(8),
        egui_color(fill),
        stroke(2.0, ink),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        format_live_value(width, value),
        FontId::monospace(13.0),
        egui_color(text),
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// Toasts and keys
// ─────────────────────────────────────────────────────────────────────────────

/// Seconds a toast stays up.
const TOAST_SECS: f32 = 6.0;

/// One toast source (authoring feedback, workspace status): a message
/// shows for [`TOAST_SECS`] from when it appears or changes, or is sent
/// again, then hides until the next one.
#[derive(Debug, Default)]
pub struct ToastSlot {
    last: Option<String>,
    age: f32,
    /// The message came up (new, changed or sent again) in the last
    /// [`tick`](Self::tick).
    fresh: bool,
}

/// The sound of a toast coming up, by what it says: a refusal, a refused
/// wire, a save, or a notice.
pub fn toast_sound(tone: FeedbackTone) -> Option<crate::audio::SoundId> {
    use crate::audio::SoundId;
    Some(match tone {
        FeedbackTone::Notice => SoundId::ToastWarning,
        FeedbackTone::Refused => SoundId::ToastError,
        FeedbackTone::WireRefused => SoundId::WireRefused,
        FeedbackTone::Saved => SoundId::SaveOk,
        FeedbackTone::Silent => return None,
    })
}

impl ToastSlot {
    /// The message to show this frame. `message` is the source's current
    /// message, `resent` whether it was written again this frame (an
    /// identical message counts as new then), `dt` the frame time.
    pub fn tick(&mut self, message: Option<&String>, resent: bool, dt: f32) -> Option<String> {
        self.fresh = resent || message != self.last.as_ref();
        if self.fresh {
            self.last = message.cloned();
            self.age = 0.0;
        } else {
            self.age += dt;
        }
        self.last.clone().filter(|_| self.age <= TOAST_SECS)
    }

    /// A message came up in the last [`tick`](Self::tick): the moment of
    /// its sound.
    pub fn came_up(&self) -> bool {
        self.fresh && self.last.is_some()
    }
}

/// Above the parts bar: the last authoring message (a refused edit, a
/// save) and the editor's workspace status, for a few seconds each. A
/// toast sounds as it comes up, by its kind ([`toast_sound`]): this is
/// the one place refusals, saves and notices get their sound.
#[allow(clippy::too_many_arguments)]
pub fn toast_system(
    mut contexts: EguiContexts,
    theme: Res<Theme>,
    mut feedback: ResMut<AuthoringFeedback>,
    mut state: ResMut<EditorState>,
    time: Res<Time>,
    game_state: Res<State<GameState>>,
    mut slots: Local<(ToastSlot, ToastSlot)>,
    mut sfx: crate::audio::Sfx,
) -> Result {
    if game_state.get() != &GameState::Simulating {
        return Ok(());
    }
    let dt = time.delta_secs();
    // Feedback is only written by authoring commands, so a change is a
    // new message. The status is compared by value: other edits of the
    // editor state (arming a part) must not bring an old one back.
    let messages: Vec<String> = [
        slots
            .0
            .tick(feedback.message.as_ref(), feedback.is_changed(), dt),
        slots.1.tick(state.status.as_ref(), false, dt),
    ]
    .into_iter()
    .flatten()
    .collect();
    // The kinds are read (and so reset) whether or not a toast came up:
    // a kind belongs to the message it was written with.
    let tone = feedback.bypass_change_detection().take_tone();
    let failed = state.bypass_change_detection().take_status_failed();
    if slots.0.came_up()
        && let Some(sound) = toast_sound(tone)
    {
        sfx.play(sound);
    }
    if slots.1.came_up() {
        sfx.play(if failed {
            crate::audio::SoundId::ToastError
        } else {
            crate::audio::SoundId::ToastWarning
        });
    }
    if messages.is_empty() {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?;
    if !crate::ui_style::workshop_fonts_ready(ctx) {
        return Ok(());
    }
    let palette = theme.palette;
    let layout = hud_layout(ctx);
    let mut dismiss = false;
    egui::Area::new(egui::Id::new("hud_toast"))
        .anchor(
            if layout.phone {
                Align2::LEFT_BOTTOM
            } else {
                Align2::CENTER_BOTTOM
            },
            [
                if layout.phone { layout.margin } else { 0.0 },
                // On a phone the toast sits above the bottom cards.
                if layout.phone {
                    layout.phone_toast_bottom() - layout.screen.y
                } else {
                    -(layout.margin + layout.parts.y + layout.gap)
                },
            ],
        )
        .order(Order::Foreground)
        .show(ctx, |ui| {
            card(&palette).show(ui, |ui| {
                ui.set_max_width(layout.parts.x - 40.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        for message in &messages {
                            ui.label(egui::RichText::new(message).color(egui_color(palette.text)));
                        }
                    });
                    if ui.small_button("×").clicked() {
                        dismiss = true;
                    }
                });
            });
        });
    if dismiss {
        feedback.message = None;
        state.status = None;
    }
    Ok(())
}

/// The Library drawer whooshes open and shut, however it was opened or
/// shut (the file card, its ×, `Esc`, opening a workspace from it).
pub fn drawer_sound_system(
    state: Res<EditorState>,
    game_state: Res<State<GameState>>,
    mut was_open: Local<bool>,
    mut sfx: crate::audio::Sfx,
) {
    let open = state.library_open;
    if open != *was_open && game_state.get() == &GameState::Simulating {
        sfx.play(if open {
            crate::audio::SoundId::PanelOpen
        } else {
            crate::audio::SoundId::PanelClose
        });
    }
    *was_open = open;
}

/// `Esc`, in order: if a part is armed or being dragged from the parts
/// bar, the wire tool is on, or the Library drawer is open, drop all of
/// those; otherwise clear the selection (close the inspector). So one `Esc`
/// cancels the tool in hand and a second deselects.
pub fn escape(state: &mut EditorState, selected: &mut SelectedGate) {
    let armed = state.selected_gate_type.is_some()
        || state.dragging_part.is_some()
        || state.connection_mode
        || state.connection_source.is_some()
        || state.library_open;
    if armed {
        state.selected_gate_type = None;
        state.selected_gate_label = None;
        state.dragging_part = None;
        state.connection_mode = false;
        state.clear_connection();
        state.library_open = false;
    } else {
        selected.0 = None;
    }
}

/// What `Esc` does, first thing first: it shuts the cheat sheet, else
/// closes the parts bar's finder (back to the tabs, the search cleared),
/// else (not during a wire drag, which the canvas pointer drops) what
/// [`escape`] does.
pub fn escape_key(state: &mut EditorState, selected: &mut SelectedGate, wiring: bool) {
    if state.shortcuts_open {
        state.shortcuts_open = false;
    } else if state.part_shelf.is_some() {
        state.part_shelf = None;
        state.part_search.clear();
    } else if !wiring {
        escape(state, selected);
    }
}

/// Where the lesson's pulse goes in the parts bar's header: on the tab it
/// points at (unless that tab is open), or, while the finder hides the
/// tabs, on the finder's Tabs chip that leads back to them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabPulse {
    Tab(PartTab),
    BackToTabs,
}

pub fn tab_pulse(hint: Option<PartTab>, open: PartTab, finder_open: bool) -> Option<TabPulse> {
    let tab = hint?;
    if finder_open {
        Some(TabPulse::BackToTabs)
    } else {
        (tab != open).then_some(TabPulse::Tab(tab))
    }
}

/// `Esc` drops the armed part, the wire tool and the Library drawer, or
/// with none of those clears the selection (see [`escape`]); during a
/// wire drag it only drops the wire; `W`
/// toggles the wire tool; `F` fits the view; `?` or `F1` opens or shuts
/// the cheat sheet (`Esc` shuts it first). Ignored while a text field has
/// the keyboard. (`1`–`9` are handled by the parts bar, `T` by the theme,
/// `Delete` by the inspector, the arrows and `E`, `H`, `V` by
/// [`super::shortcuts::arrange_keys_system`].)
pub fn editor_keys_system(
    mut contexts: EguiContexts,
    keys: Res<ButtonInput<KeyCode>>,
    mut state: ResMut<EditorState>,
    mut fit: MessageWriter<FitView>,
    game_state: Res<State<GameState>>,
    mut selected: Option<ResMut<SelectedGate>>,
    canvas: Option<Res<CanvasPointer>>,
) -> Result {
    if game_state.get() != &GameState::Simulating {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?;
    if !crate::ui_style::workshop_fonts_ready(ctx) {
        return Ok(());
    }
    if ctx.egui_wants_keyboard_input() {
        return Ok(());
    }
    // `Esc` during a wire drag drops the wire (the canvas pointer sees to
    // it) and nothing else.
    let wiring = canvas.is_some_and(|c| c.wiring());
    use super::shortcuts::{Action, fired};
    if fired(&keys, Action::Shortcuts) {
        state.shortcuts_open = !state.shortcuts_open;
    }
    if fired(&keys, Action::Escape) {
        let mut next = selected.as_deref().copied().unwrap_or_default();
        escape_key(&mut state, &mut next, wiring);
        if let Some(selected) = selected.as_mut() {
            selected.set_if_neq(next);
        }
    }
    if fired(&keys, Action::FindPart) {
        if state.part_shelf.is_none() {
            state.part_shelf = Some(super::palette::PartShelf::Recent);
        }
        state.part_search_focus = true;
    }
    if fired(&keys, Action::WireTool) {
        state.connection_mode = !state.connection_mode;
        state.selected_gate_type = None;
        state.clear_connection();
    }
    if fired(&keys, Action::Fit) {
        fit.write(FitView);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One egui frame with a background-layer area under the whole window
    /// (as the game has) and a HUD card on top: a drop over the bare
    /// canvas counts, one over the card does not (GATE-308).
    #[test]
    fn a_drop_counts_over_the_canvas_but_not_over_a_hud_card() {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let input = || egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        for _ in 0..2 {
            let mut out = ctx.run_ui(input(), |ui| {
                let ctx = ui.ctx().clone();
                egui::Area::new(egui::Id::new("under"))
                    .order(Order::Background)
                    .fixed_pos(egui::Pos2::ZERO)
                    .show(&ctx, |ui| {
                        ui.allocate_space(egui::vec2(800.0, 600.0));
                    });
                egui::Area::new(egui::Id::new("card"))
                    .order(Order::Middle)
                    .fixed_pos(egui::pos2(10.0, 10.0))
                    .show(&ctx, |ui| {
                        ui.allocate_space(egui::vec2(100.0, 100.0));
                    });
            });
            // Nothing paints here: drop the texture uploads on purpose.
            out.textures_delta.clear();
        }
        assert!(
            ctx.layer_id_at(egui::pos2(400.0, 300.0)).is_some(),
            "the background layer is reported over the whole window"
        );
        assert!(over_canvas(&ctx, egui::pos2(400.0, 300.0)));
        assert!(!over_canvas(&ctx, egui::pos2(50.0, 50.0)));
    }

    fn keys_of(items: &[SlotItem]) -> Vec<String> {
        items.iter().map(SlotItem::key).collect()
    }

    /// The search box, the Pinned and Recent shelves and the tabs decide
    /// what the bar shows (`super::super::palette`).
    #[test]
    fn the_bar_shows_the_search_the_shelf_or_the_tab() {
        let mut state = EditorState::default();
        let logic = keys_of(&shown_items(&state, &[], &[]));
        assert_eq!(logic, keys_of(&slot_items(PartTab::Logic, &state)));

        // A search looks through every tab, the chips too.
        state.part_search = "nand".into();
        let found = keys_of(&shown_items(&state, &[], &[]));
        assert_eq!(found[0], "kind:NAND");
        state.part_search = "regsiter".into();
        assert_eq!(keys_of(&shown_items(&state, &[], &[]))[0], "kind:REGISTER");
        state.part_search = "memory".into();
        let memory = keys_of(&shown_items(&state, &[], &[]));
        assert!(memory.iter().any(|k| k == "kind:RAM"), "by category");
        let counter = demos::catalog().unwrap().demos[0].id.clone();
        state.part_search = demos::catalog().unwrap().demos[0].title.clone();
        assert!(
            keys_of(&shown_items(&state, &[], &[])).contains(&format!("demo:{counter}")),
            "a demo, by its title"
        );

        // A shelf: its parts in its order, gone ones skipped; a search
        // wins over it.
        state.part_search.clear();
        state.part_shelf = Some(super::super::palette::PartShelf::Pinned);
        let pinned = [
            "kind:XOR".to_string(),
            "saved:no such workspace".into(),
            format!("demo:{counter}"),
            "kind:AND".into(),
        ];
        assert_eq!(
            keys_of(&shown_items(&state, &pinned, &[])),
            [
                "kind:XOR".to_string(),
                format!("demo:{counter}"),
                "kind:AND".into()
            ]
        );
        state.part_shelf = Some(super::super::palette::PartShelf::Recent);
        assert_eq!(
            keys_of(&shown_items(&state, &pinned, &["kind:NOT".into()])),
            ["kind:NOT"]
        );
        state.part_search = "xor".into();
        assert_eq!(keys_of(&shown_items(&state, &pinned, &[]))[0], "kind:XOR");
    }

    fn close(a: Vec2, b: Vec2) -> bool {
        (a - b).length() < 1e-3
    }

    /// A context with the Workshop fonts installed.
    fn fonts_ctx() -> egui::Context {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::ui_style::workshop_fonts());
        for _ in 0..2 {
            crate::ui_style::test_ui::run(&ctx, egui::RawInput::default(), |_| {});
        }
        assert!(crate::ui_style::workshop_fonts_ready(&ctx));
        ctx
    }

    /// Slots without a glyph show the inspector's name for the kind
    /// (`kind_title`), whole words, at a readable size, in both layouts.
    #[test]
    fn slot_text_is_the_inspector_name_and_fits() {
        let ctx = fonts_ctx();
        for screen in [Vec2::new(1920.0, 1080.0), Vec2::new(1280.0, 720.0)] {
            let side = crate::ui_style::HudLayout::new(screen).slot;
            for tab in PartTab::ALL {
                for kind in tab_kinds(tab, 8) {
                    if kind_has_glyph(&kind) {
                        continue;
                    }
                    let title = kind_title(&kind);
                    let (galley, fits) = slot_label(&ctx, title, side - SLOT_TEXT_PAD);
                    assert!(fits, "{title} does not fit a {side} slot");
                    assert_eq!(galley.text(), title);
                    let size = galley.job.sections[0].format.font_id.size;
                    assert!(size >= 8.0, "{title}: {size}");
                    if side >= 64.0 {
                        assert!(size >= 10.0, "{title}: {size} in a {side} slot");
                    }
                }
            }
        }
    }

    /// Every demo and gallery name fits its Chips slot (whole words, at
    /// most three rows) in the full layout; in the compact one no word is
    /// cut either (a very long name may lose its last row; the tooltip
    /// has it whole).
    #[test]
    fn chip_names_fit_their_slots() {
        let ctx = fonts_ctx();
        let catalog = demos::catalog().unwrap();
        for screen in [Vec2::new(1920.0, 1080.0), Vec2::new(1280.0, 720.0)] {
            let layout = crate::ui_style::HudLayout::new(screen);
            let side = layout.slot;
            // As `chip_name` lays it out: 3 a side less 2, below the key.
            let room = side - 6.0 - 2.0;
            let (height, rows) = if layout.compact {
                (f32::INFINITY, usize::MAX)
            } else {
                (side - 18.0, CHIP_TEXT_ROWS)
            };
            for demo in catalog.demos.iter().chain(&catalog.gallery) {
                let (_, fits) = fit_label(&ctx, &demo.title, room, height, &CHIP_TEXT_SIZES, rows);
                assert!(fits, "{} does not fit a {side} slot", demo.title);
            }
        }
    }

    /// The build status card's widest texts fit the room the layout
    /// keeps for it.
    #[test]
    fn status_card_fits_its_room() {
        let theme = Theme::day();
        let ctx = crate::ui_style::test_ui::ctx(&theme);
        let p = theme.palette;
        for (text, note) in [
            ("Built · 99999 parts", None),
            ("Building…", None),
            ("Loop error", Some("details")),
            ("Build error", Some("details")),
            ("Build error", Some("hide")),
        ] {
            let rect = crate::ui_style::test_ui::measure(&ctx, |ui| {
                status_card(ui, &p, p.fault, text, note);
            });
            assert!(
                rect.width() <= crate::ui_style::STATUS_WIDTH,
                "{text}: {}",
                rect.width()
            );
        }
    }

    #[test]
    fn chips_tab_lists_saved_workspaces_then_demos_then_the_gallery() {
        let catalog = demos::catalog().unwrap();
        let state = EditorState {
            saved_workspaces: Some(vec!["mine".into()]),
            ..Default::default()
        };
        let items = slot_items(PartTab::Chips, &state);
        assert_eq!(items.len(), 1 + catalog.demos.len() + catalog.gallery.len());
        assert!(matches!(&items[0], SlotItem::Saved(n) if n == "mine"));
        let ids: Vec<&str> = items[1..]
            .iter()
            .map(|i| match i {
                SlotItem::Demo(d) => d.id.as_str(),
                _ => panic!("only demos and gallery items after the saved ones"),
            })
            .collect();
        let want: Vec<&str> = catalog
            .demos
            .iter()
            .chain(&catalog.gallery)
            .map(|d| d.id.as_str())
            .collect();
        assert_eq!(ids, want);
        assert!(ids.contains(&"cpu_fibonacci"));
    }

    /// A toast sounds once, as it comes up, by its kind.
    #[test]
    fn a_toast_sounds_once_as_it_comes_up_by_its_kind() {
        use crate::audio::SoundId;
        let sound = |tone| toast_sound(tone);
        assert_eq!(sound(FeedbackTone::Refused), Some(SoundId::ToastError));
        assert_eq!(sound(FeedbackTone::Notice), Some(SoundId::ToastWarning));
        assert_eq!(sound(FeedbackTone::Saved), Some(SoundId::SaveOk));
        assert_eq!(sound(FeedbackTone::WireRefused), Some(SoundId::WireRefused));
        assert_eq!(sound(FeedbackTone::Silent), None);
        let message = "Cannot load".to_string();
        let mut slot = ToastSlot::default();
        slot.tick(None, false, 0.1);
        assert!(!slot.came_up(), "nothing to say");
        slot.tick(Some(&message), false, 0.1);
        assert!(slot.came_up());
        for _ in 0..1000 {
            slot.tick(Some(&message), false, 0.1);
            assert!(!slot.came_up(), "not while it stays, nor when it expires");
        }
        // Sent again, or another message: again.
        slot.tick(Some(&message), true, 0.1);
        assert!(slot.came_up());
        let other = "Saved".to_string();
        slot.tick(Some(&other), false, 0.1);
        assert!(slot.came_up());
        // Dismissed: silent.
        slot.tick(None, false, 0.1);
        assert!(!slot.came_up());
        // The kinds: a refusal, a refused wire and a save say so; a
        // message written without a kind is a notice, and a kind is read
        // once.
        let mut feedback = AuthoringFeedback::default();
        feedback.refuse("no".into());
        assert_eq!(feedback.take_tone(), FeedbackTone::Refused);
        feedback.message = Some("Replaced the wire".into());
        assert_eq!(feedback.take_tone(), FeedbackTone::Notice);
        feedback.refuse_wire("no".into());
        assert_eq!(feedback.take_tone(), FeedbackTone::WireRefused);
        feedback.saved("Saved".into());
        assert_eq!(feedback.take_tone(), FeedbackTone::Saved);
        let mut state = EditorState::default();
        state.fail("Cannot import".into());
        assert_eq!(state.status.as_deref(), Some("Cannot import"));
        assert!(state.take_status_failed());
        assert!(!state.take_status_failed());
    }

    #[test]
    fn toasts_expire_and_come_back_only_for_a_new_message() {
        let saved = "Saved \"adder\"".to_string();
        let mut slot = ToastSlot::default();
        assert_eq!(slot.tick(None, false, 0.1), None);
        // Shown from when it appears, for TOAST_SECS, then hidden although
        // the message stays set.
        assert_eq!(slot.tick(Some(&saved), false, 0.1), Some(saved.clone()));
        let frame = 1.0 / 60.0;
        let mut frames = 0;
        while slot.tick(Some(&saved), false, frame).is_some() {
            frames += 1;
            assert!(frames < 1000, "the toast never expires");
        }
        assert!((frames as f32 * frame - TOAST_SECS).abs() < 0.1);
        assert_eq!(slot.tick(Some(&saved), false, frame), None);
        // A different message shows again; so does the same one re-sent.
        let other = "Cannot load".to_string();
        assert_eq!(slot.tick(Some(&other), false, frame), Some(other.clone()));
        for _ in 0..1000 {
            slot.tick(Some(&other), false, frame);
        }
        assert_eq!(slot.tick(Some(&other), true, frame), Some(other.clone()));
        // Cleared, then set again: shown.
        assert_eq!(slot.tick(None, false, frame), None);
        assert_eq!(slot.tick(Some(&other), false, frame), Some(other));
    }

    #[test]
    fn escape_cancels_the_armed_tool_first_then_deselects() {
        let gate = World::new().spawn_empty().id();
        let mut selected = SelectedGate(Some(gate));
        let mut state = EditorState {
            library_open: true,
            ..Default::default()
        };
        state.arm(GateKind::Not { w: 1 }, None);
        escape(&mut state, &mut selected);
        assert!(state.selected_gate_type.is_none() && !state.library_open);
        assert_eq!(selected.0, Some(gate), "the first Esc only drops the tool");
        escape(&mut state, &mut selected);
        assert_eq!(selected.0, None, "the second Esc deselects");

        selected.0 = Some(gate);
        state.connection_mode = true;
        escape(&mut state, &mut selected);
        assert!(!state.connection_mode);
        assert_eq!(selected.0, Some(gate));
        escape(&mut state, &mut selected);
        assert_eq!(selected.0, None);
    }

    #[test]
    fn escape_shuts_the_cheat_sheet_then_the_finder_then_the_rest() {
        use super::super::palette::PartShelf;
        let gate = World::new().spawn_empty().id();
        let mut selected = SelectedGate(Some(gate));
        let mut state = EditorState {
            shortcuts_open: true,
            part_shelf: Some(PartShelf::Pinned),
            part_search: "reg".into(),
            ..Default::default()
        };
        state.arm(GateKind::Not { w: 1 }, None);
        escape_key(&mut state, &mut selected, false);
        assert!(!state.shortcuts_open);
        assert_eq!(
            state.part_shelf,
            Some(PartShelf::Pinned),
            "one thing at a time"
        );
        escape_key(&mut state, &mut selected, false);
        assert_eq!(state.part_shelf, None, "the finder closes");
        assert!(state.part_search.is_empty(), "and its search is cleared");
        assert!(state.selected_gate_type.is_some(), "before anything else");
        assert_eq!(selected.0, Some(gate));
        // During a wire drag the finder still closes, nothing else.
        state.part_shelf = Some(PartShelf::Recent);
        escape_key(&mut state, &mut selected, true);
        assert_eq!(state.part_shelf, None);
        escape_key(&mut state, &mut selected, true);
        assert!(state.selected_gate_type.is_some());
        escape_key(&mut state, &mut selected, false);
        assert!(state.selected_gate_type.is_none());
        escape_key(&mut state, &mut selected, false);
        assert_eq!(selected.0, None);
    }

    /// "AND from NAND": a search for "and" ranks the refused AND first;
    /// `Enter` takes the allowed NAND.
    #[test]
    fn enter_takes_the_first_allowed_result() {
        let no = Some("Not in this challenge".to_string());
        assert_eq!(first_allowed(&[no.clone(), None, None]), Some(1));
        assert_eq!(first_allowed(&[None, no.clone()]), Some(0));
        assert_eq!(first_allowed(&[no.clone(), no]), None);
        assert_eq!(first_allowed(&[]), None);
    }

    #[test]
    fn the_lesson_pulse_finds_its_tab_behind_the_finder() {
        let (memory, logic) = (PartTab::Memory, PartTab::Logic);
        assert_eq!(
            tab_pulse(Some(memory), logic, false),
            Some(TabPulse::Tab(memory))
        );
        assert_eq!(tab_pulse(Some(memory), memory, false), None, "already open");
        assert_eq!(
            tab_pulse(Some(memory), logic, true),
            Some(TabPulse::BackToTabs)
        );
        assert_eq!(
            tab_pulse(Some(memory), memory, true),
            Some(TabPulse::BackToTabs)
        );
        assert_eq!(tab_pulse(None, logic, true), None);
    }

    #[test]
    fn minimap_maps_world_into_the_map_at_one_scale() {
        let map = Rect::new(10.0, 20.0, 230.0, 130.0); // 220 x 110, y down
        let world = Rect::new(-100.0, -100.0, 300.0, 100.0); // 400 x 200, y up
        let t = MinimapTransform::new(world, map);
        assert!((t.scale() - 0.55).abs() < 1e-6);
        // Centres meet; world y up is map y down.
        assert!(close(t.to_map(world.center()), map.center()));
        assert!(close(
            t.to_map(Vec2::new(-100.0, 100.0)),
            Vec2::new(10.0, 20.0)
        ));
        assert!(close(
            t.to_map(Vec2::new(300.0, -100.0)),
            Vec2::new(230.0, 130.0)
        ));
        // Round trip.
        for p in [Vec2::new(0.0, 0.0), Vec2::new(123.0, -45.0)] {
            assert!(close(t.to_world(t.to_map(p)), p));
        }
        let r = t.rect_to_map(world);
        assert!(close(r.min, map.min) && close(r.max, map.max));
    }

    #[test]
    fn minimap_keeps_the_aspect_and_centres_the_short_side() {
        let map = Rect::new(0.0, 0.0, 200.0, 100.0);
        // A tall world: height decides, x is centred.
        let world = Rect::new(0.0, 0.0, 100.0, 400.0);
        let t = MinimapTransform::new(world, map);
        assert!((t.scale() - 0.25).abs() < 1e-6);
        let r = t.rect_to_map(world);
        assert!(close(r.size(), Vec2::new(25.0, 100.0)));
        assert!(close(r.center(), map.center()));
        // A click on the map's centre jumps to the world's centre.
        assert!(close(t.to_world(map.center()), world.center()));
    }

    #[test]
    fn minimap_world_pads_the_circuit() {
        let content = Rect::new(0.0, 0.0, 1000.0, 200.0);
        let world = minimap_world(content);
        assert!(world.contains(content.min) && world.contains(content.max));
        assert!(close(world.center(), content.center()));
        assert!(world.width() > content.width() + 100.0);
    }

    #[test]
    fn signals_list_watched_gates_then_ports_and_state() {
        let input = GateKind::Input { w: 1 };
        let reg = GateKind::Register { w: 8 };
        let out = GateKind::Display { w: 8 };
        let and = GateKind::And { w: 1 };
        assert_eq!(signal_order(&and, None), None);
        assert_eq!(signal_order(&and, Some(2)), Some((0, 2)));
        let o = |k| signal_order(k, None).unwrap();
        assert!(o(&input) < o(&reg) && o(&reg) < o(&out));
        assert!(signal_order(&out, Some(5)).unwrap() < o(&input));
    }
}
