//! The engine behind a message boundary (feature `wire`): the protocol
//! between the page and the simulator's Web Worker, and [`SimHost`], the
//! worker's side of it. See `docs/web-worker-plan.md`.
//!
//! Nothing here knows about browsers. The host takes decoded messages
//! ([`SimHost::push`]), runs time-boxed batches ([`SimHost::run_batch`]) and
//! collects what to send back ([`SimHost::drain`]); the worker shell only
//! moves bytes and schedules batches, and the tests drive the same host
//! natively.
//!
//! Frames are flow controlled: at most one [`FromWorker::Frame`] is in
//! flight. The reader acknowledges it ([`ToWorker::Ack`]) when it has used
//! it; ticks go on meanwhile and the next frame is built from newer state
//! (the latest wins, nothing queues).

use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::compile::{CompileError, Options};
use crate::engine::{
    Clock, EngineEvent, LocalEngine, MemProbe, Probe, ProbeFrame, Rate, Watch, WaveSnapshot,
};
use crate::netlist::{Design, NodeId};
use crate::sim::SimOptions;
use crate::stream::{
    DEFAULT_RING_RECORDS, Recording, SharedRecording, StreamMsg, StreamProbe, StreamRing,
};
use crate::terminal::TerminalTarget;

mod words;
pub use words::MemWords;

/// The wire format's version: bump it when a message changes.
pub const PROTOCOL_VERSION: u32 = 5;

/// Identifies the simulator sources this build was made from (a hash of
/// `logi-sim/src`, taken by its build script). The page and the worker are
/// separate files, so a page can meet a worker of another deploy (a cached
/// one): they must agree on this as well as on [`PROTOCOL_VERSION`].
pub const BUILD_ID: &str = env!("LOGI_SIM_SRC_HASH");

/// Whether a worker that reports `version` and `build` can be used by this
/// build. `Err` says why not.
pub fn check_compatible(version: u32, build: &str) -> Result<(), String> {
    if version != PROTOCOL_VERSION {
        Err(format!(
            "the worker speaks protocol {version}, this page {PROTOCOL_VERSION}"
        ))
    } else if build != BUILD_ID {
        Err(format!(
            "the worker is build {build}, this page is build {BUILD_ID}"
        ))
    } else {
        Ok(())
    }
}

/// Page to worker.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ToWorker {
    /// A design revision to compile and run (a whole snapshot).
    Load {
        revision: u64,
        design: Design,
    },
    /// Root input values; later entries win.
    SetInputs(Vec<(NodeId, u64)>),
    /// Bytes for a terminal's receive queue ([`crate::engine::EngineCore::push_bytes`]),
    /// in order with the other messages, never merged.
    PushBytes {
        target: TerminalTarget,
        bytes: Vec<u8>,
    },
    SetRate(Rate),
    Step(u64),
    Reset,
    /// What to read back. Every frame built after this carries `epoch`.
    SetProbes {
        epoch: u32,
        probes: Vec<Probe>,
        mem_probes: Vec<MemProbe>,
        /// The nets to record value changes of (`EngineCore::set_watches`);
        /// part of the same message so that a frame's epoch covers them.
        watches: Vec<Watch>,
    },
    /// Forget the recorded traces (the watches stay).
    ClearWaves,
    /// Fresh copies of the probed memories at the next frame (once per
    /// drawn frame).
    RequestMems,
    /// The reader used frame `seq`.
    Ack(u64),
    /// The speakers to read out (see [`crate::stream`]), in stream order.
    StreamProbes(Vec<StreamProbe>),
    /// Whether to send the speakers' events ([`FromWorker::Stream`]).
    StreamSink(bool),
    /// Record the speakers' events for `ticks` ticks from now on (as
    /// fast as the simulation goes) and send them as
    /// [`FromWorker::Recorded`]; `None` stops.
    StreamRecord(Option<RecordSpec>),
    /// The reader took stream batch `seq` (and all before it).
    StreamAck(u64),
}

/// What to record ([`ToWorker::StreamRecord`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordSpec {
    pub ticks: u64,
    /// See [`Recording::max_events`].
    pub max_events: usize,
}

/// A batch of stream messages, numbered to be acknowledged.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamBatch {
    pub seq: u64,
    pub msgs: Vec<StreamMsg>,
}

/// A recording's progress: its header and the events recorded since the
/// last update (`events` continue at index `offset`; 0 starts over).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordedUpdate {
    pub header: Recording,
    pub offset: usize,
}

/// A probed memory in a frame.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MemUpdate {
    /// The probe does not resolve in the running program.
    Absent,
    /// The same contents as in the last frame that carried them.
    Unchanged,
    Data(MemWords),
}

/// The recorded waves in a frame.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum WaveUpdate {
    /// The same snapshot as in the last frame that carried one.
    Unchanged,
    Data(WaveSnapshot),
}

/// The wire form of a [`ProbeFrame`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WireFrame {
    pub seq: u64,
    pub revision: u64,
    pub tick: u64,
    /// The probe list these values belong to.
    pub epoch: u32,
    /// See [`ProbeFrame::restarts`].
    pub restarts: u64,
    pub values: Vec<u64>,
    pub present: Vec<bool>,
    pub mems: Vec<MemUpdate>,
    pub waves: WaveUpdate,
}

/// Worker to page.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum FromWorker {
    /// The worker runs; `jit` is whether it can run generated code. Its
    /// `version` and `build` are checked with [`check_compatible`].
    Ready {
        jit: bool,
        version: u32,
        build: String,
    },
    Event(WireEvent),
    Frame(WireFrame),
    /// The speakers' events since the last batch, in order.
    Stream(StreamBatch),
    /// A recording's progress (`header.events` holds the new events).
    Recorded(RecordedUpdate),
}

/// [`EngineEvent`] on the wire.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum WireEvent {
    Loaded {
        revision: u64,
        instrs: usize,
        slots: u32,
    },
    CompileFailed {
        revision: u64,
        errors: Vec<CompileError>,
    },
}

