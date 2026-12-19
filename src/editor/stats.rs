//! The stats panel (issue #107): facts about the open circuit, opened by
//! clicking the build status pill (top right).
//!
//! The numbers come from [`crate::sim::stats::analyze`], run on the async
//! compute pool after the circuit stops changing, never in a frame: the
//! panel keeps the last result, marks it stale while a newer one is
//! computed, and does nothing at all while it is closed. (On the web the
//! pool runs on the one thread, between frames.)
//!
//! The measured speed is read live from the transport's meter.

use std::sync::Arc;

use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};
use bevy_egui::{
    EguiContexts,
    egui::{self, Order},
};

use crate::GameState;
use crate::sim::stats::{Stats, rate_fraction};
use crate::sim::systems::format_si_hz;
use crate::sim::{
    ActiveCircuit, CircuitReader, LoadedRoot, SimBridge, SimulationConfig, TickRateMeter,
    WorkspaceRevision,
};
use crate::theme::Theme;
use crate::ui_style::{HudLayout, caption, card, chunky_button, egui_color, heavy};

/// How long the circuit must stay unchanged before the stats are
/// recomputed, seconds: dragging a part is many edits.
const SETTLE_SECS: f32 = 0.4;

/// Which circuit state a result describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatsKey {
    pub circuit: uuid::Uuid,
    pub revision: u64,
}

/// The panel's state and cache.
#[derive(Resource, Default)]
pub struct StatsPanel {
    pub open: bool,
    cache: StatsCache,
    task: Option<(StatsKey, Task<Stats>)>,
}

/// The newest result, and the state of the circuit it describes.
#[derive(Default)]
pub struct StatsCache {
    result: Option<(StatsKey, Arc<Stats>)>,
    /// The state the circuit is in now, and for how long it has been.
    seen: Option<(StatsKey, f32)>,
}

impl StatsCache {
    /// Note that the circuit is in state `key` after another `dt` seconds.
    pub fn observe(&mut self, key: StatsKey, dt: f32) {
        self.seen = match self.seen {
            Some((k, t)) if k == key => Some((k, t + dt)),
            _ => Some((key, 0.0)),
        };
    }

    /// The result describes the circuit as it is now.
    pub fn is_current(&self) -> bool {
        match (&self.result, &self.seen) {
            (Some((have, _)), Some((now, _))) => have == now,
            _ => false,
        }
    }

    /// Forget everything: another workspace was loaded, so a result and
    /// a revision number no longer mean what they did.
    pub fn reset(&mut self) {
        *self = StatsCache::default();
    }

    /// The state to compute next: the circuit has not changed for
    /// [`SETTLE_SECS`] and no result describes it.
    pub fn wanted(&self) -> Option<StatsKey> {
        let (key, quiet) = self.seen?;
        (!self.is_current() && quiet >= SETTLE_SECS).then_some(key)
    }

    pub fn store(&mut self, key: StatsKey, stats: Arc<Stats>) {
        self.result = Some((key, stats));
    }

    pub fn stats(&self) -> Option<&Arc<Stats>> {
        self.result.as_ref().map(|(_, s)| s)
    }
}

impl StatsPanel {
    pub fn toggle(&mut self) {
        self.open = !self.open;
    }
}

/// Keep the stats current while the panel is open: note the circuit's
/// state, start a computation when it has settled, collect the result.
pub fn stats_compute_system(
    mut panel: ResMut<StatsPanel>,
    active: Res<ActiveCircuit>,
    revision: Res<WorkspaceRevision>,
    loaded: Res<LoadedRoot>,
    reader: CircuitReader,
    time: Res<Time>,
) {
    // A workspace was loaded (that resets the revision counter, so the
    // same key can mean other content): drop the result and any task.
    if loaded.is_changed() || active.is_changed() {
        panel.cache.reset();
        panel.task = None;
    }
    if !panel.open {
        return;
    }
    let key = StatsKey {
        circuit: active.uuid,
        revision: revision.current,
    };
    let panel = &mut *panel;
    panel.cache.observe(key, time.delta_secs());
    if let Some((k, task)) = &mut panel.task
        && let Some(stats) = check_ready(task)
    {
        let k = *k;
        panel.cache.store(k, Arc::new(stats));
        panel.task = None;
    }
    if panel.task.is_none()
        && let Some(want) = panel.cache.wanted()
    {
        let workspace = reader.workspace();
        let task = AsyncComputeTaskPool::get_or_init(Default::default)
            .spawn(async move { crate::sim::stats::analyze(&workspace) });
        panel.task = Some((want, task));
    }
}

