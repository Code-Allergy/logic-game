//! The open challenge in the editor: which challenge the workspace is,
//! the challenge card (brief, parts rule, **Check** and its result) and
//! opening a challenge from the road or the Library.
//!
//! A challenge opens as an editable workspace named after it
//! ([`Challenge::workspace_name`]): the saved one if the player has saved
//! (or quit) before, else a fresh copy of the starter. The editor knows a
//! workspace is a challenge by that name, so a challenge saved and loaded
//! again from the Library is still one. **Check** runs
//! [`Challenge::check`] on the circuit as it is (a separate simulation,
//! never the running one) and a pass is recorded in
//! [`DemoProgress`].

use std::sync::Arc;

use bevy::prelude::*;
use bevy_egui::{
    EguiContexts,
    egui::{self, Color32, CornerRadius, Order, Sense, StrokeKind},
};
use uuid::Uuid;

use crate::GameState;
use crate::sim::challenges::{Challenge, CheckReport, Failure, Signal, guide, type_name};
use crate::sim::{
    ActiveCircuit, CircuitReader, GateKind, GateType, GateValues, LoadWorkspaceEvent,
    WorkspaceDocument, WorkspaceRevision, demos,
};
use crate::theme::{Palette, Theme};
use crate::ui_style::{caption, card, chunky_button, egui_color, heavy, stroke};

use super::EditorState;
use super::PartTab;
use super::demo_map::progress::{DemoProgress, LessonState};
use super::demo_map::track;
use super::files::{OpenRequest, open_now, request_open, save_then_open};
use super::hud::hud_layout;

/// The challenge the open workspace is, and its last check.
#[derive(Resource, Debug, Default)]
pub struct ActiveChallenge {
    /// The challenge's id; `None` when the workspace is not a challenge.
    pub id: Option<String>,
    /// The workspace the id belongs to (its root circuit), and the name
    /// and kind it had when the id was worked out.
    root: Option<Uuid>,
    name: String,
    read_only: bool,
    /// The last check, and the workspace revision it checked.
    pub report: Option<(CheckReport, u64)>,
    /// The card is folded to its title and the Check button.
    pub folded: bool,
    /// "Start over" was clicked once: the next click confirms.
    confirm_restart: bool,
    /// How many of the challenge's hints are shown.
    pub hints_shown: usize,
    /// "See it built" opened a demo from this challenge: while that demo
    /// (or another read-only one) is open, a card offers the way back.
    pub came_from: Option<String>,
    /// The workspace revision a guided challenge was checked at by itself
    /// once its steps were all met (so it checks once per revision).
    auto_checked: Option<u64>,
}

impl ActiveChallenge {
    /// Whether a guided challenge whose steps are `all_met` at workspace
    /// revision `revision` checks itself now: once per revision, until it
    /// passes.
    pub fn checks_by_itself(&self, all_met: bool, revision: u64) -> bool {
        let passed = self.report.as_ref().is_some_and(|(r, _)| r.passed());
        all_met && !passed && self.auto_checked != Some(revision)
    }

    /// "Start over" was confirmed. The starter keeps the root id of saved
    /// work, so the tracking system does not see another workspace:
    /// forget the check here, and the revision the guide checked itself
    /// at (the revision counter starts over too, and would reach it again).
    pub fn start_over(&mut self) {
        self.confirm_restart = false;
        self.report = None;
        self.auto_checked = None;
    }

    /// The open challenge.
    pub fn challenge(&self) -> Option<&'static Challenge> {
        let id = self.id.as_deref()?;
        demos::catalog().ok()?.challenge(id)
    }
}

/// The challenge an open workspace is: an editable workspace named after
/// one.
pub fn challenge_of(name: &str, read_only: bool) -> Option<&'static Challenge> {
    if read_only {
        return None;
    }
    demos::catalog().ok()?.challenge_for_workspace(name)
}

/// Follow the open workspace: tag it with its challenge, and forget the
/// last check when another workspace opens.
pub fn track_challenge_system(active: Res<ActiveCircuit>, mut challenge: ResMut<ActiveChallenge>) {
    // By what the workspace is, not by the resource's change flag: a Save
    // As renames the workspace and gives it a new root without setting the
    // flag, and may turn a challenge into an ordinary workspace or back.
    if challenge.root == Some(active.uuid)
        && challenge.name == active.name
        && challenge.read_only == active.read_only
    {
        return;
    }
    let id = challenge_of(&active.name, active.read_only).map(|c| c.id.clone());
    if challenge.id != id {
        challenge.hints_shown = 0;
    }
    if challenge.id != id || challenge.root != Some(active.uuid) {
        challenge.id = id;
        challenge.report = None;
        challenge.confirm_restart = false;
        challenge.auto_checked = None;
    }
    // The way back from "See it built" lasts while demos are open: a
    // challenge, or a workspace of the player's, ends it.
    if challenge.id.is_some() || !active.read_only {
        challenge.came_from = None;
    }
    challenge.root = Some(active.uuid);
    challenge.name = active.name.clone();
    challenge.read_only = active.read_only;
}

