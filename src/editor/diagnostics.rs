//! The diagnostics panel (issue #73): the errors and warnings of the
//! workspace, grouped and counted, each one a click away from the part it
//! is about.
//!
//! The list comes from [`crate::sim::diagnostics::analyze`], run on the
//! async compute pool once the circuit has stayed unchanged for
//! [`SETTLE_SECS`] and never in a frame: dragging a part is many edits,
//! and the NES console is a big circuit. The panel keeps the last result
//! while a newer one is computed, and a state that was already analysed
//! (the same circuit, revision and build error) is never analysed again.
//! The build errors are the engine's own, from its last failed build
//! ([`crate::sim::CompileFailure::issues`]): the compiler does not run a
//! second time.
//!
//! A click, or `F8` (next) and `Shift+F8` (previous), jumps to an entry:
//! the circuit it is in is opened (the root, or the definition, the first
//! instance of it when something instances it), the part is selected and
//! the camera is brought to it. The open view takes a frame or two to be
//! built, so the jump waits for the part to exist.

use std::sync::Arc;

use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};
use bevy::window::PrimaryWindow;
use bevy_egui::{
    EguiContexts,
    egui::{self, Order},
};
use uuid::Uuid;

use crate::camera::{FIT_PADDING, fit_view, scale_for_wpp};
use crate::sim::diagnostics::{self, Diagnostic, Kind, Report, Severity, Target};
use crate::sim::{
    ActiveCircuit, CircuitReader, CircuitView, CloseView, GateIdentity, GateType, LoadedRoot,
    MultiSelection, OpenDefinitionView, SelectedGate, SimDiagnostics, WorkspaceRevision,
};
use crate::theme::{Palette, Theme};
use crate::ui_style::{HudLayout, caption, card, chunky_button, egui_color, heavy};
use crate::{GameState, MainCamera};

/// How long the circuit must stay unchanged before it is analysed again,
/// seconds.
pub const SETTLE_SECS: f32 = 0.4;

/// Frames a jump waits for the circuit to open and the part to appear
/// before it gives up (the part was deleted, or the view never came).
const JUMP_FRAMES: u32 = 180;

/// World units around a part the camera shows when it jumps to it.
const FOCUS_MARGIN: f32 = 170.0;

/// Which state of the workspace a result describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub circuit: Uuid,
    pub revision: u64,
    /// The revision of the failed build whose errors are in it.
    pub build: Option<u64>,
}

/// The last result and the state of the circuit now.
#[derive(Default)]
pub struct Cache {
    result: Option<(Key, Arc<Report>)>,
    /// The state the circuit is in now, and for how long it has been.
    seen: Option<(Key, f32)>,
}

impl Cache {
    /// Note that the circuit is in state `key` after another `dt` seconds.
    pub fn observe(&mut self, key: Key, dt: f32) {
        self.seen = match self.seen {
            Some((k, t)) if k == key => Some((k, t + dt)),
            _ => Some((key, 0.0)),
        };
    }

    /// The result describes the circuit as it is now.
    pub fn is_current(&self) -> bool {
        matches!((&self.result, &self.seen), (Some((have, _)), Some((now, _))) if have == now)
    }

    /// The state to analyse next: unchanged for [`SETTLE_SECS`] and not
    /// described by the result.
    pub fn wanted(&self) -> Option<Key> {
        let (key, quiet) = self.seen?;
        (!self.is_current() && quiet >= SETTLE_SECS).then_some(key)
    }

    pub fn store(&mut self, key: Key, report: Arc<Report>) {
        self.result = Some((key, report));
    }

    pub fn report(&self) -> Option<&Arc<Report>> {
        self.result.as_ref().map(|(_, r)| r)
    }

    /// Forget everything: another workspace was loaded, so a revision
    /// number no longer means what it did.
    pub fn reset(&mut self) {
        *self = Cache::default();
    }
}

/// A jump under way: the circuit to open, then the part to find.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pending {
    target: Target,
    asked: bool,
    frames: u32,
}

/// The panel's state.
#[derive(Resource, Default)]
pub struct DiagnosticsPanel {
    pub open: bool,
    cache: Cache,
    task: Option<(Key, Task<Report>)>,
    /// The entry the last jump went to.
    pub current: Option<usize>,
    pending: Option<Pending>,
    /// Analyses started since the workspace was loaded.
    pub runs: u64,
}

impl DiagnosticsPanel {
    pub fn toggle(&mut self) {
        self.open = !self.open;
    }

