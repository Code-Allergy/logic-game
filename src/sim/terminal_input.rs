//! Typing into a terminal: the keyboard captured by a
//! [`GateKind::Terminal`] part (`docs/terminal.md`).
//!
//! A left click on a terminal of the root circuit while the simulation
//! runs gives it the keyboard. From then on every key goes to the circuit
//! as bytes, through [`SimBridge::push_bytes`], and nothing else hears
//! it: the editor's shortcuts (undo, delete, copy and paste, Space, R, the
//! arrows' camera pan) and the keys bound to inputs are all quiet, because
//! [`terminal_keys_system`] runs before them and clears the keys it took.
//! Typing is never an edit: it leaves no step in the undo history.
//!
//! The keyboard comes back on a click anywhere but the terminal, when the
//! simulation pauses, when the window loses focus, when a text field of the
//! interface takes the keyboard, or on `Ctrl+]` (telnet's escape key; also
//! Ctrl with the key where a US layout has `]`, two right of P, for layouts
//! that type `]` only with AltGr).
//! `Escape` is not one of them: it goes to the circuit, as a shell or an
//! editor running there needs it.
//!
//! What a key sends:
//!
//! | Key | Bytes |
//! |---|---|
//! | a character (any layout) | its UTF-8 |
//! | Enter, Backspace, Tab, Escape | `\r`, 0x7F, `\t`, 0x1B |
//! | arrows, Home, End | `ESC [ A`/`B`/`C`/`D`, `ESC [ H`, `ESC [ F` |
//! | Insert, Delete, Page Up, Page Down | `ESC [ 2 ~`, `3 ~`, `5 ~`, `6 ~` |
//! | Ctrl + a letter, `@`, `[`, `\`, `^`, `_`, Space | 0x01 to 0x1A, 0x00, 0x1B, 0x1C, 0x1E, 0x1F, 0x00 |
//! | Alt (Option) + a letter, a digit or one of `.,<>/-_` | `ESC` and the character ("meta sends escape") |
//! | AltGr, or Ctrl+Alt (Windows's AltGr), or Option giving another character | the character the layout types (`@`, `[`, `å`, ...) |
//! | Ctrl+Shift+V | the clipboard's text (line ends as `\r`) |
//! | a composed character (an input method) | its UTF-8 |

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardFocusLost, KeyboardInput};
use bevy::prelude::*;

use super::systems::CanvasCursor;
use super::{GateKind, GateType, SimBridge};

/// Which terminal has the keyboard, if one does.
#[derive(Resource, Debug, Default)]
pub struct KeyboardCapture {
    pub terminal: Option<Entity>,
    /// Modifiers held, from the key events (the editor's `ButtonInput` is
    /// cleared while captured, so it cannot say).
    mods: Mods,
    shift: bool,
    /// Bytes sent since the last capture (for a status line, and tests).
    pub sent: u64,
}

impl KeyboardCapture {
    pub fn active(&self) -> bool {
        self.terminal.is_some()
    }

    fn release(&mut self) {
        self.terminal = None;
        self.mods = Mods::default();
        self.shift = false;
    }
}

/// Why the keyboard came back, for the status line and tests.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureChanged {
    Captured(Entity),
    Released,
}

