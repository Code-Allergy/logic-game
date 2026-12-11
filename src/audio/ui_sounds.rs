//! The sounds of the egui interface, from one place.
//!
//! No call site of a button asks for its click. Instead:
//!
//! * the game's own widgets (the chunky buttons and chips of
//!   `ui_style`, the parts bar's slots, the demo map's buttons) call
//!   [`button`], [`choice`] or [`toggle`] on their response where they
//!   are built, which notes a click or the pointer coming onto them in
//!   the egui context;
//! * egui's stock widgets (`ui.button`, checkboxes, sliders, number
//!   boxes, collapsing headers) report clicks and changes in the frame's
//!   output events, which are read here. They have no hover sound: egui
//!   does not report the pointer coming onto them.
//!
//! [`ui_sounds_system`] turns both into requests once a frame, after the
//! interface has been drawn.
//!
//! # A click is the fallback
//!
//! The click of a button (and the knock of a chip) is the sound of a
//! press that made no sound of its own. Run plays the run sound, Delete
//! the delete sound, the file card opens the drawer with a whoosh: the
//! click would only sit on top of those. So a click waits one frame
//! ([`ClickHold`]) and is dropped if, in its frame or the next, the game
//! asked for a sound of its own (anything but another click, a hover or
//! a slider tick). One frame, because most presses take effect through
//! a message that is applied in the next.

use bevy::ecs::message::MessageCursor;
use bevy::prelude::*;
use bevy_egui::{EguiContext, EguiOutput, PrimaryEguiContext, egui};

use super::player::PlaySound;
use super::sounds::SoundId;

/// What a widget of the interface did this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiCue {
    /// A button was clicked.
    Click,
    /// A chip or checkbox was switched on (or a choice made).
    ToggleOn,
    /// A chip or checkbox was switched off.
    ToggleOff,
    /// The pointer came onto a button.
    Hover,
    /// A slider or number box changed.
    Slider,
}

impl UiCue {
    pub const fn sound(self) -> SoundId {
        match self {
            UiCue::Click => SoundId::ButtonClick,
            UiCue::ToggleOn => SoundId::ToggleOn,
            UiCue::ToggleOff => SoundId::ToggleOff,
            UiCue::Hover => SoundId::ButtonHover,
            UiCue::Slider => SoundId::SliderTick,
        }
    }

    /// A click or a toggle: held a frame and dropped for a sound of the
    /// press's own (see the module docs).
    pub const fn is_fallback(self) -> bool {
        matches!(self, UiCue::Click | UiCue::ToggleOn | UiCue::ToggleOff)
    }
}

/// Whether `id` is the sound of something that happened, as opposed to
/// the interface's own small noises: asked for in a click's frame or the
/// next, it replaces the click.
pub const fn replaces_click(id: SoundId) -> bool {
    !matches!(
        id,
        SoundId::ButtonClick
            | SoundId::ToggleOn
            | SoundId::ToggleOff
            | SoundId::ButtonHover
            | SoundId::MenuHover
            | SoundId::SliderTick
    )
}

/// The frame's cues, kept in the egui context between the widgets and
/// [`ui_sounds_system`].
#[derive(Debug, Clone, Default)]
struct Noted {
    cues: Vec<UiCue>,
    /// The widget the pointer is on, so that staying on it is silent.
    hovered: Option<egui::Id>,
    /// A widget reported the pointer on it this frame.
    hovered_now: bool,
}

fn note(ctx: &egui::Context, f: impl FnOnce(&mut Noted)) {
    ctx.data_mut(|data| f(data.get_temp_mut_or_default::<Noted>(egui::Id::NULL)));
}

fn note_hover(response: &egui::Response) {
    if !response.hovered() {
        return;
    }
    note(&response.ctx, |noted| {
        noted.hovered_now = true;
        if noted.hovered != Some(response.id) {
            noted.hovered = Some(response.id);
            noted.cues.push(UiCue::Hover);
        }
    });
}

/// A button: a click when it is clicked, a hover when the pointer comes
/// onto it (once: not while it stays). Call it where the widget is made.
pub fn button(response: &egui::Response) {
    note_hover(response);
    if response.clicked() {
        note(&response.ctx, |noted| noted.cues.push(UiCue::Click));
    }
}