    /// The newest report.
    pub fn report(&self) -> Option<&Arc<Report>> {
        self.cache.report()
    }

    /// `(errors, warnings)` of the newest report, `None` before there is
    /// one.
    pub fn counts(&self) -> Option<(usize, usize)> {
        self.report().map(|r| (r.errors(), r.warnings()))
    }

    /// The newest report describes the circuit as it is now.
    pub fn is_current(&self) -> bool {
        self.cache.is_current()
    }

    /// Go to entry `index` of the report: the circuit is opened and the
    /// part selected as the frames pass.
    pub fn jump_to(&mut self, index: usize) {
        let Some(target) = self
            .report()
            .and_then(|r| r.items.get(index))
            .and_then(|d| d.target)
        else {
            return;
        };
        self.current = Some(index);
        self.pending = Some(Pending {
            target,
            asked: false,
            frames: 0,
        });
    }

    /// The entry after (or, `back`, before) the last one jumped to that
    /// has a place to go to, wrapping round; `None` when no entry has.
    pub fn next_index(&self, back: bool) -> Option<usize> {
        let items = &self.report()?.items;
        let n = items.len();
        if n == 0 {
            return None;
        }
        let start = match (self.current, back) {
            (Some(i), false) => i + 1,
            (Some(i), true) => i + n - 1,
            (None, false) => 0,
            (None, true) => n - 1,
        };
        (0..n)
            .map(|k| {
                if back {
                    (start + n - k) % n
                } else {
                    (start + k) % n
                }
            })
            .find(|&i| items[i].target.is_some())
    }

    /// Whether a jump is under way.
    pub fn jumping(&self) -> bool {
        self.pending.is_some()
    }
}

/// The circuit shown on the canvas: the root, or the definition of the
/// open view.
fn open_circuit(view: &CircuitView, root: Uuid) -> Uuid {
    view.frames().last().map_or(root, |f| f.definition)
}

/// Keep the report current: note the circuit's state, start an analysis
/// when it has settled, collect the result.
#[allow(clippy::too_many_arguments)]
pub fn diagnostics_compute_system(
    mut panel: ResMut<DiagnosticsPanel>,
    active: Res<ActiveCircuit>,
    revision: Res<WorkspaceRevision>,
    loaded: Res<LoadedRoot>,
    sim: Res<SimDiagnostics>,
    reader: CircuitReader,
    time: Res<Time>,
) {
    // A workspace was loaded (that resets the revision counter, so the
    // same key can mean other content): drop the result and any task.
    if loaded.is_changed() || active.is_changed() {
        panel.cache.reset();
        panel.task = None;
        panel.current = None;
        panel.pending = None;
        panel.runs = 0;
    }
    let key = Key {
        circuit: active.uuid,
        revision: revision.current,
        build: sim.compile_error.as_ref().map(|e| e.revision),
    };
    let panel = &mut *panel;
    panel.cache.observe(key, time.delta_secs());
    if let Some((k, task)) = &mut panel.task
        && let Some(report) = check_ready(task)
    {
        let k = *k;
        panel.cache.store(k, Arc::new(report));
        panel.task = None;
    }
    if panel.task.is_none()
        && let Some(want) = panel.cache.wanted()
    {
        let workspace = reader.workspace();
        let issues = sim
            .compile_error
            .as_ref()
            .map(|e| e.issues.clone())
            .unwrap_or_default();
        let read_only = active.read_only;
        let task = AsyncComputeTaskPool::get_or_init(Default::default)
            .spawn(async move { diagnostics::analyze_for(&workspace, &issues, read_only) });
        panel.task = Some((want, task));
        panel.runs += 1;
    }
}

/// The canvas camera, apart from the parts the jump looks for.
type FocusCamera = (With<MainCamera>, Without<GateType>);

