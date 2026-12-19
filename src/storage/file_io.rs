//! Files the player saves or picks through the browser: a download (a Blob
//! and a link clicked for it) and a file chooser (`<input type=file>`).
//!
//! Picking a file is asynchronous: [`pick_file`] opens the chooser, and
//! the file's bytes arrive in a later frame, through [`take_picked`], under
//! the `purpose` the request named. Anything that reads files the player
//! picks (a workspace to import, a cartridge ROM) can share this: each
//! takes only its own purpose.
//!
//! Natively the game has its files in the data folder and no file
//! dialogs: [`AVAILABLE`] is false and the calls return an error.

use std::sync::Mutex;

/// Whether downloads and the file chooser work in this build.
pub const AVAILABLE: bool = cfg!(target_arch = "wasm32");

/// A file the player picked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickedFile {
    /// Its name, without a path.
    pub name: String,
    pub bytes: Vec<u8>,
}

static PICKED: Mutex<Vec<(String, Result<PickedFile, String>)>> = Mutex::new(Vec::new());

/// Offer `bytes` to the player as a file named `file_name` (a download).
pub fn download(file_name: &str, mime: &str, bytes: &[u8]) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    {
        crate::storage::web::download(file_name, mime, bytes)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (file_name, mime, bytes);
        Err("Downloads are only offered in the web version.".into())
    }
}

/// Open the browser's file chooser for one file (`accept`: the input's
/// `accept` list, e.g. `".json,application/json"`). Call it from the frame
/// of a click: browsers open choosers only shortly after one. The file
/// arrives through [`take_picked`] with `purpose`.
pub fn pick_file(purpose: &str, accept: &str) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    {
        crate::storage::web::pick_file(purpose, accept)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (purpose, accept);
        Err("The file chooser is only offered in the web version.".into())
    }
}

/// Hand a picked file (or the error reading it) to [`take_picked`].
pub fn deliver(purpose: &str, file: Result<PickedFile, String>) {
    PICKED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push((purpose.to_string(), file));
}

/// The files picked for `purpose` since the last call, in order.
pub fn take_picked(purpose: &str) -> Vec<Result<PickedFile, String>> {
    let mut picked = PICKED.lock().unwrap_or_else(|e| e.into_inner());
    let (mine, others): (Vec<_>, Vec<_>) = picked.drain(..).partition(|(p, _)| p == purpose);
    *picked = others;
    mine.into_iter().map(|(_, file)| file).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picked_files_go_to_their_purpose_only() {
        let file = |name: &str| {
            Ok(PickedFile {
                name: name.into(),
                bytes: vec![1, 2],
            })
        };
        deliver("test-a", file("one.json"));
        deliver("test-b", file("cart.nes"));
        deliver("test-a", Err("unreadable".into()));
        let a = take_picked("test-a");
        assert_eq!(a.len(), 2);
        assert_eq!(a[0].as_ref().unwrap().name, "one.json");
        assert!(a[1].is_err());
        assert!(take_picked("test-a").is_empty());
        assert_eq!(take_picked("test-b").len(), 1);
    }
}
