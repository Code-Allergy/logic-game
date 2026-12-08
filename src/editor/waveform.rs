//! The waveform viewer: a card above the bottom row of the HUD that shows
//! the signals the player traced ([`WorkspaceWatches`]) over time.
//!
//! Recording is the engine's: it notes the tick of every value change of
//! the watched nets on the simulation thread, in a bounded ring, and only
//! while something is watched (`logi_sim::engine::wave`). The card reads
//! the latest snapshot from the probe frame (an `Arc` clone) and draws
//! from it; nothing is read or computed per tick on the main thread.
//!
//! One-bit signals are square traces, wider ones lanes holding the value
//! (hex, or decimal with the toggle). Drag pans, the wheel or a pinch
//! zooms around the pointer, a click puts the cursor on a tick and the
//! labels show the values there. "Live" follows the newest tick while the
//! circuit runs; panning leaves it. A paused or stepped circuit keeps its
//! trace.
//!
//! The geometry (time to pixels, trace polylines, lanes, axis ticks) is in
//! plain functions on `f32` pairs, tested without a UI.

use bevy::prelude::*;
use bevy_egui::{
    EguiContexts,
    egui::{self, Align2, CornerRadius, FontId, Pos2, Sense, StrokeKind, Ui},
};
use logi_sim::engine::{Change, SignalTrace, WaveSnapshot};

use crate::GameState;
use crate::sim::{CircuitLibrary, SimBridge, WatchedSignal, WorkspaceWatches};
use crate::theme::{Palette, Theme};
use crate::ui_style::{HudLayout, card, chip, egui_color, egui_rect, heavy, stroke, toggle_chip};

use super::EditorState;
use super::hud::hud_layout;

// ─────────────────────────────────────────────────────────────────────────────
// Time axis
// ─────────────────────────────────────────────────────────────────────────────

/// Most ticks per pixel (zoomed out) and fewest (zoomed in: 64 px a tick).
pub const MAX_TICKS_PER_PIXEL: f64 = 1_048_576.0;
pub const MIN_TICKS_PER_PIXEL: f64 = 1.0 / 64.0;
/// Space kept right of the newest tick while following.
const FOLLOW_PAD_PX: f32 = 16.0;

/// The visible time range: tick `start` at the left edge, `tpp` ticks
/// per pixel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimeView {
    pub start: f64,
    pub tpp: f64,
}

impl Default for TimeView {
    fn default() -> Self {
        Self {
            start: 0.0,
            tpp: 0.25,
        }
    }
}

impl TimeView {
    /// Pixel (from the left edge of the plot) of `tick`.
    pub fn x_of(&self, tick: f64) -> f32 {
        ((tick - self.start) / self.tpp) as f32
    }

    /// The tick at pixel `x`.
    pub fn tick_at(&self, x: f32) -> f64 {
        self.start + f64::from(x) * self.tpp
    }

    /// Zoom by `factor` (above 1 zooms in) keeping the tick under pixel
    /// `x` where it is.
    pub fn zoom_at(&mut self, x: f32, factor: f64) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let anchor = self.tick_at(x);
        self.tpp = (self.tpp / factor).clamp(MIN_TICKS_PER_PIXEL, MAX_TICKS_PER_PIXEL);
        self.start = anchor - f64::from(x) * self.tpp;
    }

    /// Move the content by `dx` pixels (dragging right shows earlier ticks).
    pub fn pan(&mut self, dx: f32) {
        self.start -= f64::from(dx) * self.tpp;
    }

    /// Scroll so that `latest` is at the right edge of a plot `width`
    /// pixels wide (with a little room), never showing ticks below 0.
    pub fn follow(&mut self, latest: u64, width: f32) {
        let pad = f64::from(FOLLOW_PAD_PX.min(width * 0.25));
        self.start = (latest as f64 - (f64::from(width) - pad) * self.tpp).max(0.0);
    }

    /// Show ticks `first..=last` across `width` pixels.
    pub fn fit(&mut self, first: u64, last: u64, width: f32) {
        let span = (last.saturating_sub(first)).max(1) as f64;
        let usable = f64::from((width - 2.0 * FOLLOW_PAD_PX).max(width * 0.5).max(1.0));
        self.tpp = (span / usable).clamp(MIN_TICKS_PER_PIXEL, MAX_TICKS_PER_PIXEL);
        self.start = first as f64 - f64::from(FOLLOW_PAD_PX.min(width * 0.25)) * self.tpp;
    }
}

