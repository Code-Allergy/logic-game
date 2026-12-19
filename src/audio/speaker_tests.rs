//! The speaker voice, measured: pitch, aliasing, DC, clicks, and the
//! speed follower driven by a fake simulation (everything is counted in
//! frames played, so no test waits for time).

use std::f64::consts::PI;
use std::sync::Arc;

use logi_sim::stream::{StreamMsg, StreamRing};

use super::*;
use crate::audio::synth::SAMPLE_RATE;

const RATE: f64 = SAMPLE_RATE as f64;

fn one_bit() -> StreamConfig {
    StreamConfig {
        width: 1,
        ..StreamConfig::default()
    }
}

/// The events of a square wave of `period` ticks, high for `high` of
/// them, for `seconds` of simulated time at `clock` Hz.
fn square(period: u64, high: u64, clock: f64, seconds: f64) -> (Vec<(u64, u32)>, u64) {
    let end = (clock * seconds) as u64;
    let mut ev = Vec::new();
    let mut t = 0;
    while t < end {
        ev.push((t, 1));
        ev.push((t + high, 0));
        t += period;
    }
    (ev, end)
}

/// The mean frequency of `samples` from its rising zero crossings (linear
/// interpolation between samples), over all the whole cycles in it.
fn frequency(samples: &[f32]) -> f64 {
    let mut crossings = Vec::new();
    for (i, w) in samples.windows(2).enumerate() {
        if w[0] < 0.0 && w[1] >= 0.0 {
            crossings.push(i as f64 + f64::from(-w[0]) / f64::from(w[1] - w[0]));
        }
    }
    assert!(crossings.len() > 10, "{} crossings", crossings.len());
    let cycles = (crossings.len() - 1) as f64;
    cycles / (crossings[crossings.len() - 1] - crossings[0]) * RATE
}

fn cents(got: f64, want: f64) -> f64 {
    1200.0 * (got / want).log2()
}

#[test]
fn a_square_wave_is_within_a_cent_of_its_pitch_at_awkward_periods() {
    let cfg = one_bit();
    // (clock, period in ticks, high ticks): a beeper at several speed
    // chips and at the NES's and Game Boy's clocks.
    for (clock, period, high) in [
        (1_000_000.0, 2273u64, 1136u64),
        (1_000_000.0, 2272, 1000),
        (100_000.0, 227, 113),
        (44_100.0, 100, 50),
        (44_100.0, 98, 37),
        (5_369_318.0, 12_203, 6_101),
        (4_194_304.0, 9_533, 4_000),
        (1_000_000.0, 97, 48),
        (1_000_000.0, 101, 53),
    ] {
        let (events, end) = square(period, high, clock, 1.0);
        let pcm = render_events(&cfg, clock, &events, end);
        assert!(pcm.len() > 44_000);
        let want = clock / period as f64;
        let got = frequency(&pcm[4410..]);
        assert!(
            cents(got, want).abs() < 1.0,
            "{clock} Hz clock, period {period}: {got} Hz for {want} Hz ({} cents)",
            cents(got, want)
        );
    }
}

/// The strongest power of `samples` below 16 kHz that is not within a few
/// bins of a harmonic of `f0` (so: aliasing, and noise), in dB relative
/// to the power at the fundamental. Above 16 kHz the kernel's transition
/// band lets the image of a harmonic just past the Nyquist rate through
/// (a 22.5 kHz fifth harmonic comes back at 21.6 kHz); that is not heard.
fn off_comb_db(samples: &[f32], f0: f64) -> f64 {
    let len = 1 << 15;
    let window = crate::audio::analysis::fft::hann(len);
    let spectrum = crate::audio::analysis::fft::power_spectrum(&samples[..len], len, Some(&window));
    let bin = |hz: f64| (hz / RATE * len as f64).round() as i64;
    let fundamental = spectrum[bin(f0) as usize - 2..=bin(f0) as usize + 2]
        .iter()
        .copied()
        .fold(0.0f32, f32::max);
    let mut worst = 0.0f32;
    for (k, p) in spectrum
        .iter()
        .enumerate()
        .take(bin(16_000.0) as usize)
        .skip(40)
    {
        let near_comb = (1..=20).any(|h| (k as i64 - bin(f0 * f64::from(h))).abs() <= 6);
        if !near_comb {
            worst = worst.max(*p);
        }
    }
    10.0 * f64::from(worst / fundamental).log10()
}

