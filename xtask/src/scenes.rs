//! `perf scenes`: the scene catalog (`perf/scenes/*.json`) run in one
//! process by the `scenes` binary of the `perf` crate (docs/performance.md,
//! "Scenes").
//!
//! ```text
//! perf scenes list|calibrate|merge ...      the binary's own commands
//! perf scenes run [--tier T] [--filter F] [--reps N] [--rounds N] [--label L]
//!                                           run, print the table, store the result
//! perf scenes compare <base> [<head>] [--floor PCT] [--md]
//!                                           two stored results (files or revisions)
//! perf scenes web [--reps N] [--seconds S]   the browser tier (wasm JIT in headless Chromium)
//! perf scenes ab <base-rev> [<head-rev>] [--rounds N] [--reps N] [--tier T]
//!                [--filter F] [--floor PCT] [--md] [--no-overlay]
//!                                           interleaved A/B of two builds
//! ```
//!
//! Results are kept per commit in `<target>/perf/scenes/<tier>-<rev>.json`
//! (`-dirty` for a tree with changes); see the docs for why not git notes.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use crate::util::{self, Args};

fn results_dir() -> PathBuf {
    util::perf_dir().join("scenes")
}

fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Build the `scenes` binary of the checkout at `dir` into the target
/// directory `target` and copy it to `<target>/perf/bins/<id>/scenes`
/// (every build writes the same file in its target directory).
fn build(dir: &Path, id: &str, target: &Path) -> Result<PathBuf, String> {
    eprintln!(
        "perf: building scenes in {} (target {})",
        dir.display(),
        target.display()
    );
    let mut c = util::cargo(dir);
    c.env("CARGO_TARGET_DIR", target);
    c.args([
        "build",
        "--profile",
        "profiling",
        "-p",
        "perf",
        "--bin",
        "scenes",
    ]);
    let jit = dir.join("logi-sim/src/sim/jit").exists();
    if jit {
        c.args(["--features", "jit"]);
    }
    util::run(&mut c)?;
    let built = target.join("profiling").join("scenes");
    let out = util::perf_dir().join("bins").join(id).join("scenes");
    std::fs::create_dir_all(out.parent().expect("has a parent")).map_err(|e| e.to_string())?;
    std::fs::copy(&built, &out).map_err(|e| format!("{}: {e}", built.display()))?;
    Ok(out)
}

/// The commit of `rev` in the checkout, short.
fn short(dir: &Path, rev: &str) -> Result<String, String> {
    util::git(dir, &["rev-parse", "--short=10", rev])
}

pub fn cmd(args: &[String]) -> Result<ExitCode, String> {
    let rest = args.get(1..).unwrap_or_default();
    match args.first().map(String::as_str) {
        Some("run") => run(rest),
        Some("compare") => compare(rest),
        Some("ab") => ab(rest),
        Some("web") => web(rest),
        Some(c @ ("list" | "calibrate" | "merge")) => {
            let bin = build(&util::repo_root(), "head", &util::target_dir())?;
            let mut cmd = Command::new(bin);
            cmd.arg(c).args(rest).current_dir(util::repo_root());
            util::run(&mut cmd)?;
            Ok(ExitCode::SUCCESS)
        }
        _ => Err("usage: cargo xtask perf scenes <list|run|compare|ab|calibrate|merge> (docs/performance.md)".into()),
    }
}

fn run(args: &[String]) -> Result<ExitCode, String> {
    let a = Args::parse(
        args,
        &["tier", "filter", "reps", "rounds", "label", "scale"],
        &["require-roms"],
    )?;
    let root = util::repo_root();
    let bin = build(&root, "head", &util::target_dir())?;
    let tier = a.opt("tier").unwrap_or("quick").to_string();
    let (rev, dirty) = util::git_state(&root);
    let rev = rev.map_or_else(|| "norev".into(), |r| r[..r.len().min(10)].to_string());
    let label = a.opt("label").map_or_else(
        || format!("{tier}-{rev}{}", if dirty { "-dirty" } else { "" }),
        str::to_string,
    );
    let out = results_dir().join(format!("{label}.json"));
    let mut c = Command::new(bin);
    c.arg("run")
        .args(["--tier", &tier, "--out", &path_str(&out), "--label", &label])
        .current_dir(&root);
    for k in ["filter", "reps", "rounds", "scale"] {
        if let Some(v) = a.opt(k) {
            c.args([&format!("--{k}"), v]);
        }
    }
    if a.flag("require-roms") {
        c.arg("--require-roms");
    }
    let status = c.status().map_err(|e| e.to_string())?;
    if out.exists() {
        std::fs::copy(&out, results_dir().join(format!("latest-{tier}.json")))
            .map_err(|e| e.to_string())?;
    }
    Ok(if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(status.code().unwrap_or(1) as u8)
    })
}

