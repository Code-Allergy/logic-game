//! Where the player's things are kept, behind the stores the game uses.
//!
//! Natively everything is a file in the player's data folder
//! ([`crate::editor::workspace::WorkspaceStore`], the settings and the demo
//! progress). The web build has no file system, so there:
//!
//! - **workspaces** go to IndexedDB (database `gatequest`, object store
//!   `workspaces`, one record `{name, text}` per workspace keyed by
//!   [`crate::editor::workspace::name_key`]). A workspace is a manifest of
//!   up to a few MiB (the NES is several hundred KiB, more with a ROM
//!   inserted), and IndexedDB has room for that where localStorage (about
//!   5 MiB for the whole site, strings only, blocking) does not; OPFS has
//!   the room too but writes from the page's main thread only through
//!   `createWritable`, which some browsers lack. IndexedDB is asynchronous:
//!   the game reads it once at start-up into an in-memory mirror
//!   ([`slots::Slots`]) and every save updates the mirror at once and
//!   writes behind; failed writes come back as messages
//!   ([`slots::WriteFailure`]), see [`storage_status_system`].
//! - **settings and demo progress** (a few hundred bytes each) go to
//!   localStorage ([`kv`]): synchronous, so they load before the first
//!   frame, like the files they replace.
//! - **export and import** of a workspace as a `.json` file ([`file_io`]),
//!   since browser storage can be cleared by the browser or the player.
//!
//! When browser storage cannot be used (blocked, some private modes), the
//! game still runs: saving says why it cannot, and Export still works.

pub mod file_io;
pub mod kv;
pub mod slots;
#[cfg(target_arch = "wasm32")]
pub(crate) mod web;

use bevy::prelude::*;

pub use slots::{SharedSlots, Slots, StorageState};

/// The player's workspace slots in the web build: opened, and read from
/// IndexedDB, on first use.
#[cfg(target_arch = "wasm32")]
pub fn player_slots() -> SharedSlots {
    static SLOTS: std::sync::OnceLock<SharedSlots> = std::sync::OnceLock::new();
    SLOTS
        .get_or_init(|| {
            let slots = SharedSlots::new(Slots::new(Box::new(web::IdbPersist)));
            web::open_workspaces(slots.clone());
            slots
        })
        .clone()
}

/// The player's workspace slots, when the player's workspaces are kept in
/// slots (the web build); `None` natively, where they are files.
pub fn player_slots_if_any() -> Option<SharedSlots> {
    #[cfg(target_arch = "wasm32")]
    {
        Some(player_slots())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

/// What the editor shows about browser storage: it changes when the
/// storage opens, a save or delete is made, or a write fails.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct StorageStatus {
    /// The last generation of the slots seen (see
    /// [`Slots::generation`]).
    pub generation: u64,
    /// The failures reported since the editor last showed them.
    pub failures: Vec<slots::WriteFailure>,
    /// Writes not yet confirmed by the browser.
    pub pending: usize,
    pub state: Option<StorageState>,
}

/// Follow the player's slots (web build): note their state and pending
/// writes, and collect failed writes for the editor
/// ([`crate::editor::files`] shows them and marks the open workspace
/// unsaved again).
pub fn storage_status_system(mut status: ResMut<StorageStatus>) {
    let Some(slots) = player_slots_if_any() else {
        return;
    };
    let mut slots = slots.lock();
    let failures = slots.take_failures();
    if !failures.is_empty() {
        status.failures.extend(failures);
    }
    let generation = slots.generation();
    let pending = slots.pending();
    let state = Some(slots.state().clone());
    if (status.generation, status.pending, &status.state) != (generation, pending, &state) {
        status.generation = generation;
        status.pending = pending;
        status.state = state;
    }
}

/// Opens the player's storage at start-up (web build) and follows it.
pub struct StoragePlugin;

impl Plugin for StoragePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StorageStatus>()
            .add_systems(PreUpdate, storage_status_system);
        #[cfg(target_arch = "wasm32")]
        {
            // Start reading IndexedDB now, while the title menu shows.
            let _ = player_slots();
            web::install_page_hooks();
        }
    }
}
