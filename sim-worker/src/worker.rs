//! The worker's shell: moves bytes between the page and a [`SimHost`], and
//! schedules its batches.
//!
//! A worker handles `onmessage` only when its event loop is free, and a
//! microtask yield does not free it, so the tick loop yields through a
//! `MessageChannel` (a macrotask without `setTimeout`'s 4 ms clamp). A
//! batch is a few milliseconds, so a message waits that long at most.
//! Idle (paused, or a paced rate that has caught up) it sleeps with
//! `setTimeout` for as long as the host says, or until a message arrives.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use js_sys::{Array, Uint8Array};
use logi_sim::compile::Options;
use logi_sim::sim::SimOptions;
use logi_sim::wire::{BUILD_ID, FromWorker, PROTOCOL_VERSION, SimHost, ToWorker, decode, encode};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{DedicatedWorkerGlobalScope, MessageChannel, MessageEvent, MessagePort};

/// One batch of ticks: long enough to amortise the yield, short enough
/// for a message to wait only a few milliseconds.
const BATCH: Duration = Duration::from_millis(4);

/// A callback made after the objects that call it.
type Callback = Rc<RefCell<Option<Closure<dyn FnMut()>>>>;

struct Shell {
    host: SimHost,
    scope: DedicatedWorkerGlobalScope,
    /// Posting to this runs the next batch.
    next: MessagePort,
    /// A batch is queued on the channel.
    queued: bool,
    /// A `setTimeout` wake-up is pending.
    timer: Option<i32>,
    origin_ms: f64,
}

impl Shell {
    /// Queue a batch (once).
    fn schedule(&mut self) {
        if !self.queued {
            self.queued = true;
            let _ = self.next.post_message(&JsValue::NULL);
        }
    }

    fn post(&self, msg: &FromWorker) {
        let bytes = encode(msg);
        let array = Uint8Array::from(bytes.as_slice());
        let buffer = array.buffer();
        let transfer = Array::of1(&buffer);
        let _ = self.scope.post_message_with_transfer(&buffer, &transfer);
    }
}

pub fn start() {
    std::panic::set_hook(Box::new(|info| {
        web_sys::console::error_1(&format!("sim-worker panicked: {info}").into());
    }));
    let scope: DedicatedWorkerGlobalScope = js_sys::global().unchecked_into();
    let channel = MessageChannel::new().expect("MessageChannel");
    let origin_ms = scope.performance().map_or(0.0, |p| p.now());

    let sim_options = SimOptions::interactive();
    let jit = sim_options.jit;
    let shell = Rc::new(RefCell::new(Shell {
        host: SimHost::new(Options::debug(), sim_options),
        scope: scope.clone(),
        next: channel.port2(),
        queued: false,
        timer: None,
        origin_ms,
    }));

    // The loop: one batch per message on the channel.
    let s = Rc::clone(&shell);
    let timer_cb: Callback = Rc::new(RefCell::new(None));
    let tick = {
        let timer_cb = Rc::clone(&timer_cb);
        Closure::<dyn FnMut()>::new(move || {
            let mut sh = s.borrow_mut();
            sh.queued = false;
            if let Some(t) = sh.timer.take() {
                sh.scope.clear_timeout_with_handle(t);
            }
            let origin = sh.origin_ms;
            let scope = sh.scope.clone();
            let clock = move || {
                let ms = scope.performance().map_or(0.0, |p| p.now());
                Duration::from_secs_f64(((ms - origin) / 1000.0).max(0.0))
            };
            sh.host.run_batch(BATCH, &clock);
            for m in sh.host.drain() {
                sh.post(&m);
            }
            match sh.host.wait_hint(&clock) {
                None => {}
                Some(d) if d.is_zero() => sh.schedule(),
                Some(d) => {
                    // Sleep until the hint, or until a message wakes us.
                    let cb = timer_cb.borrow();
                    let cb = cb.as_ref().expect("timer callback");
                    let ms = (d.as_secs_f64() * 1000.0).ceil() as i32;
                    sh.timer = sh
                        .scope
                        .set_timeout_with_callback_and_timeout_and_arguments_0(
                            cb.as_ref().unchecked_ref(),
                            ms,
                        )
                        .ok();
                }
            }
        })
    };
    channel
        .port1()
        .set_onmessage(Some(tick.as_ref().unchecked_ref()));
    tick.forget();
    // The timer's callback runs a batch through the channel as well.
    let s = Rc::clone(&shell);
    *timer_cb.borrow_mut() = Some(Closure::new(move || {
        let mut sh = s.borrow_mut();
        sh.timer = None;
        sh.schedule();
    }));
    std::mem::forget(timer_cb);

    // Messages from the page.
    let s = Rc::clone(&shell);
    let received = Cell::new(0u64);
    let on_message = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
        let bytes = Uint8Array::new(&e.data()).to_vec();
        received.set(received.get() + 1);
        match decode::<ToWorker>(&bytes) {
            Ok(m) => {
                let mut sh = s.borrow_mut();
                sh.host.push(m);
                sh.schedule();
            }
            Err(err) => {
                web_sys::console::error_1(&format!("sim-worker: bad message: {err}").into())
            }
        }
    });
    scope.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
    on_message.forget();

    shell.borrow().post(&FromWorker::Ready {
        jit,
        version: PROTOCOL_VERSION,
        build: BUILD_ID.to_string(),
    });
}