/// The bytes a key sends to a terminal (see the module's table), or
/// `None` for a key that sends nothing (a modifier alone, a function key).
pub fn key_bytes(key: &Key, text: Option<&str>, ctrl: bool) -> Option<Vec<u8>> {
    let csi = |s: &str| Some([b"\x1b[", s.as_bytes()].concat());
    match key {
        Key::Enter => Some(vec![b'\r']),
        Key::Backspace => Some(vec![0x7F]),
        Key::Tab => Some(vec![b'\t']),
        Key::Escape => Some(vec![0x1B]),
        Key::ArrowUp => csi("A"),
        Key::ArrowDown => csi("B"),
        Key::ArrowRight => csi("C"),
        Key::ArrowLeft => csi("D"),
        Key::Home => csi("H"),
        Key::End => csi("F"),
        Key::Insert => csi("2~"),
        Key::Delete => csi("3~"),
        Key::PageUp => csi("5~"),
        Key::PageDown => csi("6~"),
        Key::Space => Some(vec![if ctrl { 0 } else { b' ' }]),
        Key::Character(c) if ctrl => {
            let ch = c.chars().next()?;
            match ch.to_ascii_lowercase() {
                'a'..='z' => Some(vec![ch.to_ascii_lowercase() as u8 - b'a' + 1]),
                '@' | '2' => Some(vec![0]),
                '[' | '3' => Some(vec![0x1B]),
                '\\' | '4' => Some(vec![0x1C]),
                '^' | '6' => Some(vec![0x1E]),
                '_' | '-' => Some(vec![0x1F]),
                _ => None,
            }
        }
        Key::Character(c) => Some(text.unwrap_or(c.as_str()).as_bytes().to_vec()),
        _ => None,
    }
}

/// Whether a key with Ctrl held is the release key, `Ctrl+]`: the `]`
/// character, or the key where a US layout has `]` (two right of P), for
/// layouts that type `]` only with AltGr (German, French, ...). Never with
/// AltGr held ([`Mods::altgr`]): that chord types a character.
fn is_release(key: &Key, code: KeyCode, mods: Mods) -> bool {
    mods.ctrl
        && !mods.altgr()
        && (code == KeyCode::BracketRight || matches!(key, Key::Character(c) if c.as_str() == "]"))
}

/// The modifiers held, as the key events left them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    /// AltGr (`Key::AltGraph`, as Linux and macOS report it).
    pub alt_graph: bool,
}

impl Mods {
    /// AltGr: the key itself, or Ctrl+Alt, as Windows reports AltGr. With
    /// it a key types the character of its third level (`@`, `[`, `]`,
    /// `{`, `\`, `|` on many European layouts): no control code, no meta.
    pub fn altgr(self) -> bool {
        self.alt_graph || (self.ctrl && self.alt)
    }
}

/// What a pressed key sends with the modifiers held: [`key_bytes`], with
/// Ctrl as a control code and Alt as meta ("meta sends escape": `ESC`
/// first) only where they mean that. AltGr (or Ctrl+Alt) types the event's
/// text. Alt (macOS's Option) prefixes `ESC` only to a letter, a digit or
/// one of `.,<>/-_` typed as itself: when the layout turns Option+5 into
/// `[` or Option+L into `@`, that character is what is sent.
pub fn pressed_bytes(key: &Key, text: Option<&str>, mods: Mods) -> Option<Vec<u8>> {
    let text = text.filter(|t| !t.is_empty());
    if mods.altgr() {
        return match key {
            Key::Character(c) => Some(text.unwrap_or(c.as_str()).as_bytes().to_vec()),
            _ => key_bytes(key, text, false),
        };
    }
    let bytes = key_bytes(key, text, mods.ctrl)?;
    let meta = mods.alt
        && !mods.ctrl
        && matches!(bytes.as_slice(), [b] if b.is_ascii_alphanumeric() || b".,<>/-_".contains(b));
    Some(if meta {
        [&[0x1B], &bytes[..]].concat()
    } else {
        bytes
    })
}

