//! The speaker voice: turning what the Speaker parts of a circuit log
//! (`logi_sim::stream`) into sound.
//!
//! Sound is rendered in *simulated* time, a "tape": a tick is
//! `1 / clock` seconds, whatever the simulation's speed. Two stages per
//! speaker ([`Tape`] and [`Channel`]):
//!
//! 1. **Events to sim-time PCM.** Each change of the speaker's input is a
//!    step placed at its exact fractional position at 44.1 kHz *of
//!    simulated time*, as a band-limited step (a windowed-sinc impulse
//!    summed into a running level: the technique of the NES emulators'
//!    "blip buffers"), then a one-pole high-pass takes the DC out. A 1-bit
//!    pin toggled at an awkward period is then a clean square wave, not an
//!    aliased buzz.
//! 2. **Sim time to real time.** A variable-ratio resampler (cubic) reads
//!    that PCM at the *speed* of the simulation, as a fraction of its
//!    clock: pitch and tempo are exact while it keeps up, and sag together
//!    when it does not. The speed is measured from the stream's time marks
//!    against the frames played, nudged by how full the queue is (about
//!    80 ms natively), and slewed so a slowing simulation glides.
//!    Everything is counted in frames played, never in wall time, so a
//!    test drives it with a fake clock.
//!
//! Below a floor (the Sound section's, 50% by default) a speaker goes
//! quiet. A pause, a reset, a new program, a lost batch and a queue that
//! ran dry each fade out over 5 ms and back in, never stepping.
//!
//! [`SpeakerMix`] is all of it for every speaker of a design, pulling from
//! the ring the engine fills; [`render_events`] is the same synthesis
//! offline at exactly real speed, for Record and the tests.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use logi_sim::stream::{StreamMsg, StreamRing};

use super::mix::pan_gains;
use super::synth::SAMPLE_RATE;

/// Frames per second of both the simulated-time PCM and the output.
const RATE: f64 = SAMPLE_RATE as f64;

/// Taps of the band-limited step's kernel (half of them each side).
const TAPS: usize = 16;
const HALF: i64 = (TAPS / 2) as i64;
/// Fractional positions the kernel is tabulated at (and interpolated
/// between).
const PHASES: usize = 256;
/// Cut-off of the kernel, as a fraction of the Nyquist rate.
const CUTOFF: f64 = 0.92;

/// Level of a full-scale sample: a speaker is not as loud as a click.
pub const LEVEL: f32 = 0.5;

/// Most speakers (streams) one design plays.
pub const MAX_STREAMS: usize = 32;

/// Slots of a tape's delta ring (3 s of simulated time).
const DELTA_LEN: usize = 1 << 17;

/// How long a fade at a discontinuity takes, in seconds.
pub const FADE: f32 = 0.005;
/// How long the fade into and out of the floor takes, in seconds.
pub const FLOOR_FADE: f32 = 0.05;

/// The queue the tape keeps ahead of the output, in seconds.
pub const TARGET_FILL: f32 = if cfg!(target_arch = "wasm32") {
    0.150
} else {
    0.080
};

/// Most the speed follower nudges the speed by to hold the queue level.
pub const NUDGE: f64 = 0.005;

/// Most the speed may change by, per second of playing.
pub const SLEW: f64 = 1.0;

/// The queue may grow to this many times its target before the speaker
/// gives up on the old part: a simulation that runs far ahead of real time
/// (unlimited, or a ring that was not read for a while) is not played
/// seconds late but from where it is now, after a fade.
pub const MAX_FILL_FACTOR: f64 = 4.0;

/// The most simulated time one mark may add, in samples (a second):
/// nothing on the audio thread may allocate in proportion to the
/// simulation's time.
pub const MAX_MARK_JUMP: f64 = RATE;

/// The slowest clock a tape takes, in Hz (a tick of 100 s).
pub const MIN_CLOCK_HZ: f64 = 0.01;

/// How far above the floor the speed must come back to sound again.
pub const FLOOR_HYSTERESIS: f64 = 0.05;

/// A simulation this many times faster than a speaker's clock is too fast
/// for it: the speed follower holds the queue level to within half a
/// percent, nothing more. The queue is dropped (not finalised) and the
/// speaker says so, until the speed is back below [`FAST_CLEAR`].
pub const FAST_LIMIT: f64 = 1.5;
/// The speed (as a fraction of the clock) it must fall back to.
pub const FAST_CLEAR: f64 = 1.2;