impl From<EngineEvent> for WireEvent {
    fn from(e: EngineEvent) -> Self {
        match e {
            EngineEvent::Loaded {
                revision,
                instrs,
                slots,
            } => WireEvent::Loaded {
                revision,
                instrs,
                slots,
            },
            EngineEvent::CompileFailed { revision, errors } => {
                WireEvent::CompileFailed { revision, errors }
            }
        }
    }
}

impl From<WireEvent> for EngineEvent {
    fn from(e: WireEvent) -> Self {
        match e {
            WireEvent::Loaded {
                revision,
                instrs,
                slots,
            } => EngineEvent::Loaded {
                revision,
                instrs,
                slots,
            },
            WireEvent::CompileFailed { revision, errors } => {
                EngineEvent::CompileFailed { revision, errors }
            }
        }
    }
}

/// Encode a message for posting.
pub fn encode<T: Serialize>(msg: &T) -> Vec<u8> {
    postcard::to_allocvec(msg).expect("messages serialize")
}

/// Decode a posted message.
pub fn decode<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Result<T, postcard::Error> {
    postcard::from_bytes(bytes)
}

/// The page's side of the frame protocol: turns [`WireFrame`]s into the
/// [`ProbeFrame`] the app reads, keeping the `Arc` of an unchanged memory
/// (so that `Arc::ptr_eq` still means "nothing to redraw").
#[derive(Debug, Default)]
pub struct FrameReceiver {
    frame: ProbeFrame,
    epoch: u32,
    /// The last frame's sequence number, to acknowledge.
    last_seq: Option<u64>,
}

impl FrameReceiver {
    /// The probe list the app uses now (see [`ToWorker::SetProbes`]):
    /// frames of another epoch are dropped.
    ///
    /// The frame shown so far was built for the old list: it goes, so that
    /// nothing reads the old probes' values at the new indices. (Until the
    /// first frame of the new epoch arrives the frame is empty.)
    pub fn set_epoch(&mut self, epoch: u32) {
        if epoch != self.epoch {
            self.frame = ProbeFrame::default();
        }
        self.epoch = epoch;
    }

    /// Take a frame. Returns the sequence number to acknowledge: a frame
    /// of an old epoch is acknowledged but not shown.
    pub fn accept(&mut self, w: WireFrame) -> u64 {
        let seq = w.seq;
        self.last_seq = Some(seq);
        if w.epoch != self.epoch {
            return seq;
        }
        let f = &mut self.frame;
        f.revision = w.revision;
        f.tick = w.tick;
        f.epoch = w.epoch;
        f.restarts = w.restarts;
        f.values = w.values;
        f.present = w.present;
        if let WaveUpdate::Data(d) = w.waves {
            f.waves = Arc::new(d);
        }
        let old = std::mem::take(&mut f.mems);
        f.mems = w
            .mems
            .into_iter()
            .enumerate()
            .map(|(i, m)| match m {
                MemUpdate::Absent => None,
                MemUpdate::Unchanged => old.get(i).cloned().flatten(),
                MemUpdate::Data(d) => Some(d.0),
            })
            .collect();
        seq
    }

    pub fn frame(&self) -> &ProbeFrame {
        &self.frame
    }
}

/// The page's side of the protocol: the surface of the threaded `Engine`
/// over messages. It produces [`ToWorker`] messages (collected by
/// [`Client::take_outgoing`], which the transport posts once per page
/// frame) and consumes [`FromWorker`] ones ([`Client::receive`]).
pub struct Client {
    out: Vec<ToWorker>,
    rx: FrameReceiver,
    events: std::collections::VecDeque<EngineEvent>,
    epoch: u32,
    /// Tick and revision of the newest frame of any epoch.
    tick: u64,
    revision: u64,
    /// The worker said it runs (and whether it can run generated code).
    ready: Option<bool>,
    /// Why the worker cannot be used (another build, or messages that do
    /// not decode), if so.
    incompatible: Option<String>,
    /// Speaker events received and not yet taken.
    stream: Vec<StreamMsg>,
    /// Where an asked-for recording is assembled.
    recorder: Option<SharedRecording>,
}

impl Default for Client {
    fn default() -> Self {
        Self::new()
    }
}

impl Client {
    pub fn new() -> Self {
        Client {
            out: Vec::new(),
            rx: FrameReceiver::default(),
            events: Default::default(),
            epoch: 0,
            tick: 0,
            revision: 0,
            ready: None,
            incompatible: None,
            stream: Vec::new(),
            recorder: None,
        }
    }

    /// The speakers to read out, in stream order.
    pub fn set_stream_probes(&mut self, probes: Vec<StreamProbe>) {
        self.out.retain(|m| !matches!(m, ToWorker::StreamProbes(_)));
        self.out.push(ToWorker::StreamProbes(probes));
    }

    /// Whether the worker sends the speakers' events.
    pub fn set_stream_sink(&mut self, on: bool) {
        self.out.push(ToWorker::StreamSink(on));
    }

    /// Record `ticks` ticks of the speakers into `rec` (which is reset),
    /// starting where the simulation is when the worker gets this.
    /// `None` stops.
    pub fn set_stream_recorder(&mut self, rec: Option<(SharedRecording, u64)>) {
        match rec {
            Some((rec, ticks)) => {
                let max_events = rec.lock().map_or(0, |r| r.max_events);
                if let Ok(mut r) = rec.lock() {
                    *r = Recording {
                        max_events,
                        ..Recording::default()
                    };
                }
                self.recorder = Some(rec);
                self.out.push(ToWorker::StreamRecord(Some(RecordSpec {
                    ticks,
                    max_events,
                })));
            }
            None => {
                self.recorder = None;
                self.out.push(ToWorker::StreamRecord(None));
            }
        }
    }

    /// The speaker events received since the last call.
    pub fn take_stream(&mut self) -> Vec<StreamMsg> {
        std::mem::take(&mut self.stream)
    }

    /// Send a design revision (a whole snapshot).
    pub fn load(&mut self, design: &Design, revision: u64) {
        // A design still waiting to be sent is replaced.
        self.out.retain(|m| !matches!(m, ToWorker::Load { .. }));
        self.out.push(ToWorker::Load {
            revision,
            design: design.clone(),
        });
    }