/// What opening a challenge loads: the player's saved workspace for it,
/// if there is one, else a fresh editable copy of the starter.
pub fn challenge_workspace(challenge: &Challenge, fresh: bool) -> (Arc<WorkspaceDocument>, bool) {
    let name = challenge.workspace_name();
    let store = super::workspace::WorkspaceStore::player();
    if !fresh
        && store.list().is_ok_and(|names| names.contains(&name))
        && let Ok(saved) = store.read(&name)
    {
        return (Arc::new(saved), true);
    }
    let mut starter = demos::editable_copy(&challenge.starter, &name);
    // "Start over" on a saved challenge: the starter takes the place of
    // the saved work, so it is the same workspace (the same root id).
    // With an id of its own its saves would be refused, as the name holds
    // another workspace, and the road would go on opening the old work.
    if let super::workspace::Stored::Root(saved) = store.stored(&name) {
        take_root_id(&mut starter, saved);
    }
    (Arc::new(starter), false)
}

/// Give the root of `workspace` the id `id`; its tests follow it.
fn take_root_id(workspace: &mut WorkspaceDocument, id: Uuid) {
    let old = std::mem::replace(&mut workspace.root.id, id);
    if old != id
        && let Some(tests) = workspace.tests.remove(&old)
    {
        workspace.tests.insert(id, tests);
    }
}

/// Opening `challenge` (from the road or the Library), as a request for
/// [`super::files::request_open`], which asks first when that would lose
/// unsaved changes; with `fresh`, the starter even when there is saved
/// work.
pub fn challenge_request(challenge: &Challenge, fresh: bool) -> OpenRequest {
    let name = challenge.workspace_name();
    let (workspace, resumed) = challenge_workspace(challenge, fresh);
    let status = if resumed {
        format!("Back to \"{}\": your saved work.", challenge.title)
    } else {
        format!(
            "Challenge: {}. Build it, then press Check.",
            challenge.title
        )
    };
    OpenRequest::Workspace {
        name,
        workspace,
        read_only: false,
        // A fresh starter is not saved anywhere yet, but there is nothing
        // in it to lose: it counts as unsaved only once edited.
        unsaved: false,
        status: Some(status),
    }
}

/// Open `challenge` now, without the unsaved-changes question (for "Start
/// over", which the player already confirmed by clicking twice).
pub fn open_challenge(
    challenge: &Challenge,
    fresh: bool,
    editor: Option<&mut EditorState>,
    load: &mut MessageWriter<LoadWorkspaceEvent>,
) {
    let editor = editor.map(|editor| {
        editor.library_open = false;
        editor
    });
    open_now(editor, load, challenge_request(challenge, fresh));
}