#[test]
fn a_one_bit_pin_at_an_awkward_period_does_not_alias() {
    let cfg = one_bit();
    // 10.3 kHz: its third harmonic (30.9 kHz) would fold to 13.2 kHz if the
    // steps were placed on the sample grid. A 4.5 kHz and a 7.3 kHz too.
    for (clock, period) in [(1_000_000.0, 97u64), (1_000_000.0, 222), (1_000_000.0, 137)] {
        let (events, end) = square(period, period / 2, clock, 1.0);
        let pcm = render_events(&cfg, clock, &events, end);
        let f0 = clock / period as f64;
        let db = off_comb_db(&pcm[4410..], f0);
        assert!(db < -45.0, "{f0:.0} Hz: {db:.1} dB off the harmonics");
    }
    // The same wave with its edges moved to the sample grid (what a
    // sampled pin would give) is a noisy alias mess: the measure sees it.
    let mut naive = vec![-0.5f32; 44_100];
    let period = 97.0f64;
    for (i, s) in naive.iter_mut().enumerate() {
        let t = i as f64 * 1_000_000.0 / RATE;
        if (t % period) < period / 2.0 {
            *s = 0.5;
        }
    }
    let db = off_comb_db(&naive[4410..], 1_000_000.0 / period);
    assert!(db > -35.0, "the naive render is {db:.1} dB off the comb");
}

/// A recording begins with the level each speaker held (logi-sim's
/// recorder writes it at tick 0): a pin that was high and falls once is
/// heard to fall, not taken to have been low all along.
#[test]
fn a_recorded_pin_that_falls_once_is_heard_to_fall() {
    let cfg = one_bit();
    let pcm = render_events(&cfg, 44_100.0, &[(0, 1), (22_050, 0)], 44_100);
    let loudest = |s: &[f32]| s.iter().fold(0.0f32, |a, s| a.max(s.abs()));
    assert!(loudest(&pcm[..20_000]) < 0.2, "no onset step");
    assert!(loudest(&pcm[22_000..22_100]) > 0.1, "the fall is heard");
}

#[test]
fn a_pin_left_high_is_silence_and_a_dac_has_no_offset() {
    let cfg = one_bit();
    // High from the start of the run and never changing.
    let pcm = render_events(&cfg, 44_100.0, &[(0, 1)], 44_100);
    assert!(pcm[0].abs() < 0.2);
    let tail = &pcm[pcm.len() / 2..];
    assert!(
        tail.iter().all(|s| s.abs() < 1e-3),
        "{}",
        tail.iter().fold(0.0f32, |a, s| a.max(s.abs()))
    );
    // An 8-bit unsigned DAC sawtooth around a mid-level value: its mean is
    // zero, wherever the wave sits.
    let dac = StreamConfig {
        width: 8,
        signed: false,
        ..cfg
    };
    let events: Vec<(u64, u32)> = (0..88_200u64).map(|t| (t, 180 + (t % 40) as u32)).collect();
    let pcm = render_events(&dac, 44_100.0, &events, 88_200);
    let mean = pcm[22_050..].iter().sum::<f32>() / (pcm.len() - 22_050) as f32;
    assert!(mean.abs() < 2e-3, "mean {mean}");
}

#[test]
fn an_amplitude_is_centred_and_scaled() {
    let one = one_bit();
    assert_eq!(one.amplitude(0), -LEVEL);
    assert_eq!(one.amplitude(1), LEVEL);
    let unsigned = StreamConfig { width: 8, ..one };
    assert_eq!(unsigned.amplitude(128), 0.0);
    assert_eq!(unsigned.amplitude(0), -LEVEL);
    assert!((unsigned.amplitude(255) - LEVEL * 127.0 / 128.0).abs() < 1e-6);
    let signed = StreamConfig {
        signed: true,
        ..unsigned
    };
    assert_eq!(signed.amplitude(0), 0.0);
    assert_eq!(signed.amplitude(127), LEVEL * 127.0 / 128.0);
    assert_eq!(signed.amplitude(128), -LEVEL);
    assert_eq!(signed.amplitude(255), -LEVEL / 128.0);
    // Bits above the width are ignored.
    assert_eq!(signed.amplitude(0x1_00), signed.amplitude(0));
    let sixteen = StreamConfig {
        width: 16,
        signed: true,
        ..one
    };
    assert_eq!(sixteen.amplitude(0x8000), -LEVEL);
}