/// A chip that is one of a choice (a tab, a speed, a radix), shown `on`
/// when it is the chosen one: choosing it knocks, clicking the chosen
/// one again is silent.
pub fn choice(response: &egui::Response, on: bool) {
    note_hover(response);
    if response.clicked() && !on {
        note(&response.ctx, |noted| noted.cues.push(UiCue::ToggleOn));
    }
}

/// A chip that switches something on and off, shown `on`: a click
/// switches it to the other.
pub fn toggle(response: &egui::Response, on: bool) {
    note_hover(response);
    if response.clicked() {
        let cue = if on {
            UiCue::ToggleOff
        } else {
            UiCue::ToggleOn
        };
        note(&response.ctx, |noted| noted.cues.push(cue));
    }
}

/// Take the cues the widgets noted this frame.
pub fn take_noted(ctx: &egui::Context) -> Vec<UiCue> {
    let mut cues = Vec::new();
    note(ctx, |noted| {
        cues = std::mem::take(&mut noted.cues);
        if !noted.hovered_now {
            // The pointer left: coming back is a new hover.
            noted.hovered = None;
        }
        noted.hovered_now = false;
    });
    cues
}

/// The cue of a stock widget's output event, if it has one.
pub fn stock_cue(event: &egui::output::OutputEvent) -> Option<UiCue> {
    use egui::WidgetType as W;
    use egui::output::OutputEvent as E;
    let (info, clicked) = match event {
        E::Clicked(info) => (info, true),
        E::ValueChanged(info) => (info, false),
        _ => return None,
    };
    if !info.enabled {
        return None;
    }
    match info.typ {
        // A click on a slider's track or a drag of a number box is a
        // change of its value.
        W::Slider | W::DragValue => Some(UiCue::Slider),
        W::Checkbox if clicked => Some(if info.selected == Some(false) {
            UiCue::ToggleOff
        } else {
            UiCue::ToggleOn
        }),
        W::RadioButton if clicked => Some(UiCue::ToggleOn),
        W::Button | W::SelectableLabel | W::CollapsingHeader | W::Link | W::ComboBox if clicked => {
            Some(UiCue::Click)
        }
        _ => None,
    }
}

/// A click waiting a frame for a sound of its own (see the module docs).
#[derive(Debug, Default)]
pub struct ClickHold {
    held: Option<UiCue>,
}

impl ClickHold {
    /// The sounds to ask for this frame: `cues` are the frame's cues,
    /// `own_sound` whether the game asked for a sound that replaces a
    /// click since the last frame. Hovers and slider ticks pass at once;
    /// a click waits one frame.
    pub fn frame(&mut self, cues: &[UiCue], own_sound: bool) -> Vec<SoundId> {
        let mut out: Vec<SoundId> = Vec::new();
        let push = |id: SoundId, out: &mut Vec<SoundId>| {
            // One of each a frame: several number boxes changing at once
            // are one tick.
            if !out.contains(&id) {
                out.push(id);
            }
        };
        let released = self.held.take();
        if let Some(cue) = released.filter(|_| !own_sound) {
            push(cue.sound(), &mut out);
        }
        for cue in cues {
            if !cue.is_fallback() {
                push(cue.sound(), &mut out);
            } else if !own_sound {
                // The last press of the frame is the one that is heard.
                self.held = Some(*cue);
            }
        }
        out
    }
}

