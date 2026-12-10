//! The scene catalog and its runner (docs/performance.md, "Scenes"): many
//! situations, each a small declarative entry in `perf/scenes/*.json`,
//! measured in one process so that designs and compiled programs are shared.
//!
//! - [`spec`]: the scene format and the catalog reader;
//! - [`model`]: designs, ROM images and compiled programs, shared in a [`model::Ctx`];
//! - [`stress`]: generated stress designs;
//! - [`measure`]: the measurements (ticks per second, compile time, ...);
//! - [`stats`]: medians, noise and the comparison of two runs;
//! - [`report`]: the table, the JSON result file and the diff.

pub mod measure;
pub mod model;
pub mod report;
pub mod spec;
pub mod stats;
pub mod stress;

use std::path::{Path, PathBuf};
use std::time::Instant;

use measure::Params;
use report::{SceneResult, Status};
use spec::Scene;

/// The repository this crate was built in.
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// The catalog directory of `root`.
pub fn catalog_dir(root: &Path) -> PathBuf {
    root.join("perf").join("scenes")
}

/// Run `scenes` `rounds` times, in order, each round all of them; the
/// repetitions of a scene from every round are kept together. `progress`
/// is called after each scene with `(done, total, result)`.
pub fn run_scenes(
    ctx: &mut model::Ctx,
    scenes: &[&Scene],
    params: Params,
    rounds: usize,
    mut progress: impl FnMut(usize, usize, &SceneResult),
) -> Vec<SceneResult> {
    let mut results: Vec<SceneResult> = Vec::new();
    let total = scenes.len() * rounds;
    let mut done = 0;
    for round in 0..rounds {
        for (i, scene) in scenes.iter().enumerate() {
            let t = Instant::now();
            let out = measure::run(ctx, scene, params);
            let r = SceneResult::from_run(&scene.id, out, t.elapsed().as_secs_f64() * 1e3);
            done += 1;
            progress(done, total, &r);
            if round == 0 {
                results.push(r);
                continue;
            }
            let slot = &mut results[i];
            slot.wall_ms += r.wall_ms;
            if let (Status::Ok(have), Status::Ok(new)) = (&mut slot.status, r.status) {
                have.samples.extend(new.samples);
            }
        }
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The committed catalog parses, names are unique, and it is as big
    /// as the docs say.
    #[test]
    fn the_catalog_parses() {
        let scenes = spec::load_dir(&catalog_dir(&repo_root())).expect("catalog");
        assert!(scenes.len() >= 40, "{} scenes", scenes.len());
        let quick = spec::select(&scenes, spec::Tier::Quick, &[]);
        assert!(quick.len() >= 40, "{} quick scenes", quick.len());
        for s in &scenes {
            assert!(s.reps >= 1 && s.ticks >= 1, "{}", s.id);
        }
    }
}
