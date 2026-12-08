//! The signals the waveform viewer watches (`crate::editor::waveform`).
//!
//! A watch names a pin of a gate, in the root circuit or in a subcircuit
//! instance (`path`: gate ids from the root, as a [`CircuitView`](super::CircuitView)
//! has them), and whether it is the pin's own net (an output) or the net
//! feeding an input pin. They are kept with the workspace
//! ([`WorkspaceWatches`], the `watches` array of the save format) and
//! sent to the engine by the bridge, which records their value changes on
//! the simulation thread ([`logi_sim::engine::WaveRecorder`]).

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Most signals watched at once (each costs a read per tick).
pub const MAX_WATCHES: usize = 16;

/// One watched signal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchedSignal {
    /// Instance gate ids from the root; empty for the root circuit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<Uuid>,
    pub gate: Uuid,
    pub pin: u8,
    /// For a pin of a subcircuit instance: the document id of the port
    /// node of the definition behind it. Ports are ordered by label, so
    /// `pin` moves when the interface changes; the port does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<Uuid>,
    /// The net feeding input pin `pin` (a sink's value), not output `pin`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub input: bool,
    /// Name shown in the panel.
    pub label: String,
    /// Bits of the net (1 = a square trace, more = a bus lane).
    pub width: u8,
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl WatchedSignal {
    /// The same pin of the same gate in the same place.
    pub fn same_pin(&self, other: &Self) -> bool {
        self.path == other.path
            && self.gate == other.gate
            && self.input == other.input
            && match (self.port, other.port) {
                (Some(a), Some(b)) => a == b,
                _ => self.pin == other.pin,
            }
    }
}

/// Whether two saved lists watch the same pins in the same order (what
/// the history compares: the width and pin a watch resolved to do not
/// make a list a different one).
pub fn same_watches(a: &[WatchedSignal], b: &[WatchedSignal]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.same_pin(y))
}

/// The open workspace's watched signals. The engine-side id of a signal
/// is its index into the list at the time it was sent, offset by
/// [`WorkspaceWatches::serial`], so a removed signal never reuses the
/// history of another.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkspaceWatches {
    pub signals: Vec<(u64, WatchedSignal)>,
    next_id: u64,
}

impl WorkspaceWatches {
    pub fn from_saved(saved: &[WatchedSignal]) -> Self {
        let mut w = Self::default();
        for s in saved.iter().take(MAX_WATCHES) {
            w.add(s.clone());
        }
        w
    }

    /// The signals as they are saved.
    pub fn to_saved(&self) -> Vec<WatchedSignal> {
        self.signals.iter().map(|(_, s)| s.clone()).collect()
    }

    /// Watch `signal` (nothing if it is watched already or the list is
    /// full). Returns whether it was added.
    pub fn add(&mut self, signal: WatchedSignal) -> bool {
        if self.signals.len() >= MAX_WATCHES || self.contains(&signal) {
            return false;
        }
        self.next_id += 1;
        self.signals.push((self.next_id, signal));
        true
    }

    pub fn contains(&self, signal: &WatchedSignal) -> bool {
        self.signals.iter().any(|(_, s)| s.same_pin(signal))
    }

    pub fn remove(&mut self, id: u64) {
        self.signals.retain(|(i, _)| *i != id);
    }

    /// Watch `signal`, or stop watching it if it is watched.
    pub fn toggle(&mut self, signal: WatchedSignal) {
        if let Some((id, _)) = self.signals.iter().find(|(_, s)| s.same_pin(&signal)) {
            let id = *id;
            self.remove(id);
        } else {
            self.add(signal);
        }
    }

    pub fn clear(&mut self) {
        self.signals.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.signals.is_empty()
    }
}

/// What the bridge needs to resolve a watch (see
/// [`SimBridge::set_watches`](super::SimBridge::set_watches)): which pin,
/// not how it is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchRequest {
    pub id: u64,
    pub path: Vec<Uuid>,
    pub gate: Uuid,
    pub pin: u8,
    pub port: Option<Uuid>,
    pub input: bool,
}

impl WatchRequest {
    pub fn of(id: u64, s: &WatchedSignal) -> Self {
        Self {
            id,
            path: s.path.clone(),
            gate: s.gate,
            pin: s.pin,
            port: s.port,
            input: s.input,
        }
    }
}

/// What a watch resolved to at the last probe rebuild: the pin it is on
/// now and the width of its net.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedWatch {
    pub id: u64,
    pub pin: u8,
    pub width: u8,
}

impl WorkspaceWatches {
    /// Follow what the watches resolved to (an interface that changed
    /// moved a pin; a part's width changed). Returns whether anything
    /// differed. Not a change that wakes the bridge: the request is the
    /// same pin.
    pub fn apply_resolved(&mut self, resolved: &[ResolvedWatch]) -> bool {
        let mut changed = false;
        for r in resolved {
            if let Some((_, s)) = self.signals.iter_mut().find(|(id, _)| *id == r.id)
                && (s.pin != r.pin || s.width != r.width)
            {
                s.pin = r.pin;
                s.width = r.width;
                changed = true;
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sig(pin: u8) -> WatchedSignal {
        WatchedSignal {
            path: vec![],
            gate: Uuid::from_u128(1),
            pin,
            port: None,
            input: false,
            label: format!("q{pin}"),
            width: 1,
        }
    }

    #[test]
    fn a_pin_is_watched_once_and_toggles() {
        let mut w = WorkspaceWatches::default();
        assert!(w.add(sig(0)));
        assert!(!w.add(sig(0)), "already watched");
        assert!(w.add(sig(1)));
        w.toggle(sig(0));
        assert_eq!(w.signals.len(), 1);
        w.toggle(sig(0));
        assert_eq!(w.signals.len(), 2);
        // A re-added signal gets a new id: it never inherits a history.
        assert_ne!(w.signals[0].0, w.signals[1].0);
    }

    #[test]
    fn the_list_is_bounded() {
        let mut w = WorkspaceWatches::default();
        for i in 0..40 {
            w.add(sig(i));
        }
        assert_eq!(w.signals.len(), MAX_WATCHES);
        let saved = w.to_saved();
        assert_eq!(WorkspaceWatches::from_saved(&saved).to_saved(), saved);
    }
}