/// Axis labels: `(x, tick)` at multiples of a 1, 2 or 5 times a power of
/// ten that are at least `min_px` apart, within `width` pixels.
pub fn axis_ticks(view: &TimeView, width: f32, min_px: f32) -> Vec<(f32, u64)> {
    let want = f64::from(min_px.max(1.0)) * view.tpp;
    let mut step = 1u64;
    'grow: loop {
        for m in [1u64, 2, 5] {
            let s = step.saturating_mul(m);
            if s as f64 >= want || s == u64::MAX {
                step = s;
                break 'grow;
            }
        }
        match step.checked_mul(10) {
            Some(next) => step = next,
            None => break,
        }
    }
    let first = (view.start.max(0.0) / step as f64).ceil() as u64;
    let mut out = Vec::new();
    let mut i = first;
    while let Some(tick) = i.checked_mul(step) {
        let x = view.x_of(tick as f64);
        if x > width {
            break;
        }
        if x >= 0.0 {
            out.push((x, tick));
        }
        i += 1;
    }
    out
}

// ─────────────────────────────────────────────────────────────────────────────
// Trace geometry
// ─────────────────────────────────────────────────────────────────────────────

/// A one-bit trace as drawn: a polyline of `(x, y)` points (square
/// edges), and the pixel columns where changes came faster than one a
/// pixel (drawn as a solid band instead of a forest of edges).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BitTrace {
    pub points: Vec<(f32, f32)>,
    pub dense: Vec<(f32, f32)>,
}

/// The polyline of a one-bit signal through `changes` over a plot `width`
/// pixels wide, `high` and `low` being the y of a 1 and a 0, drawn up to
/// `end_tick` (the present). Nothing is drawn left of the first retained
/// change: the earlier value is unknown.
pub fn bit_trace(
    changes: &[Change],
    view: &TimeView,
    width: f32,
    end_tick: u64,
    high: f32,
    low: f32,
) -> BitTrace {
    let mut out = BitTrace::default();
    let end_x = view.x_of(end_tick as f64).min(width);
    if changes.is_empty() || end_x < 0.0 {
        return out;
    }
    let y_of = |v: u64| if v != 0 { high } else { low };
    // The change in force at the left edge, or the first one after it.
    let before = changes.partition_point(|c| (c.tick as f64) <= view.start);
    let (mut y, mut i) = match before.checked_sub(1) {
        Some(k) => {
            out.points.push((0.0, y_of(changes[k].value)));
            (y_of(changes[k].value), before)
        }
        None => (y_of(changes[0].value), 0),
    };
    if before == 0 {
        let x = view.x_of(changes[0].tick as f64).max(0.0);
        if x > end_x {
            return out;
        }
        out.points.push((x, y));
        i = 1;
    }
    while i < changes.len() {
        let x = view.x_of(changes[i].tick as f64);
        if x > end_x {
            break;
        }
        let col = x.floor();
        let mut j = i;
        while j + 1 < changes.len() && view.x_of(changes[j + 1].tick as f64).floor() == col {
            j += 1;
        }
        let next = y_of(changes[j].value);
        if j > i {
            // Several changes in one pixel column: a band, and the
            // value the column ends on.
            match out.dense.last_mut() {
                Some(last) if last.1 >= col => last.1 = col + 1.0,
                _ => out.dense.push((col, col + 1.0)),
            }
            out.points.push((col + 0.5, y));
            out.points.push((col + 0.5, next));
        } else {
            out.points.push((x, y));
            out.points.push((x, next));
        }
        y = next;
        i = j + 1;
    }
    out.points.push((end_x, y));
    out
}

/// One stretch of a bus signal holding one value, `x0..x1` pixels.
/// A `dense` lane stands for several changes within a few pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lane {
    pub x0: f32,
    pub x1: f32,
    pub value: u64,
    pub dense: bool,
}