/// The kernel: for each of `PHASES + 1` fractional positions, the taps of
/// a windowed-sinc impulse, summing to 1.
fn kernel() -> &'static [[f32; TAPS]] {
    static K: OnceLock<Vec<[f32; TAPS]>> = OnceLock::new();
    K.get_or_init(|| {
        (0..=PHASES)
            .map(|p| {
                let frac = p as f64 / PHASES as f64;
                let mut row = [0.0f64; TAPS];
                for (k, w) in row.iter_mut().enumerate() {
                    // The impulse sits `frac` after sample 0; tap k is
                    // sample k - (HALF - 1).
                    let x = (k as f64 - (HALF - 1) as f64) - frac;
                    let sinc = if x.abs() < 1e-12 {
                        CUTOFF
                    } else {
                        (std::f64::consts::PI * CUTOFF * x).sin() / (std::f64::consts::PI * x)
                    };
                    let t = x / HALF as f64;
                    let window = if t.abs() >= 1.0 {
                        0.0
                    } else {
                        0.42 + 0.5 * (std::f64::consts::PI * t).cos()
                            + 0.08 * (2.0 * std::f64::consts::PI * t).cos()
                    };
                    *w = sinc * window;
                }
                let sum: f64 = row.iter().sum();
                row.map(|v| (v / sum) as f32)
            })
            .collect()
    })
}

/// What the game knows about one speaker that the simulation does not.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StreamConfig {
    /// Bits of a sample.
    pub width: u8,
    /// Two's complement (centred on 0) or unsigned (centred on half
    /// scale). Ignored for one bit.
    pub signed: bool,
    pub clock: SpeakerClock,
    /// On top of the bus, 0..=1.
    pub volume: f32,
    /// -1 left .. 1 right.
    pub pan: f32,
    /// The corner of the DC-removing high-pass, in Hz.
    pub high_pass_hz: f32,
}

impl Default for StreamConfig {
    fn default() -> Self {
        Self {
            width: 1,
            signed: false,
            clock: SpeakerClock::Follow,
            volume: 1.0,
            pan: 0.0,
            high_pass_hz: 20.0,
        }
    }
}

/// What one tick is in real time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpeakerClock {
    /// The transport's tick rate (the speed chip), or the measured rate
    /// when the simulation is not paced.
    Follow,
    /// The design's own clock, in Hz.
    Hz(f64),
}

impl StreamConfig {
    /// The amplitude of a sample value: a one-bit pin is `-1` or `1`,
    /// wider samples span -1..1, all times [`LEVEL`].
    pub fn amplitude(&self, value: u32) -> f32 {
        let w = u32::from(self.width.clamp(1, 16));
        let v = value & ((1u32 << w) - 1);
        let a = if w == 1 {
            f64::from(v) * 2.0 - 1.0
        } else {
            let half = f64::from(1u32 << (w - 1));
            if self.signed {
                let s = if v >= 1 << (w - 1) {
                    f64::from(v) - f64::from(1u32 << w)
                } else {
                    f64::from(v)
                };
                s / half
            } else {
                (f64::from(v) - half) / half
            }
        };
        a as f32 * LEVEL
    }
}

/// What the UI wants to know about a speaker.
#[derive(Debug, Default)]
pub struct StreamStatus {
    /// The measured speed as a fraction of real time (`f32` bits).
    speed: AtomicU32,
    /// 0 idle, 1 buffering, 2 playing, 3 too slow for live sound, 4 too fast.
    mode: AtomicU32,
}

/// What a speaker is doing, for the tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeakerMode {
    /// Nothing is arriving (paused, or no ticks yet).
    Idle,
    Buffering,
    Playing,
    /// The speed is below the floor: quiet, and Record is the answer.
    TooSlow,
    /// The simulation runs much faster than the speaker's clock: what it
    /// plays is the newest part, in pieces.
    TooFast,
}

impl StreamStatus {
    pub fn speed(&self) -> f32 {
        f32::from_bits(self.speed.load(Ordering::Relaxed))
    }

    pub fn mode(&self) -> SpeakerMode {
        match self.mode.load(Ordering::Relaxed) {
            1 => SpeakerMode::Buffering,
            2 => SpeakerMode::Playing,
            3 => SpeakerMode::TooSlow,
            4 => SpeakerMode::TooFast,
            _ => SpeakerMode::Idle,
        }
    }

    fn set(&self, speed: f64, mode: SpeakerMode) {
        self.speed
            .store((speed as f32).to_bits(), Ordering::Relaxed);
        self.mode.store(
            match mode {
                SpeakerMode::Idle => 0,
                SpeakerMode::Buffering => 1,
                SpeakerMode::Playing => 2,
                SpeakerMode::TooSlow => 3,
                SpeakerMode::TooFast => 4,
            },
            Ordering::Relaxed,
        );
    }
}

/// Where the audio side gets its streams and settings: shared between
/// the game (which sets the configs and the floor) and the voice.
pub struct SpeakerFeed {
    ring: Arc<StreamRing>,
    configs: Mutex<Vec<StreamConfig>>,
    version: AtomicU64,
    floor: AtomicU32,
    status: Vec<StreamStatus>,
}

impl SpeakerFeed {
    pub fn new(ring: Arc<StreamRing>) -> Arc<Self> {
        Arc::new(Self {
            ring,
            configs: Mutex::new(Vec::new()),
            version: AtomicU64::new(0),
            floor: AtomicU32::new(super::mix::DEFAULT_SPEAKER_FLOOR.to_bits()),
            status: (0..MAX_STREAMS).map(|_| StreamStatus::default()).collect(),
        })
    }

