//! Small text values by key, for the settings and the demo progress in the
//! web build: the page's localStorage (synchronous, a few MiB for the
//! site, which these few hundred bytes never come near).
//!
//! Natively the game keeps these in files; there the values live in a map
//! in the process, for the tests of the code that uses them.

/// Where a small record (the settings, the demo progress) is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// A file (native builds).
    File(std::path::PathBuf),
    /// A key of [`get`] and [`set`] (the web build's localStorage).
    Key(String),
}

/// The value under `key`, if any. An error when the storage cannot be
/// used (blocked by the browser).
pub fn get(key: &str) -> Result<Option<String>, String> {
    imp::get(key)
}

/// Keep `value` under `key`. An error when the storage cannot be used or
/// is full.
pub fn set(key: &str, value: &str) -> Result<(), String> {
    imp::set(key, value)
}

#[cfg(target_arch = "wasm32")]
mod imp {
    pub use crate::storage::web::{local_get as get, local_set as set};
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};

    fn map() -> std::sync::MutexGuard<'static, HashMap<String, String>> {
        static MAP: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
        MAP.get_or_init(Default::default)
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    pub fn get(key: &str) -> Result<Option<String>, String> {
        Ok(map().get(key).cloned())
    }

    pub fn set(key: &str, value: &str) -> Result<(), String> {
        map().insert(key.to_string(), value.to_string());
        Ok(())
    }
}
