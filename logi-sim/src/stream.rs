//! Speaker streams: how the events a [`crate::netlist::NodeKind::Speaker`]
//! logs leave the simulation.
//!
//! * [`StreamCursor`] reads the new events out of one speaker's memory.
//! * [`StreamState`] is what an [`crate::engine::EngineCore`] keeps: the
//!   speakers to read, their cursors and the sink. After every `Sim::run`
//!   it copies what is new into the sink, and nothing else happens per
//!   tick: with no speaker registered it costs a check of an empty list.
//! * [`StreamRing`] is the sink: a lock-free single-producer
//!   single-consumer ring of [`StreamMsg`]s between the simulation's
//!   thread and the audio thread. The producer never waits: when the ring
//!   is full the incoming batch is dropped (never an entry the consumer
//!   may be reading), the drop is remembered, and a [`StreamMsg::Lost`] is
//!   the first message sent once there is room again.
//!
//! Time on a stream is the simulation's tick count. A [`StreamMsg::Mark`]
//! says the simulation has reached a tick, so that every event before it
//! has been sent: a value that does not change is a long time between two
//! events, and the mark is what says that time passed.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::compile::{NodePath, StateLoc};
use crate::netlist::{NodeId, SPEAKER_TICK_BITS, SPEAKER_TICK_SHIFT, mask};
use crate::sim::Sim;

/// One thing a stream says. `stream` is the index of the speaker in the
/// registered list ([`StreamProbe`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
pub enum StreamMsg {
    /// The speaker's input was `value` from `tick` on.
    Event { stream: u16, tick: u64, value: u32 },
    /// The simulation has reached `tick`: every event before it is sent.
    Mark { tick: u64 },
    /// Events of `stream` before `tick` were lost (a ring overflowed
    /// inside the simulation).
    Gap { stream: u16, tick: u64, lost: u32 },
    /// The simulation was reset, or another program replaced it: time
    /// goes on from `tick`, which may be earlier than before.
    Restart { tick: u64 },
    /// Messages were dropped because the ring was full (the consumer was
    /// not reading): it is the first message sent once there is room
    /// again, and what follows starts at `tick`. Everything between the
    /// last message before it and `tick` is unknown.
    Lost { tick: u64 },
}

const KIND_EVENT: u64 = 0;
const KIND_MARK: u64 = 1;
const KIND_GAP: u64 = 2;
const KIND_RESTART: u64 = 3;
const KIND_LOST: u64 = 4;

impl StreamMsg {
    fn encode(self) -> [u64; 2] {
        match self {
            Self::Event {
                stream,
                tick,
                value,
            } => [
                KIND_EVENT | u64::from(stream) << 8 | u64::from(value) << 32,
                tick,
            ],
            Self::Mark { tick } => [KIND_MARK, tick],
            Self::Gap { stream, tick, lost } => [
                KIND_GAP | u64::from(stream) << 8 | u64::from(lost) << 32,
                tick,
            ],
            Self::Restart { tick } => [KIND_RESTART, tick],
            Self::Lost { tick } => [KIND_LOST, tick],
        }
    }

    fn decode(w: [u64; 2]) -> Self {
        let stream = (w[0] >> 8 & 0xFFFF) as u16;
        match w[0] & 0xFF {
            KIND_EVENT => Self::Event {
                stream,
                tick: w[1],
                value: (w[0] >> 32) as u32,
            },
            KIND_MARK => Self::Mark { tick: w[1] },
            KIND_GAP => Self::Gap {
                stream,
                tick: w[1],
                lost: (w[0] >> 32) as u32,
            },
            KIND_RESTART => Self::Restart { tick: w[1] },
            _ => Self::Lost { tick: w[1] },
        }
    }
}

/// Records a [`StreamRing`] holds by default (a record is 16 bytes): about
/// a quarter second of the busiest console speaker.
pub const DEFAULT_RING_RECORDS: usize = 1 << 18;