    pub fn ring(&self) -> &Arc<StreamRing> {
        &self.ring
    }

    /// Set the speakers' configs, by stream number.
    pub fn set_configs(&self, configs: Vec<StreamConfig>) {
        if let Ok(mut c) = self.configs.lock()
            && *c != configs
        {
            *c = configs;
            self.version.fetch_add(1, Ordering::Release);
        }
    }

    /// The floor, as a fraction of real time.
    pub fn set_floor(&self, floor: f32) {
        let floor = if floor.is_finite() {
            floor.clamp(0.05, 0.95)
        } else {
            super::mix::DEFAULT_SPEAKER_FLOOR
        };
        self.floor.store(floor.to_bits(), Ordering::Relaxed);
    }

    pub fn floor(&self) -> f32 {
        f32::from_bits(self.floor.load(Ordering::Relaxed))
    }

    pub fn status(&self, stream: usize) -> Option<&StreamStatus> {
        self.status.get(stream)
    }
}

// ── Stage 1: events to simulated-time PCM ────────────────────────────────

/// One speaker's simulated-time PCM: band-limited steps summed as they
/// arrive, finalised up to what the time marks say is complete.
pub struct Tape {
    cfg: StreamConfig,
    /// Simulated-time samples per tick.
    per_tick: f64,
    /// The tick that is simulated-time sample 0.
    origin: u64,
    delta: Vec<f32>,
    /// The next sample to finalise.
    done: i64,
    /// The running sum of `delta` up to `done`: the band-limited level.
    acc: f32,
    /// The level the input is at now.
    level: f32,
    hp_x: f32,
    hp_y: f32,
    hp_r: f32,
    /// Finalised samples (after the high-pass).
    queue: VecDeque<f32>,
    /// The read position in `queue` (see [`Self::pull`]).
    pos: f64,
}

impl Tape {
    pub fn new(cfg: StreamConfig, clock_hz: f64, origin: u64) -> Self {
        let mut t = Self {
            cfg,
            per_tick: RATE / clock_hz.max(MIN_CLOCK_HZ),
            origin,
            delta: vec![0.0; DELTA_LEN],
            done: 0,
            acc: 0.0,
            level: 0.0,
            hp_x: 0.0,
            hp_y: 0.0,
            hp_r: 0.0,
            queue: VecDeque::new(),
            pos: 1.0,
        };
        t.restart(origin);
        t
    }

    pub fn config(&self) -> &StreamConfig {
        &self.cfg
    }

    /// Start again at `origin`: nothing queued, the input at its power-on
    /// value (0), the filter at rest.
    pub fn restart(&mut self, origin: u64) {
        self.origin = origin;
        self.delta.fill(0.0);
        self.done = 0;
        self.level = self.cfg.amplitude(0);
        self.acc = self.level;
        self.hp_x = self.level;
        self.hp_y = 0.0;
        self.hp_r = (1.0 - 2.0 * std::f64::consts::PI * f64::from(self.cfg.high_pass_hz) / RATE)
            .clamp(0.0, 1.0) as f32;
        self.queue.clear();
        // One zero of history before the first sample, for the cubic.
        self.queue.push_back(0.0);
        self.pos = 1.0;
    }

    /// Start with the input at `value` instead of 0 (no step, no
    /// filter transient).
    pub fn start_at(&mut self, value: u32) {
        self.level = self.cfg.amplitude(value);
        self.acc = self.level;
        self.hp_x = self.level;
    }

    /// Change the clock (the next ticks are `1 / clock_hz` seconds); the
    /// caller restarts the tape.
    pub fn set_clock(&mut self, clock_hz: f64) {
        self.per_tick = RATE / clock_hz.max(MIN_CLOCK_HZ);
    }

    pub fn per_tick(&self) -> f64 {
        self.per_tick
    }

    /// The clock, in ticks per second.
    pub fn clock_hz(&self) -> f64 {
        RATE / self.per_tick
    }

    /// How many samples of simulated time lie between what is final and
    /// `tick`.
    pub fn ahead(&self, tick: u64) -> f64 {
        self.at(tick) - self.done as f64
    }

    /// The simulated time of `tick`, in samples.
    fn at(&self, tick: u64) -> f64 {
        tick.saturating_sub(self.origin) as f64 * self.per_tick
    }

    /// The input became `value` at `tick`.
    pub fn event(&mut self, tick: u64, value: u32) {
        if tick < self.origin {
            return;
        }
        let new = self.cfg.amplitude(value);
        let step = new - self.level;
        self.level = new;
        if step == 0.0 {
            return;
        }
        let p = self.at(tick);
        let i = p.floor() as i64;
        let frac = ((p - i as f64) * PHASES as f64).clamp(0.0, PHASES as f64);
        let (lo, g) = (frac.floor() as usize, (frac - frac.floor()) as f32);
        let k = kernel();
        let (a, b) = (&k[lo], &k[(lo + 1).min(PHASES)]);
        let first = i - (HALF - 1);
        if first < self.done || first + TAPS as i64 > self.done + DELTA_LEN as i64 {
            // Behind what is final, or further ahead than the ring holds.
            return;
        }
        for t in 0..TAPS {
            let at = (first + t as i64) as usize & (DELTA_LEN - 1);
            self.delta[at] += step * (a[t] * (1.0 - g) + b[t] * g);
        }
    }