/// The challenge card (left, below the file card) while a challenge is
/// open and the Library is closed.
#[allow(clippy::too_many_arguments)]
pub fn challenge_card_system(
    mut contexts: EguiContexts,
    theme: Res<Theme>,
    game_state: Res<State<GameState>>,
    mut challenge: ResMut<ActiveChallenge>,
    mut editor: ResMut<EditorState>,
    mut progress: ResMut<DemoProgress>,
    revision: Res<WorkspaceRevision>,
    reader: CircuitReader,
    mut load: MessageWriter<LoadWorkspaceEvent>,
    mut sfx: crate::audio::Sfx,
    mut next_state: ResMut<NextState<GameState>>,
    watch: Res<LessonWatch>,
    mut save: MessageWriter<crate::sim::SaveWorkspaceEvent>,
) -> Result {
    if game_state.get() != &GameState::Simulating || editor.library_open {
        return Ok(());
    }
    let Some(current) = challenge.challenge() else {
        return Ok(());
    };
    let ctx = contexts.ctx_mut()?;
    if !crate::ui_style::workshop_fonts_ready(ctx) {
        return Ok(());
    }
    let palette = theme.palette;
    let layout = hud_layout(ctx);
    // A challenge is editable: below the Undo and Redo card when they
    // have one.
    let room = layout.left_column_rect(!layout.undo_in_file_card());
    let completed = progress.is_completed(&current.id);
    let (mut check, mut restart, mut fold) = (false, false, false);
    let (mut hint, mut see_demo) = (false, None);
    let (mut skip, mut go) = (false, None::<Onward>);
    let onward = onward(current, &progress);
    // A guided challenge: which steps are met, and once all are, a check
    // by itself (once per revision, until it passes).
    let met = if current.guide.is_empty() {
        Vec::new()
    } else {
        guide::met(&current.guide, &reader.root_document(), &watch.log)
    };
    let all_met = !met.is_empty() && met.iter().all(|&m| m);
    let check_by_itself = challenge.checks_by_itself(all_met, revision.current);
    egui::Area::new(egui::Id::new("hud_challenge"))
        .fixed_pos(egui::pos2(room.min.x, room.min.y))
        .order(Order::Middle)
        .show(ctx, |ui| {
            let frame = card(&palette);
            // The room includes the card's own margin and outline.
            let inset_y = frame.total_margin().sum().y;
            frame.show(ui, |ui| {
                let width = room.width() - 24.0;
                ui.set_width(width);
                ui.set_max_height(room.height() - inset_y);
                ui.spacing_mut().item_spacing.y = 6.0;
                let mut body = |ui: &mut egui::Ui| {
                    ui.horizontal(|ui| {
                        ui.label(caption(
                            &palette,
                            &format!("Challenge · stop {}", current.level),
                        ));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (label, tip) = if challenge.folded {
                                ("+", "Show the brief")
                            } else {
                                ("–", "Fold the card")
                            };
                            if ui.small_button(label).on_hover_text(tip).clicked() {
                                fold = true;
                            }
                            if completed {
                                done_badge(ui, &palette);
                            }
                        });
                    });
                    ui.add(
                        egui::Label::new(egui::RichText::new(&current.title).font(heavy(17.0)))
                            .wrap(),
                    );
                    if !challenge.folded {
                        ui.label(
                            egui::RichText::new(&current.brief)
                                .size(13.0)
                                .color(egui_color(palette.text_secondary)),
                        );
                        if let Some(rule) = current.parts_rule() {
                            rule_line(ui, &palette, &rule);
                        }
                        if !current.guide.is_empty() {
                            guide_steps(ui, &palette, current, &met);
                        }
                        let shown = challenge.hints_shown.min(current.hints.len());
                        for (i, text) in current.hints[..shown].iter().enumerate() {
                            hint_line(ui, &palette, i + 1, current.hints.len(), text);
                        }
                    }
                    ui.add_space(2.0);
                    // Wraps on a phone, where the buttons do not fit in a row.
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(8.0, 10.0);
                        if chunky_button(ui, &palette, "Check", true)
                            .on_hover_text("Test your circuit against the challenge")
                            .clicked()
                        {
                            check = true;
                        }
                        if !challenge.folded {
                            let label = if challenge.confirm_restart {
                                "Sure? Start over"
                            } else {
                                "Start over"
                            };
                            if chunky_button(ui, &palette, label, false)
                                .on_hover_text("Throw your circuit away and start from the ports")
                                .clicked()
                            {
                                restart = true;
                            }
                            if !completed
                                && !progress.is_skipped(&current.id)
                                && chunky_button(
                                    ui,
                                    &palette,
                                    if current.guide.is_empty() {
                                        "Skip"
                                    } else {
                                        "Skip the lesson"
                                    },
                                    false,
                                )
                                .on_hover_text(
                                    "Leave this one for later and go on to the next; \
                                     it stays open on the demo map",
                                )
                                .clicked()
                            {
                                skip = true;
                            }
                        }
                    });
                    if !challenge.folded {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if let Some(label) = hint_button_label(challenge.hints_shown, current)
                                && chunky_button(ui, &palette, label, false)
                                    .on_hover_text("Show one more hint")
                                    .clicked()
                            {
                                hint = true;
                            }
                            if let Some(demo) = current
                                .demo
                                .as_deref()
                                .and_then(|id| demos::catalog().ok()?.get(id))
                                && chunky_button(ui, &palette, "See it built", false)
                                    .on_hover_text(format!(
                                        "Open the demo \"{}\"; a button brings you \
                                     back to your circuit",
                                        demo.title
                                    ))
                                    .clicked()
                            {
                                see_demo = Some(demo);
                            }
                        });
                    }
                    if let Some((report, at)) = &challenge.report {
                        result(ui, &palette, current, report, *at != revision.current);
                        if report.passed() {
                            let (label, tip) = match onward {
                                Onward::Challenge(next) => (
                                    format!("Next: {}", next.title),
                                    format!("Stop {}: {}", next.level, next.brief),
                                ),
                                Onward::Map => (
                                    "Back to the demo map".to_string(),
                                    "Every challenge is done or skipped: the road and the \
                                 gallery have more to take apart"
                                        .to_string(),
                                ),
                            };
                            if chunky_button(ui, &palette, label, true)
                                .on_hover_text(tip)
                                .clicked()
                            {
                                go = Some(onward);
                            }
                        }
                    }
                };
                // The card never grows past its room (it would cover the zoom
                // row and the map): what does not fit scrolls inside it. A
                // plain `set_max_height` is not enough, it would stack the
                // widgets that follow on top of each other at the limit.
                egui::ScrollArea::vertical()
                    .id_salt("hud_challenge_scroll")
                    .max_height(room.height() - inset_y)
                    .show(ui, |ui| body(ui));
            });
        });

    if fold {
        challenge.folded = !challenge.folded;
    }
    if check_by_itself {
        challenge.auto_checked = Some(revision.current);
        check = true;
    }
    if skip {
        if record_skip(current, &mut progress)
            && let Err(e) = progress.save()
        {
            warn!("Cannot save the demo map progress: {e}");
        }
        go = Some(onward);
    }
    // Moving on keeps the player's circuit: it is saved first.
    match go {
        Some(Onward::Challenge(next)) => save_then_open(
            &mut editor,
            &mut load,
            &mut save,
            &reader.active,
            &revision,
            challenge_request(next, false),
        ),
        Some(Onward::Map) => next_state.set(GameState::DemoMap),
        None => {}
    }
    if hint {
        challenge.hints_shown = (challenge.hints_shown + 1).min(current.hints.len());
    }
    if let Some(demo) = see_demo {
        challenge.came_from = Some(current.id.clone());
        save_then_open(
            &mut editor,
            &mut load,
            &mut save,
            &reader.active,
            &revision,
            demo_request(demo, current),
        );
    }
    if restart {
        if challenge.confirm_restart {
            challenge.start_over();
            open_challenge(current, true, Some(&mut editor), &mut load);
        } else {
            challenge.confirm_restart = true;
        }
    } else if check {
        challenge.confirm_restart = false;
        let report = current.check(&reader.workspace());
        record_check(
            &mut challenge,
            current,
            report,
            revision.current,
            &mut progress,
            &mut sfx,
        );
    }
    Ok(())
}

