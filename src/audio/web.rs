//! The browser's side of the audio (wasm only).
//!
//! A page may not make sound before the player has touched it: the
//! `AudioContext` the audio backend opens at start-up begins `suspended`,
//! and stays so until `resume()` is called after a user gesture. The
//! backend calls `resume()` once, at start-up, which is too early, and
//! keeps its context to itself. So:
//!
//! * [`capture_audio_contexts`] (called first thing in `main`, before the
//!   engine's plugins open the output) wraps the page's `AudioContext`
//!   constructor in a `Proxy` that remembers every context made;
//! * [`install`] listens for the first `pointerdown`, `keydown` or
//!   `touchend` on the window and resumes the remembered contexts from
//!   inside that event (where every browser allows it); [`unlocked`] is
//!   true from then on. The player drops what is asked of it before that,
//!   so nothing queues up to burst out on the first click.
//! * the same module watches `visibilitychange`: a hidden page is muted
//!   at once through the [`LiveMix`] (frames stop on a hidden page, so the
//!   frame's focus system could not do it).

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{AudioContext, AudioContextState, Event, VisibilityState};

use super::mix::LiveMix;

static UNLOCKED: AtomicBool = AtomicBool::new(false);
static HIDDEN: AtomicBool = AtomicBool::new(false);

thread_local! {
    static CONTEXTS: RefCell<Vec<AudioContext>> = const { RefCell::new(Vec::new()) };
}

/// A pointer or key event has been seen: the page may play sound.
pub fn unlocked() -> bool {
    UNLOCKED.load(Ordering::Relaxed)
}

/// The page is hidden (another tab, a minimized window).
pub fn page_hidden() -> bool {
    HIDDEN.load(Ordering::Relaxed)
}

/// Remember every `AudioContext` the page makes from now on. Call before
/// anything opens the audio output. Does nothing where there is no
/// `AudioContext` (and logs nothing: the game is then silent).
pub fn capture_audio_contexts() {
    let Some(window) = web_sys::window() else {
        return;
    };
    for name in ["AudioContext", "webkitAudioContext"] {
        let key = JsValue::from_str(name);
        let Ok(ctor) = js_sys::Reflect::get(&window, &key) else {
            continue;
        };
        let Ok(ctor) = ctor.dyn_into::<js_sys::Function>() else {
            continue;
        };
        let construct = Closure::<dyn FnMut(JsValue, JsValue) -> Result<JsValue, JsValue>>::new(
            |target: JsValue, args: JsValue| {
                let target: js_sys::Function = target.unchecked_into();
                let args: js_sys::Array = args.unchecked_into();
                let made = js_sys::Reflect::construct(&target, &args)?;
                if let Some(ctx) = made.dyn_ref::<AudioContext>() {
                    CONTEXTS.with_borrow_mut(|all| all.push(ctx.clone()));
                    // Made after the first gesture: it may start at once.
                    if unlocked() {
                        let _ = ctx.resume();
                    }
                }
                Ok(made)
            },
        );
        let handler = js_sys::Object::new();
        let set = js_sys::Reflect::set(
            &handler,
            &JsValue::from_str("construct"),
            construct.as_ref(),
        );
        if set.is_ok() {
            let proxy = js_sys::Proxy::new(&ctor, &handler);
            let _ = js_sys::Reflect::set(&window, &key, &proxy);
        }
        construct.forget();
    }
}

fn resume_contexts() {
    CONTEXTS.with_borrow(|all| {
        for ctx in all {
            if ctx.state() != AudioContextState::Running {
                // The promise settles on its own; a refusal leaves the
                // context suspended and the next gesture tries again.
                let _ = ctx.resume();
            }
        }
    });
}

/// Listen for the gestures that unlock the audio and for the page being
/// hidden. Call once.
pub fn install(live: Arc<LiveMix>) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let on_gesture = Closure::<dyn FnMut(Event)>::new(|_: Event| {
        UNLOCKED.store(true, Ordering::Relaxed);
        resume_contexts();
    });
    let options = web_sys::AddEventListenerOptions::new();
    options.set_capture(true);
    options.set_passive(true);
    for event in ["pointerdown", "keydown", "touchend"] {
        let _ = window.add_event_listener_with_callback_and_add_event_listener_options(
            event,
            on_gesture.as_ref().unchecked_ref(),
            &options,
        );
    }
    on_gesture.forget();

    let Some(document) = window.document() else {
        return;
    };
    let watched = document.clone();
    let on_visibility = Closure::<dyn FnMut(Event)>::new(move |_: Event| {
        let hidden = watched.visibility_state() == VisibilityState::Hidden;
        HIDDEN.store(hidden, Ordering::Relaxed);
        if hidden {
            live.set_focused(false);
        }
        // Shown again: the frame's focus system restores it, with the
        // window's focus taken into account.
    });
    let _ = document.add_event_listener_with_callback(
        "visibilitychange",
        on_visibility.as_ref().unchecked_ref(),
    );
    on_visibility.forget();
}