/// A lock-free single-producer single-consumer ring of [`StreamMsg`]s.
///
/// One thread calls [`Self::push_all`] and one calls [`Self::pop`]; the rest ([`Self::follow_hz`]) is free for
/// all. It is `Sync` by construction (atomics only); using it from two
/// producers or two consumers loses messages but is not unsound.
pub struct StreamRing {
    words: Box<[AtomicU64]>,
    /// Capacity in records, a power of two.
    cap: u64,
    /// Records written, and records read.
    head: AtomicU64,
    tail: AtomicU64,
    /// The rate (ticks per second) of a transport that paces the
    /// simulation, as `f64` bits; 0 when it is not paced.
    follow: AtomicU64,
}

impl StreamRing {
    /// A ring of at least `records` records.
    pub fn new(records: usize) -> Arc<Self> {
        let cap = records.max(2).next_power_of_two() as u64;
        Arc::new(Self {
            words: (0..cap * 2).map(|_| AtomicU64::new(0)).collect(),
            cap,
            head: AtomicU64::new(0),
            tail: AtomicU64::new(0),
            follow: AtomicU64::new(0),
        })
    }

    pub fn capacity(&self) -> usize {
        self.cap as usize
    }

    /// Records waiting to be read.
    pub fn len(&self) -> usize {
        (self.head.load(Ordering::Acquire) - self.tail.load(Ordering::Acquire)) as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Producer: add all of `msgs`, or none of them when they do not fit:
    /// the ring never drops what it holds, because the consumer may be
    /// reading it. Returns whether they were added; the caller remembers a
    /// refusal ([`StreamState`] does).
    pub fn push_all(&self, msgs: &[StreamMsg]) -> bool {
        if msgs.is_empty() {
            return true;
        }
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        if head - tail + msgs.len() as u64 > self.cap {
            return false;
        }
        for (k, m) in msgs.iter().enumerate() {
            let at = ((head + k as u64) & (self.cap - 1)) as usize * 2;
            let [a, b] = m.encode();
            self.words[at].store(a, Ordering::Relaxed);
            self.words[at + 1].store(b, Ordering::Relaxed);
        }
        self.head.store(head + msgs.len() as u64, Ordering::Release);
        true
    }

    /// Consumer: the oldest message, if any.
    pub fn pop(&self) -> Option<StreamMsg> {
        let tail = self.tail.load(Ordering::Relaxed);
        if tail == self.head.load(Ordering::Acquire) {
            return None;
        }
        let at = (tail & (self.cap - 1)) as usize * 2;
        let w = [
            self.words[at].load(Ordering::Relaxed),
            self.words[at + 1].load(Ordering::Relaxed),
        ];
        self.tail.store(tail + 1, Ordering::Release);
        Some(StreamMsg::decode(w))
    }

    /// Set by the engine: the paced rate in ticks per second, or 0.
    pub fn set_follow_hz(&self, hz: f64) {
        let hz = if hz.is_finite() && hz > 0.0 { hz } else { 0.0 };
        self.follow.store(hz.to_bits(), Ordering::Relaxed);
    }

    /// The paced rate in ticks per second a `Follow` clock follows, or 0
    /// (paused or unlimited).
    pub fn follow_hz(&self) -> f64 {
        f64::from_bits(self.follow.load(Ordering::Relaxed))
    }
}

/// A speaker to read out: the node at `node` in the instance at `path`
/// from the root. Its index in the registered list is its stream number.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
pub struct StreamProbe {
    pub path: Vec<NodeId>,
    pub node: NodeId,
}

/// Reads one speaker's new events out of its memory.
#[derive(Debug, Clone)]
pub struct StreamCursor {
    mem: u32,
    ring_bits: u8,
    /// Events read so far, modulo 2^32.
    seen: u32,
    /// The speaker's state word (its own tick counter is in it), so that
    /// its time can be put on the simulation's: a speaker made while the
    /// simulation runs starts counting at 0, not at the tick it was made.
    key: Option<usize>,
}

/// The simulation tick of an event the speaker stamped `t` (40 bits, by
/// its own counter, which reads `own_now`): how long ago it was, modulo
/// 2^40, taken from the simulation's tick now. Right across the wrap of
/// the speaker's counter, and for a speaker that began counting late.
pub fn expand_tick(sim_now: u64, own_now: u64, t: u64) -> u64 {
    sim_now.wrapping_sub(own_now.wrapping_sub(t) & mask(SPEAKER_TICK_BITS))
}

/// What a drain found besides events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Drained {
    /// Events read.
    pub events: u32,
    /// Events lost to a ring that overflowed between two drains.
    pub lost: u32,
}

