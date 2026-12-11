//! The browser side of [`crate::storage`]: IndexedDB for the workspaces,
//! localStorage for small values, downloads and the file chooser, and the
//! page lifecycle events that save the open workspace when the page is
//! hidden or closed.
//!
//! Every callback here runs on the page's one thread, outside the Bevy
//! frame: it only touches the shared [`SharedSlots`] (behind their lock),
//! the picked-file queue and the page-hide state, which the frame reads.

use std::cell::RefCell;

use bevy::log::{info, warn};
use js_sys::{Array, Object, Reflect, Uint8Array};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{
    BeforeUnloadEvent, Blob, BlobPropertyBag, DomException, Event, HtmlAnchorElement,
    HtmlInputElement, IdbDatabase, IdbTransaction, IdbTransactionMode, Url, VisibilityState,
};

use super::file_io::{self, PickedFile};
use super::slots::{Persist, SharedSlots, Slot, Started};

const DB_NAME: &str = "gatequest";
const DB_VERSION: u32 = 1;
const STORE: &str = "workspaces";

thread_local! {
    /// The open database, once IndexedDB has opened it.
    static DB: RefCell<Option<IdbDatabase>> = const { RefCell::new(None) };
}

fn window() -> Result<web_sys::Window, String> {
    web_sys::window().ok_or_else(|| "the page has no window".to_string())
}

fn describe_dom(e: &DomException) -> String {
    match e.name().as_str() {
        "QuotaExceededError" => {
            "the browser's storage for this site is full (QuotaExceededError)".to_string()
        }
        "SecurityError" => "the browser blocks storage for this site (SecurityError)".to_string(),
        name => format!("{name}: {}", e.message()),
    }
}

fn describe(value: &JsValue) -> String {
    if let Some(e) = value.dyn_ref::<DomException>() {
        return describe_dom(e);
    }
    if let Some(e) = value.dyn_ref::<js_sys::Error>() {
        return String::from(e.message());
    }
    value.as_string().unwrap_or_else(|| format!("{value:?}"))
}

fn tx_error(tx: &IdbTransaction) -> String {
    tx.error().map_or_else(
        || "the browser aborted the write".to_string(),
        |e| describe_dom(&e),
    )
}

// ─────────────────────────────────────────────────────────────────────────────
// IndexedDB
// ─────────────────────────────────────────────────────────────────────────────

/// Open the database and read every workspace into `slots`; on any
/// failure the slots become unavailable, with the reason.
pub fn open_workspaces(slots: SharedSlots) {
    if let Err(reason) = try_open(slots.clone()) {
        warn!("Browser storage is not available: {reason}");
        slots.lock().unavailable(reason);
    }
}

fn try_open(slots: SharedSlots) -> Result<(), String> {
    let factory = window()?
        .indexed_db()
        .map_err(|e| describe(&e))?
        .ok_or("this browser has no IndexedDB")?;
    let request = factory
        .open_with_u32(DB_NAME, DB_VERSION)
        .map_err(|e| describe(&e))?;

    let upgrading = request.clone();
    let on_upgrade = Closure::once_into_js(move |_: Event| {
        if let Ok(db) = upgrading.result() {
            let db: IdbDatabase = db.unchecked_into();
            // Version 1: the first open makes the one store.
            if let Err(e) = db.create_object_store(STORE) {
                warn!("Cannot create the workspace store: {}", describe(&e));
            }
        }
    });
    request.set_onupgradeneeded(Some(on_upgrade.unchecked_ref()));

    // One function for both outcomes: a `once` closure is freed when it
    // runs, and exactly one of `success` and `error` fires.
    let opened = request.clone();
    let on_outcome = Closure::once_into_js(move |event: Event| {
        if event.type_() == "error" {
            let reason = match opened.error() {
                Ok(Some(e)) => describe_dom(&e),
                _ => "the browser could not open its database".to_string(),
            };
            warn!("Browser storage is not available: {reason}");
            slots.lock().unavailable(reason);
            return;
        }
        let read_slots = slots.clone();
        let result = opened.result().map_err(|e| describe(&e)).and_then(|db| {
            let db: IdbDatabase = db.unchecked_into();
            read_all(&db, read_slots.clone())?;
            DB.with(|cell| *cell.borrow_mut() = Some(db));
            Ok(())
        });
        if let Err(reason) = result {
            warn!("Cannot read browser storage: {reason}");
            read_slots.lock().unavailable(reason);
        }
    });
    request.set_onsuccess(Some(on_outcome.unchecked_ref()));
    request.set_onerror(Some(on_outcome.unchecked_ref()));
    Ok(())
}

