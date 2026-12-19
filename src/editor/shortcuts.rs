//! The editor's keyboard and mouse shortcuts, in one table
//! ([`SHORTCUTS`]), and the cheat sheet that lists them (`?` or `F1`).
//!
//! The table is what the keys do: the editor's key systems ask it
//! ([`fired`]) rather than naming keys themselves, so the cheat sheet and
//! the settings' "Keys and mouse" list, both drawn from it, cannot drift
//! from the bindings. A few shortcuts keep a detector of their own (save
//! and open, whose modifier depends on the platform; the parts bar's
//! digits; fullscreen); the tests check that each of them answers the
//! chords the table lists for it (and, but for fullscreen, only those).
//!
//! A chord matches when its key is pressed this frame and the modifiers
//! held are exactly its own: `Ctrl` (or `Cmd`, either on any platform),
//! `Shift` and `Alt`. So `Shift+arrow` is the far nudge and not also the
//! near one, and `Ctrl+V` pastes without flipping.
//!
//! No shortcut fires while a text field has the keyboard (the key systems
//! check) or while a terminal has it (it takes its keys out of
//! `ButtonInput` before the editor reads them,
//! `crate::sim::terminal_input`).

use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};

use super::EditorState;
use crate::GameState;
use crate::sim::arrange::{NUDGE_FAR, NUDGE_STEP};
use crate::sim::{ActiveCircuit, Arrange, ArrangeCommand, MultiSelection, SelectedGate};

/// The modifier of the shortcuts, as the cheat sheet names it.
pub const MODIFIER: &str = if cfg!(target_os = "macos") {
    "Cmd"
} else {
    "Ctrl"
};

/// A key and the modifiers held with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chord {
    pub key: KeyCode,
    /// `Ctrl` or `Cmd`.
    pub cmd: bool,
    pub shift: bool,
    pub alt: bool,
}

const fn bare(key: KeyCode) -> Chord {
    Chord {
        key,
        cmd: false,
        shift: false,
        alt: false,
    }
}

const fn cmd(key: KeyCode) -> Chord {
    Chord {
        cmd: true,
        ..bare(key)
    }
}

const fn shift(key: KeyCode) -> Chord {
    Chord {
        shift: true,
        ..bare(key)
    }
}

const fn cmd_shift(key: KeyCode) -> Chord {
    Chord {
        cmd: true,
        shift: true,
        ..bare(key)
    }
}

const fn alt(key: KeyCode) -> Chord {
    Chord {
        alt: true,
        ..bare(key)
    }
}

impl Chord {
    /// Whether the chord was pressed this frame (see the module docs).
    pub fn fired(&self, keys: &ButtonInput<KeyCode>) -> bool {
        let cmd = keys.any_pressed([
            KeyCode::ControlLeft,
            KeyCode::ControlRight,
            KeyCode::SuperLeft,
            KeyCode::SuperRight,
        ]);
        let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
        let alt = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
        keys.just_pressed(self.key) && cmd == self.cmd && shift == self.shift && alt == self.alt
    }

    /// The chord as the cheat sheet writes it (`Ctrl+Shift+Z`, `?`).
    pub fn label(&self) -> String {
        if self.key == KeyCode::Slash && self.shift && !self.cmd && !self.alt {
            return "?".into();
        }
        let mut parts: Vec<&str> = Vec::new();
        if self.cmd {
            parts.push(MODIFIER);
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.alt {
            parts.push(if cfg!(target_os = "macos") {
                "Option"
            } else {
                "Alt"
            });
        }
        let key = key_name(self.key);
        parts.push(&key);
        parts.join("+")
    }
}

/// A key's name on the cheat sheet.
fn key_name(key: KeyCode) -> String {
    use KeyCode as K;
    let name = match key {
        K::Space => "Space",
        K::Escape => "Esc",
        K::Delete => "Delete",
        K::Backspace => "Backspace",
        K::Enter => "Enter",
        K::Slash => "/",
        K::ArrowLeft => "Left",
        K::ArrowRight => "Right",
        K::ArrowUp => "Up",
        K::ArrowDown => "Down",
        K::F1 => "F1",
        K::F8 => "F8",
        K::F11 => "F11",
        other => {
            let debug = format!("{other:?}");
            return debug
                .strip_prefix("Key")
                .or_else(|| debug.strip_prefix("Digit"))
                .unwrap_or(&debug)
                .to_owned();
        }
    };
    name.into()
}

/// What a shortcut does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    // Mouse.
    Select,
    AddToSelection,
    BoxSelect,
    MovePart,
    MoveGroup,
    PanDrag,
    Zoom,
    // Keys.
    PickPart,
    FindPart,
    WireTool,
    Escape,
    Delete,
    Nudge,
    NudgeFar,
    RotateCw,
    RotateCcw,
    FlipHorizontal,
    FlipVertical,
    Copy,
    Cut,
    Paste,
    Duplicate,
    Undo,
    Redo,
    MakeChip,
    Save,
    Browse,
    RunPause,
    Reset,
    Fit,
    Pan,
    Theme,
    NextDiagnostic,
    PrevDiagnostic,
    Fullscreen,
    Shortcuts,
}