impl StreamCursor {
    /// A cursor at the speaker in memory `mem` (see [`Sim::mem_index`]),
    /// which starts reading at the events written from now on.
    pub fn new(sim: &Sim, mem: u32) -> Self {
        let ring_bits = sim.program().mems[mem as usize].addr_bits - 1;
        let keys = &sim.program().state_keys;
        let key = keys
            .iter()
            .find(|k| matches!(k.loc, StateLoc::Mem(m) if m == mem))
            .and_then(|mk| {
                keys.iter()
                    .position(|k| k.path == mk.path && matches!(k.loc, StateLoc::Slot(_)))
            });
        let mut c = Self {
            mem,
            ring_bits,
            seen: 0,
            key,
        };
        c.resync(sim);
        c
    }

    /// The speaker's own tick counter now.
    fn own_tick(&self, sim: &Sim) -> u64 {
        self.key.map_or(sim.tick_count(), |k| {
            sim.state(k) >> 16 & mask(SPEAKER_TICK_BITS)
        })
    }

    /// Events the ring holds (one is written per tick at most).
    pub fn ring_len(&self) -> u64 {
        1 << self.ring_bits
    }

    fn written(&self, sim: &Sim) -> u32 {
        sim.mem(self.mem)[1usize << self.ring_bits] as u32
    }

    /// The value the speaker holds now: that of the last event it
    /// wrote, 0 before any (the power-on level).
    pub fn held(&self, sim: &Sim) -> u32 {
        let written = self.written(sim);
        if written == 0 {
            return 0;
        }
        let ring = 1u32 << self.ring_bits;
        let word = sim.mem(self.mem)[(written.wrapping_sub(1) & (ring - 1)) as usize];
        (word & mask(SPEAKER_TICK_SHIFT as u8)) as u32
    }

    /// Skip what is in the ring now.
    pub fn resync(&mut self, sim: &Sim) {
        self.seen = self.written(sim);
    }

    /// Append the events written since the last call to `out` as
    /// [`StreamMsg::Event`]s of `stream` (with a [`StreamMsg::Gap`] in
    /// front when the ring overflowed). Ticks are expanded to 64 bits
    /// against the simulation's tick count.
    pub fn drain(&mut self, sim: &Sim, stream: u16, out: &mut Vec<StreamMsg>) -> Drained {
        let mem = sim.mem(self.mem);
        let ring = 1u32 << self.ring_bits;
        let written = mem[ring as usize] as u32;
        let now = self.own_tick(sim);
        let sim_now = sim.tick_count();
        let new = written.wrapping_sub(self.seen);
        let mut found = Drained::default();
        let mut first = self.seen;
        if new > ring {
            found.lost = new - ring;
            first = written.wrapping_sub(ring);
        }
        let expand = |word: u64| {
            expand_tick(
                sim_now,
                now,
                word >> SPEAKER_TICK_SHIFT & mask(SPEAKER_TICK_BITS),
            )
        };
        let mut n = first;
        if found.lost > 0 {
            out.push(StreamMsg::Gap {
                stream,
                lost: found.lost,
                tick: expand(mem[(n & (ring - 1)) as usize]),
            });
        }
        while n != written {
            let word = mem[(n & (ring - 1)) as usize];
            out.push(StreamMsg::Event {
                stream,
                tick: expand(word),
                value: (word & mask(SPEAKER_TICK_SHIFT as u8)) as u32,
            });
            found.events += 1;
            n = n.wrapping_add(1);
        }
        self.seen = written;
        found
    }
}