/// Read every record into `slots` (in one read-only transaction).
fn read_all(db: &IdbDatabase, slots: SharedSlots) -> Result<(), String> {
    let tx = db.transaction_with_str(STORE).map_err(|e| describe(&e))?;
    let store = tx.object_store(STORE).map_err(|e| describe(&e))?;
    let keys = store.get_all_keys().map_err(|e| describe(&e))?;
    let values = store.get_all().map_err(|e| describe(&e))?;
    // One function for both outcomes (see `try_open`).
    let finished = tx.clone();
    let on_outcome = Closure::once_into_js(move |event: Event| {
        if event.type_() != "complete" {
            slots.lock().unavailable(tx_error(&finished));
            return;
        }
        let array = |r: &web_sys::IdbRequest| {
            r.result()
                .map(|v| Array::from(&v))
                .unwrap_or_else(|_| Array::new())
        };
        let (keys, values) = (array(&keys), array(&values));
        let field = |v: &JsValue, name: &str| {
            Reflect::get(v, &JsValue::from_str(name))
                .ok()
                .and_then(|f| f.as_string())
        };
        let mut entries = Vec::new();
        for (key, value) in keys.iter().zip(values.iter()) {
            let Some(key) = key.as_string() else { continue };
            match (field(&value, "name"), field(&value, "text")) {
                (Some(name), Some(text)) => entries.push((
                    key,
                    Slot {
                        name,
                        text: text.into(),
                    },
                )),
                _ => warn!("Skipping an unreadable workspace record \"{key}\""),
            }
        }
        info!(
            "Browser storage: {} saved workspace(s) read from IndexedDB",
            entries.len()
        );
        slots.lock().loaded(entries);
    });
    tx.set_oncomplete(Some(on_outcome.unchecked_ref()));
    tx.set_onabort(Some(on_outcome.unchecked_ref()));
    Ok(())
}

/// Writes to IndexedDB: one read-write transaction per save or delete,
/// whose `complete` or `abort` (a full disk aborts it with
/// `QuotaExceededError`) reports back to the player's slots.
#[derive(Debug, Default)]
pub struct IdbPersist;

impl Persist for IdbPersist {
    fn start(&mut self, seq: u64, key: &str, slot: Option<&Slot>) -> Started {
        static ASKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if slot.is_some() && !ASKED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            request_persistence();
        }
        match write(seq, key, slot) {
            Ok(()) => Started::Pending,
            Err(e) => Started::Done(Err(e)),
        }
    }
}

fn finish(seq: u64, result: Result<(), String>) {
    if let Err(e) = &result {
        warn!("A write to browser storage failed: {e}");
    }
    super::player_slots().lock().finish(seq, result);
}

fn write(seq: u64, key: &str, slot: Option<&Slot>) -> Result<(), String> {
    DB.with(|db| {
        let db = db.borrow();
        let db = db.as_ref().ok_or("the database is not open")?;
        let tx = db
            .transaction_with_str_and_mode(STORE, IdbTransactionMode::Readwrite)
            .map_err(|e| describe(&e))?;
        let store = tx.object_store(STORE).map_err(|e| describe(&e))?;
        let key = JsValue::from_str(key);
        match slot {
            Some(slot) => {
                let record = Object::new();
                let set = |field: &str, value: &str| {
                    Reflect::set(
                        &record,
                        &JsValue::from_str(field),
                        &JsValue::from_str(value),
                    )
                };
                set("name", &slot.name).map_err(|e| describe(&e))?;
                set("text", &slot.text).map_err(|e| describe(&e))?;
                store
                    .put_with_key(&record, &key)
                    .map_err(|e| describe(&e))?;
            }
            None => {
                store.delete(&key).map_err(|e| describe(&e))?;
            }
        }
        // One function for both outcomes: exactly one of `complete` and
        // `abort` fires, and a `once` closure is freed when it runs (two
        // closures would leak the one never called, with the transaction).
        let finished = tx.clone();
        let on_outcome = Closure::once_into_js(move |event: Event| {
            if event.type_() == "complete" {
                finish(seq, Ok(()));
            } else {
                finish(seq, Err(tx_error(&finished)));
            }
        });
        tx.set_oncomplete(Some(on_outcome.unchecked_ref()));
        tx.set_onabort(Some(on_outcome.unchecked_ref()));
        Ok(())
    })
}