/// A section of the cheat sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Mouse,
    Parts,
    Selection,
    Edit,
    Run,
    View,
}

impl Group {
    pub const ALL: [Group; 6] = [
        Group::Parts,
        Group::Selection,
        Group::Edit,
        Group::Run,
        Group::View,
        Group::Mouse,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Group::Mouse => "Mouse",
            Group::Parts => "Parts and wires",
            Group::Selection => "Selection",
            Group::Edit => "Edit",
            Group::Run => "Run",
            Group::View => "View",
        }
    }
}

/// How a shortcut is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// Any of these chords.
    Keys(&'static [Chord]),
    /// A mouse gesture, as the cheat sheet writes it.
    Mouse(&'static str),
}

/// One row of the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut {
    pub action: Action,
    pub group: Group,
    pub input: Input,
    /// What it does, for the cheat sheet.
    pub what: &'static str,
    /// Only where it works (fullscreen: not on the web).
    pub available: bool,
}

const fn keys(
    action: Action,
    group: Group,
    chords: &'static [Chord],
    what: &'static str,
) -> Shortcut {
    Shortcut {
        action,
        group,
        input: Input::Keys(chords),
        what,
        available: true,
    }
}

const fn mouse(action: Action, gesture: &'static str, what: &'static str) -> Shortcut {
    Shortcut {
        action,
        group: Group::Mouse,
        input: Input::Mouse(gesture),
        what,
        available: true,
    }
}

use KeyCode as K;

const ARROWS: [Chord; 4] = [
    bare(K::ArrowLeft),
    bare(K::ArrowRight),
    bare(K::ArrowUp),
    bare(K::ArrowDown),
];
const SHIFT_ARROWS: [Chord; 4] = [
    shift(K::ArrowLeft),
    shift(K::ArrowRight),
    shift(K::ArrowUp),
    shift(K::ArrowDown),
];

