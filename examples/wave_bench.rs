//! Throughput of a workspace's root circuit while 0, 1 or 16 nets are
//! watched by the waveform recorder (`logi_sim::engine::wave`).
//!
//! ```sh
//! cargo run --release --example wave_bench -- .gatequest/workspaces/nes [seconds]
//! cargo run --release --features jit --example wave_bench -- .gatequest/workspaces/nes
//! ```
//!
//! A console needs a game in its cartridge (the committed `nes/workspace`
//! ships empty and is refused): `python3 nes/gen/cartridge.py install`,
//! then `insert .gatequest/workspaces/nes <rom.nes>` (nestest:
//! `sh nes/tests/fetch_roms.sh other`, `nes/roms/other/nestest.nes`).

use std::path::Path;
use std::time::{Duration, Instant};

use gate_quest::mcp::suite;
use gate_quest::sim::netlist::design_of;
use logi_sim::compile::Options;
use logi_sim::engine::{EngineCore, Probe, Rate, Watch};
use logi_sim::sim::SimOptions;

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let folder = args
        .next()
        .ok_or("usage: wave_bench <workspace folder> [seconds]")?;
    let secs: f64 = args
        .next()
        .map_or(Ok(3.0), |s| s.parse().map_err(|_| "seconds"))?;
    let ws = suite::read_workspace(Path::new(&folder))?;
    gate_quest::editor::romload::refuse_empty_cartridge(&ws)?;
    let design = design_of(&ws)?;
    // Output nets of root nodes, in node order: stand-ins for what a player watches.
    let root = design.root_def();
    let nets: Vec<_> = root
        .nodes
        .keys()
        .flat_map(|n| root.nodes[n].outputs.clone())
        .collect();
    let options = if cfg!(feature = "jit") {
        SimOptions::jit()
    } else {
        SimOptions::default()
    };
    println!("{} root nets; sim options jit={}", nets.len(), options.jit);
    for n in [0usize, 1, 16] {
        let mut core = EngineCore::new(Options::debug());
        core.set_sim_options(options.clone());
        core.load(&design, 1);
        core.set_rate(Rate::Unlimited);
        let step = (nets.len() / n.max(1)).max(1);
        core.set_watches(
            (0..n)
                .map(|i| Watch {
                    id: i as u64,
                    probe: Some(Probe {
                        path: vec![],
                        net: nets[(i * step) % nets.len()],
                    }),
                })
                .collect(),
        );
        let origin = Instant::now();
        let clock = move || origin.elapsed();
        // Warm up, then measure.
        core.run(Duration::from_millis(300), &clock);
        let t0 = core.tick_count();
        let start = Instant::now();
        while start.elapsed().as_secs_f64() < secs {
            core.run(Duration::from_millis(20), &clock);
        }
        let ticks = core.tick_count() - t0;
        let rate = ticks as f64 / start.elapsed().as_secs_f64();
        let mut frame = Default::default();
        core.publish(&mut frame);
        let changes: usize = frame.waves.signals.iter().map(|s| s.changes.len()).sum();
        println!("{n:>2} watches: {rate:>12.0} ticks/s ({ticks} ticks), {changes} changes kept");
    }
    Ok(())
}
