//! Terminals: how bytes get in and out of a
//! [`crate::netlist::NodeKind::Terminal`] between ticks.
//!
//! * [`TerminalPort`] puts bytes in a terminal's receive queue (typed keys,
//!   a paste, a test's script) through [`Sim::set_mem_word`], as many as
//!   there is room for.
//! * [`TxCursor`] reads the bytes the circuit wrote out of the transmit
//!   ring, from a running [`Sim`] or from a copy of the memory (a memory
//!   probe, on the other side of a thread or a web worker).
//!
//! The memory and state are laid out as [`TerminalLayout`] says. Nothing
//! here runs per tick: the host looks between runs.

use std::collections::VecDeque;

use crate::compile::{NodePath, StateLoc};
use crate::netlist::{NodeId, TerminalLayout, mask};
use crate::sim::Sim;

/// Most bytes a host may have waiting for one terminal (beyond its
/// receive queue): a long paste. More are dropped, and counted.
pub const BACKLOG_LIMIT: usize = 1 << 16;

/// Which terminal: its node in the instance reached by `path`, and the
/// size of its receive queue (from its kind).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
pub struct TerminalTarget {
    pub path: Vec<NodeId>,
    pub node: NodeId,
    pub rx_bits: u8,
}

/// Bytes on their way into terminals (what an engine keeps): a backlog
/// per terminal, moved into its receive queue as the circuit makes room,
/// after every run. Bytes are never merged or reordered. With no
/// terminal written to, it costs a check of an empty list. A clone is the
/// backlog at one moment (a snapshot's).
#[derive(Debug, Default, Clone)]
pub struct TerminalFeeds {
    feeds: Vec<Feed>,
    /// Bytes dropped because a backlog was full.
    pub dropped: u64,
}

#[derive(Debug, Clone)]
struct Feed {
    target: TerminalTarget,
    port: Option<TerminalPort>,
    backlog: VecDeque<u8>,
}

impl TerminalFeeds {
    /// Whether any bytes wait for a terminal of the program (bytes for a
    /// program not there yet do not count: no run can move them).
    pub fn active(&self) -> bool {
        self.feeds
            .iter()
            .any(|f| f.port.is_some() && !f.backlog.is_empty())
    }

    /// Queue `bytes` for `target` and move what fits now into `sim`: what
    /// the terminal's receive queue has room for goes in first, in order
    /// after what was already waiting, and only the rest counts against
    /// [`BACKLOG_LIMIT`] (beyond it, bytes are dropped and counted).
    pub fn push(&mut self, target: TerminalTarget, bytes: &[u8], sim: Option<&mut Sim>) {
        let k = match self.feeds.iter().position(|f| f.target == target) {
            Some(k) => k,
            None => {
                let port = sim.as_deref().and_then(|s| Self::port(s, &target));
                self.feeds.push(Feed {
                    target,
                    port,
                    backlog: VecDeque::new(),
                });
                self.feeds.len() - 1
            }
        };
        let mut bytes = bytes;
        if let Some(sim) = sim {
            // What waited goes first; then, with none left waiting, as
            // many of these as the queue takes.
            self.flush(sim);
            let f = &self.feeds[k];
            if let (Some(port), true) = (f.port, f.backlog.is_empty()) {
                bytes = &bytes[port.push(sim, bytes)..];
            }
        }
        let f = &mut self.feeds[k];
        let room = BACKLOG_LIMIT.saturating_sub(f.backlog.len());
        f.backlog.extend(&bytes[..bytes.len().min(room)]);
        self.dropped += bytes.len().saturating_sub(room) as u64;
    }

    /// Move waiting bytes into the receive queues that have room.
    pub fn flush(&mut self, sim: &mut Sim) {
        for f in &mut self.feeds {
            let Some(port) = f.port else { continue };
            if f.backlog.is_empty() {
                continue;
            }
            let (a, b) = f.backlog.as_slices();
            let mut n = port.push(sim, a);
            if n == a.len() {
                n += port.push(sim, b);
            }
            f.backlog.drain(..n);
        }
    }

    /// Find the terminals in `sim` (a new program): bytes still waiting
    /// stay for a terminal that is still there, and are dropped (counted in
    /// [`Self::dropped`]) for one that is gone. With no program (`None`)
    /// they all wait for one.
    pub fn resolve(&mut self, sim: Option<&Sim>) {
        let Some(sim) = sim else {
            for f in &mut self.feeds {
                f.port = None;
            }
            return;
        };
        for f in &mut self.feeds {
            f.port = Self::port(sim, &f.target);
            if f.port.is_none() {
                self.dropped += f.backlog.len() as u64;
            }
        }
        self.feeds.retain(|f| f.port.is_some());
    }

    /// Forget every waiting byte (a reset empties the queues too).
    pub fn clear(&mut self) {
        for f in &mut self.feeds {
            f.backlog.clear();
        }
    }

    fn port(sim: &Sim, t: &TerminalTarget) -> Option<TerminalPort> {
        TerminalPort::new(
            sim,
            &NodePath {
                instances: t.path.clone(),
                node: t.node,
            },
            t.rx_bits,
        )
    }
}