/// Every editor shortcut (see the module docs).
pub const SHORTCUTS: &[Shortcut] = &[
    keys(
        Action::PickPart,
        Group::Parts,
        &[
            bare(K::Digit1),
            bare(K::Digit2),
            bare(K::Digit3),
            bare(K::Digit4),
            bare(K::Digit5),
            bare(K::Digit6),
            bare(K::Digit7),
            bare(K::Digit8),
            bare(K::Digit9),
        ],
        "Pick a part from the open tab",
    ),
    keys(
        Action::FindPart,
        Group::Parts,
        &[bare(K::Slash)],
        "Find a part by name; pinned and recent parts",
    ),
    keys(
        Action::WireTool,
        Group::Parts,
        &[bare(K::KeyW)],
        "Wire tool (click a source, then a sink)",
    ),
    keys(
        Action::Escape,
        Group::Parts,
        &[bare(K::Escape)],
        "Drop the armed part or tool, else deselect",
    ),
    keys(
        Action::Delete,
        Group::Selection,
        &[bare(K::Delete), bare(K::Backspace)],
        "Delete the selected parts",
    ),
    keys(
        Action::Nudge,
        Group::Selection,
        &ARROWS,
        "Nudge one grid step, held: again (else pan)",
    ),
    keys(
        Action::NudgeFar,
        Group::Selection,
        &SHIFT_ARROWS,
        "Nudge five grid steps",
    ),
    keys(
        Action::RotateCw,
        Group::Selection,
        &[bare(K::KeyE)],
        "Turn the selected parts clockwise",
    ),
    keys(
        Action::RotateCcw,
        Group::Selection,
        &[shift(K::KeyE)],
        "Turn them counter-clockwise",
    ),
    keys(
        Action::FlipHorizontal,
        Group::Selection,
        &[bare(K::KeyH)],
        "Flip them left to right",
    ),
    keys(
        Action::FlipVertical,
        Group::Selection,
        &[bare(K::KeyV)],
        "Flip them top to bottom",
    ),
    keys(
        Action::MakeChip,
        Group::Selection,
        &[cmd(K::KeyG)],
        "Make a chip of the selected parts",
    ),
    keys(
        Action::Copy,
        Group::Edit,
        &[cmd(K::KeyC)],
        "Copy the selected parts",
    ),
    keys(
        Action::Cut,
        Group::Edit,
        &[cmd(K::KeyX)],
        "Cut the selected parts",
    ),
    keys(
        Action::Paste,
        Group::Edit,
        &[cmd(K::KeyV)],
        "Paste at the pointer",
    ),
    keys(
        Action::Duplicate,
        Group::Edit,
        &[cmd(K::KeyD)],
        "Duplicate the selected parts",
    ),
    keys(Action::Undo, Group::Edit, &[cmd(K::KeyZ)], "Undo"),
    keys(
        Action::Redo,
        Group::Edit,
        &[cmd_shift(K::KeyZ), cmd(K::KeyY)],
        "Redo",
    ),
    keys(Action::Save, Group::Edit, &[cmd(K::KeyS)], "Save"),
    keys(
        Action::Browse,
        Group::Edit,
        &[cmd(K::KeyO)],
        "Browse workspaces",
    ),
    keys(
        Action::RunPause,
        Group::Run,
        &[bare(K::Space)],
        "Run or pause",
    ),
    keys(
        Action::Reset,
        Group::Run,
        &[bare(K::KeyR)],
        "Reset to tick 0",
    ),
    keys(
        Action::Pan,
        Group::View,
        &ARROWS,
        "Pan (parts selected: nudge)",
    ),
    keys(
        Action::Fit,
        Group::View,
        &[bare(K::KeyF)],
        "Fit the circuit",
    ),
    keys(
        Action::Theme,
        Group::View,
        &[bare(K::KeyT)],
        "The next theme (Display: pick one)",
    ),
    keys(
        Action::NextDiagnostic,
        Group::View,
        &[bare(K::F8)],
        "Jump to the next error or warning",
    ),
    keys(
        Action::PrevDiagnostic,
        Group::View,
        &[shift(K::F8)],
        "Jump to the previous one",
    ),
    Shortcut {
        available: !cfg!(target_arch = "wasm32"),
        ..keys(
            Action::Fullscreen,
            Group::View,
            &[bare(K::F11), alt(K::Enter)],
            "Fullscreen",
        )
    },
    keys(
        Action::Shortcuts,
        Group::View,
        &[shift(K::Slash), bare(K::F1)],
        "This list of shortcuts",
    ),
    mouse(
        Action::Select,
        "Left-click",
        "Select a part, flip a 1-bit input",
    ),
    mouse(
        Action::AddToSelection,
        "Shift+click",
        "Add to the selection or take out",
    ),
    mouse(Action::BoxSelect, "Shift+drag", "Select the parts in a box"),
    mouse(Action::MovePart, "Left-drag", "Move a part"),
    mouse(Action::MoveGroup, "Right-drag", "Move the selected group"),
    mouse(Action::PanDrag, "Middle-drag", "Pan"),
    mouse(Action::Zoom, "Wheel", "Zoom"),
];

/// The chords of `action` (none for a mouse gesture).
pub fn chords(action: Action) -> &'static [Chord] {
    SHORTCUTS
        .iter()
        .find(|s| s.action == action)
        .map_or(&[], |s| match s.input {
            Input::Keys(chords) => chords,
            Input::Mouse(_) => &[],
        })
}

/// Whether a chord of `action` was pressed this frame.
pub fn fired(keys: &ButtonInput<KeyCode>, action: Action) -> bool {
    chords(action).iter().any(|c| c.fired(keys))
}

