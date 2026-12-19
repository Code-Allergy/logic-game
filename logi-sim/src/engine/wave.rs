//! Value-change recording for a waveform viewer.
//!
//! The caller registers the nets it watches ([`Watch`]); the core then
//! records, per watched net, every tick at which the value changed, in a
//! bounded ring ([`WAVE_CAPACITY`] changes per net). Nothing is recorded,
//! and the tick loop is not slowed, while no net is watched. With watches
//! the core runs one tick at a time and reads the watched slots after
//! each, so the cost grows with the number of watched nets only.
//!
//! The published form is a [`WaveSnapshot`] (an `Arc` in the probe
//! frame), rebuilt only when something was recorded since the last one,
//! so the reader does no per-tick work and a paused circuit keeps its
//! trace.

use std::collections::VecDeque;
use std::sync::Arc;

use super::Probe;

/// Most value changes kept per watched net; the oldest go first.
pub const WAVE_CAPACITY: usize = 4096;

/// A net to record: `id` is the caller's name for it (kept across
/// [`WaveRecorder::set_watches`]); `probe` is `None` while it does not
/// resolve to a net (its trace is then empty).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
pub struct Watch {
    pub id: u64,
    pub probe: Option<Probe>,
}

/// A value from `tick` on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
pub struct Change {
    pub tick: u64,
    pub value: u64,
}

/// The recorded history of one watched net.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
pub struct SignalTrace {
    pub id: u64,
    /// Changes in tick order. The first is the oldest retained one: the
    /// value before it is unknown (history older than the ring).
    pub changes: Vec<Change>,
}

impl SignalTrace {
    /// The value at `tick`, `None` before the first retained change.
    pub fn value_at(&self, tick: u64) -> Option<u64> {
        let i = self.changes.partition_point(|c| c.tick <= tick);
        i.checked_sub(1).map(|i| self.changes[i].value)
    }
}

/// Everything recorded, as of `tick`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
pub struct WaveSnapshot {
    /// The tick the recording is current to.
    pub tick: u64,
    pub signals: Vec<SignalTrace>,
}

impl WaveSnapshot {
    pub fn signal(&self, id: u64) -> Option<&SignalTrace> {
        self.signals.iter().find(|s| s.id == id)
    }
}

#[derive(Debug)]
struct Ring {
    watch: Watch,
    slot: Option<u32>,
    changes: VecDeque<Change>,
}

/// The recording state of an [`EngineCore`](super::EngineCore).
#[derive(Debug)]
pub struct WaveRecorder {
    rings: Vec<Ring>,
    capacity: usize,
    /// Bumped when anything was recorded or cleared.
    version: u64,
    published: u64,
    tick: u64,
}

impl Default for WaveRecorder {
    fn default() -> Self {
        Self::with_capacity(WAVE_CAPACITY)
    }
}

impl WaveRecorder {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            rings: Vec::new(),
            capacity: capacity.max(1),
            version: 0,
            published: 0,
            tick: 0,
        }
    }

    /// Whether any net is watched (the core runs tick by tick if so).
    pub fn active(&self) -> bool {
        !self.rings.is_empty()
    }

    /// Replace the watch list. A net kept (same id and probe) keeps its
    /// history; the rest start empty.
    pub fn set_watches(&mut self, watches: Vec<Watch>) {
        let mut old = std::mem::take(&mut self.rings);
        self.rings = watches
            .into_iter()
            .map(|watch| {
                let kept = old
                    .iter()
                    .position(|r| r.watch == watch)
                    .map(|i| old.swap_remove(i));
                kept.unwrap_or(Ring {
                    watch,
                    slot: None,
                    changes: VecDeque::new(),
                })
            })
            .collect();
        self.version += 1;
    }

    /// Point each watch at its slot (`slot_of`), after a program swap or
    /// a new watch list.
    pub fn resolve(&mut self, mut slot_of: impl FnMut(&Probe) -> Option<u32>) {
        for r in &mut self.rings {
            r.slot = r.watch.probe.as_ref().and_then(&mut slot_of);
        }
    }

    /// The slots of the watched nets that resolve.
    pub fn slots(&self) -> Vec<u32> {
        self.rings.iter().filter_map(|r| r.slot).collect()
    }

    /// Drop every recorded change (the run went back to power-on).
    pub fn clear(&mut self) {
        for r in &mut self.rings {
            r.changes.clear();
        }
        self.version += 1;
    }

    /// Record, at `tick`, every watched net whose value differs from its
    /// last recorded one. `read` gives the value of a slot.
    pub fn sample(&mut self, tick: u64, mut read: impl FnMut(u32) -> u64) {
        if tick != self.tick {
            self.tick = tick;
            self.version += 1;
        }
        for r in &mut self.rings {
            let Some(slot) = r.slot else { continue };
            let value = read(slot);
            if r.changes.back().is_none_or(|c| c.value != value) {
                if r.changes.len() >= self.capacity {
                    r.changes.pop_front();
                }
                r.changes.push_back(Change { tick, value });
                self.version += 1;
            }
        }
    }

    /// Whether the snapshot is out of date.
    pub fn stale(&self) -> bool {
        self.version != self.published
    }

    /// Snapshot the recording (and mark it published).
    pub fn snapshot(&mut self) -> Arc<WaveSnapshot> {
        self.published = self.version;
        Arc::new(WaveSnapshot {
            tick: self.tick,
            signals: self
                .rings
                .iter()
                .map(|r| SignalTrace {
                    id: r.watch.id,
                    changes: r.changes.iter().copied().collect(),
                })
                .collect(),
        })
    }
}
