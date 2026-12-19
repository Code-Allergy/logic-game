//! Saved workspaces kept as text under a key, in memory, with the writes
//! to the real storage behind (write-behind).
//!
//! The web build keeps the player's workspaces in IndexedDB, which is
//! asynchronous, while the editor reads and saves workspaces in the frame
//! that asks (as it does with files). [`Slots`] is the bridge: an
//! in-memory mirror of what is stored, filled once when the storage has
//! been read ([`Slots::loaded`]), read synchronously, and updated at once
//! on every save or delete, which also starts the write to the storage
//! ([`Persist`]). The write's outcome comes back later
//! ([`Slots::finish`]): a failed one is kept as a [`WriteFailure`] for the
//! editor to show (and the mirror still holds the text, for the session).
//!
//! Nothing here knows about the browser: the tests drive it with a fake
//! [`Persist`] on any system.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// One saved workspace: the name it was saved under and its manifest text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub name: String,
    pub text: Arc<str>,
}

/// Whether the storage can be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageState {
    /// Still being opened and read: nothing can be saved yet.
    Loading,
    Ready,
    /// It cannot be used (blocked, private browsing, an old browser): the
    /// reason, for the player.
    Unavailable(String),
}

/// A write to the storage that failed after the save was reported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriteFailure {
    pub key: String,
    pub name: String,
    /// A delete (the entry may come back on the next visit).
    pub delete: bool,
    pub message: String,
}

impl WriteFailure {
    /// The message for the player.
    pub fn describe(&self) -> String {
        if self.delete {
            format!(
                "Could not delete \"{}\" from browser storage: {}. It may come back when the \
                 page is reloaded.",
                self.name, self.message
            )
        } else {
            format!(
                "Could not save \"{}\" to browser storage: {}. It is kept for this session \
                 only: export it to a file to keep it.",
                self.name, self.message
            )
        }
    }
}

/// How a write to the storage began.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Started {
    /// Already done (in-memory storage, or it failed at once).
    Done(Result<(), String>),
    /// Running: its outcome comes through [`Slots::finish`].
    Pending,
}

/// Whether the storage holds a slot's text (see [`Slots::slot_state`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotState {
    /// The storage has this text.
    Durable,
    /// A write of it is running.
    Pending,
    /// Its last write failed (the reason): the text is kept for this
    /// session only, until a later write succeeds.
    SessionOnly(String),
}

/// A slot in the mirror, with what is known of its storage.
#[derive(Debug, Clone)]
struct Entry {
    slot: Slot,
    /// The writer's tag of the text (see [`Slots::put_tagged`]).
    tag: Option<u64>,
    /// The last write of it, and its outcome once known (`None`: as read
    /// from the storage, or written at once).
    latest: Option<u64>,
    outcome: Option<Result<(), String>>,
}

/// The storage behind the mirror.
pub trait Persist: Send {
    /// Start writing `slot` under `key` (`None` deletes it). The write is
    /// numbered `seq`; when it is [`Started::Pending`], its outcome must
    /// be reported with [`Slots::finish`].
    fn start(&mut self, seq: u64, key: &str, slot: Option<&Slot>) -> Started;
}

/// Storage that is only the mirror (tests, a session without storage).
#[derive(Debug, Default)]
pub struct NoPersist;

impl Persist for NoPersist {
    fn start(&mut self, _: u64, _: &str, _: Option<&Slot>) -> Started {
        Started::Done(Ok(()))
    }
}

#[derive(Debug, Clone)]
struct PendingWrite {
    key: String,
    name: String,
    delete: bool,
}

/// The mirror of the stored workspaces, by key (see the module docs).
pub struct Slots {
    state: StorageState,
    entries: BTreeMap<String, Entry>,
    pending: BTreeMap<u64, PendingWrite>,
    next_seq: u64,
    failures: Vec<WriteFailure>,
    generation: u64,
    /// Deletes waiting for a write: `(write, key to delete, that key's
    /// last write when the delete was asked)`. The key is deleted once the
    /// write succeeds, unless it was written again since (a newer version
    /// under the old name), and kept if the write fails (see
    /// [`Slots::remove_once_stored`]).
    deferred: Vec<(u64, String, Option<u64>)>,
    persist: Box<dyn Persist>,
}