// ── A fake simulation and the clock of frames played ─────────────────────

/// A simulation feeding a ring, a block at a time, at a chosen speed
/// (ticks per frame played), and the mix that plays it.
struct Rig {
    feed: Arc<SpeakerFeed>,
    mix: SpeakerMix,
    /// The tick the fake simulation has reached.
    tick: u64,
    /// Ticks per frame played: 1 is real time at the 44.1 kHz clock.
    speed: f64,
    owed: f64,
    /// Whole-sample sine of this many Hz (at the 44.1 kHz clock) on an
    /// 8-bit signed DAC.
    hz: f64,
    /// The sample the DAC showed last.
    last_value: Option<u32>,
    played: Vec<f32>,
    block: usize,
}

impl Rig {
    fn new(speed: f64, hz: f64) -> Self {
        let ring = StreamRing::new(1 << 16);
        let feed = SpeakerFeed::new(ring);
        let cfg = StreamConfig {
            width: 8,
            signed: true,
            clock: SpeakerClock::Hz(RATE),
            ..StreamConfig::default()
        };
        feed.set_configs(vec![cfg]);
        let mix = SpeakerMix::new(feed.clone());
        Self {
            feed,
            mix,
            tick: 0,
            speed,
            owed: 0.0,
            hz,
            last_value: None,
            played: Vec::new(),
            block: 128,
        }
    }

    /// The config the rig's speaker was made with.
    fn cfg(&self) -> StreamConfig {
        StreamConfig {
            width: 8,
            signed: true,
            clock: SpeakerClock::Hz(RATE),
            ..StreamConfig::default()
        }
    }

    fn sample(&self, tick: u64) -> u32 {
        let v = (110.0 * (2.0 * PI * self.hz * tick as f64 / RATE).sin()).round() as i32;
        (v & 0xFF) as u32
    }

    /// The simulation runs `ticks` more ticks and tells the ring.
    fn produce(&mut self, ticks: u64) {
        let ring = self.feed.ring().clone();
        let mut batch = Vec::new();
        for t in self.tick..self.tick + ticks {
            let v = self.sample(t);
            if self.last_value != Some(v) {
                batch.push(StreamMsg::Event {
                    stream: 0,
                    tick: t,
                    value: v,
                });
                self.last_value = Some(v);
            }
        }
        self.tick += ticks;
        batch.push(StreamMsg::Mark { tick: self.tick });
        for chunk in batch.chunks(4096) {
            assert!(ring.push_all(chunk), "the ring is big enough");
        }
    }

    /// One block: the simulation runs for the block's time at `speed`
    /// (unless `stalled`, when the ticks it owes wait), then the block is
    /// played. Returns the left samples.
    fn block(&mut self, stalled: bool) -> Vec<f32> {
        self.block_with(stalled, false)
    }

    /// [`Self::block`]; a stalled simulation that `catch_up` runs the
    /// ticks it owes at once when it is back (a paced engine does, for a
    /// short stall); one that does not has lost them (a pause).
    fn block_with(&mut self, stalled: bool, catch_up: bool) -> Vec<f32> {
        if !stalled || catch_up {
            self.owed += self.speed * self.block as f64;
        }
        if !stalled {
            let n = self.owed.floor();
            self.owed -= n;
            self.produce(n as u64);
        }
        let mut out = vec![0.0f32; self.block * 2];
        self.mix.render(&mut out);
        let left: Vec<f32> = out.iter().step_by(2).copied().collect();
        self.played.extend_from_slice(&left);
        left
    }

    fn run(&mut self, seconds: f64) {
        let n = (seconds * RATE / self.block as f64) as usize;
        for _ in 0..n {
            self.block(false);
        }
    }

    /// The loudest step between neighbouring samples from `from` on.
    fn max_step(&self, from: usize) -> f32 {
        self.played[from..]
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max)
    }

    fn peak(&self, from: usize, to: usize) -> f32 {
        self.played[from..to]
            .iter()
            .fold(0.0f32, |a, s| a.max(s.abs()))
    }
}

