//! The clipboard in the editor: `Ctrl+C` copies the selected parts,
//! `Ctrl+X` cuts them, `Ctrl+V` pastes, `Ctrl+D` duplicates (`Cmd` on
//! macOS). The clipboard itself is [`crate::sim::clipboard`].
//!
//! The keys act only when the canvas has the keyboard: while a text field
//! has it they are the field's (egui's own copy and paste, and the
//! browser's on the web).
//!
//! The system clipboard: a copy writes the parts as text (a version 5
//! workspace) to it through `bevy_egui`'s clipboard, so they can be pasted
//! into another window of the game, or kept in a file. A paste reads it
//! back natively, where reading is synchronous; the clipboard checks the
//! text before anything is pasted. On the web a paste uses the in-game
//! clipboard only: the canvas keeps the browser from handling its keys,
//! so there is no paste event, and reading the clipboard from script asks
//! the player's permission. The write needs a secure page (it is skipped
//! on others) and the browser may still refuse it; either way the
//! in-game clipboard has the copy.

use bevy::prelude::*;
use bevy_egui::EguiContexts;

use crate::GameState;
use crate::sim::systems::CanvasCursor;
use crate::sim::{Clipboard, ClipboardCommand, MultiSelection, SelectedGate};

/// A clipboard key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardKey {
    Copy,
    Cut,
    Paste,
    Duplicate,
}

/// The clipboard key pressed this frame: `C`, `X`, `V` or `D` with `Ctrl`
/// or `Cmd`, and neither `Shift` nor `Alt` (the chords of
/// [`super::shortcuts::SHORTCUTS`]).
pub fn shortcut(keys: &ButtonInput<KeyCode>) -> Option<ClipboardKey> {
    use super::shortcuts::{Action, fired};
    [
        (Action::Copy, ClipboardKey::Copy),
        (Action::Cut, ClipboardKey::Cut),
        (Action::Paste, ClipboardKey::Paste),
        (Action::Duplicate, ClipboardKey::Duplicate),
    ]
    .into_iter()
    .find(|(action, _)| fired(keys, *action))
    .map(|(_, key)| key)
}

/// Whether `key` may act while a pointer gesture is in progress
/// ([`super::shortcuts::pointer_busy`]): only a copy, which changes
/// nothing. A cut, paste or duplicate in the middle of a drag would fight
/// it (and a paste would land wherever the drag has the pointer).
pub fn acts_mid_gesture(key: ClipboardKey) -> bool {
    key == ClipboardKey::Copy
}

/// The command for `key` on the selection; a paste lands at `at` (the
/// pointer on the canvas), if it is there.
pub fn command(
    key: ClipboardKey,
    selection: Vec<Entity>,
    at: Option<Vec2>,
    system_text: impl FnOnce() -> Option<String>,
) -> Option<ClipboardCommand> {
    if key != ClipboardKey::Paste && selection.is_empty() {
        return None;
    }
    Some(match key {
        ClipboardKey::Copy => ClipboardCommand::Copy(selection),
        ClipboardKey::Cut => ClipboardCommand::Cut(selection),
        ClipboardKey::Duplicate => ClipboardCommand::Duplicate(selection),
        ClipboardKey::Paste => ClipboardCommand::Paste {
            system_text: system_text(),
            at,
        },
    })
}

/// The text on the system clipboard, where it can be read at once.
#[cfg(not(target_arch = "wasm32"))]
fn read_system_text(clipboard: Option<&mut bevy_egui::EguiClipboard>) -> Option<String> {
    clipboard?.get_text()
}

/// On the web a paste uses the in-game clipboard (see the module docs).
#[cfg(target_arch = "wasm32")]
fn read_system_text(_clipboard: Option<&mut bevy_egui::EguiClipboard>) -> Option<String> {
    None
}