    /// Queued; the last value per node is sent, in one message per page
    /// frame.
    pub fn set_input(&mut self, node: NodeId, value: u64) {
        // In order with the rest: an input set before a load is applied
        // at that load's first settle, one set after it by the next tick.
        match self.out.last_mut() {
            Some(ToWorker::SetInputs(v)) => v.push((node, value)),
            _ => self.out.push(ToWorker::SetInputs(vec![(node, value)])),
        }
    }

    /// Queued in order; consecutive bytes for one terminal go in one
    /// message.
    pub fn push_bytes(&mut self, target: TerminalTarget, bytes: &[u8]) {
        if let Some(ToWorker::PushBytes {
            target: t,
            bytes: b,
        }) = self.out.last_mut()
            && *t == target
        {
            b.extend_from_slice(bytes);
            return;
        }
        self.out.push(ToWorker::PushBytes {
            target,
            bytes: bytes.to_vec(),
        });
    }

    pub fn set_rate(&mut self, rate: Rate) {
        self.out.push(ToWorker::SetRate(rate));
    }

    pub fn step(&mut self, n: u64) {
        self.out.push(ToWorker::Step(n));
    }

    pub fn reset(&mut self) {
        self.out.push(ToWorker::Reset);
    }

    /// New probe lists. Frames built for older lists are not shown.
    pub fn set_probes(
        &mut self,
        probes: Vec<Probe>,
        mem_probes: Vec<MemProbe>,
        watches: Vec<Watch>,
    ) {
        self.epoch += 1;
        self.rx.set_epoch(self.epoch);
        self.out.push(ToWorker::SetProbes {
            epoch: self.epoch,
            probes,
            mem_probes,
            watches,
        });
    }

    /// Forget the recorded traces (the watches stay).
    pub fn clear_waves(&mut self) {
        self.out.push(ToWorker::ClearWaves);
    }

    pub fn request_mems(&mut self) {
        if !self.out.iter().any(|m| matches!(m, ToWorker::RequestMems)) {
            self.out.push(ToWorker::RequestMems);
        }
    }

    /// The messages to post now: inputs coalesced into one, in order with
    /// the rest.
    ///
    /// Nothing is sent before the worker has said it runs
    /// ([`FromWorker::Ready`]): a worker whose module is still being
    /// instantiated has no message handler yet, and a message that
    /// arrives then is lost.
    pub fn take_outgoing(&mut self) -> Vec<ToWorker> {
        if self.ready.is_none() || self.incompatible.is_some() {
            return Vec::new();
        }
        let mut out = std::mem::take(&mut self.out);
        // Last value per node wins within a run of inputs (first-seen
        // order); a run stays where it was, between the messages around it.
        for m in &mut out {
            if let ToWorker::SetInputs(v) = m {
                let mut seen = std::collections::HashSet::new();
                let mut kept: Vec<(NodeId, u64)> =
                    v.drain(..).rev().filter(|(n, _)| seen.insert(*n)).collect();
                kept.reverse();
                *v = kept;
            }
        }
        out
    }

    /// Take a message from the worker.
    pub fn receive(&mut self, msg: FromWorker) {
        match msg {
            FromWorker::Ready {
                jit,
                version,
                build,
            } => match check_compatible(version, &build) {
                Ok(()) => self.ready = Some(jit),
                Err(why) => self.incompatible = Some(why),
            },
            FromWorker::Event(e) => self.events.push_back(e.into()),
            FromWorker::Stream(b) => {
                self.stream.extend(b.msgs);
                self.out.push(ToWorker::StreamAck(b.seq));
            }
            FromWorker::Recorded(u) => {
                if let Some(rec) = &self.recorder
                    && let Ok(mut r) = rec.lock()
                {
                    let mut h = u.header;
                    if u.offset == 0 {
                        h.max_events = r.max_events;
                        *r = h;
                    } else if r.events.len() == u.offset {
                        r.events.append(&mut h.events);
                        h.events = std::mem::take(&mut r.events);
                        h.max_events = r.max_events;
                        *r = h;
                    }
                }
            }
            FromWorker::Frame(f) => {
                self.tick = f.tick;
                self.revision = f.revision;
                let seq = self.rx.accept(f);
                self.out.push(ToWorker::Ack(seq));
            }
        }
    }

    pub fn try_event(&mut self) -> Option<EngineEvent> {
        self.events.pop_front()
    }

    /// The newest frame of the current probe lists.
    pub fn frame(&self) -> &ProbeFrame {
        self.rx.frame()
    }