#[test]
fn a_simulation_at_the_clock_plays_at_exact_pitch_with_the_queue_held() {
    let mut rig = Rig::new(1.0, 1000.0);
    rig.run(6.0);
    assert_eq!(rig.mix.underruns(0), 0);
    // After the buffering (80 ms), the tone is 1 kHz, within the nudge.
    let from = (RATE * 1.0) as usize;
    let got = frequency(&rig.played[from..]);
    assert!(cents(got, 1000.0).abs() < 4.0, "{got} Hz");
    let fill = rig.mix.fill_seconds(0).unwrap();
    assert!((0.07..=0.09).contains(&fill), "fill {fill}");
    // Loud, and no step the sine does not have: 1 kHz at 0.43 peak moves
    // 2 pi f A / fs = 0.061 per sample.
    assert!(rig.peak(from, rig.played.len()) > 0.4);
    assert!(rig.max_step(from) < 0.07, "{}", rig.max_step(from));
    // The playback speed is 1 (within the nudge).
    let r = rig.mix.playback_speed(0).unwrap();
    assert!((r - 1.0).abs() < 0.006, "{r}");
}

#[test]
fn stalls_of_forty_milliseconds_are_absorbed() {
    let mut rig = Rig::new(1.0, 440.0);
    // Two minutes; every two seconds the simulation stalls for 40 ms
    // (7 blocks of 128 frames = 20 ms... 14 of them) and then catches up.
    let blocks_per_s = RATE / rig.block as f64;
    let stall_blocks = (0.040 * blocks_per_s).ceil() as usize;
    let mut fills = Vec::new();
    let mut min_fill = f64::MAX;
    for b in 0..(120.0 * blocks_per_s) as usize {
        let into = b % (2.0 * blocks_per_s) as usize;
        let stalled = into < stall_blocks && b > blocks_per_s as usize;
        rig.block_with(stalled, true);
        let fill = rig.mix.fill_seconds(0).unwrap();
        if b > (2.0 * blocks_per_s) as usize {
            min_fill = min_fill.min(fill);
            // Away from a stall (200 ms later), the queue is back at 80 ms.
            if into > (0.2 * blocks_per_s) as usize {
                fills.push(fill);
            }
        }
    }
    assert_eq!(rig.mix.underruns(0), 0, "never ran dry");
    assert!(min_fill > 0.030, "the queue went down to {min_fill}");
    let mean = fills.iter().sum::<f64>() / fills.len() as f64;
    assert!((0.070..=0.090).contains(&mean), "mean fill {mean}");
    assert!(
        fills.iter().all(|f| (0.065..=0.095).contains(f)),
        "{:?}",
        fills
            .iter()
            .fold((f64::MAX, 0.0f64), |a, f| (a.0.min(*f), a.1.max(*f)))
    );
    // And it never clicked: the 440 Hz sine's own step is 0.03.
    assert!(
        rig.max_step(RATE as usize) < 0.07,
        "{}",
        rig.max_step(RATE as usize)
    );
}

#[test]
fn a_slowing_simulation_glides_down_and_the_pitch_follows() {
    // 100% for 3 s, then the simulation drops to 60%.
    let mut rig = Rig::new(1.0, 1000.0);
    rig.run(3.0);
    let at_drop = rig.played.len();
    rig.speed = 0.6;
    let mut speeds = Vec::new();
    for _ in 0..(6.0 * RATE / rig.block as f64) as usize {
        rig.block(false);
        speeds.push(rig.mix.playback_speed(0).unwrap());
    }
    // r goes down, never faster than the slew limit; it may come up a
    // little (the nudge that holds the queue is 0.5%).
    let per_block = SLEW * rig.block as f64 / RATE;
    for w in speeds.windows(2) {
        assert!(w[1] <= w[0] + 0.006, "{} then {}", w[0], w[1]);
        assert!(w[0] - w[1] <= per_block + 1e-9, "{} then {}", w[0], w[1]);
    }
    // The glide is a glide: halfway down a second after the drop, and
    // all the way within three.
    let per_second = (RATE / rig.block as f64) as usize;
    assert!(speeds[per_second] < 0.9 && speeds[per_second] > 0.55);
    assert!(speeds[3 * per_second] < 0.62);
    // It ends at the new speed, within the nudge.
    let r = *speeds.last().unwrap();
    assert!((r - 0.6).abs() < 0.01, "{r}");
    // 1 kHz at 60% is 600 Hz.
    let tail = &rig.played[rig.played.len() - 2 * RATE as usize..];
    let got = frequency(tail);
    assert!(cents(got, 600.0).abs() < 20.0, "{got} Hz");
    // No click on the way, and it did not go quiet.
    assert!(rig.max_step(at_drop) < 0.07, "{}", rig.max_step(at_drop));
    assert!(rig.peak(rig.played.len() - 4410, rig.played.len()) > 0.3);
    assert!(
        rig.mix.underruns(0) <= 1,
        "{} underruns",
        rig.mix.underruns(0)
    );
}