/// A result file, or the stored result of a revision (`<tier>-<short>.json`).
fn resolve(spec: &str, tier: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(spec);
    if p.is_file() {
        return Ok(p);
    }
    let root = util::repo_root();
    let sha =
        short(&root, spec).map_err(|_| format!("{spec}: neither a result file nor a revision"))?;
    for suffix in ["", "-dirty"] {
        let f = results_dir().join(format!("{tier}-{sha}{suffix}.json"));
        if f.is_file() {
            return Ok(f);
        }
    }
    Err(format!(
        "no stored {tier} result for {spec} ({sha}): run `cargo xtask perf scenes run` on it, or `perf scenes ab`"
    ))
}

fn compare(args: &[String]) -> Result<ExitCode, String> {
    let a = Args::parse(args, &["tier", "floor"], &["md", "fail-on-slower"])?;
    let tier = a.opt("tier").unwrap_or("quick");
    let (base, head) = match a.positional.as_slice() {
        [b] => (
            resolve(b, tier)?,
            results_dir().join(format!("latest-{tier}.json")),
        ),
        [b, h] => (resolve(b, tier)?, resolve(h, tier)?),
        _ => return Err("compare takes <base> [<head>]: result files or revisions".into()),
    };
    let bin = build(&util::repo_root(), "head", &util::target_dir())?;
    let mut c = Command::new(bin);
    c.arg("compare").arg(&base).arg(&head);
    if let Some(f) = a.opt("floor") {
        c.args(["--floor", f]);
    }
    for f in ["md", "fail-on-slower"] {
        if a.flag(f) {
            c.arg(format!("--{f}"));
        }
    }
    let status = c.status().map_err(|e| e.to_string())?;
    Ok(ExitCode::from(status.code().unwrap_or(1) as u8))
}

/// Copy the runner and the catalog of `from` into the checkout `to`, so
/// that both sides of an A/B run the same harness (the code under test is
/// each checkout's own). The runner is a module of the game crate
/// (`src/workbench/scenes`); a checkout from before it was there gets the
/// module declared (in `src/workbench/mod.rs`, or as an inline `workbench`
/// module of `src/lib.rs` when it has no workbench).
fn overlay(from: &Path, to: &Path) -> Result<(), String> {
    let had_workbench = to.join("src/workbench/mod.rs").exists();
    for rel in [
        "src/workbench/scenes",
        "perf/Cargo.toml",
        "perf/src/bin/scenes.rs",
        "perf/src/lib.rs",
        "perf/scenes",
    ] {
        let (src, dst) = (from.join(rel), to.join(rel));
        if dst.is_dir() {
            let _ = std::fs::remove_dir_all(&dst);
        }
        if let Some(d) = dst.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        if src.is_dir() {
            util::run(Command::new("cp").arg("-r").arg(&src).arg(&dst))?;
        } else {
            std::fs::copy(&src, &dst).map_err(|e| format!("{}: {e}", src.display()))?;
        }
    }
    let declare = |file: &Path, has: &str, add: &str| -> Result<(), String> {
        let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        if !text.contains(has) {
            std::fs::write(file, format!("{text}\n{add}\n"))
                .map_err(|e| format!("{}: {e}", file.display()))?;
        }
        Ok(())
    };
    let gate = "#[cfg(not(target_arch = \"wasm32\"))]";
    if had_workbench {
        declare(
            &to.join("src/workbench/mod.rs"),
            "pub mod scenes;",
            &format!("{gate}\npub mod scenes;"),
        )?;
    } else {
        declare(
            &to.join("src/lib.rs"),
            "pub mod workbench",
            &format!("pub mod workbench {{\n    {gate}\n    pub mod scenes;\n}}"),
        )?;
    }
    // The workspace keeps `perf` as a member: nothing else to register.
    Ok(())
}