/// Events kept for an offline render (Record): everything the speakers
/// logged over a span of simulated time, however long it took to
/// simulate. The engine core fills it ([`StreamState::set_recorder`]); the
/// owner reads it.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
pub struct Recording {
    /// The first tick recorded and the one it stops at.
    pub start: u64,
    pub end: u64,
    /// `(stream, tick, value)`, in the order the simulation made them.
    pub events: Vec<(u16, u64, u32)>,
    /// The tick the simulation has reached (at most `end`).
    pub reached: u64,
    /// The span has been recorded.
    pub done: bool,
    /// The simulation was reset, or replaced, while recording: what was
    /// recorded is not one run.
    pub broken: bool,
    /// Events that a ring overflowed on before they were read.
    pub lost: u64,
    /// The most events to keep (0: [`MAX_RECORDED_EVENTS`]); a recording
    /// that reaches it ends there, short, and says so.
    pub max_events: usize,
    /// It ended short because it kept as many events as it may: `end` is
    /// where it stopped.
    pub truncated: bool,
}

/// The most events a recording keeps by default: 8 million (128 MB). A
/// speaker of a console can change every tick; two minutes of that is
/// hundreds of millions of events.
pub const MAX_RECORDED_EVENTS: usize = 8_000_000;

/// A [`Recording`] shared between the engine's thread and its owner.
pub type SharedRecording = Arc<Mutex<Recording>>;

/// The streams an engine core feeds.
#[derive(Default)]
pub struct StreamState {
    recorder: Option<SharedRecording>,
    probes: Vec<StreamProbe>,
    cursors: Vec<Option<StreamCursor>>,
    sink: Option<Arc<StreamRing>>,
    buf: Vec<StreamMsg>,
    /// A batch was dropped because the sink was full, and the
    /// [`StreamMsg::Lost`] that says so has not been sent yet.
    lost: bool,
    /// Batches dropped because the sink was full, in total.
    pub dropped_batches: u64,
}

impl StreamState {
    /// Whether anything is registered and there is somewhere to send it.
    #[inline]
    pub fn active(&self) -> bool {
        (self.sink.is_some() || self.recorder.is_some()) && !self.probes.is_empty()
    }

    /// Record the speakers' events from tick `start` on, for `ticks`
    /// ticks, into `recording` (which is reset). `None` stops.
    ///
    /// The recording begins with an event at `start` for each speaker
    /// found in `sim`, of the value it holds then: a speaker's events are
    /// its changes, and one that changes once during the recording must
    /// be heard to change from where it was.
    pub fn set_recorder(
        &mut self,
        recorder: Option<(SharedRecording, u64, u64)>,
        sim: Option<&Sim>,
    ) {
        let held: Vec<(u16, u64, u32)> = match (&recorder, sim) {
            (Some((_, start, _)), Some(sim)) => self
                .cursors
                .iter()
                .enumerate()
                .filter_map(|(k, c)| Some((k as u16, *start, c.as_ref()?.held(sim))))
                .collect(),
            _ => Vec::new(),
        };
        self.recorder = recorder.map(|(rec, start, ticks)| {
            if let Ok(mut r) = rec.lock() {
                let cap = if r.max_events == 0 {
                    MAX_RECORDED_EVENTS
                } else {
                    r.max_events
                };
                *r = Recording {
                    start,
                    end: start.saturating_add(ticks),
                    reached: start,
                    max_events: r.max_events,
                    ..Recording::default()
                };
                r.events = held.into_iter().take(cap).collect();
            }
            rec
        });
    }

    pub fn sink(&self) -> Option<&Arc<StreamRing>> {
        self.sink.as_ref()
    }

    pub fn set_sink(&mut self, sink: Option<Arc<StreamRing>>) {
        self.sink = sink;
    }

    pub fn probes(&self) -> &[StreamProbe] {
        &self.probes
    }

    /// Register the speakers (replacing the earlier ones) and find them
    /// in `sim`, reading from now on.
    pub fn set_probes(&mut self, probes: Vec<StreamProbe>, sim: Option<&Sim>) {
        self.probes = probes;
        self.resolve(sim);
        // The streams are numbered by the list: a stream that was another
        // speaker is another speaker now. The listener starts them afresh
        // (a recording of the old list is over).
        if let Some(sim) = sim {
            self.restart(sim);
        }
        // Nothing left to record: the recording is over, and broken.
        if self.probes.is_empty() {
            self.break_recording();
        }
    }