/// Lanes narrower than this many pixels are merged into dense ones.
pub const MIN_LANE_PX: f32 = 3.0;

/// The lanes of a bus signal through `changes`, clipped to the plot and
/// ending at `end_tick`.
pub fn bus_lanes(changes: &[Change], view: &TimeView, width: f32, end_tick: u64) -> Vec<Lane> {
    let mut raw: Vec<Lane> = Vec::new();
    let end_x = view.x_of(end_tick as f64);
    for (k, c) in changes.iter().enumerate() {
        let x0 = view.x_of(c.tick as f64);
        let x1 = changes
            .get(k + 1)
            .map_or(end_x, |n| view.x_of(n.tick as f64));
        if x1 < 0.0 {
            continue;
        }
        if x0 > width {
            break;
        }
        raw.push(Lane {
            x0: x0.max(0.0),
            x1: x1.min(width),
            value: c.value,
            dense: false,
        });
    }
    let mut out: Vec<Lane> = Vec::new();
    for lane in raw {
        if lane.x1 < lane.x0 {
            continue;
        }
        let narrow = lane.x1 - lane.x0 < MIN_LANE_PX;
        match out.last_mut() {
            Some(last) if narrow && (last.dense || last.x1 - last.x0 < MIN_LANE_PX) => {
                last.x1 = lane.x1;
                last.value = lane.value;
                last.dense = true;
            }
            _ => out.push(Lane {
                dense: narrow,
                ..lane
            }),
        }
    }
    out
}

/// A bus value as a lane or label shows it: hex (`0x1F`) or decimal.
pub fn format_bus(width: u8, value: u64, decimal: bool) -> String {
    if width <= 1 {
        return value.to_string();
    }
    if decimal {
        value.to_string()
    } else {
        let digits = usize::from(width).div_ceil(4);
        format!("0x{value:0digits$X}")
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Layout
// ─────────────────────────────────────────────────────────────────────────────

/// Window width below which the card takes the whole width, over the
/// inspector column.
const NARROW: f32 = 760.0;

/// The card's rectangle: above the bottom row, from the left margin to
/// the inspector column (to the right margin in a narrow window), at most
/// half the window high.
pub fn waves_rect(layout: &HudLayout) -> egui::Rect {
    let right = if layout.screen.x < NARROW {
        layout.screen.x - layout.margin
    } else {
        layout.inspector_rect().min.x - layout.gap
    };
    let bottom = layout.bottom_band() - layout.gap;
    let wanted = if layout.compact { 196.0 } else { 264.0 };
    let top = (bottom - wanted)
        .max(layout.top_band())
        .max(bottom - layout.screen.y * 0.5);
    egui_rect(Rect::new(
        layout.margin,
        top,
        right.max(layout.margin + 120.0),
        bottom,
    ))
}

/// Pixels of the label column in a card `width` wide.
pub fn label_width(width: f32) -> f32 {
    (width * 0.24).clamp(72.0, 168.0)
}

// ─────────────────────────────────────────────────────────────────────────────
// The card
// ─────────────────────────────────────────────────────────────────────────────

/// What the player set in the card.
#[derive(Resource, Debug, Clone)]
pub struct WaveUi {
    pub view: TimeView,
    /// Scroll with the newest tick.
    pub follow: bool,
    pub cursor: Option<u64>,
    pub decimal: bool,
}

impl Default for WaveUi {
    fn default() -> Self {
        Self {
            view: TimeView::default(),
            follow: true,
            cursor: None,
            decimal: false,
        }
    }
}

/// The first and last tick the snapshot holds.
fn extent(snapshot: &WaveSnapshot) -> (u64, u64) {
    let first = snapshot
        .signals
        .iter()
        .filter_map(|s| s.changes.first().map(|c| c.tick))
        .min()
        .unwrap_or(0);
    (first, snapshot.tick.max(first))
}

/// The waveform card (see the module docs).
#[allow(clippy::too_many_arguments)]
pub fn waveform_card_system(
    mut contexts: EguiContexts,
    theme: Res<Theme>,
    mut state: ResMut<EditorState>,
    mut ui_state: ResMut<WaveUi>,
    mut watches: ResMut<WorkspaceWatches>,
    bridge: Res<SimBridge>,
    active: Res<crate::sim::ActiveCircuit>,
    mut revision: ResMut<crate::sim::WorkspaceRevision>,
    game_state: Res<State<GameState>>,
    _library: Res<CircuitLibrary>,
) -> Result {
    if game_state.get() != &GameState::Simulating || !state.waves_open {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?;
    if !crate::ui_style::workshop_fonts_ready(ctx) {
        return Ok(());
    }
    let palette = theme.palette;
    let layout = hud_layout(ctx);
    let rect = waves_rect(&layout);
    let snapshot = bridge.with_frame(|f| std::sync::Arc::clone(&f.waves));
    let signals: Vec<(u64, WatchedSignal)> = watches.signals.clone();

    let mut close = false;
    let mut clear = false;
    let mut remove = None;
    let frame = card(&palette).inner_margin(egui::Margin::same(10));
    let inset = frame.total_margin().sum();
    let inner = rect.size() - inset;
    egui::Area::new(egui::Id::new("hud_waves"))
        .fixed_pos(rect.min)
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            frame.show(ui, |ui| {
                ui.set_min_size(inner);
                ui.set_max_size(inner);
                header(
                    ui,
                    &palette,
                    &mut ui_state,
                    &snapshot,
                    inner.x,
                    &mut clear,
                    &mut close,
                );
                if signals.is_empty() {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(
                            "Select a part and press Trace in the inspector to watch its pins.",
                        )
                        .color(egui_color(palette.text_secondary)),
                    );
                    return;
                }
                plot(
                    ui,
                    &palette,
                    &mut ui_state,
                    &snapshot,
                    &signals,
                    inner,
                    &mut remove,
                );
            });
        });
    if clear {
        bridge.clear_waves();
        ui_state.cursor = None;
    }
    if let Some(id) = remove {
        watches.remove(id);
        if !active.read_only {
            revision.mark_dirty();
        }
    }
    if close {
        state.waves_open = false;
    }
    Ok(())
}