/// A click takes the keyboard for a terminal or gives it back: on a
/// terminal of the running circuit it takes it, anywhere else (the
/// interface included: a panel, a button) the keyboard comes back. In
/// `PostUpdate`, after the interface's pass: the pointer (refreshed in
/// `Update`) and whether it is over the interface are this frame's, so a
/// click as the pointer crosses a panel's edge is judged where it is. The
/// keys go to a terminal from the next frame on (this frame's were read
/// before the click, in `PreUpdate`).
#[allow(clippy::too_many_arguments)]
pub fn terminal_click_system(
    mut capture: ResMut<KeyboardCapture>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    cursor: Option<Res<CanvasCursor>>,
    pointer: Option<Res<crate::UiPointerState>>,
    bridge: Option<Res<SimBridge>>,
    terminals: Terminals,
    mut changed: MessageWriter<CaptureChanged>,
) {
    if !mouse
        .as_ref()
        .is_some_and(|m| m.just_pressed(MouseButton::Left))
    {
        return;
    }
    let running = bridge.as_ref().is_some_and(|b| b.is_running());
    let over_ui = pointer.as_ref().is_some_and(|p| p.over_egui);
    // (Never through the interface: a terminal under a panel is not hit.)
    let hit = cursor
        .as_ref()
        .filter(|_| !over_ui)
        .and_then(|c| c.world)
        .and_then(|at| {
            terminals.iter().find_map(|(e, ty, t)| {
                (matches!(ty.kind, GateKind::Terminal { .. }) && hit(t, &ty.kind, at)).then_some(e)
            })
        });
    match hit {
        Some(e) if running => {
            if capture.terminal == Some(e) {
                return;
            }
            if capture.terminal.is_none() {
                // The modifiers held now, from the editor's view of the
                // keys (from here on the key events say).
                let held = |a, b| keys.as_ref().is_some_and(|k| k.pressed(a) || k.pressed(b));
                capture.mods = Mods {
                    ctrl: held(KeyCode::ControlLeft, KeyCode::ControlRight),
                    alt: held(KeyCode::AltLeft, KeyCode::AltRight),
                    // (AltGr has no key code of its own: its event says.)
                    alt_graph: false,
                };
                capture.shift = held(KeyCode::ShiftLeft, KeyCode::ShiftRight);
            }
            capture.terminal = Some(e);
            capture.sent = 0;
            changed.write(CaptureChanged::Captured(e));
        }
        _ => {
            if capture.terminal.is_some() {
                capture.release();
                changed.write(CaptureChanged::Released);
            }
        }
    }
}

/// The root's terminals on show: a parked one (a chip's view is open over
/// the root) can neither be clicked into nor keep the keyboard.
type Terminals<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static GateType, &'static Transform),
    Without<super::InstanceViewItem>,
>;

/// Send what is typed to the terminal that has the keyboard, and give the
/// keyboard back when the window loses focus, the simulation pauses, the
/// terminal goes (or is parked), a text field of the interface takes the
/// keyboard, or on `Ctrl+]`. In `PreUpdate`, after Bevy's input systems
/// and before every other reader of the keys.
#[allow(clippy::too_many_arguments)]
pub fn terminal_keys_system(
    mut capture: ResMut<KeyboardCapture>,
    mut events: MessageReader<KeyboardInput>,
    mut ime: MessageReader<bevy::window::Ime>,
    mut lost: MessageReader<KeyboardFocusLost>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    pointer: Option<Res<crate::UiPointerState>>,
    bridge: Option<Res<SimBridge>>,
    terminals: Terminals,
    mut clipboard: Option<ResMut<bevy_egui::EguiClipboard>>,
    mut changed: MessageWriter<CaptureChanged>,
) {
    let running = bridge.as_ref().is_some_and(|b| b.is_running());
    let gone = capture.terminal.is_some_and(|e| {
        !terminals
            .get(e)
            .is_ok_and(|(_, ty, _)| matches!(ty.kind, GateKind::Terminal { .. }))
    });
    let text_field = pointer.as_ref().is_some_and(|p| p.wants_keyboard);
    let lost = lost.read().count() > 0;
    if capture.terminal.is_some() && (lost || !running || gone || text_field) {
        capture.release();
        changed.write(CaptureChanged::Released);
    }
    let Some(terminal) = capture.terminal else {
        // Keys typed while the editor has the keyboard are the editor's:
        // none of them may reach a terminal captured later.
        events.clear();
        ime.clear();
        return;
    };
    let mut bytes: Vec<u8> = Vec::new();
    let mut release = false;
    // What the key events typed: an input method may commit the same text
    // for a key it did not compose (see the IME loop below).
    let mut typed: Vec<&str> = Vec::new();
    for event in events.read() {
        let down = event.state == ButtonState::Pressed;
        match event.logical_key {
            Key::Control => capture.mods.ctrl = down,
            Key::Shift => capture.shift = down,
            Key::Alt => capture.mods.alt = down,
            Key::AltGraph => capture.mods.alt_graph = down,
            _ => {}
        }
        if !down || release {
            continue;
        }
        if is_release(&event.logical_key, event.key_code, capture.mods) {
            release = true;
            continue;
        }
        if capture.mods.ctrl
            && !capture.mods.altgr()
            && capture.shift
            && matches!(&event.logical_key, Key::Character(c) if c.eq_ignore_ascii_case("v"))
        {
            let text = clipboard.as_deref_mut().and_then(|c| c.get_text());
            if let Some(text) = text {
                bytes.extend(text.replace("\r\n", "\r").replace('\n', "\r").bytes());
            }
            continue;
        }
        if let Some(b) = pressed_bytes(&event.logical_key, event.text.as_deref(), capture.mods) {
            bytes.extend(b);
            typed.extend(event.text.as_deref());
        }
    }
    for event in ime.read() {
        if let bevy::window::Ime::Commit { value, .. } = event {
            // Text a key event of this frame already sent is not sent twice.
            if let Some(k) = typed.iter().position(|t| t == value) {
                typed.remove(k);
                continue;
            }
            bytes.extend(value.bytes());
        }
    }
    // Nothing else hears these keys this frame.
    keys.reset_all();
    if !bytes.is_empty()
        && let Some(bridge) = &bridge
    {
        bridge.push_bytes(terminal, &bytes);
        capture.sent += bytes.len() as u64;
    }
    if release {
        capture.release();
        changed.write(CaptureChanged::Released);
    }
}