    /// End a recording under way as broken (the speakers went away, the
    /// simulation was reset or replaced).
    pub fn break_recording(&mut self) {
        if let Some(rec) = &self.recorder
            && let Ok(mut r) = rec.lock()
            && !r.done
        {
            r.broken = true;
            r.done = true;
        }
    }

    /// The most ticks a chunk of the simulation may run between two
    /// drains: the smallest speaker ring (a speaker writes one event a
    /// tick at most), so that no event is overwritten before it is read.
    pub fn chunk_limit(&self) -> u64 {
        self.cursors
            .iter()
            .flatten()
            .map(StreamCursor::ring_len)
            .min()
            .unwrap_or(u64::MAX)
    }

    /// Find the registered speakers in `sim` (a new program), reading
    /// from now on.
    pub fn resolve(&mut self, sim: Option<&Sim>) {
        self.cursors = self
            .probes
            .iter()
            .map(|p| {
                let sim = sim?;
                let mem = sim.mem_index(&NodePath {
                    instances: p.path.clone(),
                    node: p.node,
                })?;
                Some(StreamCursor::new(sim, mem))
            })
            .collect();
    }

    /// Tell the consumer time restarts at the simulation's tick count
    /// (a reset, or another program), and skip what the speakers hold.
    pub fn restart(&mut self, sim: &Sim) {
        if !self.active() {
            return;
        }
        for c in self.cursors.iter_mut().flatten() {
            c.resync(sim);
        }
        // A restart makes up for what was lost before it: the consumer
        // starts afresh at it. A full sink refuses it like any batch: the
        // `Lost` that the next batch begins with then says the same (time
        // goes on from that batch, earlier than before).
        if let Some(sink) = &self.sink {
            if sink.push_all(&[StreamMsg::Restart {
                tick: sim.tick_count(),
            }]) {
                self.lost = false;
            } else {
                self.lost = true;
                self.dropped_batches += 1;
            }
        }
        self.break_recording();
    }

    /// Send what the speakers logged since the last call, then a mark at
    /// the tick the simulation has reached.
    pub fn drain(&mut self, sim: &Sim) {
        if self.probes.is_empty() || (self.sink.is_none() && self.recorder.is_none()) {
            return;
        }
        self.buf.clear();
        for (k, c) in self.cursors.iter_mut().enumerate() {
            if let Some(c) = c {
                c.drain(sim, k as u16, &mut self.buf);
            }
        }
        self.buf.push(StreamMsg::Mark {
            tick: sim.tick_count(),
        });
        if let Some(rec) = &self.recorder
            && let Ok(mut r) = rec.lock()
            && !r.done
        {
            let cap = if r.max_events == 0 {
                MAX_RECORDED_EVENTS
            } else {
                r.max_events
            };
            // The speakers' events come one speaker after the other: in
            // tick order, so that a recording that runs out of room stops
            // at one tick for all of them.
            let (start, end) = (r.start, r.end);
            let mut fresh: Vec<(u16, u64, u32)> = self
                .buf
                .iter()
                .filter_map(|m| match *m {
                    StreamMsg::Event {
                        stream,
                        tick,
                        value,
                    } if tick >= start && tick < end => Some((stream, tick, value)),
                    _ => None,
                })
                .collect();
            if self.probes.len() > 1 {
                fresh.sort_by_key(|e| e.1);
            }
            for e in fresh {
                if r.events.len() >= cap {
                    // Full: it ends where the first event that did not
                    // fit was, so that the data and the span agree.
                    r.end = e.1;
                    r.reached = e.1;
                    r.truncated = true;
                    r.done = true;
                    let cut = e.1;
                    r.events.retain(|k| k.1 < cut);
                    break;
                }
                r.events.push(e);
            }
            if !r.done {
                for m in &self.buf {
                    match *m {
                        StreamMsg::Mark { tick } => {
                            r.reached = tick.clamp(r.start, r.end);
                            r.done = tick >= r.end;
                        }
                        StreamMsg::Gap { lost, .. } => r.lost += u64::from(lost),
                        _ => {}
                    }
                }
            }
        }
        let Some(sink) = &self.sink else { return };
        // A batch the ring could never hold (a long chunk of a busy
        // speaker into a small ring) keeps its newest half: the part
        // that was never sent is lost like a dropped batch.
        let cap = sink.capacity();
        if self.buf.len() + 1 > cap {
            let keep = cap / 2;
            self.buf.drain(..self.buf.len() - keep);
            self.lost = true;
            self.dropped_batches += 1;
        }
        if self.lost {
            // The gap marker goes first: what follows starts at the
            // earliest tick of this batch.
            let tick = self
                .buf
                .iter()
                .map(|m| match *m {
                    StreamMsg::Event { tick, .. }
                    | StreamMsg::Mark { tick }
                    | StreamMsg::Gap { tick, .. }
                    | StreamMsg::Restart { tick }
                    | StreamMsg::Lost { tick } => tick,
                })
                .min()
                .unwrap_or(0);
            self.buf.insert(0, StreamMsg::Lost { tick });
        }
        if sink.push_all(&self.buf) {
            self.lost = false;
        } else {
            self.lost = true;
            self.dropped_batches += 1;
        }
    }
}