fn row(ui: &mut egui::Ui, label: &str, value: impl Into<String>) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(value.into()).monospace());
        });
    });
}

fn number(n: u64) -> String {
    crate::sim::systems::format_tick(n)
}

fn bits_text(bits: u64) -> String {
    if bits >= 8 * 1024 && bits.is_multiple_of(8) {
        format!("{} bits ({} KiB)", number(bits), bits / 8 / 1024)
    } else {
        format!("{} bits", number(bits))
    }
}

/// The panel's contents.
fn contents(
    ui: &mut egui::Ui,
    palette: &crate::theme::Palette,
    stats: &Stats,
    stale: bool,
    speed: &Speed,
) -> bool {
    let mut copy = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Stats").font(heavy(16.0)));
        if stale {
            ui.label(caption(palette, "updating…"));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            copy = chunky_button(ui, palette, "Copy", false)
                .on_hover_text("Copy these numbers as text")
                .clicked();
        });
    });
    egui::ScrollArea::vertical()
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            section(ui, palette, "Speed");
            row(ui, "Measured", speed.measured_text());
            if let Some(f) = speed.fraction() {
                row(ui, "Of the set rate", format!("{:.0}%", f * 100.0));
            }
            match &stats.program {
                Ok(p) => {
                    section(ui, palette, "Compiled program");
                    row(ui, "Instructions", number(p.instructions as u64));
                    row(ui, "Ranks", number(u64::from(p.ranks)));
                    row(ui, "Slots", number(u64::from(p.slots)));
                    row(ui, "State words", number(p.state_words as u64));
                    row(ui, "Memories", number(p.memories as u64));
                    row(
                        ui,
                        "Compile time",
                        format!("{:.1} ms", p.compile_us as f64 / 1e3),
                    );
                }
                Err(e) => {
                    section(ui, palette, "Compiled program");
                    ui.colored_label(egui_color(palette.fault_text), e);
                }
            }
            section(ui, palette, "Size");
            row(ui, "Parts here", number(stats.top_parts));
            row(ui, "Wires here", number(stats.top_wires));
            for (kind, n) in stats.top.iter().take(12) {
                row(ui, &format!("  {kind}"), number(*n));
            }
            row(ui, "Primitives, flattened", number(stats.flat_total));
            row(ui, "Gate equivalents", number(stats.gate_equivalents));
            if stats.flat_chips > 0 {
                row(ui, "Chips, flattened", number(stats.flat_chips));
                row(ui, "Chip nesting", stats.nesting.to_string());
            }
            for (kind, n) in stats.flat.iter().take(12) {
                row(ui, &format!("  {kind}"), number(*n));
            }
            if !stats.chips.is_empty() {
                section(ui, palette, "Chips");
                for chip in stats.chips.iter().take(12) {
                    row(
                        ui,
                        &chip.name,
                        format!(
                            "×{} · {} gates",
                            number(chip.instances),
                            number(chip.primitives)
                        ),
                    );
                }
            }
            section(ui, palette, "State");
            let s = &stats.state;
            row(ui, "Registers and latches", bits_text(s.flops));
            row(ui, "RAM", bits_text(s.ram));
            row(ui, "ROM", bits_text(s.rom));
            row(ui, "Screens", bits_text(s.screen));
            section(ui, palette, "Logic depth");
            match &stats.depth {
                Some(d) => {
                    row(ui, "Longest path", format!("{} levels", d.levels));
                    egui::CollapsingHeader::new("The path")
                        .id_salt("stats_path")
                        .show(ui, |ui| {
                            for step in &d.path {
                                row(ui, &step.text(), step.level.to_string());
                            }
                        });
                }
                None => {
                    ui.label("Unknown: the circuit does not build.");
                }
            }
        });
    copy
}

fn section(ui: &mut egui::Ui, palette: &crate::theme::Palette, title: &str) {
    ui.add_space(6.0);
    ui.label(caption(palette, title));
}

/// The measured and configured rates.
pub struct Speed {
    pub running: bool,
    pub measured: Option<f64>,
    pub configured: Option<f64>,
}

impl Speed {
    fn measured_text(&self) -> String {
        match (self.running, self.measured) {
            (true, Some(hz)) => format_si_hz(hz),
            (true, None) => "measuring…".to_string(),
            (false, _) => "paused".to_string(),
        }
    }

    fn fraction(&self) -> Option<f64> {
        if !self.running {
            return None;
        }
        rate_fraction(self.measured?, self.configured)
    }
}