fn ab(args: &[String]) -> Result<ExitCode, String> {
    let a = Args::parse(
        args,
        &["tier", "filter", "reps", "rounds", "floor", "out"],
        &["md", "no-overlay"],
    )?;
    let root = util::repo_root();
    let (base_rev, head_rev) = match a.positional.as_slice() {
        [b] => (b.clone(), None),
        [b, h] => (b.clone(), Some(h.clone())),
        _ => return Err("ab takes <base-rev> [<head-rev>] (head: the working tree)".into()),
    };
    let tier = a.opt("tier").unwrap_or("quick").to_string();
    let rounds: usize = a
        .opt("rounds")
        .map_or(Ok(3), str::parse)
        .map_err(|_| "--rounds takes a number")?;
    let reps = a.opt("reps").unwrap_or("3").to_string();
    let work = results_dir().join("ab");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;

    // The checkouts: base and head each in a worktree (head: the working
    // tree when no revision is given), built into their own binary.
    let mut worktrees = Vec::new();
    let overlay_on = !a.flag("no-overlay");
    let result = (|| -> Result<ExitCode, String> {
        let sides = [
            prepare(&root, "base", Some(&base_rev), overlay_on, &mut worktrees)?,
            prepare(
                &root,
                "head",
                head_rev.as_deref(),
                overlay_on,
                &mut worktrees,
            )?,
        ];
        // Rounds alternate the order (A B, B A, A B ...) so that a drift
        // of the machine over the run falls on both sides alike.
        let mut files: [Vec<PathBuf>; 2] = [Vec::new(), Vec::new()];
        for r in 0..rounds {
            let order = if r % 2 == 0 { [0, 1] } else { [1, 0] };
            for side in order {
                let (label, dir, bin) = &sides[side];
                let out = work.join(format!("{label}-{r}.json"));
                eprintln!("perf: round {}/{rounds}, {label}", r + 1);
                let mut c = Command::new(bin);
                c.arg("run")
                    .args(["--tier", &tier, "--reps", &reps, "--out", &path_str(&out)])
                    .args(["--root", &path_str(dir), "--label", &format!("{label}-{r}")])
                    .arg("--rev")
                    .arg(short(dir, "HEAD").unwrap_or_default())
                    .stdout(std::process::Stdio::null())
                    .current_dir(dir);
                if let Some(f) = a.opt("filter") {
                    c.args(["--filter", f]);
                }
                // A failed scene does not stop the comparison.
                let _ = c.status().map_err(|e| e.to_string())?;
                if out.exists() {
                    files[side].push(out);
                }
            }
        }
        let bin = &sides[1].2;
        let mut merged = Vec::new();
        for (side, name) in [(0, "base"), (1, "head")] {
            let out = work.join(format!("{name}.json"));
            let mut c = Command::new(bin);
            c.arg("merge")
                .args(["--out", &path_str(&out)])
                .args(&files[side]);
            util::run(&mut c)?;
            merged.push(out);
        }
        // Keep both merged results next to the others, per revision.
        for (m, (_, dir, _)) in merged.iter().zip(sides.iter()) {
            let sha = short(dir, "HEAD").unwrap_or_else(|_| "norev".into());
            let dirty = util::git_state(dir).1;
            let f = results_dir().join(format!(
                "{tier}-{sha}{}.json",
                if dirty { "-dirty" } else { "" }
            ));
            let _ = std::fs::copy(m, f);
        }
        let mut c = Command::new(bin);
        c.arg("compare").args(&merged);
        if let Some(f) = a.opt("floor") {
            c.args(["--floor", f]);
        }
        if a.flag("md") {
            c.arg("--md");
        }
        let status = c.status().map_err(|e| e.to_string())?;
        Ok(ExitCode::from(status.code().unwrap_or(1) as u8))
    })();
    for wt in worktrees {
        let _ = util::git(&root, &["worktree", "remove", "--force", &path_str(&wt)]);
    }
    result
}

/// The ROM images are untracked (`perf/roms.sh`), so a fresh worktree has
/// none: link the directories of `from` into `to` so that the ROM scenes
/// run on both sides.
fn link_roms(from: &Path, to: &Path) -> Result<(), String> {
    for rel in ROM_DIRS {
        let (src, dst) = (from.join(rel), to.join(rel));
        if !src.is_dir() || dst.exists() {
            continue;
        }
        if let Some(d) = dst.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        link_dir(&src, &dst).map_err(|e| format!("{}: {e}", dst.display()))?;
    }
    Ok(())
}

/// `dst` as a link to the directory `src`. Windows makes a directory
/// symlink only with Developer Mode or as an administrator; without one the
/// ROMs are copied (a few megabytes).
fn link_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::symlink(src, dst);
    #[cfg(windows)]
    if std::os::windows::fs::symlink_dir(src, dst).is_ok() {
        return Ok(());
    }
    #[cfg(not(unix))]
    copy_dir(src, dst)
}

#[cfg(not(unix))]
fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let to = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &to)?;
        } else {
            std::fs::copy(entry.path(), &to)?;
        }
    }
    Ok(())
}

/// Where `perf/roms.sh` puts what the console scenes load.
const ROM_DIRS: [&str; 3] = ["nes/roms", "gb/roms", "riscv/sw/build"];