/// One terminal of a [`Sim`]: its memory and its state word (the receive
/// queue's head).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalPort {
    mem: u32,
    head: usize,
    layout: TerminalLayout,
}

impl TerminalPort {
    /// The terminal at `path` in `sim`, whose receive queue has `rx_bits`
    /// address bits (from its [`crate::netlist::NodeKind::Terminal`]);
    /// `None` if `path` is not a terminal of that size in this program.
    pub fn new(sim: &Sim, path: &NodePath, rx_bits: u8) -> Option<Self> {
        let mem = sim.mem_index(path)?;
        let keys = &sim.program().state_keys;
        let mem_key = keys
            .iter()
            .find(|k| matches!(k.loc, StateLoc::Mem(m) if m == mem))?;
        let head = keys
            .iter()
            .position(|k| k.path == mem_key.path && matches!(k.loc, StateLoc::Slot(_)))?;
        // The program keeps the memory's size (so `tx_bits`), not the
        // receive queue's: the caller reads that from the node's kind.
        let layout = TerminalLayout {
            tx_bits: sim.program().mems[mem as usize].addr_bits - 1,
            rx_bits,
        };
        (rx_bits > 0 && layout.rx_base() + layout.rx_len() <= 2 * layout.tx_len()).then_some(Self {
            mem,
            head,
            layout,
        })
    }

    /// The memory's index in the program (for a memory probe).
    pub fn mem(&self) -> u32 {
        self.mem
    }

    pub fn layout(&self) -> TerminalLayout {
        self.layout
    }

    /// Bytes waiting in the receive queue.
    pub fn queued(&self, sim: &Sim) -> usize {
        let tail = sim.mem(self.mem)[self.layout.rx_tail()];
        (tail.wrapping_sub(sim.state(self.head)) & mask(32)) as usize
    }

    /// Put `bytes` at the end of the receive queue, as many as there is
    /// room for; returns how many went in (the rest are the caller's to
    /// keep or drop). The circuit sees them from the next tick.
    pub fn push(&self, sim: &mut Sim, bytes: &[u8]) -> usize {
        let lay = self.layout;
        let room = lay.rx_len() - self.queued(sim).min(lay.rx_len());
        let n = bytes.len().min(room);
        if n == 0 {
            return 0;
        }
        let tail = sim.mem(self.mem)[lay.rx_tail()];
        for (k, &b) in bytes[..n].iter().enumerate() {
            let at = lay.rx_base() + ((tail + k as u64) & mask(lay.rx_bits)) as usize;
            sim.set_mem_word(self.mem, at, u64::from(b));
        }
        sim.set_mem_word(self.mem, lay.rx_tail(), (tail + n as u64) & mask(32));
        n
    }
}

/// What a [`TxCursor`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TxDrained {
    /// Bytes read.
    pub bytes: u32,
    /// Bytes lost: written while the ring went round more than once
    /// between two reads.
    pub lost: u32,
}

/// Reads the bytes a terminal transmitted, in order, from its memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TxCursor {
    tx_bits: u8,
    /// Bytes read so far, modulo 2^32.
    seen: u32,
}

impl TxCursor {
    /// A cursor that reads from the first byte ever written (a terminal
    /// starts empty, and so after a reset).
    pub fn new(tx_bits: u8) -> Self {
        Self { tx_bits, seen: 0 }
    }

    /// A cursor that reads what is written from now on.
    pub fn at_end(tx_bits: u8, words: &[u64]) -> Self {
        let mut c = Self::new(tx_bits);
        c.seen = c.written(words);
        c
    }

    fn written(&self, words: &[u64]) -> u32 {
        words.get(1usize << self.tx_bits).map_or(0, |&w| w as u32)
    }

    /// Whether `words` (the terminal's memory) has fewer bytes written than
    /// this cursor read: the terminal was reset, or replaced. Start again
    /// with [`TxCursor::new`] then.
    pub fn went_back(&self, words: &[u64]) -> bool {
        // Counts are modulo 2^32: going back shows as more than half of
        // that written, which no frame ever writes.
        self.written(words).wrapping_sub(self.seen) > u32::MAX / 2
    }

    /// Append the bytes written since the last drain to `out`.
    pub fn drain(&mut self, words: &[u64], out: &mut Vec<u8>) -> TxDrained {
        let written = self.written(words);
        let mut n = written.wrapping_sub(self.seen);
        let ring = 1u32 << self.tx_bits;
        let mut lost = 0;
        if n > ring {
            lost = n - ring;
            n = ring;
        }
        let first = written.wrapping_sub(n);
        out.extend((0..n).map(|k| {
            let at = (first.wrapping_add(k) & (ring - 1)) as usize;
            words.get(at).map_or(0, |&w| w as u8)
        }));
        self.seen = written;
        TxDrained { bytes: n, lost }
    }
}

#[cfg(test)]
#[path = "terminal_tests.rs"]
mod tests;