#[test]
fn below_the_floor_it_fades_out_and_above_it_comes_back() {
    let mut rig = Rig::new(1.0, 1000.0);
    rig.feed.set_floor(0.5);
    rig.run(3.0);
    assert_eq!(rig.feed.status(0).unwrap().mode(), SpeakerMode::Playing);
    let slow_at = rig.played.len();
    rig.speed = 0.35;
    rig.run(3.0);
    // Quiet within the measurement window and the fade, and it says so.
    let quiet_from = slow_at + (0.6 * RATE) as usize;
    assert!(rig.peak(quiet_from, rig.played.len()) < 1e-4);
    assert_eq!(rig.feed.status(0).unwrap().mode(), SpeakerMode::TooSlow);
    assert!((rig.feed.status(0).unwrap().speed() - 0.35).abs() < 0.02);
    // The way down is a fade, not a cut: no step bigger than the tone's.
    assert!(rig.max_step(slow_at) < 0.07, "{}", rig.max_step(slow_at));
    // 0.52 is above the floor but not above floor + 5%: still quiet.
    let again = rig.played.len();
    rig.speed = 0.52;
    rig.run(2.0);
    assert!(rig.peak(again + (0.5 * RATE) as usize, rig.played.len()) < 1e-4);
    // 0.7 is: it comes back, fading in, at the new speed.
    let back = rig.played.len();
    rig.speed = 0.7;
    rig.run(4.0);
    assert_eq!(rig.feed.status(0).unwrap().mode(), SpeakerMode::Playing);
    assert!(rig.peak(rig.played.len() - 4410, rig.played.len()) > 0.3);
    assert!(rig.max_step(back) < 0.07, "{}", rig.max_step(back));
    let got = frequency(&rig.played[rig.played.len() - RATE as usize..]);
    assert!(cents(got, 700.0).abs() < 25.0, "{got} Hz");
}

#[test]
fn the_floor_is_adjustable() {
    let mut rig = Rig::new(0.4, 1000.0);
    rig.feed.set_floor(0.3);
    rig.run(4.0);
    assert_eq!(rig.feed.status(0).unwrap().mode(), SpeakerMode::Playing);
    assert!(rig.peak(rig.played.len() - 4410, rig.played.len()) > 0.3);
    rig.feed.set_floor(0.5);
    rig.run(2.0);
    assert_eq!(rig.feed.status(0).unwrap().mode(), SpeakerMode::TooSlow);
}

/// What each kind of discontinuity does to the loudest step: it never
/// exceeds the sine's own.
#[test]
fn pause_reset_new_program_and_lost_data_fade_without_a_click() {
    for what in ["pause", "reset", "new_program", "lost", "gap"] {
        let mut rig = Rig::new(1.0, 440.0);
        rig.run(2.0);
        let before = rig.played.len();
        match what {
            "pause" => {
                // The simulation stops: nothing arrives for a second.
                for _ in 0..(RATE / rig.block as f64) as usize {
                    rig.block(true);
                }
                // The queue ran dry and it faded.
                assert!(rig.peak(rig.played.len() - 2205, rig.played.len()) < 1e-4);
                // It resumes: the same tick base, the ticks it owed.
                rig.run(1.5);
                assert!(rig.peak(rig.played.len() - 4410, rig.played.len()) > 0.3);
            }
            "reset" | "new_program" => {
                // Time restarts at tick 0; the speaker is at its power-on
                // value again.
                rig.tick = 0;
                rig.owed = 0.0;
                rig.last_value = None;
                rig.feed.ring().push_all(&[StreamMsg::Restart { tick: 0 }]);
                rig.run(1.5);
                assert!(rig.peak(rig.played.len() - 4410, rig.played.len()) > 0.3);
                let _ = what;
            }
            "lost" => {
                rig.feed.ring().push_all(&[StreamMsg::Lost {
                    tick: rig.tick + 5000,
                }]);
                rig.tick += 5000;
                rig.run(1.5);
                assert!(rig.peak(rig.played.len() - 4410, rig.played.len()) > 0.3);
            }
            _ => {
                rig.feed.ring().push_all(&[StreamMsg::Gap {
                    stream: 0,
                    tick: rig.tick + 300,
                    lost: 0,
                }]);
                rig.tick += 300;
                rig.run(1.5);
                assert!(rig.peak(rig.played.len() - 4410, rig.played.len()) > 0.3);
            }
        }
        // The sine at 440 Hz and 0.43 moves 0.027 per sample; the fades
        // add 0.5 / 220 per sample at most.
        let step = rig.max_step(before.saturating_sub(10));
        assert!(step < 0.05, "{what}: a step of {step}");
        // And it was quiet in the discontinuity: the fade reached zero.
        let min = rig.played[before..]
            .windows(441)
            .map(|w| w.iter().fold(0.0f32, |a, s| a.max(s.abs())))
            .fold(f32::MAX, f32::min);
        assert!(min < 0.005, "{what}: quietest 10 ms is {min}");
    }
}

