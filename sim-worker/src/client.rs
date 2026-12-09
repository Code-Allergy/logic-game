//! A `Worker` running the `sim-worker` binary, and a [`Client`] talking to
//! it. The page calls [`WorkerClient::pump`] once per frame: it posts what
//! the client has queued (inputs coalesced into one message) and the
//! callbacks deliver what the worker sent into the client, where the page
//! reads it.

use std::cell::{Ref, RefCell, RefMut};
use std::rc::Rc;

use js_sys::{Array, Uint8Array};
use logi_sim::wire::{BUILD_ID, Client, FromWorker, decode, encode};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{
    Blob, BlobPropertyBag, ErrorEvent, MessageEvent, Url, Worker, WorkerOptions, WorkerType,
};

/// What the page keeps of a worker.
pub struct WorkerClient {
    worker: Worker,
    client: Rc<RefCell<Client>>,
    /// Why the worker stopped (its script failed to load or it panicked
    /// into an error event), if it did.
    failure: Rc<RefCell<Option<String>>>,
    _on_message: Closure<dyn FnMut(MessageEvent)>,
    _on_error: Closure<dyn FnMut(ErrorEvent)>,
}

impl WorkerClient {
    /// Start the worker. Its files are the page's own `sim-worker.js` and
    /// `sim-worker_bg.wasm` (what trunk puts next to the page), asked for
    /// with `?v=` and the build's id so that a cache cannot serve the
    /// files of another deploy (they have no hash in their names). The
    /// worker is a module script made on the spot, because a loader file
    /// would pass no query on to the files it imports.
    pub fn spawn() -> Result<Self, String> {
        let base = web_sys::window()
            .ok_or("no window")?
            .location()
            .href()
            .map_err(describe)?;
        let url = |file: &str| -> Result<String, String> {
            let u =
                Url::new_with_base(&format!("./{file}?v={BUILD_ID}"), &base).map_err(describe)?;
            Ok(u.href())
        };
        let (js, wasm) = (url("sim-worker.js")?, url("sim-worker_bg.wasm")?);
        let source = format!("import init from {js:?}; await init({wasm:?});");
        let parts = Array::of1(&source.into());
        let opts = BlobPropertyBag::new();
        opts.set_type("text/javascript");
        let blob = Blob::new_with_str_sequence_and_options(&parts, &opts).map_err(describe)?;
        let blob_url = Url::create_object_url_with_blob(&blob).map_err(describe)?;
        let worker_opts = WorkerOptions::new();
        worker_opts.set_type(WorkerType::Module);
        let worker = Worker::new_with_options(&blob_url, &worker_opts).map_err(describe);
        let _ = Url::revoke_object_url(&blob_url);
        let worker = worker?;
        let client = Rc::new(RefCell::new(Client::new()));
        let failure = Rc::new(RefCell::new(None));

        let c = Rc::clone(&client);
        let on_message = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
            let bytes = Uint8Array::new(&e.data()).to_vec();
            match decode::<FromWorker>(&bytes) {
                Ok(m) => c.borrow_mut().receive(m),
                Err(err) => {
                    // Another build's worker speaks another format.
                    web_sys::console::warn_1(&format!("bad worker message: {err}").into());
                    c.borrow_mut()
                        .mark_incompatible(format!("its messages do not decode ({err})"));
                }
            }
        });
        worker.set_onmessage(Some(on_message.as_ref().unchecked_ref()));

        let f = Rc::clone(&failure);
        let on_error = Closure::<dyn FnMut(ErrorEvent)>::new(move |e: ErrorEvent| {
            *f.borrow_mut() = Some(format!("{} ({}:{})", e.message(), e.filename(), e.lineno()));
        });
        worker.set_onerror(Some(on_error.as_ref().unchecked_ref()));

        Ok(WorkerClient {
            worker,
            client,
            failure,
            _on_message: on_message,
            _on_error: on_error,
        })
    }

    /// Post the messages the client has queued.
    pub fn pump(&self) {
        let out = self.client.borrow_mut().take_outgoing();
        for m in out {
            let bytes = encode(&m);
            let array = Uint8Array::from(bytes.as_slice());
            let buffer = array.buffer();
            let _ = self
                .worker
                .post_message_with_transfer(&buffer, &Array::of1(&buffer));
        }
    }

    pub fn client(&self) -> Ref<'_, Client> {
        self.client.borrow()
    }

    pub fn client_mut(&self) -> RefMut<'_, Client> {
        self.client.borrow_mut()
    }

    /// Why the worker is unusable, if it is.
    pub fn failure(&self) -> Option<String> {
        self.failure.borrow().clone()
    }
}

impl Drop for WorkerClient {
    fn drop(&mut self) {
        self.worker.terminate();
    }
}

fn describe(e: JsValue) -> String {
    e.dyn_ref::<js_sys::Error>()
        .map(|e| String::from(e.message()))
        .or_else(|| e.as_string())
        .unwrap_or_else(|| format!("{e:?}"))
}