    fn finalise_to(&mut self, end: i64) {
        while self.done < end {
            let at = self.done as usize & (DELTA_LEN - 1);
            self.acc += self.delta[at];
            self.delta[at] = 0.0;
            let y = self.acc - self.hp_x + self.hp_r * self.hp_y;
            self.hp_x = self.acc;
            self.hp_y = y;
            self.queue.push_back(y);
            self.done += 1;
        }
    }

    /// The simulation has reached `tick`: every event before it has
    /// come, so the PCM up to it (less the kernel's reach) is final.
    pub fn mark(&mut self, tick: u64) {
        let end = self.at(tick).floor() as i64 - HALF;
        self.finalise_to(end);
    }

    /// No more events: finalise up to `tick` itself.
    pub fn finish(&mut self, tick: u64) {
        let end = self.at(tick).ceil() as i64;
        self.finalise_to(end);
    }

    /// Simulated-time samples queued beyond the read position.
    pub fn fill(&self) -> f64 {
        (self.queue.len() as f64 - self.pos - 2.0).max(0.0)
    }

    /// The simulated-time samples finalised so far (offline use).
    pub fn take_all(&mut self) -> Vec<f32> {
        self.queue.iter().skip(1).copied().collect()
    }

    /// The next output sample, reading the queue `step` samples further
    /// on (cubic, Catmull-Rom); `None` when the queue has run dry.
    pub fn pull(&mut self, step: f64) -> Option<f32> {
        let i = self.pos.floor() as usize;
        if i + 2 >= self.queue.len() {
            return None;
        }
        let t = (self.pos - i as f64) as f32;
        let (p0, p1, p2, p3) = (
            self.queue[i - 1],
            self.queue[i],
            self.queue[i + 1],
            self.queue[i + 2],
        );
        let y = p1
            + 0.5
                * t
                * (p2 - p0
                    + t * (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3 + t * (3.0 * (p1 - p2) + p3 - p0)));
        self.pos += step;
        while self.pos >= 2.0 {
            self.queue.pop_front();
            self.pos -= 1.0;
        }
        Some(y)
    }

    /// Drop everything queued but keep the timeline (for a fade that
    /// ended and a speaker that comes back).
    pub fn clear_queue(&mut self) {
        self.queue.clear();
        self.queue.push_back(0.0);
        self.pos = 1.0;
    }
}

/// How much to nudge the speed by, as a fraction of it, to hold a queue of
/// `fill` samples at `target`: up to [`NUDGE`] either way, and when the
/// queue is below half its target slower still, so that a simulation that
/// falls behind slows the tape instead of running it dry.
fn nudge(fill: f64, target: f64) -> f64 {
    let ratio = fill / target;
    if ratio >= 0.5 {
        ((ratio - 1.0) * 0.02).clamp(-NUDGE, NUDGE)
    } else {
        -NUDGE - (0.5 - ratio) * 0.8
    }
}

// ── The speed of the simulation ──────────────────────────────────────────

/// The simulation's tick rate, from the marks against the frames played.
#[derive(Debug, Default)]
struct SpeedMeter {
    /// `(frames played, tick reached)` at recent marks.
    points: VecDeque<(u64, u64)>,
}

impl SpeedMeter {
    /// The window the speed is measured over, in frames.
    const WINDOW: u64 = (RATE * 0.25) as u64;
    /// The shortest window worth reading, in frames.
    const MIN: u64 = (RATE * 0.10) as u64;

    fn mark(&mut self, frames: u64, tick: u64) {
        self.points.push_back((frames, tick));
        // Keep one point older than the window, so that it spans it.
        while self.points.len() > 2 && frames - self.points[1].0 >= Self::WINDOW {
            self.points.pop_front();
        }
    }

    fn clear(&mut self) {
        self.points.clear();
    }

    /// Ticks per real second over the window; `None` when the window is
    /// too short, or nothing has arrived for a while (paused).
    fn tick_rate(&self, frames: u64) -> Option<f64> {
        let (f1, t1) = *self.points.back()?;
        let (f0, t0) = *self.points.front()?;
        if frames.saturating_sub(f1) > Self::WINDOW || f1 - f0 < Self::MIN {
            return None;
        }
        Some(t1.saturating_sub(t0) as f64 / ((f1 - f0) as f64 / RATE))
    }

    /// Nothing has arrived for a while.
    fn idle(&self, frames: u64) -> bool {
        self.points
            .back()
            .is_none_or(|p| frames.saturating_sub(p.0) > Self::WINDOW)
    }
}

// ── Stage 2: one speaker's playback ──────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Waiting for the queue to fill.
    Buffering,
    Playing,
    /// Fading out, then doing [`Channel::then`].
    Fading,
    /// Below the floor: quiet.
    Floored,
}