    /// Tick of the newest frame (one frame late, never ahead).
    pub fn tick_count(&self) -> u64 {
        self.tick
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The worker is of another build, or its messages do not decode (an
    /// older worker has another format): never use it.
    pub fn mark_incompatible(&mut self, why: String) {
        self.incompatible.get_or_insert(why);
    }

    /// Why the worker must not be used, if it must not.
    pub fn incompatible(&self) -> Option<&str> {
        self.incompatible.as_deref()
    }

    /// `None` until the worker has said it runs.
    pub fn ready(&self) -> Option<bool> {
        self.ready
    }
}

/// Frames are not built faster than this (the reader draws at most about
/// 60 a second, and each costs a copy).
const FRAME_INTERVAL: Duration = Duration::from_millis(8);

/// The worker's side: one engine, an inbox of messages, an outbox of
/// replies.
pub struct SimHost {
    engine: LocalEngine,
    inbox: Vec<ToWorker>,
    outbox: Vec<FromWorker>,
    epoch: u32,
    seq: u64,
    /// A frame was sent and not yet acknowledged.
    in_flight: bool,
    /// When the last frame was built (`None`: none yet).
    last_frame: Option<Duration>,
    frame: ProbeFrame,
    /// The memory copies last sent, to send `Unchanged` for the same one.
    sent_mems: Vec<Option<Arc<[u64]>>>,
    /// The wave snapshot last sent (`None`: send the next one).
    sent_waves: Option<Arc<WaveSnapshot>>,
    /// The speakers' events come out of the engine through this ring.
    stream: Option<Arc<StreamRing>>,
    stream_seq: u64,
    stream_acked: u64,
    /// The recording asked for, and how many of its events were sent.
    recording: Option<SharedRecording>,
    rec_sent: usize,
    rec_finished: bool,
}

/// Stream batches the page may hold unread before the worker stops
/// taking events out of the ring (which then drops what does not fit
/// and says so, as for any slow reader).
const STREAM_WINDOW: u64 = 64;

impl SimHost {
    pub fn new(options: Options, sim_options: SimOptions) -> Self {
        SimHost {
            engine: LocalEngine::with_sim_options(options, sim_options),
            inbox: Vec::new(),
            outbox: Vec::new(),
            epoch: 0,
            seq: 0,
            in_flight: false,
            last_frame: None,
            frame: ProbeFrame::default(),
            sent_mems: Vec::new(),
            sent_waves: None,
            stream: None,
            stream_seq: 0,
            stream_acked: 0,
            recording: None,
            rec_sent: 0,
            rec_finished: false,
        }
    }

    /// Send what the speakers logged, and a recording's progress.
    fn flush_stream(&mut self) {
        if let Some(ring) = &self.stream
            && self.stream_seq - self.stream_acked < STREAM_WINDOW
        {
            let mut msgs = Vec::new();
            while let Some(m) = ring.pop() {
                msgs.push(m);
            }
            if !msgs.is_empty() {
                self.stream_seq += 1;
                self.outbox.push(FromWorker::Stream(StreamBatch {
                    seq: self.stream_seq,
                    msgs,
                }));
            }
        }
        if let Some(rec) = &self.recording
            && !self.rec_finished
            && let Ok(r) = rec.lock()
        {
            let new = r.events.len() > self.rec_sent;
            if new || r.done || self.rec_sent == 0 {
                let header = Recording {
                    events: r.events[self.rec_sent.min(r.events.len())..].to_vec(),
                    start: r.start,
                    end: r.end,
                    reached: r.reached,
                    done: r.done,
                    broken: r.broken,
                    lost: r.lost,
                    max_events: r.max_events,
                    truncated: r.truncated,
                };
                let offset = self.rec_sent.min(r.events.len());
                self.rec_sent = r.events.len();
                self.rec_finished = r.done;
                self.outbox
                    .push(FromWorker::Recorded(RecordedUpdate { header, offset }));
            }
        }
    }

    /// Queue a message. It takes effect at the start of the next batch.
    pub fn push(&mut self, msg: ToWorker) {
        self.inbox.push(msg);
    }

    /// Whether messages wait for the next batch.
    pub fn has_input(&self) -> bool {
        !self.inbox.is_empty()
    }

    /// The engine (diagnostics, tests).
    pub fn engine(&self) -> &LocalEngine {
        &self.engine
    }

    /// Apply the inbox. Of several designs waiting, only the last is
    /// compiled (each compile blocks the tick loop).
    fn apply_inbox(&mut self) {
        let msgs = std::mem::take(&mut self.inbox);
        let last_load = msgs
            .iter()
            .rposition(|m| matches!(m, ToWorker::Load { .. }));
        for (i, m) in msgs.into_iter().enumerate() {
            match m {
                ToWorker::Load { revision, design } => {
                    if Some(i) == last_load {
                        self.engine.load(&design, revision);
                    }
                }
                ToWorker::SetInputs(v) => {
                    for (n, x) in v {
                        self.engine.core.set_input(n, x);
                    }
                }
                ToWorker::PushBytes { target, bytes } => {
                    self.engine.core.push_bytes(target, &bytes)
                }
                ToWorker::SetRate(r) => self.engine.core.set_rate(r),
                ToWorker::Step(n) => self.engine.core.step(n),
                ToWorker::Reset => self.engine.core.reset(),
                ToWorker::SetProbes {
                    epoch,
                    probes,
                    mem_probes,
                    watches,
                } => {
                    self.epoch = epoch;
                    self.sent_mems.clear();
                    // The reader dropped its waves with the old epoch.
                    self.sent_waves = None;
                    self.engine.core.set_watches(watches);
                    self.engine.core.set_probes(probes);
                    self.engine.core.set_mem_probes(mem_probes);
                }
                ToWorker::ClearWaves => self.engine.core.clear_waves(),
                ToWorker::RequestMems => self.engine.core.request_mems(),
                ToWorker::Ack(seq) => {
                    if seq == self.seq {
                        self.in_flight = false;
                    }
                }
                ToWorker::StreamProbes(p) => self.engine.core.set_stream_probes(p),
                ToWorker::StreamSink(on) => {
                    if on {
                        let ring = self
                            .stream
                            .get_or_insert_with(|| StreamRing::new(DEFAULT_RING_RECORDS))
                            .clone();
                        self.engine.core.set_stream_sink(Some(ring));
                    } else {
                        self.stream = None;
                        self.engine.core.set_stream_sink(None);
                    }
                }
                ToWorker::StreamRecord(spec) => {
                    self.rec_sent = 0;
                    self.rec_finished = false;
                    match spec {
                        Some(RecordSpec { ticks, max_events }) => {
                            let rec = Arc::new(std::sync::Mutex::new(Recording {
                                max_events,
                                ..Recording::default()
                            }));
                            self.engine
                                .core
                                .set_stream_recorder(Some((Arc::clone(&rec), ticks)));
                            self.recording = Some(rec);
                        }
                        None => {
                            self.engine.core.set_stream_recorder(None);
                            self.recording = None;
                        }
                    }
                }
                ToWorker::StreamAck(seq) => self.stream_acked = self.stream_acked.max(seq),
            }
        }
    }

    /// Apply the inbox, run for at most `budget`, and queue the events and
    /// (if one is due) a frame. Returns the ticks run.
    pub fn run_batch(&mut self, budget: Duration, clock: Clock<'_>) -> u64 {
        self.apply_inbox();
        for e in self.engine.drain_events() {
            self.outbox.push(FromWorker::Event(e.into()));
        }
        let ran = self.engine.run_batch(budget, clock);
        self.flush_stream();
        let now = clock();
        let core = &mut self.engine.core;
        if !self.in_flight
            && (core.dirty() || core.mems_stale())
            && self
                .last_frame
                .is_none_or(|t| now.saturating_sub(t) >= FRAME_INTERVAL)
        {
            core.publish(&mut self.frame);
            self.seq += 1;
            let mems = self.frame.mems.iter().enumerate().map(|(i, m)| match m {
                None => MemUpdate::Absent,
                Some(a) => match self.sent_mems.get(i) {
                    Some(Some(sent)) if Arc::ptr_eq(sent, a) => MemUpdate::Unchanged,
                    _ => MemUpdate::Data(MemWords(Arc::clone(a))),
                },
            });
            let mems: Vec<MemUpdate> = mems.collect();
            self.sent_mems = self.frame.mems.clone();
            let waves = match &self.sent_waves {
                Some(sent) if Arc::ptr_eq(sent, &self.frame.waves) => WaveUpdate::Unchanged,
                _ => WaveUpdate::Data((*self.frame.waves).clone()),
            };
            self.sent_waves = Some(Arc::clone(&self.frame.waves));
            self.outbox.push(FromWorker::Frame(WireFrame {
                seq: self.seq,
                revision: self.frame.revision,
                tick: self.frame.tick,
                epoch: self.epoch,
                restarts: self.frame.restarts,
                values: self.frame.values.clone(),
                present: self.frame.present.clone(),
                mems,
                waves,
            }));
            self.in_flight = true;
            self.last_frame = Some(now);
        }
        ran
    }

    /// Replies queued since the last call.
    pub fn drain(&mut self) -> Vec<FromWorker> {
        std::mem::take(&mut self.outbox)
    }

    /// How long until the next batch is useful (see
    /// `EngineCore::wait_hint`): `None` = when a message arrives.
    pub fn wait_hint(&self, clock: Clock<'_>) -> Option<Duration> {
        if self.has_input() {
            return Some(Duration::ZERO);
        }
        let hint = self.engine.core.wait_hint(clock);
        // A frame waiting for the interval needs a wake-up of its own; one
        // waiting for its acknowledgement does not (the `Ack` is a message).
        if !self.in_flight && (self.engine.core.dirty() || self.engine.core.mems_stale()) {
            let due = self.last_frame.map_or(Duration::ZERO, |t| {
                (t + FRAME_INTERVAL).saturating_sub(clock())
            });
            return Some(hint.map_or(due, |h| h.min(due)));
        }
        // Tiered code still being instantiated is picked up by a batch.
        if self.engine.jit_pending() {
            let poll = Duration::from_millis(5);
            return Some(hint.map_or(poll, |h| h.min(poll)));
        }
        hint
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::fixtures;

    fn clock() -> impl Fn() -> Duration {
        let origin = std::time::Instant::now();
        move || origin.elapsed()
    }

    /// One probe per output net of every root node, and the input ports.
    fn probes(d: &Design) -> (Vec<Probe>, Vec<NodeId>) {
        let root = d.root_def();
        let mut ps = Vec::new();
        for (_, n) in &root.nodes {
            for &net in &n.outputs {
                ps.push(Probe {
                    path: Vec::new(),
                    net,
                });
            }
        }
        (ps, root.inputs.clone())
    }

    fn ready(jit: bool) -> FromWorker {
        FromWorker::Ready {
            jit,
            version: PROTOCOL_VERSION,
            build: BUILD_ID.to_string(),
        }
    }

    #[test]
    fn a_worker_of_another_version_or_build_is_refused() {
        assert!(check_compatible(PROTOCOL_VERSION, BUILD_ID).is_ok());
        assert!(check_compatible(PROTOCOL_VERSION + 1, BUILD_ID).is_err());
        assert!(check_compatible(PROTOCOL_VERSION, "0123456789abcdef").is_err());

        // A client given such a worker never sends it anything.
        let mut c = Client::new();
        c.set_rate(Rate::Unlimited);
        c.receive(FromWorker::Ready {
            jit: true,
            version: PROTOCOL_VERSION,
            build: "stale".to_string(),
        });
        assert!(c.incompatible().is_some());
        assert_eq!(c.ready(), None);
        assert!(c.take_outgoing().is_empty());

        // A worker whose messages do not decode is refused as well.
        let mut c = Client::new();
        c.mark_incompatible("undecodable".into());
        c.receive(ready(true));
        assert!(c.take_outgoing().is_empty());
        assert_eq!(c.incompatible(), Some("undecodable"));
    }

    #[test]
    fn the_worker_reports_the_builds_identity_it_would_be_checked_against() {
        // The id is a hash of the sources: never empty.
        assert!(BUILD_ID.len() >= 8);
    }

    fn host() -> SimHost {
        SimHost::new(Options::debug(), SimOptions::default())
    }

    fn frames(out: Vec<FromWorker>) -> Vec<WireFrame> {
        out.into_iter()
            .filter_map(|m| match m {
                FromWorker::Frame(f) => Some(f),
                _ => None,
            })
            .collect()
    }

    /// Bytes for a terminal cross the wire in order, consecutive ones for
    /// one terminal in one message, never merged like inputs, and the
    /// worker's engine echoes them all.
    #[test]
    fn terminal_bytes_cross_the_wire() {
        use crate::terminal::{TerminalTarget, TxCursor};
        let (d, term) = fixtures::terminal_echo(6, 4);
        let take = d.defs[d.root].find("take").unwrap();
        let target = TerminalTarget {
            path: vec![],
            node: term,
            rx_bits: 4,
        };
        let mut client = Client::new();
        client.receive(FromWorker::Ready {
            jit: false,
            version: PROTOCOL_VERSION,
            build: BUILD_ID.to_string(),
        });
        client.push_bytes(target.clone(), b"ab");
        client.push_bytes(target.clone(), b"c");
        client.set_input(take, 1);
        client.push_bytes(target.clone(), b"d");
        let out = client.take_outgoing();
        assert_eq!(out.len(), 3, "{out:?}");
        let mut h = host();
        h.push(ToWorker::Load {
            revision: 1,
            design: d,
        });
        for m in out {
            assert!(
                matches!(m, ToWorker::PushBytes { .. } | ToWorker::SetInputs(_)),
                "unexpected {m:?}"
            );
            h.push(decode(&encode(&m)).unwrap());
        }
        h.push(ToWorker::Step(50));
        h.run_batch(Duration::from_secs(5), &clock());
        let sim = h.engine().core.sim().unwrap();
        let mem = sim
            .mem_index(&crate::compile::NodePath {
                instances: vec![],
                node: term,
            })
            .unwrap();
        let mut echoed = Vec::new();
        TxCursor::new(6).drain(sim.mem(mem), &mut echoed);
        assert_eq!(echoed, b"abcd");
    }

    #[test]
    fn a_design_survives_the_wire() {
        let d = fixtures::cpu(&[0x100, 0x2FF]);
        let msg = ToWorker::Load {
            revision: 7,
            design: d.clone(),
        };
        let bytes = encode(&msg);
        let ToWorker::Load { revision, design } = decode(&bytes).unwrap() else {
            panic!("not a load");
        };
        assert_eq!(revision, 7);
        // Same compiled program: same ids, same instructions.
        let a = crate::compile::compile(&d, &Options::debug()).unwrap();
        let b = crate::compile::compile(&design, &Options::debug()).unwrap();
        assert_eq!(a.instrs.len(), b.instrs.len());
        assert_eq!(a.slot_count, b.slot_count);
        assert_eq!(design.defs.len(), d.defs.len());
        assert!(design.validate().is_ok());
    }

    #[test]
    fn the_host_matches_a_local_engine() {
        let d = fixtures::counter(16);
        let (ps, inputs) = probes(&d);

        let mut local = LocalEngine::new(Options::debug());
        local.load(&d, 1);
        local.core.set_probes(ps.clone());
        for &i in &inputs[..1] {
            local.core.set_input(i, 1);
        }
        local.core.step(1000);
        local.run_frame(Duration::from_secs(1), &clock());

        let mut h = host();
        h.push(ToWorker::Load {
            revision: 1,
            design: d.clone(),
        });
        h.push(ToWorker::SetProbes {
            epoch: 3,
            probes: ps,
            mem_probes: vec![],
            watches: vec![],
        });
        h.push(ToWorker::SetInputs(vec![(inputs[0], 1)]));
        h.push(ToWorker::Step(1000));
        h.run_batch(Duration::from_secs(1), &clock());
        let out = h.drain();
        assert!(
            out.iter()
                .any(|m| matches!(m, FromWorker::Event(WireEvent::Loaded { revision: 1, .. })))
        );
        let fs = frames(out);
        assert_eq!(fs.len(), 1);
        let mut rx = FrameReceiver::default();
        rx.set_epoch(3);
        rx.accept(fs[0].clone());
        assert_eq!(rx.frame().tick, 1000);
        assert_eq!(rx.frame().tick, local.frame().tick);
        assert_eq!(rx.frame().values, local.frame().values);
        assert_eq!(rx.frame().present, local.frame().present);
        assert_eq!(rx.frame().revision, 1);
        assert!(rx.frame().values.iter().any(|&v| v != 0));
    }

    #[test]
    fn one_frame_in_flight_until_acknowledged() {
        let d = fixtures::counter(8);
        let (ps, inputs) = probes(&d);
        let mut h = host();
        h.push(ToWorker::Load {
            revision: 1,
            design: d,
        });
        h.push(ToWorker::SetProbes {
            epoch: 1,
            probes: ps,
            mem_probes: vec![],
            watches: vec![],
        });
        h.push(ToWorker::SetInputs(vec![(inputs[0], 1)]));
        h.push(ToWorker::SetRate(Rate::Unlimited));
        let c = clock();
        let mut sent = 0;
        let mut seqs = Vec::new();
        for _ in 0..50 {
            h.run_batch(Duration::from_millis(1), &c);
            for f in frames(h.drain()) {
                sent += 1;
                seqs.push(f.seq);
            }
            // Let the frame interval pass.
            std::thread::sleep(Duration::from_millis(1));
        }
        // Nothing else is sent while the first frame is not acknowledged.
        assert_eq!(sent, 1);
        h.push(ToWorker::Ack(seqs[0]));
        let mut more = 0;
        for _ in 0..50 {
            h.run_batch(Duration::from_millis(1), &c);
            more += frames(h.drain()).len();
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(more, 1, "the next frame is built from newer state");
    }

    #[test]
    fn frames_of_an_old_probe_epoch_are_not_shown() {
        let mut rx = FrameReceiver::default();
        rx.set_epoch(2);
        let f = |seq, epoch, tick| WireFrame {
            seq,
            revision: 1,
            tick,
            epoch,
            restarts: 0,
            values: vec![tick],
            present: vec![true],
            mems: vec![],
            waves: WaveUpdate::Unchanged,
        };
        assert_eq!(rx.accept(f(1, 1, 10)), 1);
        assert_eq!(rx.frame().tick, 0, "epoch 1 frame is dropped");
        assert_eq!(rx.accept(f(2, 2, 20)), 2);
        assert_eq!(rx.frame().tick, 20);
    }

    #[test]
    fn an_unchanged_memory_keeps_its_arc() {
        let mut rx = FrameReceiver::default();
        let f = |seq, mems| WireFrame {
            seq,
            revision: 1,
            tick: seq,
            epoch: 0,
            restarts: 0,
            values: vec![],
            present: vec![],
            mems,
            waves: WaveUpdate::Unchanged,
        };
        rx.accept(f(
            1,
            vec![MemUpdate::Data(vec![1, 2, 3].into()), MemUpdate::Absent],
        ));
        let first = rx.frame().mems[0].clone().unwrap();
        rx.accept(f(2, vec![MemUpdate::Unchanged, MemUpdate::Absent]));
        assert!(Arc::ptr_eq(&first, rx.frame().mems[0].as_ref().unwrap()));
        rx.accept(f(
            3,
            vec![MemUpdate::Data(vec![4].into()), MemUpdate::Absent],
        ));
        assert!(!Arc::ptr_eq(&first, rx.frame().mems[0].as_ref().unwrap()));
        assert!(rx.frame().mems[1].is_none());
    }

    #[test]
    fn of_several_waiting_designs_only_the_last_compiles() {
        let mut h = host();
        for rev in 1..=3 {
            h.push(ToWorker::Load {
                revision: rev,
                design: fixtures::counter(8),
            });
        }
        h.run_batch(Duration::from_millis(1), &clock());
        let loaded: Vec<u64> = h
            .drain()
            .into_iter()
            .filter_map(|m| match m {
                FromWorker::Event(WireEvent::Loaded { revision, .. }) => Some(revision),
                _ => None,
            })
            .collect();
        assert_eq!(loaded, vec![3]);
    }

    #[test]
    fn a_compile_error_travels_and_the_old_program_runs() {
        let mut h = host();
        h.push(ToWorker::Load {
            revision: 1,
            design: fixtures::counter(8),
        });
        h.run_batch(Duration::from_millis(1), &clock());
        h.drain();
        let bad = fixtures::ring_oscillator(3).design;
        let bytes = encode(&ToWorker::Load {
            revision: 2,
            design: bad,
        });
        h.push(decode(&bytes).unwrap());
        h.run_batch(Duration::from_millis(1), &clock());
        let out = h.drain();
        assert!(out.iter().any(|m| matches!(
            m,
            FromWorker::Event(WireEvent::CompileFailed { revision: 2, .. })
        )));
        assert_eq!(h.engine().core.revision(), 1);
    }

    /// Run a client and a host against each other until `rounds` rounds
    /// have passed, through the bytes; returns the stream messages seen.
    fn pump(c: &mut Client, h: &mut SimHost, rounds: usize) -> Vec<StreamMsg> {
        let clk = clock();
        let mut seen = Vec::new();
        for _ in 0..rounds {
            for m in c.take_outgoing() {
                h.push(decode(&encode(&m)).unwrap());
            }
            h.run_batch(Duration::from_millis(2), &clk);
            for m in h.drain() {
                c.receive(decode(&encode(&m)).unwrap());
            }
            seen.extend(c.take_stream());
        }
        seen
    }

    fn event_list(msgs: &[StreamMsg]) -> Vec<(u16, u64, u32)> {
        msgs.iter()
            .filter_map(|m| match *m {
                StreamMsg::Event {
                    stream,
                    tick,
                    value,
                } => Some((stream, tick, value)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_beeper_streams_the_same_events_over_the_wire_as_in_the_engine() {
        let (d, spk) = fixtures::beeper(8, 4, 8);
        let probes = vec![StreamProbe {
            path: vec![],
            node: spk,
        }];
        // The engine itself.
        let mut core = crate::engine::EngineCore::new(Options::debug());
        let ring = StreamRing::new(4096);
        core.set_stream_sink(Some(ring.clone()));
        core.set_stream_probes(probes.clone());
        core.load(&d, 1);
        core.step(300);
        let start = std::time::Instant::now();
        let clk = || start.elapsed();
        for _ in 0..20 {
            core.run(Duration::from_millis(2), &clk);
        }
        let mut direct = Vec::new();
        while let Some(m) = ring.pop() {
            direct.push(m);
        }
        // The same over the wire.
        let mut c = Client::new();
        let mut h = host();
        c.receive(ready(false));
        c.load(&d, 1);
        c.set_stream_probes(probes);
        c.set_stream_sink(true);
        c.step(300);
        let wired = pump(&mut c, &mut h, 20);
        assert!(!event_list(&direct).is_empty());
        assert_eq!(event_list(&wired), event_list(&direct));
        assert!(
            wired
                .iter()
                .any(|m| matches!(m, StreamMsg::Mark { tick } if *tick >= 300))
        );
        // Switched off, nothing more comes.
        c.set_stream_sink(false);
        c.step(100);
        assert!(event_list(&pump(&mut c, &mut h, 10)).is_empty());
    }

    #[test]
    fn a_recording_is_made_in_the_worker_and_arrives_whole() {
        let (d, spk) = fixtures::beeper(8, 4, 8);
        let mut c = Client::new();
        let mut h = host();
        c.receive(ready(false));
        c.load(&d, 1);
        c.set_stream_probes(vec![StreamProbe {
            path: vec![],
            node: spk,
        }]);
        let rec = SharedRecording::default();
        c.set_stream_recorder(Some((rec.clone(), 400)));
        c.set_rate(Rate::Unlimited);
        for _ in 0..40 {
            pump(&mut c, &mut h, 1);
            if rec.lock().unwrap().done {
                break;
            }
        }
        let r = rec.lock().unwrap().clone();
        assert!(r.done && !r.broken, "{r:?}");
        assert_eq!(r.end - r.start, 400);
        // The level held at the start, then an edge every four ticks.
        assert_eq!(r.events[0], (0, r.start, 0));
        let ticks: Vec<u64> = r.events[1..].iter().map(|e| e.1).collect();
        assert!(ticks.len() >= 90, "{}", ticks.len());
        assert!(ticks.windows(2).all(|w| w[1] - w[0] == 4), "{ticks:?}");
    }

    #[test]
    fn a_page_that_stops_reading_does_not_make_the_worker_queue_without_end() {
        let (d, spk) = fixtures::beeper(2, 1, 8);
        let mut c = Client::new();
        let mut h = host();
        c.receive(ready(false));
        c.load(&d, 1);
        c.set_stream_probes(vec![StreamProbe {
            path: vec![],
            node: spk,
        }]);
        c.set_stream_sink(true);
        c.set_rate(Rate::Unlimited);
        let clk = clock();
        for m in c.take_outgoing() {
            h.push(m);
        }
        // Never acknowledged.
        let mut batches = 0;
        for _ in 0..300 {
            h.run_batch(Duration::from_millis(1), &clk);
            batches += h
                .drain()
                .iter()
                .filter(|m| matches!(m, FromWorker::Stream(_)))
                .count();
        }
        assert!(batches as u64 <= STREAM_WINDOW, "{batches}");
        assert!(batches > 0);
    }

    #[test]
    fn a_client_and_a_host_in_a_loop_agree() {
        let d = fixtures::counter(16);
        let (ps, inputs) = probes(&d);
        let mut c = Client::new();
        let mut h = host();
        c.load(&d, 1);
        c.set_probes(ps, vec![], vec![]);
        c.set_input(inputs[0], 0);
        c.set_input(inputs[0], 1); // the last one wins
        c.set_rate(Rate::Unlimited);
        let clk = clock();
        assert!(c.take_outgoing().is_empty(), "nothing before Ready");
        c.receive(ready(false));
        let mut frames_seen = 0;
        for _ in 0..40 {
            for m in c.take_outgoing() {
                // Through the bytes, as in the browser.
                h.push(decode(&encode(&m)).unwrap());
            }
            h.run_batch(Duration::from_millis(1), &clk);
            for m in h.drain() {
                if matches!(m, FromWorker::Frame(_)) {
                    frames_seen += 1;
                }
                c.receive(decode(&encode(&m)).unwrap());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(frames_seen > 3, "acknowledged frames keep coming");
        assert!(c.tick_count() > 0);
        assert_eq!(c.frame().tick, c.tick_count());
        assert_eq!(c.revision(), 1);
        assert!(matches!(
            c.try_event(),
            Some(EngineEvent::Loaded { revision: 1, .. })
        ));
        // The counter counts: the output differs from tick to tick.
        assert!(c.frame().values.iter().any(|&v| v != 0));
    }

    #[test]
    fn a_new_probe_list_hides_the_old_frame_and_its_frame_is_a_new_one() {
        let mut c = Client::new();
        c.receive(ready(false));
        c.set_probes(vec![], vec![], vec![]);
        let f = |epoch| WireFrame {
            seq: u64::from(epoch),
            revision: 1,
            tick: 7,
            epoch,
            restarts: 0,
            values: vec![u64::from(epoch)],
            present: vec![true],
            mems: vec![],
            waves: WaveUpdate::Unchanged,
        };
        c.receive(FromWorker::Frame(f(1)));
        assert_eq!(c.frame().values, vec![1]);
        let before = (c.frame().revision, c.frame().tick, c.frame().epoch);

        // Switching views while paused: nothing of the old view remains.
        c.set_probes(vec![], vec![], vec![]);
        assert!(c.frame().values.is_empty(), "the old frame is gone");
        assert_eq!(c.frame().epoch, 0);

        // The frame for the new list has the same revision and tick, and
        // is told apart from the old one by its epoch (a reader's cache
        // key includes it).
        c.receive(FromWorker::Frame(f(2)));
        let after = (c.frame().revision, c.frame().tick, c.frame().epoch);
        assert_eq!(c.frame().values, vec![2]);
        assert_eq!((before.0, before.1), (after.0, after.1));
        assert_ne!(before, after);
    }

    #[test]
    fn inputs_set_before_a_load_are_settled_by_it() {
        // `en` set to 1 before the load, nothing running (paused): the
        // first frame is what a local engine shows in the same order.
        let d = fixtures::counter(8);
        let (ps, inputs) = probes(&d);
        let en = inputs[0];

        let mut local = LocalEngine::new(Options::debug());
        local.core.set_input(en, 1);
        local.load(&d, 1);
        local.core.set_probes(ps.clone());
        local.run_frame(Duration::from_millis(1), &clock());

        let run = |inputs_first: bool| {
            let mut c = Client::new();
            let mut h = host();
            c.receive(ready(false));
            if inputs_first {
                c.set_input(en, 1);
                c.load(&d, 1);
            } else {
                c.load(&d, 1);
                c.set_input(en, 1);
            }
            c.set_probes(ps.clone(), vec![], vec![]);
            let clk = clock();
            for _ in 0..3 {
                for m in c.take_outgoing() {
                    h.push(decode(&encode(&m)).unwrap());
                }
                h.run_batch(Duration::from_millis(1), &clk);
                for m in h.drain() {
                    c.receive(decode(&encode(&m)).unwrap());
                }
            }
            c.frame().clone()
        };
        let first = run(true);
        assert_eq!(first.tick, 0, "paused");
        assert_eq!(first.values, local.frame().values);
        // Sensitive to the order: an input set after the load only takes
        // effect at the next tick.
        assert_ne!(run(false).values, first.values);
    }

    #[test]
    fn watches_through_the_client_record_what_the_local_engine_records() {
        let d = fixtures::counter(8);
        let (ps, inputs) = probes(&d);
        let en = inputs[0];
        // Watch the counter's output net, the last probe of the root.
        let watch = |p: &Probe| Watch {
            id: 9,
            probe: Some(p.clone()),
        };
        let watches: Vec<Watch> = ps.iter().map(watch).take(1).collect();

        let mut local = LocalEngine::new(Options::debug());
        local.load(&d, 1);
        local.core.set_input(en, 1);
        local.core.set_watches(watches.clone());
        local.core.set_probes(ps.clone());
        local.core.step(50);
        local.run_frame(Duration::from_secs(1), &clock());
        assert!(
            !local.frame().waves.signals[0].changes.is_empty(),
            "the counter counts: there are changes to compare"
        );

        let mut c = Client::new();
        let mut h = host();
        c.receive(ready(false));
        c.load(&d, 1);
        c.set_input(en, 1);
        c.set_probes(ps, vec![], watches);
        c.step(50);
        let clk = clock();
        let pump = |c: &mut Client, h: &mut SimHost| {
            for m in c.take_outgoing() {
                h.push(decode(&encode(&m)).unwrap());
            }
            h.run_batch(Duration::from_millis(1), &clk);
            for m in h.drain() {
                c.receive(decode(&encode(&m)).unwrap());
            }
            // Let the frame interval pass.
            std::thread::sleep(Duration::from_millis(10));
        };
        for _ in 0..4 {
            pump(&mut c, &mut h);
        }
        assert_eq!(*c.frame().waves, *local.frame().waves);

        // Unchanged waves are not sent again (the same `Arc` stays), and
        // clearing them reaches the worker and comes back.
        let before = Arc::clone(&c.frame().waves);
        for _ in 0..3 {
            pump(&mut c, &mut h);
        }
        assert!(Arc::ptr_eq(&before, &c.frame().waves));
        local.core.clear_waves();
        local.run_frame(Duration::from_millis(1), &clock());
        c.clear_waves();
        for _ in 0..4 {
            pump(&mut c, &mut h);
        }
        assert_eq!(*c.frame().waves, *local.frame().waves);
        assert_ne!(*c.frame().waves, *before);
    }
}