/// The player pressed **Check**: keep the report for the card, record a
/// pass in the road's progress, and say how it went. The only place a
/// result sounds: a load, an undo or a tool never reaches it.
fn record_check(
    challenge: &mut ActiveChallenge,
    current: &Challenge,
    report: CheckReport,
    revision: u64,
    progress: &mut DemoProgress,
    sfx: &mut crate::audio::Sfx,
) {
    sfx.play(if report.passed() {
        crate::audio::SoundId::CheckPass
    } else {
        crate::audio::SoundId::CheckFail
    });
    if report.passed() {
        // A guided challenge is the first lesson: passing it finishes it.
        let lesson = !current.guide.is_empty() && progress.set_lesson(LessonState::Done);
        if (progress.mark_completed(&current.id) || lesson)
            && let Err(e) = progress.save()
        {
            warn!("Cannot save the demo map progress: {e}");
        }
    }
    challenge.report = Some((report, revision));
}

/// The player skipped `current`: record it (a guided one skips the
/// lesson too, unless it was done). Returns whether anything changed.
pub fn record_skip(current: &Challenge, progress: &mut DemoProgress) -> bool {
    let lesson = !current.guide.is_empty()
        && progress.lesson() != LessonState::Done
        && progress.set_lesson(LessonState::Skipped);
    progress.mark_skipped(&current.id) || lesson
}

// ─────────────────────────────────────────────────────────────────────────────
// The first lesson
// ─────────────────────────────────────────────────────────────────────────────

/// The values the Output of a guided challenge has shown since its
/// circuit was built ([`guide::watching`]), for its `seen` step.
#[derive(Resource, Debug, Default)]
pub struct LessonWatch {
    pub log: Vec<u64>,
    /// The workspace the log is for.
    root: Option<Uuid>,
}

/// What the parts bar points at for the lesson's step: the tab to open
/// and the part to place.
#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub struct PartsHint {
    pub tab: Option<PartTab>,
    /// The primitive `type` name ([`type_name`]) of the part.
    pub part: Option<String>,
}

impl PartsHint {
    /// The hint for placing a part of primitive type `part`: the tab it
    /// sits under.
    pub fn place(part: &str) -> Self {
        let tab = PartTab::ALL.into_iter().find(|&t| {
            super::parts::tab_kinds(t, 1)
                .iter()
                .any(|k| type_name(k).as_deref() == Some(part))
        });
        Self {
            tab,
            part: tab.map(|_| part.to_string()),
        }
    }

    /// Whether a parts bar slot holding `kind` is the one pointed at.
    pub fn points_at(&self, kind: &GateKind) -> bool {
        self.part.is_some() && type_name(kind) == self.part
    }
}

/// Follow the first lesson while it is open: log the Output's values
/// once the circuit is built, and point the parts bar at the part the
/// current step asks for.
pub fn lesson_system(
    challenge: Res<ActiveChallenge>,
    reader: CircuitReader,
    gates: Query<(&GateType, &GateValues)>,
    mut watch: ResMut<LessonWatch>,
    mut hint: ResMut<PartsHint>,
) {
    let Some(current) = challenge.challenge().filter(|c| !c.guide.is_empty()) else {
        if !watch.log.is_empty() || watch.root.is_some() {
            *watch = LessonWatch::default();
        }
        hint.set_if_neq(PartsHint::default());
        return;
    };
    if watch.root != Some(reader.active.uuid) {
        watch.log.clear();
        watch.root = Some(reader.active.uuid);
    }
    let root = reader.root_document();
    if guide::watching(&current.guide, &root) {
        let lit = gates
            .iter()
            .find(|(t, _)| matches!(t.kind, GateKind::Output { .. }))
            .and_then(|(_, v)| v.inputs.first().copied());
        if let Some(value) = lit {
            guide::record(&mut watch.log, value);
        }
    } else if !watch.log.is_empty() {
        watch.log.clear();
    }
    let want = guide::current(&current.guide, &root, &watch.log)
        .and_then(|i| current.guide[i].when.part_to_place(&root))
        .map(PartsHint::place)
        .unwrap_or_default();
    hint.set_if_neq(want);
}

/// The lesson's step on the card: "Step n of m", a dot per step (filled
/// once met) and what the current one says. Steps are met in any order;
/// the card shows the first one not met.
fn guide_steps(ui: &mut egui::Ui, palette: &Palette, current: &Challenge, met: &[bool]) {
    let now = met.iter().position(|m| !m);
    egui::Frame::new()
        .fill(egui_color(palette.well))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(caption(
                    palette,
                    &match now {
                        Some(i) => format!("Step {} of {}", i + 1, met.len()),
                        None => "Every step done".to_string(),
                    },
                ));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // Right to left: the last step's dot first.
                    for (i, done) in met.iter().enumerate().rev() {
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(10.0, 10.0), Sense::hover());
                        let fill = if *done {
                            palette.on
                        } else if Some(i) == now {
                            palette.tile
                        } else {
                            palette.well
                        };
                        ui.painter().circle(
                            rect.center(),
                            4.0,
                            egui_color(fill),
                            stroke(1.5, egui_color(palette.ink)),
                        );
                    }
                });
            });
            let say = match now {
                Some(i) => current.guide[i].say.as_str(),
                None => "Every step done: the check is below.",
            };
            ui.add(
                egui::Label::new(
                    egui::RichText::new(say)
                        .size(14.0)
                        .color(egui_color(palette.text)),
                )
                .wrap(),
            );
        });
}

