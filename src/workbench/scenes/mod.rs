//! The scene catalog and its runner (docs/performance.md, "Scenes"): many
//! situations, each a small declarative entry in `perf/scenes/*.json`,
//! measured in one process so that designs and compiled programs are shared.
//! One runner for both front ends: `gatequest bench` and the perf crate's
//! `scenes` program, which `cargo xtask perf scenes` builds and drives.
//!
//! It reaches the rest of the crate only through paths that also exist in
//! revisions from before it moved here (`crate::sim`, `crate::mcp::{memfile,
//! suite}`), so that `cargo xtask perf scenes ab` can copy it into an older
//! checkout and measure that checkout with the same harness.
//!
//! - [`cli`]: the commands (`list`, `run`, `compare`, `merge`, ...);
//! - [`spec`]: the scene format and the catalog reader;
//! - [`model`]: designs, ROM images and compiled programs, shared in a [`model::Ctx`];
//! - [`stress`]: generated stress designs;
//! - [`measure`]: the measurements (ticks per second, compile time, ...);
//! - [`stats`]: medians, noise and the comparison of two runs;
//! - [`report`]: the table, the JSON result file and the diff.

pub mod cli;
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

/// Add the result of a later round to the accumulated one: its repetitions
/// join the samples; a failure in any round makes the scene failed, with the
/// error and the round (the good samples are not reported as a success).
fn fold_round(slot: &mut SceneResult, new: SceneResult, round: usize) {
    slot.wall_ms += new.wall_ms;
    match (&mut slot.status, new.status) {
        (Status::Failed(_), _) => {}
        (Status::Ok(have), Status::Ok(more)) => have.samples.extend(more.samples),
        (status, Status::Failed(e)) => *status = Status::Failed(format!("round {round}: {e}")),
        _ => {}
    }
}

/// The repository this crate was built in (the game crate is its root).
pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The built-in demos and gallery as compiled into this binary: what a
/// `demo:<id>` scene measures. Not `sim::demos::catalog()`, which prefers
/// the `assets/` folders of the working directory: a binary run from
/// another checkout (or the base of an A/B, run from the head's) would
/// measure that checkout's circuits.
pub fn demos() -> Result<&'static crate::sim::demos::DemoCatalog, String> {
    static DEMOS: std::sync::OnceLock<Result<crate::sim::demos::DemoCatalog, String>> =
        std::sync::OnceLock::new();
    DEMOS
        .get_or_init(crate::sim::demos::DemoCatalog::embedded)
        .as_ref()
        .map_err(Clone::clone)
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
            fold_round(&mut results[i], r, round + 1);
        }
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use measure::{Outcome, TICKS_PER_S};

    fn ok(samples: Vec<f64>) -> SceneResult {
        SceneResult {
            id: "s".into(),
            status: Status::Ok(Outcome {
                metric: TICKS_PER_S,
                samples,
                extras: Default::default(),
                notes: Vec::new(),
            }),
            wall_ms: 1.0,
        }
    }

    #[test]
    fn a_later_failure_fails_the_scene() {
        let mut slot = ok(vec![1.0, 2.0]);
        let mut bad = ok(vec![]);
        bad.status = Status::Failed("timeout".into());
        fold_round(&mut slot, ok(vec![3.0]), 2);
        assert!(matches!(&slot.status, Status::Ok(o) if o.samples.len() == 3));
        fold_round(&mut slot, bad, 3);
        assert!(matches!(&slot.status, Status::Failed(e) if e == "round 3: timeout"));
        // It stays failed whatever follows.
        fold_round(&mut slot, ok(vec![4.0]), 4);
        assert!(matches!(slot.status, Status::Failed(_)));
    }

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