/// One side of an A/B run: its checkout and its binary.
fn prepare(
    root: &Path,
    label: &str,
    rev: Option<&str>,
    overlay_on: bool,
    worktrees: &mut Vec<PathBuf>,
) -> Result<(String, PathBuf, PathBuf), String> {
    // A checkout of another revision builds into a target directory of its
    // own: cargo reuses a build script's binary between checkouts that
    // share one, and the build script of a revision from before f20944b
    // bakes its checkout's path in, which breaks every later build of the
    // main checkout once the worktree is gone. The price is a full build
    // per revision, kept for the next run against it (docs/performance.md).
    let (dir, target) = match rev {
        Some(r) => {
            let sha = util::git(root, &["rev-parse", r])?;
            let wt = util::perf_dir().join("worktrees").join(&sha[..10]);
            if wt.exists() {
                let _ = util::git(root, &["worktree", "remove", "--force", &path_str(&wt)]);
            }
            util::git(root, &["worktree", "add", "--detach", &path_str(&wt), &sha])?;
            worktrees.push(wt.clone());
            if overlay_on {
                overlay(root, &wt)?;
            }
            link_roms(root, &wt)?;
            let target = util::perf_dir()
                .join("targets")
                .join(format!("{label}-{}", &sha[..10]));
            (wt, target)
        }
        None => (root.to_path_buf(), util::target_dir()),
    };
    let bin = build(&dir, label, &target)?;
    Ok((label.to_string(), dir, bin))
}

/// The web tier: the `tier: web` scenes of `perf/scenes/web.json`, built
/// for wasm32 and driven in headless Chromium by `examples/web_sim_bench/run.js`
/// (interpreter against wasm JIT, interleaved). Needs `rustup target add
/// wasm32-unknown-unknown`, `wasm-bindgen` (the CLI, the version of the
/// lockfile), node and Playwright.
fn web(args: &[String]) -> Result<ExitCode, String> {
    let a = Args::parse(args, &["reps", "seconds"], &[])?;
    let root = util::repo_root();
    let catalog = util::read_json(&root.join("perf/scenes/web.json"))?;
    let mut cases = Vec::new();
    for s in catalog["scenes"].as_array().ok_or("web.json: no scenes")? {
        let w = s["workspace"]
            .as_str()
            .ok_or("a web scene needs a workspace")?;
        let name = match w.strip_prefix("demo:") {
            Some(d) => d.to_string(),
            None => Path::new(w)
                .parent()
                .and_then(Path::file_name)
                .map_or_else(|| w.to_string(), |n| n.to_string_lossy().into_owned()),
        };
        let ticks = s["measure"]["ticks"]
            .as_u64()
            .ok_or("a web scene needs measure.ticks")?;
        cases.push(format!("{name}:{ticks}"));
    }
    let mut c = util::cargo(&root);
    c.args([
        "build",
        "--release",
        "--target",
        "wasm32-unknown-unknown",
        "--example",
        "web_sim_bench",
    ]);
    util::run(&mut c)
        .map_err(|e| format!("{e}\n(is the wasm32-unknown-unknown target installed?)"))?;
    let out_dir = util::target_dir().join("web_sim_bench");
    let wasm =
        util::target_dir().join("wasm32-unknown-unknown/release/examples/web_sim_bench.wasm");
    let mut c = Command::new("wasm-bindgen");
    c.args(["--target", "web", "--out-dir"])
        .arg(&out_dir)
        .arg(&wasm);
    util::run(&mut c)
        .map_err(|e| format!("{e}\n(wasm-bindgen CLI, the lockfile's version, is needed)"))?;
    let (rev, dirty) = util::git_state(&root);
    let rev = rev.map_or_else(|| "norev".into(), |r| r[..r.len().min(10)].to_string());
    let label = format!("web-{rev}{}", if dirty { "-dirty" } else { "" });
    let out = results_dir().join(format!("{label}.json"));
    let mut c = Command::new("node");
    c.arg(root.join("examples/web_sim_bench/run.js"))
        .arg(&out_dir)
        .args(&cases)
        .env("OUT", &out)
        .env("LABEL", &label)
        .env("REV", &rev)
        .current_dir(&root);
    if let Some(r) = a.opt("reps") {
        c.env("REPS", r);
    }
    if let Some(s) = a.opt("seconds") {
        c.env("SECONDS", s);
    }
    util::run(&mut c)?;
    // As `run` does: the latest result of the tier, for `compare --tier web`.
    if out.exists() {
        std::fs::copy(&out, results_dir().join("latest-web.json")).map_err(|e| e.to_string())?;
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worktrees_get_the_rom_directories() {
        let base = std::env::temp_dir().join(format!("xtask-roms-{}", std::process::id()));
        let (from, to) = (base.join("from"), base.join("to"));
        std::fs::create_dir_all(from.join("nes/roms/other")).unwrap();
        std::fs::write(from.join("nes/roms/other/x.nes"), b"rom").unwrap();
        std::fs::create_dir_all(to.join("nes")).unwrap();
        link_roms(&from, &to).unwrap();
        assert!(to.join("nes/roms/other/x.nes").is_file());
        // A directory that is not there is skipped, and a second call is harmless.
        assert!(!to.join("gb/roms").exists());
        link_roms(&from, &to).unwrap();
        let _ = std::fs::remove_dir_all(&base);
    }
}