impl std::fmt::Debug for Slots {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Slots")
            .field("state", &self.state)
            .field("entries", &self.entries.len())
            .field("pending", &self.pending.len())
            .field("failures", &self.failures)
            .finish()
    }
}

/// [`Slots`] shared between the editor and the storage's callbacks.
#[derive(Debug, Clone)]
pub struct SharedSlots(Arc<Mutex<Slots>>);

impl SharedSlots {
    pub fn new(slots: Slots) -> Self {
        Self(Arc::new(Mutex::new(slots)))
    }

    /// The slots (a poisoned lock is still usable: every change leaves
    /// them consistent).
    pub fn lock(&self) -> MutexGuard<'_, Slots> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn same(&self, other: &SharedSlots) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Slots {
    /// Slots in `Loading` state, written through `persist` once loaded.
    pub fn new(persist: Box<dyn Persist>) -> Self {
        Self {
            state: StorageState::Loading,
            entries: BTreeMap::new(),
            pending: BTreeMap::new(),
            next_seq: 0,
            failures: Vec::new(),
            generation: 0,
            deferred: Vec::new(),
            persist,
        }
    }

    /// Empty, ready slots kept in memory only.
    pub fn in_memory() -> Self {
        let mut slots = Self::new(Box::new(NoPersist));
        slots.loaded(Vec::new());
        slots
    }

    /// The storage has been read: these are the stored entries.
    pub fn loaded(&mut self, entries: Vec<(String, Slot)>) {
        self.entries = entries
            .into_iter()
            .map(|(key, slot)| {
                let entry = Entry {
                    slot,
                    tag: None,
                    latest: None,
                    outcome: None,
                };
                (key, entry)
            })
            .collect();
        self.state = StorageState::Ready;
        self.generation += 1;
    }

    /// The storage cannot be used, for `reason`.
    pub fn unavailable(&mut self, reason: impl Into<String>) {
        self.state = StorageState::Unavailable(reason.into());
        self.generation += 1;
    }

    pub fn state(&self) -> &StorageState {
        &self.state
    }

    /// `Ok` when a save can be made now, else why not (for the player).
    pub fn writable(&self) -> Result<(), String> {
        match &self.state {
            StorageState::Ready => Ok(()),
            StorageState::Loading => Err("Browser storage is still opening; try again in a \
                                          moment."
                .into()),
            StorageState::Unavailable(reason) => Err(format!(
                "Browser storage is not available ({reason}), so nothing can be saved in this \
                 browser. Export the workspace to a file to keep it."
            )),
        }
    }