/// Ask for the interface's sounds: the cues its widgets noted and the
/// stock widgets' output events. Runs after egui has ended its frame.
pub fn ui_sounds_system(
    mut contexts: Query<(&mut EguiContext, Option<&EguiOutput>), With<PrimaryEguiContext>>,
    mut requests: ResMut<Messages<PlaySound>>,
    mut cursor: Local<MessageCursor<PlaySound>>,
    mut hold: Local<ClickHold>,
) {
    let mut cues = Vec::new();
    for (mut context, output) in &mut contexts {
        cues.extend(take_noted(context.get_mut()));
        if let Some(output) = output {
            cues.extend(output.platform_output.events.iter().filter_map(stock_cue));
        }
    }
    let own_sound = cursor
        .read(&requests)
        .any(|request| replaces_click(request.id));
    for id in hold.frame(&cues, own_sound) {
        requests.write(PlaySound::new(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_waits_a_frame_and_gives_way_to_a_sound_of_its_own() {
        let click = SoundId::ButtonClick;
        // A press that makes no sound of its own: its click, a frame on.
        let mut hold = ClickHold::default();
        assert_eq!(hold.frame(&[UiCue::Click], false), []);
        assert_eq!(hold.frame(&[], false), [click]);
        assert_eq!(hold.frame(&[], false), []);
        // The press made its sound in the same frame (Run): no click.
        assert_eq!(hold.frame(&[UiCue::Click], true), []);
        assert_eq!(hold.frame(&[], false), []);
        // ... or in the next (Delete, through a message): no click.
        assert_eq!(hold.frame(&[UiCue::Click], false), []);
        assert_eq!(hold.frame(&[], true), []);
        assert_eq!(hold.frame(&[], false), []);
        // Toggles wait and give way the same.
        assert_eq!(hold.frame(&[UiCue::ToggleOff], false), []);
        assert_eq!(hold.frame(&[], false), [SoundId::ToggleOff]);
        assert_eq!(hold.frame(&[UiCue::ToggleOn], false), []);
        assert_eq!(hold.frame(&[], true), []);
        // Hovers and slider ticks do not wait, and nothing replaces them.
        assert_eq!(
            hold.frame(&[UiCue::Hover, UiCue::Slider], true),
            [SoundId::ButtonHover, SoundId::SliderTick]
        );
        // Many changes in one frame are one sound each kind.
        assert_eq!(
            hold.frame(&[UiCue::Slider, UiCue::Slider, UiCue::Slider], false),
            [SoundId::SliderTick]
        );
        // A click every frame: each plays, one frame late.
        assert_eq!(hold.frame(&[UiCue::Click], false), []);
        assert_eq!(hold.frame(&[UiCue::Click], false), [click]);
        assert_eq!(hold.frame(&[], false), [click]);
    }

    #[test]
    fn the_interfaces_own_noises_do_not_replace_a_click() {
        for id in SoundId::ALL {
            let small = [
                SoundId::ButtonClick,
                SoundId::ToggleOn,
                SoundId::ToggleOff,
                SoundId::ButtonHover,
                SoundId::MenuHover,
                SoundId::SliderTick,
            ]
            .contains(&id);
            assert_eq!(replaces_click(id), !small, "{id:?}");
        }
        for cue in [UiCue::Click, UiCue::ToggleOn, UiCue::ToggleOff] {
            assert!(cue.is_fallback() && !replaces_click(cue.sound()));
        }
        for cue in [UiCue::Hover, UiCue::Slider] {
            assert!(!cue.is_fallback() && !replaces_click(cue.sound()));
        }
    }

    #[test]
    fn stock_widgets_report_clicks_toggles_and_changes() {
        use egui::output::OutputEvent as E;
        use egui::{WidgetInfo, WidgetType as W};
        let info = |typ| WidgetInfo::labeled(typ, true, "x");
        assert_eq!(stock_cue(&E::Clicked(info(W::Button))), Some(UiCue::Click));
        assert_eq!(
            stock_cue(&E::Clicked(info(W::CollapsingHeader))),
            Some(UiCue::Click)
        );
        assert_eq!(
            stock_cue(&E::Clicked(WidgetInfo::selected(
                W::Checkbox,
                true,
                true,
                "x"
            ))),
            Some(UiCue::ToggleOn)
        );
        assert_eq!(
            stock_cue(&E::Clicked(WidgetInfo::selected(
                W::Checkbox,
                true,
                false,
                "x"
            ))),
            Some(UiCue::ToggleOff)
        );
        assert_eq!(
            stock_cue(&E::ValueChanged(WidgetInfo::slider(true, 0.5, "x"))),
            Some(UiCue::Slider)
        );
        assert_eq!(
            stock_cue(&E::ValueChanged(WidgetInfo::drag_value(true, 3.0))),
            Some(UiCue::Slider)
        );
        // A text field's change, a label, keyboard focus, a disabled
        // button: silent.
        assert_eq!(stock_cue(&E::ValueChanged(info(W::TextEdit))), None);
        assert_eq!(stock_cue(&E::Clicked(info(W::Label))), None);
        assert_eq!(stock_cue(&E::FocusGained(info(W::Button))), None);
        assert_eq!(
            stock_cue(&E::Clicked(WidgetInfo::labeled(W::Button, false, "x"))),
            None
        );
    }
}