/// The panel, beside the inspector column where the build error details
/// also open.
#[allow(clippy::too_many_arguments)]
pub fn stats_panel_system(
    mut contexts: EguiContexts,
    panel: Res<StatsPanel>,
    theme: Res<Theme>,
    game_state: Res<State<GameState>>,
    bridge: Res<SimBridge>,
    meter: Res<TickRateMeter>,
    config: Res<SimulationConfig>,
    diagnostics: Res<crate::sim::SimDiagnostics>,
) -> Result {
    // A build error's details take this spot.
    if game_state.get() != &GameState::Simulating
        || !panel.open
        || diagnostics.compile_error.is_some()
    {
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
    let speed = Speed {
        running: bridge.is_running(),
        measured: meter.average_hz,
        configured: (!config.unlimited_tick_rate).then_some(config.tick_rate),
    };
    let frame = card(&palette);
    let inner = egui::vec2(rect.width(), rect.height()) - frame.total_margin().sum();
    let stale = !panel.cache.is_current();
    let stats = panel.cache.stats().cloned();
    let mut copy = false;
    egui::Area::new(egui::Id::new("hud_stats"))
        .anchor(
            egui::Align2::RIGHT_TOP,
            [rect.max.x - layout.screen.x, rect.min.y],
        )
        .order(Order::Foreground)
        .show(ctx, |ui| {
            frame.show(ui, |ui| {
                ui.set_width(inner.x);
                ui.set_max_height(inner.y);
                match &stats {
                    Some(stats) => copy = contents(ui, &palette, stats, stale, &speed),
                    None => {
                        ui.label(egui::RichText::new("Stats").font(heavy(16.0)));
                        ui.label(caption(&palette, "computing…"));
                    }
                }
            });
        });
    if copy && let Some(stats) = &stats {
        ctx.copy_text(stats.to_text());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn key(revision: u64) -> StatsKey {
        StatsKey {
            circuit: Uuid::nil(),
            revision,
        }
    }

    #[test]
    fn nothing_is_computed_until_the_circuit_settles() {
        let mut cache = StatsCache::default();
        assert_eq!(cache.wanted(), None);
        cache.observe(key(1), 0.1);
        assert_eq!(cache.wanted(), None, "just changed");
        cache.observe(key(1), 0.5);
        assert_eq!(cache.wanted(), Some(key(1)));
    }

    #[test]
    fn an_edit_makes_the_result_stale_and_is_recomputed_once_settled() {
        let mut cache = StatsCache::default();
        cache.observe(key(1), 0.0);
        cache.observe(key(1), 1.0);
        cache.store(key(1), Arc::new(Stats::default()));
        assert!(cache.is_current());
        assert_eq!(cache.wanted(), None);
        // An edit: stale at once, wanted after it settles.
        cache.observe(key(2), 0.016);
        assert!(!cache.is_current());
        assert!(cache.stats().is_some(), "the old numbers stay on show");
        assert_eq!(cache.wanted(), None);
        cache.observe(key(2), 0.5);
        assert_eq!(cache.wanted(), Some(key(2)));
        cache.store(key(2), Arc::new(Stats::default()));
        assert!(cache.is_current());
        assert_eq!(cache.wanted(), None);
        // Undo back to revision 1 is a change too.
        cache.observe(key(1), 0.5);
        assert!(!cache.is_current());
    }

    #[test]
    fn a_reload_forgets_the_result_whose_key_comes_back() {
        let mut cache = StatsCache::default();
        cache.observe(key(3), 1.0);
        cache.store(key(3), Arc::new(Stats::default()));
        assert!(cache.is_current());
        // Another workspace loads and is edited up to the same revision.
        cache.reset();
        assert!(cache.stats().is_none());
        cache.observe(key(3), 0.0);
        cache.observe(key(3), 1.0);
        assert!(!cache.is_current());
        assert_eq!(cache.wanted(), Some(key(3)));
    }

    #[test]
    fn the_rate_is_a_fraction_of_the_set_rate() {
        let s = Speed {
            running: true,
            measured: Some(50.0),
            configured: Some(200.0),
        };
        assert_eq!(s.fraction(), Some(0.25));
        let max = Speed {
            configured: None,
            ..s
        };
        assert_eq!(max.fraction(), None);
        let paused = Speed {
            running: false,
            measured: Some(5.0),
            configured: Some(10.0),
        };
        assert_eq!(paused.fraction(), None);
        assert_eq!(paused.measured_text(), "paused");
    }
}
