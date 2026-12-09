//! The browser's side of the audio (wasm only).
//!
//! A page may not make sound before the player has touched it: the
//! `AudioContext` the audio backend opens at start-up begins `suspended`,
//! and stays so until `resume()` is called after a user gesture. The
//! backend calls `resume()` once, at start-up, which is too early, and
//! keeps its context to itself. So:
//!
//! * [`capture_audio_contexts`] (called first thing in `main`, before the
//!   engine's plugins open the output) remembers every context the page
//!   uses. The constructor cannot be wrapped from here (the generated
//!   bindings take `AudioContext` once, when their module loads, before
//!   any Rust runs), so the methods are: `resume` and `createBuffer` on
//!   the prototypes are replaced by `Proxy`s that note which context they
//!   were called on and then call the original. The backend calls both as
//!   it opens its stream.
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
    static WATCHED: RefCell<Vec<(JsValue, &'static str)>> = const { RefCell::new(Vec::new()) };
}

/// A pointer or key event has been seen: the page may play sound.
pub fn unlocked() -> bool {
    UNLOCKED.load(Ordering::Relaxed)
}

/// The page is hidden (another tab, a minimized window).
pub fn page_hidden() -> bool {
    HIDDEN.load(Ordering::Relaxed)
}

fn remember(ctx: &AudioContext) {
    CONTEXTS.with_borrow_mut(|all| {
        if !all.iter().any(|known| js_sys::Object::is(known, ctx)) {
            all.push(ctx.clone());
        }
    });
}

/// Replace method `name` of `prototype` by a `Proxy` of it that remembers
/// the `AudioContext` it is called on, then calls the original.
fn watch_method(prototype: &JsValue, name: &str) {
    let key = JsValue::from_str(name);
    let Ok(original) = js_sys::Reflect::get(prototype, &key) else {
        return;
    };
    let Ok(original) = original.dyn_into::<js_sys::Function>() else {
        return;
    };
    let apply = Closure::<dyn FnMut(JsValue, JsValue, JsValue) -> Result<JsValue, JsValue>>::new(
        |target: JsValue, this: JsValue, args: JsValue| {
            if let Some(ctx) = this.dyn_ref::<AudioContext>() {
                remember(ctx);
            }
            let target: js_sys::Function = target.unchecked_into();
            let args: js_sys::Array = args.unchecked_into();
            js_sys::Reflect::apply(&target, &this, &args)
        },
    );
    let handler = js_sys::Object::new();
    if js_sys::Reflect::set(&handler, &JsValue::from_str("apply"), apply.as_ref()).is_ok() {
        let proxy = js_sys::Proxy::new(&original, &handler);
        let _ = js_sys::Reflect::set(prototype, &key, &proxy);
    }
    apply.forget();
}

/// How many periods before the end of a buffer the backend refills it
/// (0 = as cpal does, when it ends; at most 1). `window.__gqEarly`
/// overrides it, for measuring.
const REFILL_EARLY: f64 = 1.0;

/// Give the backend's buffers more lead against main-thread stalls
/// (`web_early.js`, docs/audio.md "Stalls on the web").
fn refill_early() {
    let source = include_str!("web_early.js").replace("@EARLY@", &REFILL_EARLY.to_string());
    let _ = js_sys::Function::new_no_args(&source).call0(&JsValue::NULL);
}

/// Remember every `AudioContext` the page uses from now on. Call before
/// anything opens the audio output. Does nothing where there is no
/// `AudioContext` (and logs nothing: the game is then silent).
pub fn capture_audio_contexts() {
    refill_early();
    let Some(window) = web_sys::window() else {
        return;
    };
    for (class, method) in [
        ("AudioContext", "resume"),
        ("webkitAudioContext", "resume"),
        ("BaseAudioContext", "createBuffer"),
    ] {
        let Ok(ctor) = js_sys::Reflect::get(&window, &JsValue::from_str(class)) else {
            continue;
        };
        let Ok(prototype) = js_sys::Reflect::get(&ctor, &JsValue::from_str("prototype")) else {
            continue;
        };
        // The same prototype under two names (the prefixed alias): once
        // is enough.
        let watched = WATCHED.with_borrow(|w| {
            w.iter()
                .any(|(p, m)| *m == method && js_sys::Object::is(p, &prototype))
        });
        if prototype.is_object() && !watched {
            watch_method(&prototype, method);
            WATCHED.with_borrow_mut(|w| w.push((prototype, method)));
        }
    }
}

fn resume_contexts() {
    // A copy of the list: `resume` is one of the watched methods, so the
    // call comes back into `remember` while this runs.
    let contexts = CONTEXTS.with_borrow(Vec::clone);
    for ctx in contexts {
        if ctx.state() != AudioContextState::Running {
            // The promise settles on its own; a refusal leaves the
            // context suspended and the next gesture tries again.
            let _ = ctx.resume();
        }
    }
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