#[test]
fn a_beeper_through_the_whole_path_has_the_pitch_of_its_period() {
    use logi_sim::compile::Options;
    use logi_sim::engine::{EngineCore, Rate};
    use logi_sim::netlist::{Design, SpeakerMode as Mode};
    use logi_sim::stream::StreamProbe;
    use std::time::{Duration, Instant};

    // A clock of period 4 ticks into a 1-bit speaker, at 1 kHz tick rate
    // that is a 250 Hz tone. The simulation runs paced at 1 kHz: here at
    // the speed chip of 100 kHz, 25 kHz is above Nyquist; use 44.1 kHz ticks
    // and a period of 100 ticks: 441 Hz.
    let mut d = Design::new("beeper");
    let r = d.root;
    let mut b = d.builder(r);
    let clk = b.clock(100, 50, 0);
    let spk = b.speaker(Mode::Level, 1, 10, &[Some(clk)]);
    let ring = StreamRing::new(1 << 16);
    let mut core = EngineCore::new(Options::default());
    core.set_stream_sink(Some(ring.clone()));
    core.set_stream_probes(vec![StreamProbe {
        path: vec![],
        node: spk,
    }]);
    core.load(&d, 1);
    core.set_rate(Rate::Hz(44_100.0));
    assert_eq!(ring.follow_hz(), 44_100.0);
    // A fake clock: the engine runs `block` frames of time per call, the
    // mix plays one block per call.
    let feed = SpeakerFeed::new(ring);
    feed.set_configs(vec![StreamConfig {
        width: 1,
        clock: SpeakerClock::Follow,
        ..StreamConfig::default()
    }]);
    let mut mix = SpeakerMix::new(feed.clone());
    let block = 256usize;
    let mut now = Duration::ZERO;
    let mut played = Vec::new();
    for _ in 0..(5.0 * RATE / block as f64) as usize {
        now += Duration::from_secs_f64(block as f64 / RATE);
        let t = now;
        core.run(Duration::from_millis(5), &|| t);
        let mut out = vec![0.0f32; block * 2];
        mix.render(&mut out);
        played.extend(out.iter().step_by(2));
    }
    let _ = Instant::now();
    let got = frequency(&played[RATE as usize..]);
    assert!(
        cents(got, 441.0).abs() < 5.0,
        "{got} Hz for 441 Hz ({} cents)",
        cents(got, 441.0)
    );
    assert!(played.iter().fold(0.0f32, |a, s| a.max(s.abs())) > 0.3);
}

#[test]
fn a_simulation_far_ahead_of_real_time_is_played_from_now_not_from_long_ago() {
    // Three times too fast (unlimited, say): the queue is cut back, with a
    // fade, instead of growing into seconds of delay.
    let mut rig = Rig::new(3.0, 440.0);
    let mut worst = 0.0f64;
    for _ in 0..(8.0 * RATE / rig.block as f64) as usize {
        rig.block(false);
        worst = worst.max(rig.mix.fill_seconds(0).unwrap());
    }
    // 4 x the 80 ms target, and one block's worth of what arrives meanwhile.
    assert!(worst < 0.40, "the queue grew to {worst} s");
    assert!(rig.peak(rig.played.len() - 4410, rig.played.len()) > 0.3);
    // A cut is a fade, so it is not a click; each fade dips to silence.
    assert!(
        rig.max_step(RATE as usize) < 0.07,
        "{}",
        rig.max_step(RATE as usize)
    );
}