/// Where the card leads after a pass or a skip.
#[derive(Debug, Clone, Copy)]
pub enum Onward {
    /// The next challenge on the track.
    Challenge(&'static Challenge),
    /// The track is done: back to the road.
    Map,
}

/// After `current` passes or is skipped: the next challenge on the track
/// neither done nor skipped (never `current` itself), else the map.
pub fn onward(current: &Challenge, progress: &DemoProgress) -> Onward {
    demos::catalog()
        .ok()
        .and_then(|catalog| track::next_in_after(catalog, &current.id, progress))
        .map_or(Onward::Map, Onward::Challenge)
}

/// The hint button's label: "Hint", then "Another hint"; `None` once
/// every hint is shown (or the challenge has none).
pub fn hint_button_label(shown: usize, challenge: &Challenge) -> Option<&'static str> {
    match shown {
        n if n >= challenge.hints.len() => None,
        0 => Some("Hint"),
        _ => Some("Another hint"),
    }
}

/// Opening the demo that shows `challenge` built: read-only, with a
/// status line that says how to get back.
pub fn demo_request(demo: &demos::Demo, challenge: &Challenge) -> OpenRequest {
    OpenRequest::Workspace {
        name: demo.title.clone(),
        workspace: Arc::clone(&demo.workspace),
        read_only: true,
        unsaved: false,
        status: Some(format!(
            "\"{}\", built. \"Back to {}\" brings back your circuit.",
            demo.title, challenge.title
        )),
    }
}

/// The card that leads back to the challenge "See it built" came from,
/// while a read-only demo is open.
#[allow(clippy::too_many_arguments)]
pub fn back_to_challenge_system(
    mut contexts: EguiContexts,
    theme: Res<Theme>,
    game_state: Res<State<GameState>>,
    mut challenge: ResMut<ActiveChallenge>,
    mut editor: ResMut<EditorState>,
    active: Res<ActiveCircuit>,
    revision: Res<WorkspaceRevision>,
    mut load: MessageWriter<LoadWorkspaceEvent>,
) -> Result {
    if game_state.get() != &GameState::Simulating || editor.library_open || !active.read_only {
        return Ok(());
    }
    let Some(from) = challenge
        .came_from
        .as_deref()
        .and_then(|id| demos::catalog().ok()?.challenge(id))
    else {
        return Ok(());
    };
    let ctx = contexts.ctx_mut()?;
    if !crate::ui_style::workshop_fonts_ready(ctx) {
        return Ok(());
    }
    let palette = theme.palette;
    let room = hud_layout(ctx).left_column_rect(false);
    let mut back = false;
    egui::Area::new(egui::Id::new("hud_back_to_challenge"))
        .fixed_pos(egui::pos2(room.min.x, room.min.y))
        .order(Order::Middle)
        .show(ctx, |ui| {
            card(&palette).show(ui, |ui| {
                ui.set_width(room.width() - 24.0);
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.label(caption(&palette, "Seeing it built"));
                ui.label(
                    egui::RichText::new(format!(
                        "This is the demo for \"{}\". Your circuit was \
                         saved; the button opens it again.",
                        from.title
                    ))
                    .size(13.0)
                    .color(egui_color(palette.text_secondary)),
                );
                if chunky_button(ui, &palette, format!("Back to {}", from.title), true).clicked() {
                    back = true;
                }
            });
        });
    if back {
        challenge.came_from = None;
        request_open(
            &mut editor,
            &mut load,
            &active,
            &revision,
            challenge_request(from, false),
        );
    }
    Ok(())
}

/// A hint shown on the card, numbered.
fn hint_line(ui: &mut egui::Ui, palette: &Palette, n: usize, of: usize, text: &str) {
    egui::Frame::new()
        .fill(egui_color(palette.well))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(caption(palette, &format!("Hint {n} of {of}")));
            ui.label(
                egui::RichText::new(text)
                    .size(13.0)
                    .color(egui_color(palette.text)),
            );
        });
}

/// "Done": a marigold tick chip.
fn done_badge(ui: &mut egui::Ui, palette: &Palette) {
    let text = "Done";
    let galley = ui
        .painter()
        .layout_no_wrap(text.into(), heavy(11.0), egui_color(palette.on_ink));
    let (rect, _) = ui.allocate_exact_size(galley.size() + egui::vec2(14.0, 6.0), Sense::hover());
    ui.painter().rect(
        rect,
        CornerRadius::same(7),
        egui_color(palette.on),
        stroke(2.0, egui_color(palette.ink)),
        StrokeKind::Inside,
    );
    ui.painter().galley(
        rect.center() - galley.size() * 0.5,
        galley,
        egui_color(palette.on_ink),
    );
}

/// The parts rule, in a well.
fn rule_line(ui: &mut egui::Ui, palette: &Palette, rule: &str) {
    egui::Frame::new()
        .fill(egui_color(palette.well))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new(format!("Parts: {rule}."))
                    .size(13.0)
                    .color(egui_color(palette.text)),
            );
        });
}

