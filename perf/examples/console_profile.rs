//! A console playing in the headless app, for profiling end to end: the
//! simulation runtime and visuals (probe projection, screen textures) of
//! the game with no window or renderer, the engine on its worker thread,
//! and an audio thread pulling the speakers' voice at 44.1 kHz as the
//! output device would.
//!
//! ```sh
//! cargo build --profile profiling -p perf --features gate_quest/jit --example console_profile
//! perf record -e cpu-clock -F 1999 -- target/profiling/examples/console_profile nes/workspace 15 real
//! ```
//!
//! Arguments: the workspace folder, seconds to run (default 10), and the
//! speed: `real` (the speakers' declared clock, as "Real speed"),
//! `unlimited` (default) or a tick rate in Hz. Frames are paced at 60 per
//! second. It prints the ticks run (and their rate over the second half,
//! after the load and the tiered compile), the frames drawn and the audio
//! pulled.
//! See `perf/profile/README.md`.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use bevy::audio::Decodable;
use gate_quest::audio::mix::LiveMix;
use gate_quest::audio::player::Voice;
use gate_quest::audio::speaker::SpeakerFeed;
use gate_quest::audio::speaker_voice::stream_config;
use gate_quest::editor::workspace::read_workspace_at;
use gate_quest::sim::{SimBridge, SimRuntime, SimulationConfig};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let folder = args.first().map(String::as_str).unwrap_or("nes/workspace");
    let seconds: f64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(10.0);
    let speed = args.get(2).map(String::as_str).unwrap_or("unlimited");

    let ws = read_workspace_at(Path::new(folder), "console").expect("the workspace reads");
    let mut app = perf::headless_app(SimRuntime::Threaded);
    perf::load(&mut app, ws);
    {
        let mut config = app.world_mut().resource_mut::<SimulationConfig>();
        match speed {
            "unlimited" => config.unlimited_tick_rate = true,
            "real" => config.real_speed = true,
            hz => config.tick_rate = hz.parse().expect("a tick rate"),
        }
    }
    app.world_mut().resource_mut::<SimBridge>().resume();
    perf::settle(&mut app);

    // The speakers' voice, pulled by an "audio device" thread.
    let stop = Arc::new(AtomicBool::new(false));
    let pulled = Arc::new(AtomicU64::new(0));
    let audio = {
        let bridge = app.world().resource::<SimBridge>();
        bridge.speaker_ring().cloned().map(|ring| {
            let feed = SpeakerFeed::new(ring);
            feed.set_configs(
                bridge
                    .speakers()
                    .iter()
                    .map(|s| stream_config(&s.params))
                    .collect(),
            );
            let voice = Voice::speakers(feed, LiveMix::shared(), Arc::new(AtomicBool::new(false)));
            let (stop, pulled) = (stop.clone(), pulled.clone());
            std::thread::Builder::new()
                .name("audio".into())
                .spawn(move || {
                    let mut decoder = voice.decoder();
                    let block = 512usize;
                    let start = Instant::now();
                    let mut frames = 0u64;
                    let mut sum = 0.0f32;
                    while !stop.load(Ordering::Relaxed) {
                        for _ in 0..block * 2 {
                            sum += decoder.next().unwrap_or(0.0);
                        }
                        frames += block as u64;
                        pulled.store(frames, Ordering::Relaxed);
                        let due = start + Duration::from_secs_f64(frames as f64 / 44_100.0);
                        if let Some(wait) = due.checked_duration_since(Instant::now()) {
                            std::thread::sleep(wait);
                        }
                    }
                    std::hint::black_box(sum);
                })
                .expect("the audio thread starts")
        })
    };

    let tick0 = app.world().resource::<SimBridge>().with_frame(|f| f.tick);
    let start = Instant::now();
    let frame = Duration::from_secs_f64(1.0 / 60.0);
    let mut frames = 0u64;
    let mut busy = Duration::ZERO;
    // The ticks of the second half alone: the load and the tiered compile
    // are over by then.
    let mut half: Option<(Instant, u64)> = None;
    while start.elapsed().as_secs_f64() < seconds {
        if half.is_none() && start.elapsed().as_secs_f64() >= seconds / 2.0 {
            let tick = app.world().resource::<SimBridge>().with_frame(|f| f.tick);
            half = Some((Instant::now(), tick));
        }
        let t = Instant::now();
        app.update();
        busy += t.elapsed();
        frames += 1;
        let due = start + frame * frames as u32;
        if let Some(wait) = due.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
    }
    let elapsed = start.elapsed().as_secs_f64();
    let end = app.world().resource::<SimBridge>().with_frame(|f| f.tick);
    let ticks = end - tick0;
    let steady = half.map_or(0.0, |(t, tick)| {
        (end - tick) as f64 / t.elapsed().as_secs_f64()
    });
    stop.store(true, Ordering::Relaxed);
    if let Some(a) = audio {
        a.join().unwrap();
    }
    app.world_mut().resource_mut::<SimBridge>().pause();
    println!(
        "{elapsed:.2} s: {ticks} ticks ({:.0} ticks/s; second half {steady:.0} ticks/s), {frames} frames, main thread busy {:.1}%, audio {} frames",
        ticks as f64 / elapsed,
        100.0 * busy.as_secs_f64() / elapsed,
        pulled.load(Ordering::Relaxed),
    );
}