/// What a fade that has ended does.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Then {
    /// Start the tape again at this tick, and buffer.
    Restart(u64),
    /// Buffer again (the queue ran dry).
    Rebuffer,
    /// Go quiet: the speed is below the floor.
    Floor,
}

/// One speaker: its tape, its speed and its gain.
struct Channel {
    tape: Tape,
    mode: Mode,
    then: Then,
    meter: SpeedMeter,
    /// The playback speed now, as a fraction of the clock, and where it
    /// is going.
    r: f64,
    r_target: f64,
    /// Whether `r` has taken a measured speed since the last restart.
    r_known: bool,
    gain: f32,
    gain_target: f32,
    gain_step: f32,
    /// The last output sample, held while the queue is dry.
    last: f32,
    /// What came after a discontinuity, until its fade has ended.
    held: Vec<StreamMsg>,
    /// The latest mark.
    mark_tick: u64,
    /// The simulation is much faster than the clock: the speed follower
    /// cannot keep up, so the queue is dropped (not finalised) and the
    /// speaker plays from where the simulation is, saying so, until the
    /// speed is back in range.
    fast: bool,
    /// Frames played at the last change of an unpaced Follow clock.
    last_clock_change: u64,
    target_fill: f64,
    /// Underruns so far (a queue that ran dry while playing).
    underruns: u64,
}

impl Channel {
    fn new(cfg: StreamConfig, clock_hz: f64, target_fill: f32, origin: u64) -> Self {
        Self {
            tape: Tape::new(cfg, clock_hz, origin),
            mode: Mode::Buffering,
            then: Then::Rebuffer,
            meter: SpeedMeter::default(),
            r: 1.0,
            r_target: 1.0,
            r_known: false,
            gain: 0.0,
            gain_target: 0.0,
            gain_step: 1.0,
            last: 0.0,
            held: Vec::new(),
            mark_tick: origin,
            fast: false,
            last_clock_change: 0,
            target_fill: f64::from(target_fill) * RATE,
            underruns: 0,
        }
    }

    fn set_gain_target(&mut self, target: f32, fade: f32) {
        self.gain_target = target;
        self.gain_step = 1.0 / (fade * RATE as f32);
    }

    /// Fade out, then do `then`.
    fn fade_to(&mut self, then: Then) {
        // What waits for a fade is older than a restart started now: the
        // restart plays from its own tick, and only what comes after it is
        // held for it.
        if matches!(then, Then::Restart(_)) {
            self.held.clear();
        }
        self.then = then;
        self.mode = Mode::Fading;
        let fade = if then == Then::Floor {
            FLOOR_FADE
        } else {
            FADE
        };
        // Never slower than a fade already under way.
        if self.gain_target > 0.0 || fade < FLOOR_FADE {
            self.set_gain_target(0.0, fade);
        } else {
            self.gain_target = 0.0;
        }
    }

    /// A message for this speaker (`stream`), at `frames` played.
    fn message(&mut self, m: StreamMsg, stream: u16, frames: u64) {
        if self.mode == Mode::Fading
            && matches!(m, StreamMsg::Event { .. } | StreamMsg::Mark { .. })
        {
            // After a discontinuity: wait for the fade (bounded).
            if self.held.len() < (1 << 16) {
                self.held.push(m);
            }
            return;
        }
        match m {
            StreamMsg::Event {
                stream: s,
                tick,
                value,
            } => {
                if s == stream && self.mode != Mode::Floored {
                    self.tape.event(tick, value);
                }
            }
            StreamMsg::Mark { tick } => {
                self.mark_tick = tick;
                self.meter.mark(frames, tick);
                if self.mode != Mode::Floored {
                    if self.tape.ahead(tick) > MAX_MARK_JUMP.max(4.0 * self.tape.per_tick()) {
                        // Far more simulated time than a queue holds (a
                        // channel that missed the start, a slow clock
                        // under an unlimited run): play from there, do
                        // not finalise seconds of it.
                        self.held.clear();
                        self.fade_to(Then::Restart(tick));
                    } else {
                        self.tape.mark(tick);
                    }
                }
            }
            StreamMsg::Gap {
                stream: s, tick, ..
            } if s == stream => {
                self.fade_to(Then::Restart(tick));
            }
            StreamMsg::Gap { .. } => {}
            StreamMsg::Restart { tick } | StreamMsg::Lost { tick } => {
                self.held.clear();
                self.meter.clear();
                self.fade_to(Then::Restart(tick));
            }
        }
    }

    /// The speed as a fraction of the clock, if it is known.
    fn speed(&self, frames: u64, clock_hz: f64) -> Option<f64> {
        Some(self.meter.tick_rate(frames)? / clock_hz.max(MIN_CLOCK_HZ))
    }