/// Carry out a jump: open the circuit, wait for the part, select it and
/// bring the camera to it.
#[allow(clippy::too_many_arguments)]
pub fn diagnostics_jump_system(
    mut panel: ResMut<DiagnosticsPanel>,
    active: Res<ActiveCircuit>,
    view: Res<CircuitView>,
    mut open: MessageWriter<OpenDefinitionView>,
    mut close: MessageWriter<CloseView>,
    gates: Query<(Entity, &GateIdentity, &Transform, &GateType)>,
    mut selected: ResMut<SelectedGate>,
    mut multi: ResMut<MultiSelection>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut cameras: Query<(&mut Projection, &mut Transform), FocusCamera>,
    settings: Option<Res<crate::settings::Settings>>,
) {
    let Some(mut pending) = panel.pending else {
        return;
    };
    pending.frames += 1;
    if pending.frames > JUMP_FRAMES {
        panel.pending = None;
        return;
    }
    let shown = open_circuit(&view, active.uuid);
    if shown != pending.target.circuit {
        if !pending.asked {
            if pending.target.circuit == active.uuid {
                close.write(CloseView { to_root: true });
            } else {
                open.write(OpenDefinitionView {
                    definition: pending.target.circuit,
                });
            }
            pending.asked = true;
        }
        panel.pending = Some(pending);
        return;
    }
    let Some(gate) = pending.target.gate else {
        panel.pending = None;
        return;
    };
    let Some((entity, _, transform, ty)) = gates.iter().find(|(_, id, ..)| id.uuid == gate) else {
        // The view is still being built (or the part is gone).
        panel.pending = Some(pending);
        return;
    };
    // The part alone: a group it was in would stay selected (and a Delete
    // would take it all).
    multi.clear();
    selected.set_if_neq(SelectedGate(Some(entity)));
    let (Ok((mut projection, mut camera)), Ok(window)) = (cameras.single_mut(), windows.single())
    else {
        panel.pending = None;
        return;
    };
    let size = ty.size();
    let centre = transform.translation.truncate();
    let content = Rect::from_center_size(centre, size + Vec2::splat(2.0 * FOCUS_MARGIN));
    let screen = window.size();
    let scale = crate::ui_style::ui_scale_for(settings.as_deref(), screen);
    let free = HudLayout::scaled(screen, scale).free_area_in_window(scale);
    let (target, wpp) = fit_view(content, screen, free, FIT_PADDING);
    if let Projection::Orthographic(ortho) = projection.as_mut() {
        ortho.scale = scale_for_wpp(ortho, screen.y, wpp);
    }
    camera.translation = Vec3::new(target.x, target.y, camera.translation.z);
    panel.pending = None;
}

/// `F8` jumps to the next diagnostic, `Shift+F8` to the previous one (the
/// shortcuts table, [`super::shortcuts`]). Ignored while a text field or a
/// terminal has the keyboard, while a pointer gesture is in progress and
/// while the cheat sheet is open.
#[allow(clippy::too_many_arguments)]
pub fn diagnostics_keys_system(
    mut contexts: EguiContexts,
    keys: Res<ButtonInput<KeyCode>>,
    mut panel: ResMut<DiagnosticsPanel>,
    game_state: Res<State<GameState>>,
    capture: Option<Res<crate::sim::terminal_input::KeyboardCapture>>,
    pointer: super::shortcuts::PointerGesture,
    editor: Option<Res<super::EditorState>>,
) -> Result {
    use super::shortcuts::{Action, fired};
    if game_state.get() != &GameState::Simulating
        || capture.is_some_and(|c| c.active())
        || pointer.busy()
        || editor.is_some_and(|e| e.shortcuts_open)
    {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?;
    if ctx.egui_wants_keyboard_input() {
        return Ok(());
    }
    let back = fired(&keys, Action::PrevDiagnostic);
    if !back && !fired(&keys, Action::NextDiagnostic) {
        return Ok(());
    }
    if let Some(i) = panel.next_index(back) {
        panel.jump_to(i);
    }
    Ok(())
}

/// What a click in the panel asks for.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Action {
    pub jump: Option<usize>,
    pub stats: bool,
    pub close: bool,
}

/// The colour of a diagnostic's dot.
fn dot_color(palette: &Palette, severity: Severity) -> egui::Color32 {
    match severity {
        Severity::Error => egui_color(palette.fault),
        Severity::Warning => egui_color(palette.on),
    }
}

/// The counts the build pill shows. While a guided lesson has not been
/// checked yet its warnings wait: a part the step just asked for (a lone
/// Input drives nothing) is not a mistake. Errors always show.
pub fn counts_shown(
    counts: Option<(usize, usize)>,
    guided_unchecked: bool,
) -> Option<(usize, usize)> {
    counts.map(|(e, w)| (e, if guided_unchecked { 0 } else { w }))
}

/// `"2 errors"`, `"1 warning"`, or both.
pub fn counts_text(errors: usize, warnings: usize) -> String {
    let part = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    match (errors, warnings) {
        (0, 0) => "No problems".to_string(),
        (e, 0) => part(e, "error", "errors"),
        (0, w) => part(w, "warning", "warnings"),
        (e, w) => format!(
            "{} · {}",
            part(e, "error", "errors"),
            part(w, "warning", "warnings")
        ),
    }
}