#[test]
fn a_speaker_that_starts_late_does_not_finalise_the_whole_run_before_it() {
    // The voice starts when the simulation is at tick 4e9 (a day of a
    // 44.1 kHz clock): the first mark must not make the audio thread
    // render 4e9 samples.
    let mut rig = Rig::new(1.0, 440.0);
    rig.tick = 4_000_000_000;
    rig.run(3.0);
    assert!(rig.mix.fill_seconds(0).unwrap() < 1.0);
    assert_eq!(rig.mix.underruns(0), 0);
    // It plays what follows, at pitch.
    let got = frequency(&rig.played[(RATE * 1.5) as usize..]);
    assert!(cents(got, 440.0).abs() < 5.0, "{got} Hz");
    // A restart named before the speaker existed puts it there too.
    let ring = StreamRing::new(1 << 12);
    let feed = SpeakerFeed::new(ring.clone());
    ring.push_all(&[
        StreamMsg::Restart {
            tick: 9_000_000_000,
        },
        StreamMsg::Mark {
            tick: 9_000_000_100,
        },
    ]);
    let mut mix = SpeakerMix::new(feed.clone());
    feed.set_configs(vec![StreamConfig {
        clock: SpeakerClock::Hz(RATE),
        ..StreamConfig::default()
    }]);
    mix.render(&mut vec![0.0; 2 * 512]);
    assert!(mix.fill_seconds(0).unwrap() < 0.01);
}

#[test]
fn an_unlimited_run_on_a_slow_clock_is_not_rendered_in_proportion_to_its_time() {
    // A 1 kHz clock and a simulation that runs a million ticks (a quarter
    // of an hour of simulated time) between two blocks.
    let ring = StreamRing::new(1 << 12);
    let feed = SpeakerFeed::new(ring.clone());
    feed.set_configs(vec![StreamConfig {
        clock: SpeakerClock::Hz(1000.0),
        ..StreamConfig::default()
    }]);
    let mut mix = SpeakerMix::new(feed);
    let mut tick = 0u64;
    for k in 0..200u64 {
        tick += 1_000_000;
        ring.push_all(&[
            StreamMsg::Event {
                stream: 0,
                tick: tick - 500,
                value: (k % 2) as u32,
            },
            StreamMsg::Mark { tick },
        ]);
        mix.render(&mut vec![0.0; 2 * 256]);
        assert!(mix.fill_seconds(0).unwrap() < 1.5, "block {k}");
    }
}

#[test]
fn an_unpaced_follow_speaker_takes_the_rate_the_simulation_runs_at() {
    let mut rig = Rig::new(10.0, 440.0);
    // Follow, and the transport is not pacing (unlimited): 10 ticks a frame
    // is 441 kHz.
    rig.feed.set_configs(vec![StreamConfig {
        clock: SpeakerClock::Follow,
        ..rig.cfg()
    }]);
    assert_eq!(rig.feed.ring().follow_hz(), 0.0);
    rig.run(4.0);
    let clock = rig.mix.clock_hz_of(0).unwrap();
    assert!((clock / 441_000.0 - 1.0).abs() < 0.05, "{clock}");
    // Playing, at its own pace, not late.
    let r = rig.mix.playback_speed(0).unwrap();
    assert!((r - 1.0).abs() < 0.02, "{r}");
    assert!(rig.mix.fill_seconds(0).unwrap() < 0.2);
}

#[test]
fn a_follow_speaker_paced_below_one_hertz_still_clicks() {
    // A 0.5 Hz transport: a tick is two seconds, and a mark jumps 88 200
    // samples, more than a second of them.
    let ring = StreamRing::new(1 << 12);
    ring.set_follow_hz(0.5);
    let feed = SpeakerFeed::new(ring.clone());
    feed.set_configs(vec![StreamConfig {
        clock: SpeakerClock::Follow,
        ..StreamConfig::default()
    }]);
    let mut mix = SpeakerMix::new(feed);
    let mut peak = 0.0f32;
    let mut tick = 0u64;
    for block in 0..400 {
        // A tick every two seconds (20 blocks of 4410 frames).
        if block % 20 == 0 {
            ring.push_all(&[
                StreamMsg::Event {
                    stream: 0,
                    tick,
                    value: (tick % 2) as u32,
                },
                StreamMsg::Mark { tick: tick + 1 },
            ]);
            tick += 1;
        }
        let mut out = vec![0.0f32; 2 * 4410];
        mix.render(&mut out);
        peak = peak.max(out.iter().fold(0.0, |a, s| a.max(s.abs())));
        assert!(mix.fill_seconds(0).unwrap() < 5.0);
    }
    assert!(peak > 0.05, "a 0.5 Hz beeper is silent: {peak}");
}