/// The window's input method (IME) is on while a terminal has the
/// keyboard, so composed text (Chinese, Japanese, Korean; dead keys on
/// macOS) arrives as `Ime::Commit`, and back as it was when it is
/// released (the editor keeps it off: it wants the exact keys). Runs
/// after [`terminal_keys_system`]. Where the candidate box goes is left
/// to the system.
pub fn terminal_ime_system(
    mut changed: MessageReader<CaptureChanged>,
    mut windows: Query<&mut Window, With<bevy::window::PrimaryWindow>>,
    mut before: Local<Option<bool>>,
) {
    let Some(last) = changed.read().last() else {
        return;
    };
    let Ok(mut window) = windows.single_mut() else {
        return;
    };
    match last {
        CaptureChanged::Captured(_) => {
            if before.is_none() {
                *before = Some(window.ime_enabled);
            }
            window.ime_enabled = true;
        }
        CaptureChanged::Released => {
            window.ime_enabled = before.take().unwrap_or(false);
        }
    }
}

fn hit(transform: &Transform, kind: &GateKind, world: Vec2) -> bool {
    let half = kind.size() * 0.5;
    let local = transform
        .to_matrix()
        .inverse()
        .transform_point3(world.extend(0.0))
        .truncate();
    local.x.abs() <= half.x && local.y.abs() <= half.y
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(s: &str) -> Key {
        Key::Character(s.into())
    }

    #[test]
    fn keys_become_bytes() {
        assert_eq!(key_bytes(&ch("a"), Some("a"), false), Some(b"a".to_vec()));
        assert_eq!(key_bytes(&ch("A"), Some("A"), false), Some(b"A".to_vec()));
        assert_eq!(
            key_bytes(&ch("é"), Some("é"), false),
            Some("é".as_bytes().to_vec())
        );
        assert_eq!(key_bytes(&Key::Enter, None, false), Some(b"\r".to_vec()));
        assert_eq!(key_bytes(&Key::Backspace, None, false), Some(vec![0x7F]));
        assert_eq!(key_bytes(&Key::Escape, None, false), Some(vec![0x1B]));
        assert_eq!(
            key_bytes(&Key::ArrowUp, None, false),
            Some(b"\x1b[A".to_vec())
        );
        assert_eq!(
            key_bytes(&Key::Delete, None, false),
            Some(b"\x1b[3~".to_vec())
        );
        assert_eq!(
            key_bytes(&Key::Space, Some(" "), false),
            Some(b" ".to_vec())
        );
        // Ctrl: control codes, Ctrl+C is ETX, Ctrl+Z is SUB (not undo).
        assert_eq!(key_bytes(&ch("c"), Some("c"), true), Some(vec![3]));
        assert_eq!(key_bytes(&ch("Z"), Some("Z"), true), Some(vec![0x1A]));
        assert_eq!(key_bytes(&ch("["), None, true), Some(vec![0x1B]));
        assert_eq!(key_bytes(&Key::Space, None, true), Some(vec![0]));
        // Keys that send nothing.
        assert_eq!(key_bytes(&Key::Control, None, false), None);
        assert_eq!(key_bytes(&Key::F1, None, false), None);
        let ctrl = Mods {
            ctrl: true,
            ..Mods::default()
        };
        assert!(is_release(&ch("]"), KeyCode::Digit9, ctrl));
        assert!(is_release(&ch("+"), KeyCode::BracketRight, ctrl));
        assert!(!is_release(
            &ch("]"),
            KeyCode::BracketRight,
            Mods::default()
        ));
    }

    /// AltGr, and Ctrl+Alt as Windows reports it, type the layout's
    /// character: no control code, no release; Alt (macOS's Option) is
    /// meta only for a key that types itself.
    #[test]
    fn altgr_and_option_type_their_characters() {
        let ctrl_alt = Mods {
            ctrl: true,
            alt: true,
            alt_graph: false,
        };
        let altgr = Mods {
            alt_graph: true,
            ..Mods::default()
        };
        let alt = Mods {
            alt: true,
            ..Mods::default()
        };
        // German Windows: AltGr+Q is @, AltGr+8 is [, AltGr+9 is ].
        assert_eq!(
            pressed_bytes(&ch("@"), Some("@"), ctrl_alt),
            Some(b"@".to_vec())
        );
        assert_eq!(
            pressed_bytes(&ch("["), Some("["), ctrl_alt),
            Some(b"[".to_vec())
        );
        assert!(!is_release(&ch("]"), KeyCode::Digit9, ctrl_alt));
        assert_eq!(
            pressed_bytes(&ch("]"), Some("]"), ctrl_alt),
            Some(b"]".to_vec())
        );
        // Linux: AltGr as its own key; the text wins over the plain key.
        assert_eq!(
            pressed_bytes(&ch("q"), Some("@"), altgr),
            Some(b"@".to_vec())
        );
        assert_eq!(
            pressed_bytes(&Key::Enter, None, altgr),
            Some(b"\r".to_vec())
        );
        // German Mac: Option+5 is [, Option+L is @, Option+A is å.
        assert_eq!(pressed_bytes(&ch("["), Some("["), alt), Some(b"[".to_vec()));
        assert_eq!(pressed_bytes(&ch("5"), Some("["), alt), Some(b"[".to_vec()));
        assert_eq!(pressed_bytes(&ch("@"), Some("@"), alt), Some(b"@".to_vec()));
        assert_eq!(
            pressed_bytes(&ch("å"), Some("å"), alt),
            Some("å".as_bytes().to_vec())
        );
        // Alt+b (a shell's word back) and Alt+. are meta.
        assert_eq!(
            pressed_bytes(&ch("b"), Some("b"), alt),
            Some(b"\x1bb".to_vec())
        );
        assert_eq!(
            pressed_bytes(&ch("."), Some("."), alt),
            Some(b"\x1b.".to_vec())
        );
        // Ctrl alone is still a control code; an empty text is no text.
        let ctrl = Mods {
            ctrl: true,
            ..Mods::default()
        };
        assert_eq!(pressed_bytes(&ch("c"), Some(""), ctrl), Some(vec![3]));
        assert_eq!(
            pressed_bytes(&ch("x"), Some(""), Mods::default()),
            Some(b"x".to_vec())
        );
    }
}