fn header(
    ui: &mut Ui,
    palette: &Palette,
    wave: &mut WaveUi,
    snapshot: &WaveSnapshot,
    width: f32,
    clear: &mut bool,
    close: &mut bool,
) {
    let plot_w = (width - label_width(width)).max(40.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(egui::RichText::new("Waves").font(heavy(15.0)));
        if toggle_chip(ui, palette, "Live", wave.follow)
            .on_hover_text("Follow the newest tick")
            .clicked()
        {
            wave.follow = !wave.follow;
        }
        if chip(ui, palette, "−", false)
            .on_hover_text("Zoom out")
            .clicked()
        {
            wave.view.zoom_at(plot_w * 0.5, 0.5);
        }
        if chip(ui, palette, "+", false)
            .on_hover_text("Zoom in")
            .clicked()
        {
            wave.view.zoom_at(plot_w * 0.5, 2.0);
        }
        if chip(ui, palette, "Fit", false)
            .on_hover_text("Show everything recorded")
            .clicked()
        {
            let (first, last) = extent(snapshot);
            wave.view.fit(first, last, plot_w);
            wave.follow = false;
        }
        if chip(ui, palette, if wave.decimal { "Dec" } else { "Hex" }, false)
            .on_hover_text("Show buses in hex or decimal")
            .clicked()
        {
            wave.decimal = !wave.decimal;
        }
        if chip(ui, palette, "Clear", false)
            .on_hover_text("Forget the recorded history")
            .clicked()
        {
            *clear = true;
        }
        if chip(ui, palette, "×", false)
            .on_hover_text("Close")
            .clicked()
        {
            *close = true;
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn plot(
    ui: &mut Ui,
    palette: &Palette,
    wave: &mut WaveUi,
    snapshot: &WaveSnapshot,
    signals: &[(u64, WatchedSignal)],
    inner: egui::Vec2,
    remove: &mut Option<u64>,
) {
    let avail = ui.available_rect_before_wrap();
    let lw = label_width(inner.x);
    let axis_h = 20.0;
    let row_h = if inner.x < 520.0 { 34.0 } else { 38.0 };
    let rows_fit = (((avail.height() - axis_h - 4.0) / row_h).floor() as usize).max(1);
    let shown = if signals.len() > rows_fit {
        rows_fit.saturating_sub(1).max(1)
    } else {
        signals.len()
    };
    let plot_rect = egui::Rect::from_min_max(
        Pos2::new(avail.min.x + lw, avail.min.y),
        Pos2::new(avail.max.x, avail.min.y + axis_h + shown as f32 * row_h),
    );
    let width = plot_rect.width();
    let response = ui.interact(
        plot_rect,
        ui.id().with("wave_plot"),
        Sense::click_and_drag(),
    );

    // Input.
    if response.dragged() {
        let dx = response.drag_delta().x;
        if dx != 0.0 {
            wave.view.pan(dx);
            wave.follow = false;
        }
    }
    if response.hovered() {
        let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
        let x = response
            .hover_pos()
            .map_or(width * 0.5, |p| p.x - plot_rect.min.x);
        if zoom != 1.0 {
            wave.view.zoom_at(x, f64::from(zoom));
        } else if scroll.y != 0.0 {
            wave.view.zoom_at(x, (f64::from(scroll.y) * 0.004).exp());
        }
        if scroll.x != 0.0 {
            wave.view.pan(scroll.x);
            wave.follow = false;
        }
    }
    if response.clicked()
        && let Some(p) = response.interact_pointer_pos()
    {
        let tick = wave.view.tick_at(p.x - plot_rect.min.x).round().max(0.0) as u64;
        wave.cursor = Some(tick.min(snapshot.tick));
    }
    if wave.follow {
        wave.view.follow(snapshot.tick, width);
    }
    wave.view.start = wave.view.start.max(-f64::from(width) * wave.view.tpp * 0.5);

    let painter = ui.painter().clone();
    let clip = painter.with_clip_rect(plot_rect);
    let faint = egui_color(palette.text_faint);

    // Axis.
    for (x, tick) in axis_ticks(&wave.view, width, 64.0) {
        let px = plot_rect.min.x + x;
        clip.line_segment(
            [
                Pos2::new(px, plot_rect.min.y + axis_h - 5.0),
                Pos2::new(px, plot_rect.max.y),
            ],
            stroke(1.0, egui_color(palette.divider)),
        );
        clip.text(
            Pos2::new(px + 3.0, plot_rect.min.y + 2.0),
            Align2::LEFT_TOP,
            tick.to_string(),
            FontId::monospace(11.0),
            faint,
        );
    }

    // Rows.
    let tick_cursor = wave.cursor;
    for (n, (id, signal)) in signals.iter().take(shown).enumerate() {
        let top = plot_rect.min.y + axis_h + n as f32 * row_h;
        let row = egui::Rect::from_min_max(
            Pos2::new(plot_rect.min.x, top),
            Pos2::new(plot_rect.max.x, top + row_h),
        );
        let trace = snapshot.signal(*id);
        let at = tick_cursor.unwrap_or(snapshot.tick);
        let value = trace.and_then(|t| t.value_at(at));
        label(
            ui,
            palette,
            signal,
            value,
            wave.decimal,
            avail.min.x,
            lw,
            top,
            row_h,
            remove,
            *id,
        );
        painter.line_segment(
            [
                Pos2::new(avail.min.x, row.max.y),
                Pos2::new(plot_rect.max.x, row.max.y),
            ],
            stroke(1.0, egui_color(palette.divider)),
        );
        draw_signal(
            &clip,
            palette,
            &wave.view,
            snapshot,
            trace,
            signal,
            wave.decimal,
            row,
        );
    }
    if shown < signals.len() {
        let y = plot_rect.max.y + 2.0;
        painter.text(
            Pos2::new(avail.min.x + 2.0, y),
            Align2::LEFT_TOP,
            format!(
                "+{} more (remove one, or widen the window)",
                signals.len() - shown
            )
            .to_uppercase(),
            FontId::monospace(11.0),
            faint,
        );
    }

    // Cursor and its tick.
    if let Some(tick) = tick_cursor {
        let x = plot_rect.min.x + wave.view.x_of(tick as f64);
        if x >= plot_rect.min.x && x <= plot_rect.max.x {
            clip.line_segment(
                [Pos2::new(x, plot_rect.min.y), Pos2::new(x, plot_rect.max.y)],
                stroke(2.0, egui_color(palette.fault)),
            );
            clip.text(
                Pos2::new(x + 3.0, plot_rect.min.y + 2.0),
                Align2::LEFT_TOP,
                format!("t={tick}"),
                FontId::monospace(11.0),
                egui_color(palette.fault_text),
            );
        }
    }
    // Reserve what was drawn so the card's contents are laid out around it.
    ui.allocate_rect(
        egui::Rect::from_min_max(avail.min, Pos2::new(avail.max.x, plot_rect.max.y + 14.0)),
        Sense::hover(),
    );
}

#[allow(clippy::too_many_arguments)]
fn label(
    ui: &mut Ui,
    palette: &Palette,
    signal: &WatchedSignal,
    value: Option<u64>,
    decimal: bool,
    left: f32,
    lw: f32,
    top: f32,
    row_h: f32,
    remove: &mut Option<u64>,
    id: u64,
) {
    let area = egui::Rect::from_min_size(Pos2::new(left, top), egui::vec2(lw - 6.0, row_h));
    let painter = ui.painter().with_clip_rect(area);
    painter.text(
        Pos2::new(left + 2.0, top + 4.0),
        Align2::LEFT_TOP,
        &signal.label,
        heavy(12.5),
        egui_color(palette.text),
    );
    let shown = match value {
        Some(v) => format_bus(signal.width, v, decimal),
        None => "–".to_string(),
    };
    painter.text(
        Pos2::new(left + 2.0, top + row_h - 5.0),
        Align2::LEFT_BOTTOM,
        shown,
        FontId::monospace(12.0),
        egui_color(palette.on_text),
    );
    let x_rect = egui::Rect::from_min_size(
        Pos2::new(left + lw - 24.0, top + 2.0),
        egui::vec2(18.0, 18.0),
    );
    let resp = ui
        .interact(x_rect, ui.id().with(("wave_remove", id)), Sense::click())
        .on_hover_text("Stop tracing");
    ui.painter().text(
        x_rect.center(),
        Align2::CENTER_CENTER,
        "×",
        FontId::monospace(14.0),
        egui_color(if resp.hovered() {
            palette.fault_text
        } else {
            palette.text_faint
        }),
    );
    if resp.clicked() {
        *remove = Some(id);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_signal(
    painter: &egui::Painter,
    palette: &Palette,
    view: &TimeView,
    snapshot: &WaveSnapshot,
    trace: Option<&SignalTrace>,
    signal: &WatchedSignal,
    decimal: bool,
    row: egui::Rect,
) {
    let Some(trace) = trace.filter(|t| !t.changes.is_empty()) else {
        painter.text(
            row.left_center() + egui::vec2(8.0, 0.0),
            Align2::LEFT_CENTER,
            "no data yet",
            FontId::monospace(12.0),
            egui_color(palette.text_faint),
        );
        return;
    };
    let x0 = row.min.x;
    let width = row.width();
    let ink = egui_color(palette.ink);
    if signal.width <= 1 {
        let high = row.min.y + 8.0;
        let low = row.max.y - 8.0;
        let t = bit_trace(&trace.changes, view, width, snapshot.tick, high, low);
        let line = stroke(2.5, egui_color(palette.on));
        let pts: Vec<Pos2> = t
            .points
            .iter()
            .map(|&(x, y)| Pos2::new(x0 + x, y))
            .collect();
        for (a, b) in dense_gaps(&t) {
            painter.rect_filled(
                egui::Rect::from_min_max(Pos2::new(x0 + a, high), Pos2::new(x0 + b, low)),
                CornerRadius::ZERO,
                egui_color(palette.on).gamma_multiply(0.55),
            );
        }
        painter.add(egui::Shape::line(pts, line));
        return;
    }
    for lane in bus_lanes(&trace.changes, view, width, snapshot.tick) {
        let r = egui::Rect::from_min_max(
            Pos2::new(x0 + lane.x0, row.min.y + 5.0),
            Pos2::new(x0 + lane.x1.max(lane.x0 + 1.0), row.max.y - 5.0),
        );
        let (fill, label_col) = if lane.dense || lane.value != 0 {
            (palette.bus, palette.tile)
        } else {
            (palette.bus_zero, palette.text)
        };
        painter.rect(
            r,
            CornerRadius::same(if lane.dense { 0 } else { 5 }),
            egui_color(fill),
            stroke(1.5, ink),
            StrokeKind::Inside,
        );
        if lane.dense {
            continue;
        }
        let s = format_bus(signal.width, lane.value, decimal);
        let galley = painter.layout_no_wrap(s, FontId::monospace(12.0), egui_color(label_col));
        if galley.size().x + 8.0 <= r.width() {
            painter.galley(
                r.center() - galley.size() * 0.5,
                galley,
                egui_color(label_col),
            );
        }
    }
}

/// The bands a trace draws for its dense columns.
fn dense_gaps(t: &BitTrace) -> impl Iterator<Item = (f32, f32)> + '_ {
    t.dense.iter().copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(tick: u64, value: u64) -> Change {
        Change { tick, value }
    }

    fn view(start: f64, tpp: f64) -> TimeView {
        TimeView { start, tpp }
    }

    #[test]
    fn time_and_pixels_round_trip_and_zoom_keeps_the_anchor() {
        let mut v = view(100.0, 0.5);
        assert_eq!(v.x_of(110.0), 20.0);
        assert_eq!(v.tick_at(20.0), 110.0);
        let before = v.tick_at(80.0);
        v.zoom_at(80.0, 4.0);
        assert!((v.tick_at(80.0) - before).abs() < 1e-9);
        assert!((v.tpp - 0.125).abs() < 1e-12);
        // Limits hold.
        v.zoom_at(0.0, 1e12);
        assert_eq!(v.tpp, MIN_TICKS_PER_PIXEL);
        v.zoom_at(0.0, 1e-12);
        assert_eq!(v.tpp, MAX_TICKS_PER_PIXEL);
        // Dragging right shows earlier ticks.
        let mut v = view(100.0, 2.0);
        v.pan(10.0);
        assert_eq!(v.start, 80.0);
    }

    #[test]
    fn following_puts_the_newest_tick_at_the_right_edge() {
        let mut v = view(0.0, 1.0);
        v.follow(500, 200.0);
        let x = v.x_of(500.0);
        assert!((150.0..=200.0).contains(&x), "{x}");
        v.follow(10, 200.0);
        assert_eq!(v.start, 0.0, "never before tick 0");
        let mut f = TimeView::default();
        f.fit(100, 1100, 400.0);
        assert!(f.x_of(100.0) >= 0.0 && f.x_of(1100.0) <= 400.0);
    }

    #[test]
    fn axis_ticks_are_round_numbers_a_readable_distance_apart() {
        let ticks = axis_ticks(&view(0.0, 1.0), 400.0, 64.0);
        let nums: Vec<u64> = ticks.iter().map(|t| t.1).collect();
        assert_eq!(
            nums,
            vec![0, 100, 200, 300, 400]
                .into_iter()
                .take(nums.len())
                .collect::<Vec<_>>()
        );
        assert!(ticks.windows(2).all(|w| w[1].0 - w[0].0 >= 64.0));
        let z = axis_ticks(&view(1000.0, 0.05), 300.0, 64.0);
        assert!(z.iter().all(|(x, _)| (0.0..=300.0).contains(x)));
        assert!(z.iter().all(|(_, t)| t % 5 == 0 || t % 2 == 0));
        assert!(axis_ticks(&view(0.0, 1.0), 0.0, 64.0).len() <= 1);
    }

    #[test]
    fn a_bit_trace_has_square_edges_at_the_change_ticks() {
        let c = [ch(0, 0), ch(10, 1), ch(30, 0)];
        let t = bit_trace(&c, &view(0.0, 1.0), 100.0, 50, 4.0, 20.0);
        assert_eq!(
            t.points,
            vec![
                (0.0, 20.0),
                (10.0, 20.0),
                (10.0, 4.0),
                (30.0, 4.0),
                (30.0, 20.0),
                (50.0, 20.0)
            ]
        );
        assert!(t.dense.is_empty());
    }

    #[test]
    fn a_bit_trace_starts_at_the_value_in_force_and_stops_at_the_present() {
        let c = [ch(0, 1), ch(10, 0), ch(200, 1)];
        // Scrolled: the view starts inside the first level.
        let t = bit_trace(&c, &view(5.0, 1.0), 40.0, 25, 0.0, 10.0);
        assert_eq!(t.points.first(), Some(&(0.0, 0.0)));
        assert_eq!(t.points.last(), Some(&(20.0, 10.0)), "ends at tick 25");
        // Left of the first change nothing is known: the trace starts there.
        let c = [ch(50, 1)];
        let t = bit_trace(&c, &view(0.0, 1.0), 100.0, 80, 0.0, 10.0);
        assert_eq!(t.points, vec![(50.0, 0.0), (80.0, 0.0)]);
        // Nothing to draw before the data, or without changes.
        assert!(
            bit_trace(&c, &view(0.0, 1.0), 100.0, 40, 0.0, 10.0)
                .points
                .is_empty()
        );
        assert!(
            bit_trace(&[], &view(0.0, 1.0), 100.0, 40, 0.0, 10.0)
                .points
                .is_empty()
        );
    }

    #[test]
    fn changes_faster_than_a_pixel_become_a_band() {
        // A clock toggling every tick, 8 ticks per pixel.
        let c: Vec<Change> = (0..800).map(|t| ch(t, t % 2)).collect();
        let t = bit_trace(&c, &view(0.0, 8.0), 100.0, 800, 0.0, 10.0);
        assert_eq!(t.dense, vec![(0.0, 100.0)], "one merged band");
        assert!(
            t.points.len() <= 2 * 100 + 4,
            "bounded by the pixels: {}",
            t.points.len()
        );
    }

    #[test]
    fn bus_lanes_hold_values_between_changes_and_merge_narrow_ones() {
        let c = [ch(0, 5), ch(40, 6), ch(41, 7), ch(42, 8), ch(90, 9)];
        let lanes = bus_lanes(&c, &view(0.0, 1.0), 100.0, 100);
        assert_eq!(
            lanes,
            vec![
                Lane {
                    x0: 0.0,
                    x1: 40.0,
                    value: 5,
                    dense: false
                },
                Lane {
                    x0: 40.0,
                    x1: 42.0,
                    value: 7,
                    dense: true
                },
                Lane {
                    x0: 42.0,
                    x1: 90.0,
                    value: 8,
                    dense: false
                },
                Lane {
                    x0: 90.0,
                    x1: 100.0,
                    value: 9,
                    dense: false
                },
            ]
        );
        // Clipped to the view.
        let lanes = bus_lanes(&c, &view(45.0, 1.0), 20.0, 100);
        assert_eq!(lanes.len(), 1);
        assert_eq!((lanes[0].x0, lanes[0].x1), (0.0, 20.0));
    }

    #[test]
    fn values_format_in_hex_or_decimal() {
        assert_eq!(format_bus(8, 0x2a, false), "0x2A");
        assert_eq!(format_bus(8, 0x2a, true), "42");
        assert_eq!(format_bus(12, 0x2a, false), "0x02A");
        assert_eq!(format_bus(1, 1, false), "1");
    }

    #[test]
    fn the_card_fits_the_window_at_phone_and_desktop_sizes() {
        for (w, h) in [
            (390.0, 780.0),
            (1280.0, 720.0),
            (1920.0, 1080.0),
            (700.0, 400.0),
        ] {
            let layout = HudLayout::new(Vec2::new(w, h));
            let r = waves_rect(&layout);
            assert!(r.min.x >= 0.0 && r.max.x <= w, "{w}x{h}: {r:?}");
            assert!(r.min.y >= 0.0 && r.max.y <= h, "{w}x{h}: {r:?}");
            assert!(r.width() >= 120.0 && r.height() > 0.0, "{w}x{h}: {r:?}");
        }
        assert!(label_width(300.0) >= 72.0 && label_width(2000.0) <= 168.0);
    }
}