/// The panel's contents.
pub fn contents(
    ui: &mut egui::Ui,
    palette: &Palette,
    report: &Report,
    current: Option<usize>,
    stale: bool,
    build_note: Option<&str>,
) -> Action {
    let mut action = Action::default();
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Diagnostics").font(heavy(16.0)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if chunky_button(ui, palette, "Close", false)
                .on_hover_text("Hide the list (F8 still jumps to the next problem)")
                .clicked()
            {
                action.close = true;
            }
            if chunky_button(ui, palette, "Stats", false)
                .on_hover_text("The size, state and speed of the circuit")
                .clicked()
            {
                action.stats = true;
            }
        });
    });
    let mut counts = counts_text(report.errors(), report.warnings());
    if stale {
        counts.push_str(" · updating…");
    }
    ui.label(caption(palette, &counts));
    if let Some(note) = build_note {
        ui.label(egui::RichText::new(note).color(egui_color(palette.fault_text)));
    }
    egui::ScrollArea::vertical()
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if report.is_empty() {
                ui.add_space(6.0);
                ui.label("Nothing to report.");
            }
            for kind in Kind::ALL {
                let items: Vec<(usize, &Diagnostic)> = report
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, d)| d.kind == kind)
                    .collect();
                if items.is_empty() {
                    continue;
                }
                let color = match kind.severity() {
                    Severity::Error => egui_color(palette.fault_text),
                    Severity::Warning => egui_color(palette.on_text),
                };
                let title = egui::RichText::new(format!("{} ({})", kind.title(), items.len()))
                    .font(heavy(13.0))
                    .color(color);
                egui::CollapsingHeader::new(title)
                    .id_salt(("diagnostics", kind as u8))
                    .default_open(true)
                    .show(ui, |ui| {
                        for (index, d) in items {
                            ui.horizontal_top(|ui| {
                                // A long message wraps in the room that is left.
                                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                                let (r, _) = ui.allocate_exact_size(
                                    egui::vec2(10.0, 16.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().circle_filled(
                                    r.center(),
                                    4.0,
                                    dot_color(palette, d.severity()),
                                );
                                let response = ui.selectable_label(
                                    current == Some(index),
                                    egui::RichText::new(&d.message),
                                );
                                if response.clicked() {
                                    action.jump = Some(index);
                                }
                                if d.target.is_some() {
                                    response.on_hover_text("Go to the part");
                                }
                            });
                        }
                    });
            }
        });
    action
}

/// The panel, beside the inspector column, where the stats open too.
#[allow(clippy::too_many_arguments)]
pub fn diagnostics_panel_system(
    mut contexts: EguiContexts,
    mut panel: ResMut<DiagnosticsPanel>,
    theme: Res<Theme>,
    game_state: Res<State<GameState>>,
    sim: Res<SimDiagnostics>,
    mut stats: ResMut<super::stats::StatsPanel>,
) -> Result {
    if game_state.get() != &GameState::Simulating || !panel.open {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?;
    if !crate::ui_style::workshop_fonts_ready(ctx) {
        return Ok(());
    }
    let palette = theme.palette;
    let size = ctx.content_rect().size();
    let layout = HudLayout::new(Vec2::new(size.x, size.y));
    let rect = layout.build_details_rect();
    let frame = card(&palette);
    let inner = egui::vec2(rect.width(), rect.height()) - frame.total_margin().sum();
    let stale = !panel.is_current();
    let report = panel.report().cloned();
    let note = sim.compile_error.as_ref().map(|e| {
        format!(
            "Edit {} not applied; the previous circuit keeps running.",
            e.revision
        )
    });
    let mut action = Action::default();
    egui::Area::new(egui::Id::new("hud_diagnostics"))
        .anchor(
            egui::Align2::RIGHT_TOP,
            [rect.max.x - layout.screen.x, rect.min.y],
        )
        .order(Order::Foreground)
        .show(ctx, |ui| {
            frame.show(ui, |ui| {
                ui.set_width(inner.x);
                ui.set_max_height(inner.y);
                match &report {
                    Some(report) => {
                        action =
                            contents(ui, &palette, report, panel.current, stale, note.as_deref());
                    }
                    None => {
                        ui.label(egui::RichText::new("Diagnostics").font(heavy(16.0)));
                        ui.label(caption(&palette, "computing…"));
                    }
                }
            });
        });
    if let Some(i) = action.jump {
        panel.jump_to(i);
    }
    if action.stats {
        panel.open = false;
        stats.open = true;
    }
    if action.close {
        panel.open = false;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