/// The clipboard keys, ignored while a text field has the keyboard. A
/// paste lands at the pointer when it is over the canvas (not over a
/// panel).
#[allow(clippy::too_many_arguments)]
pub fn clipboard_keys_system(
    mut contexts: EguiContexts,
    keys: Res<ButtonInput<KeyCode>>,
    game_state: Res<State<GameState>>,
    selected: Res<SelectedGate>,
    multi: Res<MultiSelection>,
    cursor: Option<Res<CanvasCursor>>,
    gesture: super::shortcuts::PointerGesture,
    pointer: Option<Res<crate::UiPointerState>>,
    mut system: Option<ResMut<bevy_egui::EguiClipboard>>,
    mut commands: MessageWriter<ClipboardCommand>,
) -> Result {
    if game_state.get() != &GameState::Simulating {
        return Ok(());
    }
    if contexts.ctx_mut()?.egui_wants_keyboard_input() {
        return Ok(());
    }
    let Some(key) = shortcut(&keys) else {
        return Ok(());
    };
    if gesture.busy() && !acts_mid_gesture(key) {
        return Ok(());
    }
    let selection = multi.all(selected.0);
    let over_panel = pointer.is_some_and(|p| p.over_egui);
    let at = cursor.and_then(|c| c.world).filter(|_| !over_panel);
    if let Some(command) = command(key, selection, at, || {
        read_system_text(system.as_deref_mut())
    }) {
        commands.write(command);
    }
    Ok(())
}

/// Write a copy to the system clipboard.
pub fn system_clipboard_write_system(
    mut clipboard: ResMut<Clipboard>,
    system: Option<ResMut<bevy_egui::EguiClipboard>>,
) {
    let Some(text) = clipboard.outgoing.take() else {
        return;
    };
    let Some(mut system) = system else {
        return;
    };
    // On the web the clipboard API is only there on a secure page.
    #[cfg(target_arch = "wasm32")]
    if !web_sys::window().is_some_and(|w| w.is_secure_context()) {
        return;
    }
    system.set_text(&text);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(held: &[KeyCode], pressed: KeyCode) -> ButtonInput<KeyCode> {
        let mut keys = ButtonInput::default();
        for k in held {
            keys.press(*k);
        }
        keys.clear();
        keys.press(pressed);
        keys
    }

    #[test]
    fn shortcuts() {
        use ClipboardKey as K;
        use KeyCode::*;
        assert_eq!(shortcut(&keys(&[ControlLeft], KeyC)), Some(K::Copy));
        assert_eq!(shortcut(&keys(&[SuperLeft], KeyX)), Some(K::Cut));
        assert_eq!(shortcut(&keys(&[ControlRight], KeyV)), Some(K::Paste));
        assert_eq!(shortcut(&keys(&[SuperRight], KeyD)), Some(K::Duplicate));
        assert_eq!(shortcut(&keys(&[], KeyC)), None, "a bare C is not copy");
        assert_eq!(shortcut(&keys(&[ControlLeft, ShiftLeft], KeyC)), None);
        assert_eq!(shortcut(&keys(&[ControlLeft, AltLeft], KeyV)), None);
        assert_eq!(shortcut(&keys(&[ControlLeft], KeyZ)), None);
    }

    /// Mid-drag only a copy acts; Delete waits too (the inspector and the
    /// selection card check the same [`super::super::shortcuts::PointerGesture`]).
    #[test]
    fn only_copy_acts_during_a_pointer_gesture() {
        assert!(acts_mid_gesture(ClipboardKey::Copy));
        for key in [
            ClipboardKey::Cut,
            ClipboardKey::Paste,
            ClipboardKey::Duplicate,
        ] {
            assert!(!acts_mid_gesture(key), "{key:?}");
        }
        let mut app = App::new();
        app.init_resource::<ButtonInput<MouseButton>>();
        let busy = |app: &mut App| {
            use bevy::ecs::system::RunSystemOnce;
            app.world_mut()
                .run_system_once(|g: super::super::shortcuts::PointerGesture| g.busy())
                .unwrap()
        };
        assert!(!busy(&mut app));
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Right);
        assert!(busy(&mut app), "a right drag (the group) is a gesture");
    }

    #[test]
    fn copy_needs_a_selection_and_paste_reads_the_system_clipboard() {
        let e = Entity::from_raw_u32(7).unwrap();
        assert_eq!(command(ClipboardKey::Copy, vec![], None, || None), None);
        assert_eq!(
            command(ClipboardKey::Copy, vec![e], None, || panic!("not read")),
            Some(ClipboardCommand::Copy(vec![e]))
        );
        let at = Some(Vec2::new(40.0, -20.0));
        assert_eq!(
            command(ClipboardKey::Paste, vec![], at, || Some("text".into())),
            Some(ClipboardCommand::Paste {
                system_text: Some("text".into()),
                at,
            })
        );
    }
}