    /// Decisions that need the speed; every few dozen frames.
    fn control(&mut self, frames: u64, clock_hz: f64, floor: f64) {
        let speed = self.speed(frames, clock_hz);
        match (self.mode, speed) {
            (Mode::Buffering | Mode::Playing, Some(s)) if s < floor => {
                if self.gain > 0.0 {
                    self.fade_to(Then::Floor);
                } else {
                    self.go_quiet();
                }
            }
            (Mode::Floored, Some(s)) if s >= floor + FLOOR_HYSTERESIS => {
                self.tape.restart(self.mark_tick);
                self.mode = Mode::Buffering;
                self.r_known = false;
            }
            _ => {}
        }
        // Much faster than the clock (with a margin before it clears):
        // what is queued is dropped at once, not finalised, and the
        // channel keeps playing from where the simulation is.
        match speed {
            Some(s) if !self.fast && s > FAST_LIMIT => {
                self.fast = true;
                if matches!(self.mode, Mode::Buffering | Mode::Playing) {
                    self.held.clear();
                    self.fade_to(Then::Restart(self.mark_tick));
                }
            }
            Some(s) if self.fast && s <= FAST_CLEAR => self.fast = false,
            _ => {}
        }
        // Far too much queued: play from now on, not from long ago.
        if matches!(self.mode, Mode::Buffering | Mode::Playing)
            // (a tick of a very slow clock is itself more than the queue)
            && self.tape.fill() > (MAX_FILL_FACTOR * self.target_fill).max(4.0 * self.tape.per_tick())
        {
            self.fade_to(Then::Restart(self.mark_tick));
        }
        if let Some(s) = speed
            && self.mode != Mode::Floored
        {
            let s = s.clamp(0.02, 1.0);
            if !self.r_known {
                self.r = s;
                self.r_known = true;
            }
            let fill = self.tape.fill();
            self.r_target = (s * (1.0 + nudge(fill, self.target_fill))).clamp(0.02, 1.0 + NUDGE);
        }
    }

    fn go_quiet(&mut self) {
        self.mode = Mode::Floored;
        self.tape.clear_queue();
        self.held.clear();
        self.gain = 0.0;
        self.gain_target = 0.0;
        self.last = 0.0;
    }

    /// The fade has reached silence.
    fn faded(&mut self, stream: u16, frames: u64) {
        match self.then {
            Then::Floor => self.go_quiet(),
            Then::Rebuffer => {
                // What came during the fade goes on the tape now.
                self.mode = Mode::Buffering;
                for m in std::mem::take(&mut self.held) {
                    self.message(m, stream, frames);
                }
            }
            Then::Restart(tick) => {
                self.tape.restart(tick);
                self.mark_tick = tick;
                self.mode = Mode::Buffering;
                self.r_known = false;
                self.last = 0.0;
                for m in std::mem::take(&mut self.held) {
                    self.message(m, stream, frames);
                }
            }
        }
    }

    /// The next output sample.
    fn frame(&mut self, stream: u16, frames: u64) -> f32 {
        if self.gain < self.gain_target {
            self.gain = (self.gain + self.gain_step).min(self.gain_target);
        } else if self.gain > self.gain_target {
            self.gain = (self.gain - self.gain_step).max(self.gain_target);
        }
        let dr = SLEW / RATE;
        self.r += (self.r_target - self.r).clamp(-dr, dr);
        match self.mode {
            Mode::Floored => return 0.0,
            Mode::Buffering => {
                if self.tape.fill() >= self.target_fill {
                    self.mode = Mode::Playing;
                    self.set_gain_target(1.0, FADE);
                }
                return 0.0;
            }
            Mode::Playing | Mode::Fading => match self.tape.pull(self.r) {
                Some(v) => self.last = v,
                None if self.mode == Mode::Playing => {
                    // The queue ran dry: the last value fades out.
                    self.underruns += 1;
                    self.fade_to(Then::Rebuffer);
                }
                None => {}
            },
        }
        let out = self.last * self.gain;
        if self.mode == Mode::Fading && self.gain <= 0.0 {
            self.faded(stream, frames);
        }
        out
    }

    fn status(&self, frames: u64, speed: Option<f64>) -> (f64, SpeakerMode) {
        let mode = match self.mode {
            Mode::Floored => SpeakerMode::TooSlow,
            _ if self.meter.idle(frames) => SpeakerMode::Idle,
            _ if self.fast => SpeakerMode::TooFast,
            Mode::Playing => SpeakerMode::Playing,
            Mode::Buffering | Mode::Fading => SpeakerMode::Buffering,
        };
        (speed.unwrap_or(0.0), mode)
    }
}

/// Every speaker of a design, played from the stream ring: the source of
/// the speakers' voice. It reads the ring in whatever blocks the output
/// asks for.
pub struct SpeakerMix {
    feed: Arc<SpeakerFeed>,
    channels: Vec<Channel>,
    configs: Vec<StreamConfig>,
    version: u64,
    /// Frames played: the clock everything is counted on.
    frames: u64,
    target_fill: f32,
    /// The latest tick any mark or restart named: where a speaker that
    /// starts now starts.
    last_tick: u64,
}