/// The last check: passed, or the first failure with its case laid out
/// as inputs, expected and got.
fn result(
    ui: &mut egui::Ui,
    palette: &Palette,
    challenge: &Challenge,
    report: &CheckReport,
    edited: bool,
) {
    let passed = report.passed();
    let (fill, edge) = if passed {
        (palette.on, palette.ink)
    } else {
        (palette.tile, palette.fault)
    };
    egui::Frame::new()
        .fill(egui_color(fill))
        .stroke(stroke(2.5, egui_color(edge)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            let headline_colour = if passed {
                palette.on_ink
            } else {
                palette.fault_text
            };
            let headline = match &report.failure {
                None => report.summary(),
                Some(Failure::Case(c)) => match c.tick {
                    Some(t) => format!("Step {} went wrong (tick {t})", c.case),
                    None => format!("Case {} went wrong", c.case),
                },
                Some(Failure::Part { .. }) => "A part that is not allowed".into(),
                Some(Failure::Port(_)) => "A port is missing or changed".into(),
                Some(Failure::Placed(_)) => "Some parts are missing".into(),
                Some(Failure::Build(_)) => "The circuit does not build".into(),
            };
            ui.label(
                egui::RichText::new(headline)
                    .font(heavy(14.0))
                    .color(egui_color(headline_colour)),
            );
            match &report.failure {
                None => {
                    ui.label(
                        egui::RichText::new(format!(
                            "\"{}\" is done; it is ticked on the demo map.",
                            challenge.title
                        ))
                        .size(13.0)
                        .color(egui_color(palette.on_ink)),
                    );
                }
                Some(Failure::Case(c)) => {
                    let wrong: Vec<&str> = c
                        .expected
                        .iter()
                        .zip(&c.got)
                        .filter(|(e, g)| e.value != g.value)
                        .map(|(e, _)| e.name.as_str())
                        .collect();
                    egui::Grid::new("challenge_case")
                        .num_columns(2)
                        .spacing([10.0, 3.0])
                        .show(ui, |ui| {
                            signal_row(ui, palette, "Inputs", &c.inputs, &[]);
                            signal_row(ui, palette, "Expected", &c.expected, &[]);
                            signal_row(ui, palette, "Got", &c.got, &wrong);
                        });
                }
                Some(other) => {
                    let text = other.to_string();
                    ui.label(
                        egui::RichText::new(text)
                            .size(13.0)
                            .color(egui_color(palette.text)),
                    );
                }
            }
            if edited {
                ui.label(
                    egui::RichText::new("You have changed the circuit since: check again.")
                        .size(13.0)
                        .italics()
                        .color(egui_color(if passed {
                            palette.on_ink
                        } else {
                            palette.text_secondary
                        })),
                );
            }
        });
}

/// One row of the failing case: a caption and the values, the wrong ones
/// in the fault colour.
fn signal_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    label: &str,
    signals: &[Signal],
    wrong: &[&str],
) {
    ui.label(caption(palette, label));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        for s in signals {
            let bad = wrong.contains(&s.name.as_str());
            let colour: Color32 = egui_color(if bad {
                palette.fault_text
            } else {
                palette.text
            });
            let text = egui::RichText::new(s.to_string())
                .monospace()
                .size(12.5)
                .color(colour);
            ui.label(if bad { text.strong().underline() } else { text });
        }
    });
    ui.end_row();
}

/// The Library's list of challenges, by stop. Returns the one clicked.
pub fn library_list(
    ui: &mut egui::Ui,
    palette: &Palette,
    progress: &DemoProgress,
    open: Option<&str>,
) -> Option<&'static Challenge> {
    let catalog = demos::catalog().ok()?;
    let mut picked = None;
    let mut level = None;
    for c in &catalog.challenges {
        if level != Some(c.level) {
            level = Some(c.level);
            ui.label(caption(
                palette,
                &format!("Level {}: {}", c.level, catalog.level_title(c.level)),
            ));
        }
        let done = if progress.is_completed(&c.id) {
            " (done)"
        } else {
            ""
        };
        if ui
            .selectable_label(open == Some(c.id.as_str()), format!("{}{done}", c.title))
            .on_hover_text(&c.brief)
            .clicked()
        {
            picked = Some(c);
        }
    }
    picked
}