/// The page's side of a stream that crossed a message boundary (the web
/// worker): puts what arrived into a ring without ever joining the two
/// sides of a gap. [`StreamRing::push_all`] takes a batch whole or not at
/// all; a refused batch is remembered, and the next one that fits is
/// preceded by the marker that says so, as [`StreamState`] does.
#[derive(Debug, Default)]
pub struct StreamRelay {
    /// Something was dropped and the marker has not been sent yet.
    lost: bool,
    /// The last [`StreamMsg::Restart`] that was dropped: time goes on from
    /// it, which a plain `Lost` would not say.
    restart: Option<u64>,
    /// Batches dropped, in total.
    pub dropped_batches: u64,
}

impl StreamRelay {
    /// Push `msgs` (in order) into `ring`, in pieces that fit it. A piece
    /// the ring refuses ends the push: the rest is dropped (the reader is
    /// not reading; more of the same would only join more of the past).
    pub fn push(&mut self, ring: &StreamRing, msgs: &[StreamMsg]) {
        // A piece must fit an empty ring with its marker.
        let piece = (ring.capacity() / 2).max(1);
        let mut at = 0;
        while at < msgs.len() {
            let end = (at + piece).min(msgs.len());
            let chunk = &msgs[at..end];
            if self.lost {
                let mut buf = Vec::with_capacity(chunk.len() + 1);
                buf.push(match self.restart {
                    Some(tick) => StreamMsg::Restart { tick },
                    None => StreamMsg::Lost {
                        tick: chunk.iter().map(msg_tick).min().unwrap_or(0),
                    },
                });
                buf.extend_from_slice(chunk);
                if ring.push_all(&buf) {
                    self.lost = false;
                    self.restart = None;
                } else {
                    self.drop_rest(&msgs[at..]);
                    return;
                }
            } else if !ring.push_all(chunk) {
                self.drop_rest(&msgs[at..]);
                return;
            }
            at = end;
        }
    }

    fn drop_rest(&mut self, rest: &[StreamMsg]) {
        self.lost = true;
        self.dropped_batches += 1;
        if let Some(tick) = rest.iter().rev().find_map(|m| match *m {
            StreamMsg::Restart { tick } => Some(tick),
            _ => None,
        }) {
            self.restart = Some(tick);
        }
    }
}

fn msg_tick(m: &StreamMsg) -> u64 {
    match *m {
        StreamMsg::Event { tick, .. }
        | StreamMsg::Mark { tick }
        | StreamMsg::Gap { tick, .. }
        | StreamMsg::Restart { tick }
        | StreamMsg::Lost { tick } => tick,
    }
}

#[cfg(test)]
#[path = "stream_tests.rs"]
mod tests;
