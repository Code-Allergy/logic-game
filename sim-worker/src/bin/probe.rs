//! A page that drives the worker with the wire protocol and reports what
//! it measures in `window.result` (docs/web-worker-plan.md, milestones M0
//! and M1): ticks per second as the page sees them, frames per second, and
//! whether the JIT runs. Build it with trunk (`sim-worker/spike`).

#[cfg(target_arch = "wasm32")]
fn main() {
    probe::run();
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {}

#[cfg(target_arch = "wasm32")]
mod probe {
    use std::cell::RefCell;
    use std::rc::Rc;

    use logi_sim::engine::{Probe, Rate};
    use logi_sim::testkit::fixtures;
    use sim_worker::client::WorkerClient;
    use wasm_bindgen::JsCast;
    use wasm_bindgen::prelude::*;

    type Callback = Rc<RefCell<Option<Closure<dyn FnMut()>>>>;

    fn set(o: &js_sys::Object, k: &str, v: JsValue) {
        let _ = js_sys::Reflect::set(o, &k.into(), &v);
    }

    fn now() -> f64 {
        web_sys::window().unwrap().performance().unwrap().now()
    }

    pub fn run() {
        std::panic::set_hook(Box::new(|i| {
            web_sys::console::error_1(&format!("probe panicked: {i}").into());
        }));
        let wc = Rc::new(WorkerClient::spawn().expect("worker"));
        let design = fixtures::counter(32);
        let probes: Vec<Probe> = {
            let root = design.root_def();
            root.nodes
                .iter()
                .flat_map(|(_, n)| n.outputs.iter().map(|&net| Probe { path: vec![], net }))
                .collect()
        };
        let en = design.root_def().inputs[0];
        {
            let mut c = wc.client_mut();
            c.load(&design, 1);
            c.set_probes(probes, vec![], vec![]);
            c.set_input(en, 1);
            c.set_rate(Rate::Unlimited);
        }

        // Per second: ticks and frames seen.
        let state = Rc::new(RefCell::new((
            now(),
            0u64,
            0u64,
            Vec::<f64>::new(),
            Vec::<f64>::new(),
        )));
        let frames = Rc::new(RefCell::new(0u64));
        let tick_cb: Callback = Rc::new(RefCell::new(None));
        let (wc2, state2, tcb2) = (Rc::clone(&wc), Rc::clone(&state), Rc::clone(&tick_cb));
        let mut last_seen_tick = 0u64;
        *tick_cb.borrow_mut() = Some(Closure::new(move || {
            let t = now();
            wc2.pump();
            let (tick, rev, ready) = {
                let c = wc2.client();
                (c.frame().tick, c.revision(), c.ready())
            };
            while let Some(e) = wc2.client_mut().try_event() {
                web_sys::console::log_1(&format!("event: {e:?}").into());
            }
            if tick != last_seen_tick {
                *frames.borrow_mut() += 1;
                last_seen_tick = tick;
            }
            let mut s = state2.borrow_mut();
            if t - s.0 >= 1000.0 {
                let dt = (t - s.0) / 1000.0;
                let rate = (tick - s.1) as f64 / dt;
                let fps = (*frames.borrow() - s.2) as f64 / dt;
                s.3.push(rate);
                s.4.push(fps);
                s.0 = t;
                s.1 = tick;
                s.2 = *frames.borrow();
                let o = js_sys::Object::new();
                set(&o, "ticks", (tick as f64).into());
                set(&o, "revision", (rev as f64).into());
                set(&o, "ready", ready.map_or(JsValue::NULL, JsValue::from_bool));
                set(&o, "build", logi_sim::wire::BUILD_ID.into());
                set(
                    &o,
                    "incompatible",
                    wc2.client()
                        .incompatible()
                        .map_or(JsValue::NULL, |f| f.into()),
                );
                set(
                    &o,
                    "failure",
                    wc2.failure().map_or(JsValue::NULL, |f| f.into()),
                );
                set(
                    &o,
                    "rates",
                    s.3.iter()
                        .map(|&r| JsValue::from_f64(r))
                        .collect::<js_sys::Array>()
                        .into(),
                );
                set(
                    &o,
                    "framesPerSecond",
                    s.4.iter()
                        .map(|&r| JsValue::from_f64(r))
                        .collect::<js_sys::Array>()
                        .into(),
                );
                let _ = js_sys::Reflect::set(&js_sys::global(), &"result".into(), &o);
            }
            let w = web_sys::window().unwrap();
            let _ =
                w.request_animation_frame(tcb2.borrow().as_ref().unwrap().as_ref().unchecked_ref());
        }));
        let w = web_sys::window().unwrap();
        let _ =
            w.request_animation_frame(tick_cb.borrow().as_ref().unwrap().as_ref().unchecked_ref());
        std::mem::forget(tick_cb);
        std::mem::forget(wc);
    }
}