/// Where the parts bar stands on a part while a challenge is open:
/// `None` when it is allowed, else why not.
pub fn refusal(challenge: Option<&Challenge>, allowed: bool) -> Option<String> {
    let challenge = challenge?;
    (!allowed).then(|| {
        format!(
            "Not for this challenge. {}.",
            challenge.parts_rule().unwrap_or_default()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_workspace_is_a_challenge_by_its_name_when_editable() {
        let catalog = demos::catalog().unwrap();
        let c = catalog.challenge("half_adder").unwrap();
        assert_eq!(c.workspace_name(), "Build a half adder (challenge)");
        assert_eq!(
            challenge_of(&c.workspace_name(), false).map(|c| c.id.as_str()),
            Some("half_adder")
        );
        assert!(challenge_of(&c.workspace_name(), true).is_none());
        assert!(challenge_of("Half adder", false).is_none());
    }

    /// Opening a challenge is an ordinary open request, so it goes behind
    /// the unsaved-changes question like any other.
    #[test]
    fn a_challenge_opens_as_an_editable_workspace_request() {
        let catalog = demos::catalog().unwrap();
        let c = catalog.challenge("half_adder").unwrap();
        let OpenRequest::Workspace {
            name,
            workspace,
            read_only,
            unsaved,
            status,
        } = challenge_request(c, true)
        else {
            panic!("a workspace request");
        };
        assert_eq!(name, c.workspace_name());
        assert_eq!(workspace.root.name, name);
        assert!(!read_only && !unsaved);
        assert!(status.is_some_and(|s| s.contains(&c.title)));
    }

    #[test]
    fn a_fresh_challenge_is_a_copy_of_its_starter_under_new_ids() {
        let catalog = demos::catalog().unwrap();
        let c = catalog.challenge("mux2").unwrap();
        let (ws, resumed) = challenge_workspace(c, true);
        assert!(!resumed);
        assert_ne!(ws.root.id, c.starter.root.id);
        assert_eq!(ws.root.name, c.workspace_name());
        assert_eq!(ws.root.nodes.len(), c.starter.root.nodes.len());
        assert!(!c.check(&ws).passed());
    }

    #[test]
    fn hints_come_one_at_a_time_and_the_demo_opens_read_only() {
        let catalog = demos::catalog().unwrap();
        let c = catalog.challenge("half_adder").unwrap();
        assert_eq!(c.hints.len(), 3);
        assert_eq!(hint_button_label(0, c), Some("Hint"));
        assert_eq!(hint_button_label(1, c), Some("Another hint"));
        assert_eq!(hint_button_label(2, c), Some("Another hint"));
        assert_eq!(hint_button_label(3, c), None, "all shown");

        let demo = catalog.get(c.demo.as_deref().unwrap()).unwrap();
        let OpenRequest::Workspace {
            name,
            read_only,
            unsaved,
            status,
            ..
        } = demo_request(demo, c)
        else {
            panic!("a workspace request");
        };
        assert_eq!(name, demo.title);
        assert!(read_only && !unsaved);
        let status = status.unwrap();
        assert!(status.contains(&format!("Back to {}", c.title)), "{status}");
    }

    /// The hints start over with each challenge, and the way back from
    /// "See it built" lasts while demos are open.
    #[test]
    fn tracking_resets_hints_and_keeps_the_way_back_over_demos() {
        use bevy::ecs::system::RunSystemOnce;
        let catalog = demos::catalog().unwrap();
        let c = catalog.challenge("half_adder").unwrap();
        let mut app = App::new();
        app.init_resource::<ActiveChallenge>();
        let open = |app: &mut App, name: &str, read_only: bool| {
            app.insert_resource(ActiveCircuit {
                uuid: Uuid::new_v4(),
                name: name.into(),
                read_only,
            });
            app.world_mut()
                .run_system_once(track_challenge_system)
                .unwrap();
        };
        let state = |app: &mut App| {
            let ch = app.world().resource::<ActiveChallenge>();
            (ch.id.clone(), ch.hints_shown, ch.came_from.clone())
        };
        open(&mut app, &c.workspace_name(), false);
        assert_eq!(state(&mut app), (Some(c.id.clone()), 0, None));
        {
            let mut ch = app.world_mut().resource_mut::<ActiveChallenge>();
            ch.hints_shown = 2;
            ch.came_from = Some(c.id.clone());
        }
        // "See it built": the demo is read-only; the way back stays, also
        // over another demo.
        open(&mut app, "Half adder", true);
        assert_eq!(state(&mut app), (None, 0, Some(c.id.clone())));
        open(&mut app, "Full adder", true);
        assert_eq!(state(&mut app).2, Some(c.id.clone()));
        // Back on the challenge: no way back needed, hints from the top.
        open(&mut app, &c.workspace_name(), false);
        assert_eq!(state(&mut app), (Some(c.id.clone()), 0, None));
        // A workspace of the player's ends it too.
        app.world_mut().resource_mut::<ActiveChallenge>().came_from = Some(c.id.clone());
        open(&mut app, "my circuit", false);
        assert_eq!(state(&mut app).2, None);
    }

    /// After a pass, or a skip, the card leads down the track, and to the
    /// map once it is done.
    #[test]
    fn onward_follows_the_track_then_the_map() {
        let catalog = demos::catalog().unwrap();
        let ids = track::ids(catalog);
        let first = catalog.challenge(ids[0]).unwrap();
        let second = ids[1];
        let mut progress = DemoProgress::in_memory();
        progress.mark_completed(&first.id);
        assert!(
            matches!(onward(first, &progress), Onward::Challenge(c) if c.id == second),
            "the next one down the track"
        );
        // A skipped one is passed over.
        progress.mark_skipped(second);
        assert!(matches!(onward(first, &progress), Onward::Challenge(c) if c.id == ids[2]));
        // Everything else done or skipped: back to the map.
        for id in &ids[2..] {
            progress.mark_completed(id);
        }
        assert!(matches!(onward(first, &progress), Onward::Map));
        // From the last one, with an earlier one left: back up the track.
        let last = catalog.challenge(ids[ids.len() - 1]).unwrap();
        let mut progress = DemoProgress::in_memory();
        progress.mark_completed(&last.id);
        assert!(matches!(onward(last, &progress), Onward::Challenge(c) if c.id == ids[0]));
    }

    #[test]
    fn the_parts_bar_points_at_the_tab_and_the_part() {
        let input = PartsHint::place("Input");
        assert_eq!(input.tab, Some(PartTab::InOut));
        assert!(input.points_at(&GateKind::Input { w: 1 }));
        assert!(input.points_at(&GateKind::Input { w: 8 }), "any width");
        assert!(!input.points_at(&GateKind::Output { w: 1 }));
        assert_eq!(PartsHint::place("And").tab, Some(PartTab::Logic));
        assert_eq!(PartsHint::place("Output").tab, Some(PartTab::InOut));
        // Nothing to point at: nowhere.
        let none = PartsHint::place("NoSuchPart");
        assert_eq!(none, PartsHint::default());
        assert!(!none.points_at(&GateKind::Input { w: 1 }));
    }

    /// Passing the lesson finishes it; skipping it skips it, but never
    /// takes back a finished one.
    #[test]
    fn the_lesson_is_finished_by_a_pass_and_skipped_by_skip() {
        use crate::audio::Sfx;
        use bevy::ecs::system::RunSystemOnce;
        let catalog = demos::catalog().unwrap();
        let lesson = catalog.challenge("first_light").unwrap();
        assert!(!lesson.guide.is_empty());
        let other = catalog.challenge("half_adder").unwrap();

        let mut progress = DemoProgress::in_memory();
        assert!(record_skip(lesson, &mut progress));
        assert_eq!(progress.lesson(), LessonState::Skipped);
        assert!(progress.is_skipped("first_light"));
        // Skipping another challenge leaves the lesson alone.
        let mut fresh = DemoProgress::in_memory();
        assert!(record_skip(other, &mut fresh));
        assert_eq!(fresh.lesson(), LessonState::New);

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<crate::audio::PlaySound>();
        let passed = app
            .world_mut()
            .run_system_once(move |mut sfx: Sfx| {
                let mut challenge = ActiveChallenge::default();
                let mut progress = progress.clone();
                let report = CheckReport {
                    cases: 4,
                    failure: None,
                };
                record_check(&mut challenge, lesson, report, 1, &mut progress, &mut sfx);
                progress
            })
            .unwrap();
        assert_eq!(passed.lesson(), LessonState::Done);
        assert!(passed.is_completed("first_light") && !passed.is_skipped("first_light"));
        // A finished lesson stays finished.
        let mut passed = passed;
        assert!(!record_skip(lesson, &mut passed));
        assert_eq!(passed.lesson(), LessonState::Done);
    }

    /// Codex P2 on #192: a saved lesson passes its check by itself, the
    /// player starts over (same root id, so tracking keeps the state) and
    /// rebuilds it the same way, reaching the same revision number: it
    /// must check itself again.
    #[test]
    fn starting_over_lets_the_lesson_check_itself_again() {
        let mut challenge = ActiveChallenge {
            id: Some("first_light".into()),
            ..Default::default()
        };
        // Built at revision 7: every step met, it checks itself once.
        assert!(challenge.checks_by_itself(true, 7));
        challenge.auto_checked = Some(7);
        challenge.report = Some((
            CheckReport {
                cases: 4,
                failure: None,
            },
            7,
        ));
        assert!(!challenge.checks_by_itself(true, 7), "once per revision");
        assert!(!challenge.checks_by_itself(true, 8), "not after a pass");
        // Start over, then the same build reaches revision 7 again.
        challenge.confirm_restart = true;
        challenge.start_over();
        assert!(challenge.report.is_none() && !challenge.confirm_restart);
        assert!(!challenge.checks_by_itself(false, 3), "not while building");
        assert!(challenge.checks_by_itself(true, 7), "checks itself again");
    }

    /// A check says how it went, and only the player's check does: the
    /// recording of the result is the one place that asks for the sound.
    #[test]
    fn a_check_sounds_its_result_and_nothing_else_does() {
        use crate::audio::{PlaySound, Sfx, SoundId};
        use bevy::ecs::system::RunSystemOnce;

        #[derive(Resource, Default)]
        struct Heard(Vec<SoundId>);
        fn listen(mut requests: MessageReader<PlaySound>, mut heard: ResMut<Heard>) {
            heard.0.extend(requests.read().map(|r| r.id));
        }
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<PlaySound>()
            .init_resource::<Heard>()
            .add_systems(Update, listen);
        let catalog = demos::catalog().unwrap();
        let c = catalog.challenge("half_adder").unwrap();
        let heard = |app: &mut App| std::mem::take(&mut app.world_mut().resource_mut::<Heard>().0);

        // Opening the challenge and tracking the workspace: no sound.
        app.update();
        assert!(heard(&mut app).is_empty());

        let pass = CheckReport {
            cases: 4,
            failure: None,
        };
        let fail = CheckReport {
            cases: 1,
            failure: Some(Failure::Build("a loop".into())),
        };
        let check = |app: &mut App, report: CheckReport| {
            app.world_mut()
                .run_system_once(move |mut sfx: Sfx| {
                    let mut challenge = ActiveChallenge::default();
                    let mut progress = DemoProgress::in_memory();
                    record_check(
                        &mut challenge,
                        c,
                        report.clone(),
                        7,
                        &mut progress,
                        &mut sfx,
                    );
                    (challenge.report.is_some(), progress.is_completed(&c.id))
                })
                .unwrap()
        };
        // A pass: the reward, and the road remembers.
        assert_eq!(check(&mut app, pass.clone()), (true, true));
        app.update();
        assert_eq!(heard(&mut app), vec![SoundId::CheckPass]);
        // A failed check: the gentle one, and nothing is recorded.
        assert_eq!(check(&mut app, fail), (true, false));
        app.update();
        assert_eq!(heard(&mut app), vec![SoundId::CheckFail]);
        // Not touching the button asks for nothing, frame after frame.
        for _ in 0..5 {
            app.update();
        }
        assert!(heard(&mut app).is_empty());
        // Both are of the reward class and on the interface bus.
        for id in [SoundId::CheckPass, SoundId::CheckFail] {
            assert_eq!(id.def().class, crate::audio::SoundClass::Reward);
            assert_eq!(id.def().bus, crate::audio::Bus::Interface);
        }
    }
}