/// How the cheat sheet writes a row's input: the chords joined by "or",
/// with runs it can say shorter (`1–9`, `Arrow keys`).
pub fn input_label(shortcut: &Shortcut) -> String {
    let chords = match shortcut.input {
        Input::Mouse(gesture) => return gesture.into(),
        Input::Keys(chords) => chords,
    };
    let arrows = [K::ArrowLeft, K::ArrowRight, K::ArrowUp, K::ArrowDown];
    if chords.len() == 4 && chords.iter().map(|c| c.key).eq(arrows) {
        let first = chords[0];
        if chords
            .iter()
            .all(|c| (c.cmd, c.shift, c.alt) == (first.cmd, first.shift, first.alt))
        {
            let mods = Chord {
                key: K::ArrowLeft,
                ..first
            }
            .label();
            return mods.replace("Left", "Arrow keys");
        }
    }
    if chords.len() == 9 && chords.iter().all(|c| !c.cmd && !c.shift && !c.alt) {
        let digits = [
            K::Digit1,
            K::Digit2,
            K::Digit3,
            K::Digit4,
            K::Digit5,
            K::Digit6,
            K::Digit7,
            K::Digit8,
            K::Digit9,
        ];
        if chords.iter().map(|c| c.key).eq(digits) {
            return "1–9".into();
        }
    }
    chords
        .iter()
        .map(Chord::label)
        .collect::<Vec<_>>()
        .join(" or ")
}

/// The rows of `group` that work here.
pub fn rows(group: Group) -> impl Iterator<Item = &'static Shortcut> {
    SHORTCUTS
        .iter()
        .filter(move |s| s.group == group && s.available)
}

/// Whether the arrow keys nudge the selection rather than pan: something
/// is selected in an editable circuit.
pub fn arrows_nudge(selected: Option<Entity>, read_only: bool) -> bool {
    selected.is_some() && !read_only
}

/// The arrange command for the keys pressed this frame, if any.
pub fn arrange_shortcut(keys: &ButtonInput<KeyCode>) -> Option<Arrange> {
    let direction = |key: KeyCode| match key {
        K::ArrowLeft => Vec2::NEG_X,
        K::ArrowRight => Vec2::X,
        K::ArrowUp => Vec2::Y,
        _ => Vec2::NEG_Y,
    };
    for (action, step) in [(Action::Nudge, NUDGE_STEP), (Action::NudgeFar, NUDGE_FAR)] {
        let by: Vec2 = chords(action)
            .iter()
            .filter(|c| c.fired(keys))
            .map(|c| direction(c.key) * step)
            .sum();
        if by != Vec2::ZERO {
            return Some(Arrange::Nudge(by));
        }
    }
    [
        (Action::RotateCw, Arrange::RotateCw),
        (Action::RotateCcw, Arrange::RotateCcw),
        (Action::FlipHorizontal, Arrange::FlipHorizontal),
        (Action::FlipVertical, Arrange::FlipVertical),
    ]
    .into_iter()
    .find(|(action, _)| fired(keys, *action))
    .map(|(_, op)| op)
}

/// Seconds an arrow is held before the nudge repeats.
pub const REPEAT_DELAY: f64 = 0.4;

/// Nudges a second while an arrow stays held after [`REPEAT_DELAY`].
pub const REPEAT_RATE: f64 = 15.0;

/// The nudge the held arrow keys ask for now (one step, or the far step
/// with `Shift`), whether or not one was pressed this frame.
pub fn held_nudge(keys: &ButtonInput<KeyCode>) -> Option<Vec2> {
    let cmd_or_alt = keys.any_pressed([
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
        KeyCode::AltLeft,
        KeyCode::AltRight,
    ]);
    if cmd_or_alt {
        return None;
    }
    let step = if keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) {
        NUDGE_FAR
    } else {
        NUDGE_STEP
    };
    let axis = |neg: KeyCode, pos: KeyCode| {
        f32::from(u8::from(keys.pressed(pos))) - f32::from(u8::from(keys.pressed(neg)))
    };
    let by = Vec2::new(
        axis(K::ArrowLeft, K::ArrowRight),
        axis(K::ArrowDown, K::ArrowUp),
    ) * step;
    (by != Vec2::ZERO).then_some(by)
}

/// Key repeat of a held arrow: the nudge repeats [`REPEAT_DELAY`] after
/// the press, then [`REPEAT_RATE`] times a second, while an arrow stays
/// held. One hold is one undo step ([`crate::sim::UndoHistory::key_hold`]).
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct NudgeRepeat {
    /// When the next repeat is due, while an arrow is held after a nudge.
    next: Option<f64>,
}

impl NudgeRepeat {
    /// Whether a hold is in progress.
    pub fn holding(&self) -> bool {
        self.next.is_some()
    }