impl SpeakerMix {
    pub fn new(feed: Arc<SpeakerFeed>) -> Self {
        Self::with_fill(feed, TARGET_FILL)
    }

    /// With another queue length (seconds), for tests.
    pub fn with_fill(feed: Arc<SpeakerFeed>, target_fill: f32) -> Self {
        Self {
            feed,
            channels: Vec::new(),
            configs: Vec::new(),
            version: u64::MAX,
            frames: 0,
            target_fill,
            last_tick: 0,
        }
    }

    /// Frames played so far.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// The queue of a speaker, in seconds of simulated time (tests).
    pub fn fill_seconds(&self, stream: usize) -> Option<f64> {
        Some(self.channels.get(stream)?.tape.fill() / RATE)
    }

    /// What a tick is for a speaker now, in Hz.
    pub fn clock_hz_of(&self, stream: usize) -> Option<f64> {
        Some(self.channels.get(stream)?.tape.clock_hz())
    }

    /// The playback speed of a speaker as a fraction of its clock.
    pub fn playback_speed(&self, stream: usize) -> Option<f64> {
        Some(self.channels.get(stream)?.r)
    }

    /// Times a speaker's queue ran dry while it played.
    pub fn underruns(&self, stream: usize) -> u64 {
        self.channels.get(stream).map_or(0, |c| c.underruns)
    }

    fn clock_hz(&self, cfg: &StreamConfig, ch: &Channel) -> f64 {
        match cfg.clock {
            SpeakerClock::Hz(hz) => hz,
            SpeakerClock::Follow => {
                let paced = self.feed.ring.follow_hz();
                if paced > 0.0 {
                    paced
                } else {
                    // Not paced: the rate the simulation runs at, kept
                    // while the tape runs.
                    ch.tape.clock_hz()
                }
            }
        }
    }

    fn sync_configs(&mut self) {
        let version = self.feed.version.load(Ordering::Acquire);
        if version == self.version {
            return;
        }
        let Ok(configs) = self.feed.configs.try_lock() else {
            return;
        };
        self.version = version;
        self.configs = configs.iter().copied().take(MAX_STREAMS).collect();
        drop(configs);
        self.channels.truncate(self.configs.len());
        for (k, cfg) in self.configs.iter().enumerate() {
            match self.channels.get_mut(k) {
                Some(ch) => {
                    if ch.tape.cfg != *cfg {
                        let rebuild = ch.tape.cfg.width != cfg.width
                            || ch.tape.cfg.signed != cfg.signed
                            || ch.tape.cfg.high_pass_hz != cfg.high_pass_hz
                            || ch.tape.cfg.clock != cfg.clock;
                        ch.tape.cfg = *cfg;
                        if rebuild {
                            ch.fade_to(Then::Restart(ch.mark_tick));
                        }
                    }
                }
                None => {
                    let hz = match cfg.clock {
                        SpeakerClock::Hz(h) => h,
                        SpeakerClock::Follow => {
                            let f = self.feed.ring.follow_hz();
                            if f > 0.0 { f } else { 1000.0 }
                        }
                    };
                    self.channels
                        .push(Channel::new(*cfg, hz, self.target_fill, self.last_tick));
                }
            }
        }
    }

    /// Read what the engine has sent.
    fn pump(&mut self) {
        let frames = self.frames;
        while let Some(m) = self.feed.ring.pop() {
            if let StreamMsg::Mark { tick }
            | StreamMsg::Restart { tick }
            | StreamMsg::Lost { tick } = m
            {
                self.last_tick = tick;
            }
            match m {
                StreamMsg::Event { stream, .. } | StreamMsg::Gap { stream, .. } => {
                    if let Some(ch) = self.channels.get_mut(usize::from(stream)) {
                        ch.message(m, stream, frames);
                    }
                }
                _ => {
                    for (k, ch) in self.channels.iter_mut().enumerate() {
                        ch.message(m, k as u16, frames);
                    }
                }
            }
        }
    }

    /// Follow the clock of a `Follow` speaker that the transport changed.
    fn follow_clocks(&mut self) {
        let paced = self.feed.ring.follow_hz();
        let frames = self.frames;
        for ch in &mut self.channels {
            if ch.tape.cfg.clock != SpeakerClock::Follow {
                continue;
            }
            // Paced: the transport's rate. Not paced (unlimited): the
            // rate the simulation is measured to run at, changed only when
            // it is off by a quarter and at most once a second.
            let want = if paced > 0.0 {
                paced
            } else {
                match ch.meter.tick_rate(frames) {
                    Some(r)
                        if (r / ch.tape.clock_hz() - 1.0).abs() > 0.25
                            && frames.saturating_sub(ch.last_clock_change) > RATE as u64 =>
                    {
                        ch.last_clock_change = frames;
                        r.max(1.0)
                    }
                    _ => ch.tape.clock_hz(),
                }
            };
            if (ch.tape.clock_hz() - want).abs() > 1e-9 * want.max(1.0) {
                ch.tape.set_clock(want);
                // The simulated seconds per tick changed: start the tape
                // again at the latest mark.
                ch.fade_to(Then::Restart(ch.mark_tick));
            }
        }
    }