    /// Changes with every load, save and delete: lists built from the
    /// slots are out of date when it moves.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn get(&self, key: &str) -> Option<&Slot> {
        self.entries.get(key).map(|e| &e.slot)
    }

    /// The entries in the mirror, by key.
    pub fn entries(&self) -> impl Iterator<Item = (&String, &Slot)> {
        self.entries.iter().map(|(key, e)| (key, &e.slot))
    }

    /// Whether the storage holds the slot under `key` as the mirror has
    /// it: `Durable` only once every write of it has finished and the last
    /// one succeeded (`None`: no such slot).
    pub fn slot_state(&self, key: &str) -> Option<SlotState> {
        let entry = self.entries.get(key)?;
        let running = self.pending.values().any(|w| w.key == key && !w.delete);
        Some(match &entry.outcome {
            _ if running => SlotState::Pending,
            Some(Err(reason)) => SlotState::SessionOnly(reason.clone()),
            _ => SlotState::Durable,
        })
    }

    /// The slot written with `tag` (see [`Slots::put_tagged`]), with its
    /// key and state.
    pub fn tagged(&self, tag: u64) -> Option<(&String, SlotState)> {
        let (key, _) = self.entries.iter().find(|(_, e)| e.tag == Some(tag))?;
        Some((key, self.slot_state(key)?))
    }

    /// Whether every slot of the player's work is held by the storage and
    /// no write (or delete) of it is running. The game's own records
    /// (keys with a leading dot: the autosave) do not count: losing one
    /// loses no saved work.
    pub fn all_durable(&self) -> bool {
        let work = |key: &str| !key.starts_with('.');
        self.pending.values().all(|w| !work(&w.key))
            && self
                .entries
                .keys()
                .filter(|key| work(key))
                .all(|key| self.slot_state(key) == Some(SlotState::Durable))
    }

    /// Save `slot` under `key`: in the mirror at once, in the storage
    /// behind. Returns the write's number. An error means nothing changed.
    pub fn put(&mut self, key: &str, slot: Slot) -> Result<u64, String> {
        self.put_tagged(key, slot, None)
    }

    /// [`Slots::put`], tagging the text with `tag` (the writer's own
    /// number for what it wrote: see [`Slots::tagged`]).
    pub fn put_tagged(&mut self, key: &str, slot: Slot, tag: Option<u64>) -> Result<u64, String> {
        self.writable()?;
        let seq = self.begin(key, &slot.name, false);
        let started = self.persist.start(seq, key, Some(&slot));
        self.entries.insert(
            key.to_string(),
            Entry {
                slot,
                tag,
                latest: Some(seq),
                outcome: None,
            },
        );
        self.generation += 1;
        self.started(seq, started).map(|()| seq)
    }

    /// Delete the entry under `key`; `Ok(false)` when there is none.
    pub fn remove(&mut self, key: &str) -> Result<bool, String> {
        self.writable()?;
        let Some(name) = self.entries.get(key).map(|e| e.slot.name.clone()) else {
            return Ok(false);
        };
        let seq = self.begin(key, &name, true);
        let started = self.persist.start(seq, key, None);
        self.entries.remove(key);
        self.generation += 1;
        self.started(seq, started).map(|()| true)
    }

    /// Delete the entry under `old` once the entry under `new` is held by
    /// the storage (a rename: the two are separate writes, and the old
    /// one must not go if the new one fails). Now when it already is;
    /// after its running write, if that succeeds; never when its last
    /// write failed (both are kept), nor when `old` is written again in
    /// the meantime (a newer version under the old name). `Ok(true)` when
    /// the delete is made or waits.
    pub fn remove_once_stored(&mut self, old: &str, new: &str) -> Result<bool, String> {
        let latest = self.entries.get(new).and_then(|e| e.latest);
        match self.slot_state(new) {
            Some(SlotState::Durable) => self.remove(old),
            Some(SlotState::Pending) => match latest.filter(|seq| self.pending.contains_key(seq)) {
                Some(seq) => {
                    let old_latest = self.entries.get(old).and_then(|e| e.latest);
                    self.deferred.push((seq, old.to_string(), old_latest));
                    Ok(true)
                }
                None => Ok(false),
            },
            _ => Ok(false),
        }
    }

    fn begin(&mut self, key: &str, name: &str, delete: bool) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.pending.insert(
            seq,
            PendingWrite {
                key: key.to_string(),
                name: name.to_string(),
                delete,
            },
        );
        seq
    }

    fn started(&mut self, seq: u64, started: Started) -> Result<(), String> {
        match started {
            Started::Pending => Ok(()),
            Started::Done(Ok(())) => {
                self.pending.remove(&seq);
                Ok(())
            }
            // Failed at once: the mirror keeps the change for the session
            // and the failure is reported like a late one.
            Started::Done(Err(message)) => {
                self.finish(seq, Err(message));
                Ok(())
            }
        }
    }

    /// The outcome of write `seq` (see [`Persist::start`]).
    pub fn finish(&mut self, seq: u64, result: Result<(), String>) {
        let Some(write) = self.pending.remove(&seq) else {
            return;
        };
        self.generation += 1;
        if !write.delete
            && let Some(entry) = self.entries.get_mut(&write.key)
            && entry.latest == Some(seq)
        {
            entry.outcome = Some(result.clone());
        }
        // Deletes that waited for this write: made now it is stored,
        // dropped if it failed (the old entry is kept).
        let (due, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.deferred)
            .into_iter()
            .partition(|(s, _, _)| *s == seq);
        self.deferred = rest;
        if result.is_ok() {
            for (_, key, then) in due {
                // Written again since the delete was asked (or deleted):
                // that is newer work, and it stays.
                let unchanged = self.entries.get(&key).is_some_and(|e| e.latest == then);
                if unchanged {
                    let _ = self.remove(&key);
                }
            }
        }
        if let Err(message) = result {
            self.failures.push(WriteFailure {
                key: write.key,
                name: write.name,
                delete: write.delete,
                message,
            });
            self.generation += 1;
        }
    }

    /// Writes not finished yet.
    pub fn pending(&self) -> usize {
        self.pending.len()
    }

    /// The failed writes since the last call.
    pub fn take_failures(&mut self) -> Vec<WriteFailure> {
        std::mem::take(&mut self.failures)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A write started: its number, key and slot (`None`: a delete).
    pub type StartedWrite = (u64, String, Option<Slot>);

    /// Storage whose writes stay pending until the test finishes them.
    #[derive(Clone, Default)]
    pub struct ManualPersist {
        pub started: Arc<Mutex<Vec<StartedWrite>>>,
    }

    impl Persist for ManualPersist {
        fn start(&mut self, seq: u64, key: &str, slot: Option<&Slot>) -> Started {
            self.started
                .lock()
                .unwrap()
                .push((seq, key.to_string(), slot.cloned()));
            Started::Pending
        }
    }

    fn slot(name: &str, text: &str) -> Slot {
        Slot {
            name: name.into(),
            text: text.into(),
        }
    }

    #[test]
    fn nothing_is_written_before_the_storage_is_read() {
        let persist = ManualPersist::default();
        let mut slots = Slots::new(Box::new(persist.clone()));
        let err = slots.put("a", slot("A", "1")).unwrap_err();
        assert!(err.contains("still opening"), "{err}");
        slots.loaded(vec![("b".into(), slot("B", "2"))]);
        assert_eq!(slots.get("b"), Some(&slot("B", "2")));
        slots.put("a", slot("A", "1")).unwrap();
        assert_eq!(slots.get("a").unwrap().text.as_ref(), "1");
        assert_eq!(persist.started.lock().unwrap().len(), 1);

        let mut gone = Slots::new(Box::new(NoPersist));
        gone.unavailable("blocked by the browser");
        let err = gone.put("a", slot("A", "1")).unwrap_err();
        assert!(err.contains("blocked by the browser"), "{err}");
        assert!(err.contains("Export"), "{err}");
        assert!(gone.get("a").is_none());
    }

    /// The game's own records (a leading dot: the autosave) never make
    /// the player's work count as not kept.
    #[test]
    fn hidden_records_do_not_count_as_unkept_work() {
        let persist = ManualPersist::default();
        let mut slots = Slots::new(Box::new(persist.clone()));
        slots.loaded(Vec::new());
        slots.put(".autosave", slot(".autosave", "{}")).unwrap();
        assert!(slots.all_durable(), "a running autosave write");
        let seq = persist.started.lock().unwrap()[0].0;
        slots.finish(seq, Err("QuotaExceededError".into()));
        assert!(slots.all_durable(), "a failed autosave write");
        slots.put("a", slot("A", "1")).unwrap();
        assert!(!slots.all_durable(), "the player's work still counts");
    }

    #[test]
    fn writes_finish_later_and_failures_are_reported_once() {
        let persist = ManualPersist::default();
        let mut slots = Slots::new(Box::new(persist.clone()));
        slots.loaded(Vec::new());
        let before = slots.generation();
        slots.put("a", slot("A", "1")).unwrap();
        slots.put("b", slot("B", "2")).unwrap();
        assert_eq!(slots.slot_state("a"), Some(SlotState::Pending));
        assert!(slots.generation() > before);
        assert_eq!(slots.pending(), 2);
        let seqs: Vec<u64> = persist
            .started
            .lock()
            .unwrap()
            .iter()
            .map(|s| s.0)
            .collect();
        slots.finish(seqs[0], Ok(()));
        slots.finish(
            seqs[1],
            Err("QuotaExceededError: the quota has been exceeded".into()),
        );
        assert_eq!(slots.pending(), 0);
        let failures = slots.take_failures();
        assert_eq!(failures.len(), 1);
        assert_eq!((failures[0].key.as_str(), failures[0].delete), ("b", false));
        let message = failures[0].describe();
        assert!(message.contains("\"B\""), "{message}");
        assert!(message.contains("Quota"), "{message}");
        assert!(message.contains("export it"), "{message}");
        assert!(slots.take_failures().is_empty(), "reported once");
        assert_eq!(slots.slot_state("a"), Some(SlotState::Durable));
        assert_eq!(
            slots.slot_state("b"),
            Some(SlotState::SessionOnly(
                "QuotaExceededError: the quota has been exceeded".into()
            ))
        );
        assert!(!slots.all_durable());
        // The session keeps the text.
        assert_eq!(slots.get("b").unwrap().text.as_ref(), "2");
        // An unknown or repeated outcome is ignored.
        slots.finish(seqs[1], Err("again".into()));
        slots.finish(99, Err("unknown".into()));
        assert!(slots.take_failures().is_empty());
    }

    #[test]
    fn deletes_go_to_the_storage_too() {
        let persist = ManualPersist::default();
        let mut slots = Slots::new(Box::new(persist.clone()));
        slots.loaded(vec![("a".into(), slot("A", "1"))]);
        assert_eq!(slots.remove("zzz"), Ok(false));
        assert_eq!(slots.remove("a"), Ok(true));
        assert!(slots.get("a").is_none());
        let (seq, key, written) = persist.started.lock().unwrap()[0].clone();
        assert_eq!((key.as_str(), written), ("a", None));
        slots.finish(seq, Err("aborted".into()));
        let failure = &slots.take_failures()[0];
        assert!(failure.delete);
        assert!(failure.describe().contains("may come back"));
    }

    #[test]
    fn a_write_that_fails_at_once_is_kept_for_the_session_and_reported() {
        struct Full;
        impl Persist for Full {
            fn start(&mut self, _: u64, _: &str, _: Option<&Slot>) -> Started {
                Started::Done(Err("the browser's storage is full".into()))
            }
        }
        let mut slots = Slots::new(Box::new(Full));
        slots.loaded(Vec::new());
        slots.put("a", slot("A", "1")).unwrap();
        assert_eq!(slots.pending(), 0);
        assert_eq!(slots.take_failures().len(), 1);
        assert!(slots.get("a").is_some());
    }

    #[test]
    fn a_slot_is_durable_only_once_its_last_write_is_stored_and_none_runs() {
        let persist = ManualPersist::default();
        let mut slots = Slots::new(Box::new(persist.clone()));
        slots.loaded(vec![("a".into(), slot("A", "0"))]);
        assert_eq!(slots.slot_state("a"), Some(SlotState::Durable), "as read");
        assert!(slots.all_durable());
        let first = slots.put_tagged("a", slot("A", "1"), Some(7)).unwrap();
        let second = slots.put_tagged("a", slot("A", "2"), Some(8)).unwrap();
        assert_eq!(slots.tagged(8).map(|t| t.1), Some(SlotState::Pending));
        assert_eq!(slots.tagged(7), None, "replaced by the later write");
        // The later write finishes first: an earlier one still runs.
        slots.finish(second, Ok(()));
        assert_eq!(slots.slot_state("a"), Some(SlotState::Pending));
        // The earlier one fails: it never wrote, the later text is stored.
        slots.finish(first, Err("aborted".into()));
        assert_eq!(slots.slot_state("a"), Some(SlotState::Durable));
        assert!(slots.all_durable());

        // The other way round: the later write fails.
        let first = slots.put("a", slot("A", "3")).unwrap();
        let second = slots.put("a", slot("A", "4")).unwrap();
        slots.finish(first, Ok(()));
        assert_eq!(slots.slot_state("a"), Some(SlotState::Pending));
        slots.finish(second, Err("QuotaExceededError".into()));
        assert_eq!(
            slots.slot_state("a"),
            Some(SlotState::SessionOnly("QuotaExceededError".into()))
        );
        // Until a later write succeeds.
        let third = slots.put("a", slot("A", "4")).unwrap();
        slots.finish(third, Ok(()));
        assert_eq!(slots.slot_state("a"), Some(SlotState::Durable));

        // A delete that runs keeps the slots from being all durable.
        slots.remove("a").unwrap();
        assert!(!slots.all_durable());
    }
}