/// Ask the browser to keep the site's storage under pressure (best effort;
/// browsers may grant it silently, ask, or refuse).
pub fn request_persistence() {
    if let Ok(window) = window()
        && let Ok(storage) = Reflect::get(&window.navigator(), &JsValue::from_str("storage"))
        && !storage.is_undefined()
    {
        let storage: web_sys::StorageManager = storage.unchecked_into();
        let _ = storage.persist();
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// localStorage
// ─────────────────────────────────────────────────────────────────────────────

fn local_storage() -> Result<web_sys::Storage, String> {
    window()?
        .local_storage()
        .map_err(|e| describe(&e))?
        .ok_or_else(|| "this browser has no localStorage".to_string())
}

pub fn local_get(key: &str) -> Result<Option<String>, String> {
    local_storage()?.get_item(key).map_err(|e| describe(&e))
}

pub fn local_set(key: &str, value: &str) -> Result<(), String> {
    local_storage()?
        .set_item(key, value)
        .map_err(|e| describe(&e))
}

// ─────────────────────────────────────────────────────────────────────────────
// Files
// ─────────────────────────────────────────────────────────────────────────────

pub fn download(file_name: &str, mime: &str, bytes: &[u8]) -> Result<(), String> {
    let window = window()?;
    let document = window.document().ok_or("the page has no document")?;
    let body = document.body().ok_or("the page has no body")?;
    let parts = Array::of1(&Uint8Array::from(bytes));
    let options = BlobPropertyBag::new();
    options.set_type(mime);
    let blob =
        Blob::new_with_u8_array_sequence_and_options(&parts, &options).map_err(|e| describe(&e))?;
    let url = Url::create_object_url_with_blob(&blob).map_err(|e| describe(&e))?;
    let link: HtmlAnchorElement = document
        .create_element("a")
        .map_err(|e| describe(&e))?
        .unchecked_into();
    link.set_href(&url);
    link.set_download(file_name);
    let _ = link.set_attribute("style", "display:none");
    body.append_child(&link).map_err(|e| describe(&e))?;
    link.click();
    link.remove();
    // The download reads the URL after this returns: revoke it later.
    let revoke = Closure::once_into_js(move || {
        let _ = Url::revoke_object_url(&url);
    });
    let _ = window
        .set_timeout_with_callback_and_timeout_and_arguments_0(revoke.unchecked_ref(), 60_000);
    Ok(())
}

pub fn pick_file(purpose: &str, accept: &str) -> Result<(), String> {
    let document = window()?.document().ok_or("the page has no document")?;
    let body = document.body().ok_or("the page has no body")?;
    let input: HtmlInputElement = document
        .create_element("input")
        .map_err(|e| describe(&e))?
        .unchecked_into();
    input.set_type("file");
    input.set_accept(accept);
    let _ = input.set_attribute("style", "display:none");
    body.append_child(&input).map_err(|e| describe(&e))?;

    let purpose = purpose.to_string();
    let chosen = input.clone();
    // One function for `change` and `cancel` (one of them fires), freed
    // when it runs.
    let on_outcome = Closure::once_into_js(move |event: Event| {
        let file = (event.type_() == "change")
            .then(|| chosen.files().and_then(|files| files.get(0)))
            .flatten();
        chosen.remove();
        let Some(file) = file else { return };
        let name = file.name();
        // And one for the read's outcome, given to `then` as both
        // handlers: the buffer, or the error.
        let on_read = Closure::once_into_js(move |value: JsValue| {
            let file = if value.is_instance_of::<js_sys::ArrayBuffer>() {
                Ok(PickedFile {
                    name,
                    bytes: Uint8Array::new(&value).to_vec(),
                })
            } else {
                Err(describe(&value))
            };
            file_io::deliver(&purpose, file);
        });
        let promise = file.array_buffer();
        let then = Reflect::get(&promise, &JsValue::from_str("then"))
            .ok()
            .and_then(|f| f.dyn_into::<js_sys::Function>().ok());
        if let Some(then) = then {
            let _ = then.call2(&promise, &on_read, &on_read);
        }
    });
    input.set_onchange(Some(on_outcome.unchecked_ref()));
    let _ = input.add_event_listener_with_callback("cancel", on_outcome.unchecked_ref());
    input.click();
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// Page lifecycle
// ─────────────────────────────────────────────────────────────────────────────

/// Save the open workspace when the page is hidden (another tab, the
/// window minimized, the page closing: the last moment a page is sure to
/// run), and ask before the page is left while edits could not be saved.
pub fn install_page_hooks() {
    let Ok(window) = window() else { return };
    let Some(document) = window.document() else {
        return;
    };
    let hidden = document.clone();
    let on_visibility = Closure::<dyn FnMut(Event)>::new(move |_: Event| {
        if hidden.visibility_state() == VisibilityState::Hidden {
            crate::editor::hide_save::on_page_hidden();
        }
    });
    let _ = document.add_event_listener_with_callback(
        "visibilitychange",
        on_visibility.as_ref().unchecked_ref(),
    );
    on_visibility.forget();

    let on_pagehide = Closure::<dyn FnMut(Event)>::new(|_: Event| {
        crate::editor::hide_save::on_page_hidden();
    });
    let _ =
        window.add_event_listener_with_callback("pagehide", on_pagehide.as_ref().unchecked_ref());
    on_pagehide.forget();

    let on_before_unload = Closure::<dyn FnMut(BeforeUnloadEvent)>::new(|e: BeforeUnloadEvent| {
        if crate::editor::hide_save::on_before_unload() {
            // The browser asks "Leave site?" (its own words).
            e.prevent_default();
            e.set_return_value("Changes you made may not be saved.");
        }
    });
    let _ = window.add_event_listener_with_callback(
        "beforeunload",
        on_before_unload.as_ref().unchecked_ref(),
    );
    on_before_unload.forget();
}