    /// At time `now`: `pressed` is the nudge pressed this frame, if any,
    /// and `held` the one the held arrows ask for. The repeat nudge due
    /// now, if any (at most one a frame).
    pub fn tick(&mut self, now: f64, pressed: bool, held: Option<Vec2>) -> Option<Vec2> {
        if pressed {
            self.next = Some(now + REPEAT_DELAY);
            return None;
        }
        let Some(by) = held else {
            self.next = None;
            return None;
        };
        let next = self.next?;
        if now < next {
            return None;
        }
        // Behind by more than a step (a slow frame): no burst, the next
        // one a full interval on.
        let following = next + 1.0 / REPEAT_RATE;
        self.next = Some(if following <= now {
            now + 1.0 / REPEAT_RATE
        } else {
            following
        });
        Some(by)
    }

    /// The hold ends (focus moved, the selection went, ...).
    pub fn stop(&mut self) {
        self.next = None;
    }
}

/// Whether a pointer gesture is in progress: a mouse button is down (a
/// part or the group being dragged, a box being drawn, a wire, a pan, a
/// part dragged from the bar) or the canvas still holds a press. The
/// arrange keys wait for it to end: a nudge during a drag would fight the
/// drag (the dragged part snaps back, the group's followers move twice).
pub fn pointer_busy(
    mouse: Option<&ButtonInput<MouseButton>>,
    canvas: Option<&crate::sim::systems::CanvasPointer>,
    boxed: Option<&crate::sim::multi_select::BoxSelect>,
) -> bool {
    mouse.is_some_and(|m| m.get_pressed().next().is_some())
        || canvas.is_some_and(|c| c.press.is_some())
        || boxed.is_some_and(|b| b.start.is_some())
}

/// [`pointer_busy`] as a system parameter, for the key systems that wait
/// for a pointer gesture: the arrange keys, `Delete`, and cut, paste and
/// duplicate (copy changes nothing, so it need not wait).
#[derive(bevy::ecs::system::SystemParam)]
pub struct PointerGesture<'w> {
    mouse: Option<Res<'w, ButtonInput<MouseButton>>>,
    canvas: Option<Res<'w, crate::sim::systems::CanvasPointer>>,
    boxed: Option<Res<'w, crate::sim::multi_select::BoxSelect>>,
}

impl PointerGesture<'_> {
    /// Whether a pointer gesture is in progress.
    pub fn busy(&self) -> bool {
        pointer_busy(
            self.mouse.as_deref(),
            self.canvas.as_deref(),
            self.boxed.as_deref(),
        )
    }
}

/// The nudge, rotate and flip keys on the selection, with key repeat for
/// a held arrow ([`NudgeRepeat`]); ignored while a text field or a
/// terminal has the keyboard, and in a read-only demo (where the arrows
/// pan), while a pointer gesture is in progress ([`pointer_busy`]) and
/// while the cheat sheet is open.
#[allow(clippy::too_many_arguments)]
pub fn arrange_keys_system(
    mut contexts: EguiContexts,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    game_state: Res<State<GameState>>,
    selected: Res<SelectedGate>,
    multi: Res<MultiSelection>,
    active: Res<ActiveCircuit>,
    capture: Option<Res<crate::sim::terminal_input::KeyboardCapture>>,
    pointer: PointerGesture,
    editor: Option<Res<EditorState>>,
    mut repeat: Local<NudgeRepeat>,
    mut history: ResMut<crate::sim::UndoHistory>,
    mut commands: MessageWriter<ArrangeCommand>,
) -> Result {
    let quiet = game_state.get() != &GameState::Simulating
        || capture.is_some_and(|c| c.active())
        || !arrows_nudge(selected.0, active.read_only)
        || pointer.busy()
        // The cheat sheet covers the canvas: no edits behind it.
        || editor.is_some_and(|e| e.shortcuts_open)
        // (Without the interface's context nothing can be judged: quiet,
        // and the hold ends rather than sticking.)
        || !contexts
            .ctx_mut()
            .is_ok_and(|c| !c.egui_wants_keyboard_input());
    let op = if quiet {
        repeat.stop();
        None
    } else {
        let pressed = arrange_shortcut(&keys);
        let nudged = matches!(pressed, Some(Arrange::Nudge(_)));
        let repeated = repeat
            .tick(time.elapsed_secs_f64(), nudged, held_nudge(&keys))
            .map(Arrange::Nudge);
        pressed.or(repeated)
    };
    if history.key_hold != repeat.holding() {
        history.key_hold = repeat.holding();
    }
    if let Some(op) = op {
        commands.write(ArrangeCommand {
            parts: multi.all(selected.0),
            op,
        });
    }
    Ok(())
}