#[test]
fn a_simulation_much_faster_than_the_clock_is_too_fast_until_it_is_back() {
    let mut rig = Rig::new(1.0, 1000.0);
    rig.run(3.0);
    assert_eq!(rig.feed.status(0).unwrap().mode(), SpeakerMode::Playing);
    // Three times the clock: the follower cannot keep up. It says so (and
    // not "too slow"), drops the queue instead of finalising it, and
    // keeps playing from where the simulation is.
    let fast_at = rig.played.len();
    let mut worst = 0.0f64;
    for _ in 0..(3.0 * RATE / rig.block as f64) as usize {
        rig.speed = 3.0;
        rig.block(false);
        worst = worst.max(rig.mix.fill_seconds(0).unwrap());
    }
    assert_eq!(rig.feed.status(0).unwrap().mode(), SpeakerMode::TooFast);
    assert!((rig.feed.status(0).unwrap().speed() - 3.0).abs() < 0.1);
    assert!(worst < 0.40, "the queue grew to {worst} s");
    assert!(rig.peak(rig.played.len() - 4410, rig.played.len()) > 0.3);
    assert!(rig.max_step(fast_at) < 0.07, "{}", rig.max_step(fast_at));
    // 1.3 is above the clear level (1.2): it still says so.
    rig.speed = 1.3;
    rig.run(2.0);
    assert_eq!(rig.feed.status(0).unwrap().mode(), SpeakerMode::TooFast);
    // Back at the clock: playing, and it no longer says so.
    let back = rig.played.len();
    rig.speed = 1.0;
    rig.run(4.0);
    assert_eq!(rig.feed.status(0).unwrap().mode(), SpeakerMode::Playing);
    assert!(rig.peak(rig.played.len() - 4410, rig.played.len()) > 0.3);
    assert!(rig.max_step(back) < 0.07, "{}", rig.max_step(back));
    let got = frequency(&rig.played[rig.played.len() - RATE as usize..]);
    assert!(cents(got, 1000.0).abs() < 25.0, "{got} Hz");
}

#[test]
fn a_speed_a_little_over_the_clock_is_not_too_fast() {
    // The follower's nudge and a measurement's noise are not "too fast".
    let mut rig = Rig::new(1.0, 1000.0);
    rig.run(2.0);
    rig.speed = 1.1;
    rig.run(4.0);
    assert_eq!(rig.feed.status(0).unwrap().mode(), SpeakerMode::Playing);
}

/// Messages that arrive while a channel fades out after an underrun
/// (`Then::Rebuffer`) go on the tape when the fade ends; they are not left
/// in `held` (to be replayed stale at a later restart, or to fill it).
#[test]
fn messages_during_an_underrun_fade_are_applied_not_left_held() {
    let cfg = one_bit();
    let mut ch = Channel::new(cfg, 1000.0, 0.01, 0);
    ch.mode = Mode::Playing;
    ch.gain = 1.0;
    ch.gain_target = 1.0;
    // The queue ran dry: fade out, then buffer again (same timeline).
    ch.fade_to(Then::Rebuffer);
    ch.message(
        StreamMsg::Event {
            stream: 0,
            tick: 5,
            value: 1,
        },
        0,
        0,
    );
    ch.message(StreamMsg::Mark { tick: 100 }, 0, 0);
    let mut f = 0;
    while ch.mode == Mode::Fading && f < 10_000 {
        ch.frame(0, f);
        f += 1;
    }
    assert_eq!(ch.mode, Mode::Buffering);
    assert!(ch.held.is_empty(), "left in held: {:?}", ch.held);
    assert_eq!(ch.mark_tick, 100, "the mark never reached the channel");
    assert_eq!(
        ch.tape.level,
        cfg.amplitude(1),
        "the event never reached the tape"
    );
}