    /// Fill `out` with stereo frames (interleaved).
    pub fn render(&mut self, out: &mut [f32]) {
        self.sync_configs();
        let floor = f64::from(self.feed.floor());
        for chunk in out.chunks_mut(2 * 64) {
            self.pump();
            self.follow_clocks();
            for k in 0..self.channels.len() {
                let cfg = self.configs[k];
                let hz = self.clock_hz(&cfg, &self.channels[k]);
                self.channels[k].control(self.frames, hz, floor);
                if let Some(status) = self.feed.status.get(k) {
                    let speed = self.channels[k].speed(self.frames, hz);
                    let (s, mode) = self.channels[k].status(self.frames, speed);
                    status.set(s, mode);
                }
            }
            for frame in chunk.chunks_mut(2) {
                let (mut l, mut r) = (0.0f32, 0.0f32);
                for (k, ch) in self.channels.iter_mut().enumerate() {
                    let cfg = self.configs[k];
                    let y = ch.frame(k as u16, self.frames) * cfg.volume.clamp(0.0, 1.0);
                    let (pl, pr) = pan_gains(cfg.pan);
                    l += y * pl;
                    r += y * pr;
                }
                frame[0] = l.clamp(-1.0, 1.0);
                if let Some(slot) = frame.get_mut(1) {
                    *slot = r.clamp(-1.0, 1.0);
                }
                self.frames += 1;
            }
        }
    }
}

/// The frames of a speakers' voice, one at a time: a block of the
/// mix is rendered when the last one is used up.
pub struct SpeakerFrames {
    mix: SpeakerMix,
    block: Vec<f32>,
    at: usize,
}

impl SpeakerFrames {
    /// Frames rendered at a time.
    const BLOCK: usize = 256;

    pub fn new(feed: Arc<SpeakerFeed>) -> Self {
        Self {
            mix: SpeakerMix::new(feed),
            block: vec![0.0; Self::BLOCK * 2],
            at: Self::BLOCK * 2,
        }
    }

    /// The next stereo frame.
    #[inline]
    pub fn next_frame(&mut self) -> (f32, f32) {
        if self.at >= self.block.len() {
            self.mix.render(&mut self.block);
            self.at = 0;
        }
        let frame = (self.block[self.at], self.block[self.at + 1]);
        self.at += 2;
        frame
    }
}

/// Render events offline, at exactly real speed: what Record plays and
/// saves. `events` are `(tick, value)` in order; the clip ends at
/// `end_tick`. Returns mono samples at 44.1 kHz. The speaker starts at
/// the level of its first event, so a recording of a machine that is
/// already running does not begin with a step: a recording's first event
/// of each speaker is the level it held when the recording started
/// (`logi_sim::stream::StreamState::set_recorder`), so its first change
/// is heard.
pub fn render_events(
    cfg: &StreamConfig,
    clock_hz: f64,
    events: &[(u64, u32)],
    end_tick: u64,
) -> Vec<f32> {
    let mut tape = Tape::new(*cfg, clock_hz, 0);
    if let Some(&(_, first)) = events.first() {
        tape.start_at(first);
    }
    for &(tick, value) in events {
        tape.mark(tick);
        tape.event(tick, value);
    }
    tape.finish(end_tick);
    let v = cfg.volume.clamp(0.0, 1.0);
    tape.take_all().into_iter().map(|s| s * v).collect()
}

/// One speaker's recorded events and how to play them.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedStream {
    pub cfg: StreamConfig,
    /// What a tick is, in Hz.
    pub clock_hz: f64,
    /// `(tick, value)` from the start of the recording (tick 0).
    pub events: Vec<(u64, u32)>,
}

/// Mix recorded speakers into stereo frames (interleaved) at 44.1 kHz and
/// exactly real speed: each speaker is rendered offline
/// ([`render_events`]) for `seconds` of its own clock (never more events or
/// samples than that, whatever its clock is), panned and summed.
pub fn render_recording(streams: &[RecordedStream], seconds: f64) -> Vec<f32> {
    let mono: Vec<Vec<f32>> = streams
        .iter()
        .map(|s| {
            let end = (seconds * s.clock_hz).ceil().max(0.0) as u64;
            let n = s.events.partition_point(|e| e.0 < end);
            render_events(&s.cfg, s.clock_hz, &s.events[..n], end)
        })
        .collect();
    let frames = mono.iter().map(Vec::len).max().unwrap_or(0);
    let mut out = vec![0.0f32; frames * 2];
    for (s, pcm) in streams.iter().zip(&mono) {
        let (l, r) = pan_gains(s.cfg.pan);
        for (i, y) in pcm.iter().enumerate() {
            out[2 * i] += y * l;
            out[2 * i + 1] += y * r;
        }
    }
    for v in &mut out {
        *v = v.clamp(-1.0, 1.0);
    }
    out
}

#[cfg(test)]
#[path = "speaker_tests.rs"]
mod tests;