/// The rows of the table, laid out in two columns (input, what it does).
pub fn shortcut_rows(ui: &mut egui::Ui, group: Group, size: f32) {
    egui::Grid::new(("shortcuts", group.title()))
        .num_columns(2)
        .spacing([14.0, 2.0])
        .show(ui, |ui| {
            for row in rows(group) {
                ui.label(egui::RichText::new(input_label(row)).size(size).strong());
                ui.label(egui::RichText::new(row.what).size(size));
                ui.end_row();
            }
        });
}

/// The cheat sheet (`?` or `F1`; `Esc` or the close button shuts it).
pub fn cheat_sheet_system(
    mut contexts: EguiContexts,
    mut state: ResMut<EditorState>,
    game_state: Res<State<GameState>>,
    theme: Res<crate::theme::Theme>,
) -> Result {
    if !state.shortcuts_open || game_state.get() != &GameState::Simulating {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?;
    if !crate::ui_style::workshop_fonts_ready(ctx) {
        return Ok(());
    }
    let palette = &theme.palette;
    let mut open = true;
    let screen = ctx.content_rect();
    egui::Window::new("Shortcuts")
        .id(egui::Id::new("shortcut_cheat_sheet"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .frame(crate::ui_style::card(palette).inner_margin(egui::Margin::same(16)))
        .max_height(screen.height() - 80.0)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.columns(2, |cols| {
                    for (i, group) in Group::ALL.into_iter().enumerate() {
                        let ui = &mut cols[usize::from(i >= 3)];
                        ui.label(
                            egui::RichText::new(group.title()).font(crate::ui_style::heavy(15.0)),
                        );
                        shortcut_rows(ui, group, 13.0);
                        ui.add_space(10.0);
                    }
                });
            });
        });
    if !open {
        state.shortcuts_open = false;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn press(chord: Chord) -> ButtonInput<KeyCode> {
        let mut keys = ButtonInput::default();
        let held = [
            (chord.cmd, KeyCode::ControlLeft),
            (chord.shift, KeyCode::ShiftLeft),
            (chord.alt, KeyCode::AltLeft),
        ];
        for (on, key) in held {
            if on {
                keys.press(key);
            }
        }
        keys.clear();
        keys.press(chord.key);
        keys
    }

    /// Every chord a test presses: each key of the table with each set of
    /// modifiers.
    fn universe() -> Vec<Chord> {
        let mut keys: Vec<KeyCode> = SHORTCUTS
            .iter()
            .flat_map(|s| match s.input {
                Input::Keys(c) => c.to_vec(),
                Input::Mouse(_) => Vec::new(),
            })
            .map(|c| c.key)
            .collect();
        keys.dedup();
        let mut out = Vec::new();
        for key in keys {
            for (cmd, shift, alt) in [
                (false, false, false),
                (true, false, false),
                (false, true, false),
                (true, true, false),
                (false, false, true),
            ] {
                out.push(Chord {
                    key,
                    cmd,
                    shift,
                    alt,
                });
            }
        }
        out
    }

    #[test]
    fn every_action_has_one_row_and_no_chord_does_two_things() {
        let mut seen = HashSet::new();
        for s in SHORTCUTS {
            assert!(seen.insert(s.action), "{:?} twice", s.action);
        }
        // Two actions on one chord only where one hands over to the
        // other: the arrows nudge a selection and pan without one.
        let mut owners: Vec<(Chord, Action)> = Vec::new();
        for s in SHORTCUTS {
            if let Input::Keys(chords) = s.input {
                for c in chords {
                    if let Some((_, other)) = owners.iter().find(|(o, _)| o == c) {
                        assert!(
                            matches!(
                                (other, s.action),
                                (Action::Nudge, Action::Pan) | (Action::Pan, Action::Nudge)
                            ),
                            "{} is {other:?} and {:?}",
                            c.label(),
                            s.action
                        );
                    }
                    owners.push((*c, s.action));
                }
            }
        }
    }

    /// The detectors the editor keeps of its own answer exactly the
    /// table's chords (the others ask the table, [`fired`]).
    #[test]
    fn the_table_is_what_the_keys_do() {
        for chord in universe() {
            let keys = press(chord);
            let listed = |action| chords(action).contains(&chord);
            assert_eq!(
                super::super::undo::shortcut(&keys),
                if listed(Action::Undo) {
                    Some(crate::sim::HistoryCommand::Undo)
                } else if listed(Action::Redo) {
                    Some(crate::sim::HistoryCommand::Redo)
                } else {
                    None
                },
                "undo, {}",
                chord.label()
            );
            use super::super::clipboard::{ClipboardKey as C, shortcut};
            let clip = [
                (Action::Copy, C::Copy),
                (Action::Cut, C::Cut),
                (Action::Paste, C::Paste),
                (Action::Duplicate, C::Duplicate),
            ]
            .into_iter()
            .find(|(a, _)| listed(*a))
            .map(|(_, k)| k);
            assert_eq!(shortcut(&keys), clip, "clipboard, {}", chord.label());
            assert_eq!(
                super::super::chips::make_chip_shortcut(&keys),
                listed(Action::MakeChip),
                "make chip, {}",
                chord.label()
            );
            // Save and open: Ctrl here (Cmd on macOS), Shift and Alt
            // ignored, as a browser's own shortcuts are.
            if !chord.shift && !chord.alt && !cfg!(target_os = "macos") {
                assert_eq!(
                    super::super::ui::save_shortcut(&keys),
                    listed(Action::Save),
                    "save, {}",
                    chord.label()
                );
                assert_eq!(
                    super::super::browser::open_shortcut(&keys),
                    listed(Action::Browse),
                    "open, {}",
                    chord.label()
                );
            }
            if listed(Action::Fullscreen) {
                assert!(
                    crate::settings::fullscreen_shortcut(&keys),
                    "{}",
                    chord.label()
                );
            }
            if chord == bare(chord.key) {
                assert_eq!(
                    super::super::parts::slot_for_key(chord.key).is_some(),
                    listed(Action::PickPart),
                    "parts bar, {}",
                    chord.label()
                );
            }
            let arranged = arrange_shortcut(&keys);
            let listed_arrange = [
                Action::Nudge,
                Action::NudgeFar,
                Action::RotateCw,
                Action::RotateCcw,
                Action::FlipHorizontal,
                Action::FlipVertical,
            ]
            .into_iter()
            .any(listed);
            assert_eq!(
                arranged.is_some(),
                listed_arrange,
                "arrange, {}",
                chord.label()
            );
        }
    }

    #[test]
    fn arrange_keys() {
        assert_eq!(
            arrange_shortcut(&press(bare(K::ArrowLeft))),
            Some(Arrange::Nudge(Vec2::new(-NUDGE_STEP, 0.0)))
        );
        assert_eq!(
            arrange_shortcut(&press(shift(K::ArrowUp))),
            Some(Arrange::Nudge(Vec2::new(0.0, NUDGE_FAR)))
        );
        assert_eq!(
            arrange_shortcut(&press(bare(K::KeyE))),
            Some(Arrange::RotateCw)
        );
        assert_eq!(
            arrange_shortcut(&press(shift(K::KeyE))),
            Some(Arrange::RotateCcw)
        );
        assert_eq!(
            arrange_shortcut(&press(bare(K::KeyH))),
            Some(Arrange::FlipHorizontal)
        );
        assert_eq!(
            arrange_shortcut(&press(bare(K::KeyV))),
            Some(Arrange::FlipVertical)
        );
        assert_eq!(arrange_shortcut(&press(cmd(K::KeyV))), None, "paste");
        assert_eq!(arrange_shortcut(&press(cmd(K::ArrowLeft))), None);
        // Nothing selected, or a demo: the arrows pan.
        let e = Entity::from_raw_u32(3).unwrap();
        assert!(arrows_nudge(Some(e), false));
        assert!(!arrows_nudge(None, false));
        assert!(!arrows_nudge(Some(e), true));
    }

    #[test]
    fn a_held_arrow_repeats_after_a_delay() {
        let mut r = NudgeRepeat::default();
        let by = Some(Vec2::X * NUDGE_STEP);
        assert_eq!(r.tick(0.0, true, by), None, "the press nudged by itself");
        assert!(r.holding());
        assert_eq!(r.tick(0.2, false, by), None, "within the delay");
        assert_eq!(r.tick(REPEAT_DELAY, false, by), by, "then it repeats");
        assert_eq!(r.tick(REPEAT_DELAY + 0.03, false, by), None);
        assert_eq!(r.tick(REPEAT_DELAY + 1.0 / REPEAT_RATE, false, by), by);
        // A slow frame: one nudge, not a burst.
        assert_eq!(r.tick(5.0, false, by), by);
        assert_eq!(r.tick(5.0, false, by), None);
        // Shift pressed mid-hold: the far step.
        let far = Some(Vec2::X * NUDGE_FAR);
        assert_eq!(r.tick(6.0, false, far), far);
        // Let go: the hold ends.
        assert_eq!(r.tick(6.1, false, None), None);
        assert!(!r.holding());
        assert_eq!(r.tick(9.0, false, by), None, "no repeat without a press");
    }

    #[test]
    fn the_keys_wait_for_a_pointer_gesture() {
        use crate::sim::multi_select::BoxSelect;
        use crate::sim::systems::{CanvasPointer, CanvasPress};
        assert!(!pointer_busy(None, None, None));
        let mut mouse = ButtonInput::<MouseButton>::default();
        assert!(!pointer_busy(Some(&mouse), None, None));
        for button in [MouseButton::Left, MouseButton::Right, MouseButton::Middle] {
            mouse.press(button);
            assert!(pointer_busy(Some(&mouse), None, None), "{button:?} held");
            mouse.release(button);
        }
        let canvas = CanvasPointer {
            press: Some(CanvasPress {
                button: MouseButton::Left,
                gate: None,
                start: Vec2::ZERO,
                offset: Vec2::ZERO,
                dragging: true,
                moved: true,
                pin: None,
                wire: false,
                cancelled: false,
            }),
        };
        assert!(pointer_busy(Some(&mouse), Some(&canvas), None), "a press");
        assert!(!pointer_busy(
            Some(&mouse),
            Some(&CanvasPointer::default()),
            None
        ));
        let boxed = BoxSelect {
            start: Some(Vec2::ZERO),
            current: Some(Vec2::ONE),
        };
        assert!(pointer_busy(None, None, Some(&boxed)), "a box being drawn");
    }

    #[test]
    fn held_arrows() {
        let mut keys = ButtonInput::default();
        assert_eq!(held_nudge(&keys), None);
        keys.press(K::ArrowUp);
        keys.press(K::ArrowLeft);
        assert_eq!(held_nudge(&keys), Some(Vec2::new(-1.0, 1.0) * NUDGE_STEP));
        keys.press(K::ShiftLeft);
        assert_eq!(held_nudge(&keys), Some(Vec2::new(-1.0, 1.0) * NUDGE_FAR));
        keys.press(K::ControlLeft);
        assert_eq!(held_nudge(&keys), None, "Ctrl+arrow is not a nudge");
    }

    #[test]
    fn labels() {
        assert_eq!(cmd_shift(K::KeyZ).label(), format!("{MODIFIER}+Shift+Z"));
        assert_eq!(shift(K::Slash).label(), "?");
        assert_eq!(bare(K::Digit1).label(), "1");
        let row = |a| SHORTCUTS.iter().find(|s| s.action == a).unwrap();
        assert_eq!(input_label(row(Action::PickPart)), "1–9");
        assert_eq!(input_label(row(Action::Nudge)), "Arrow keys");
        assert_eq!(input_label(row(Action::NudgeFar)), "Shift+Arrow keys");
        assert_eq!(
            input_label(row(Action::Redo)),
            format!("{MODIFIER}+Shift+Z or {MODIFIER}+Y")
        );
        assert_eq!(input_label(row(Action::Shortcuts)), "? or F1");
        assert_eq!(input_label(row(Action::Zoom)), "Wheel");
        // Every row is listed in a group of the cheat sheet.
        for s in SHORTCUTS {
            assert!(Group::ALL.contains(&s.group));
        }
    }

    /// The cheat sheet draws every row (smoke test of the layout code).
    #[test]
    fn the_rows_draw() {
        let theme = crate::theme::Theme::day();
        let ctx = crate::ui_style::test_ui::ctx(&theme);
        let rect = crate::ui_style::test_ui::measure(&ctx, |ui| {
            for group in Group::ALL {
                shortcut_rows(ui, group, 13.0);
            }
        });
        assert!(rect.height() > 100.0, "{rect:?}");
    }
}
