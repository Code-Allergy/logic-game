//! The commands: each parses its arguments, calls the workbench and
//! returns what to print, for people and as JSON.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use gate_quest::editor::workspace::WorkspaceStore;
use gate_quest::sim::WorkspaceDocument;
use gate_quest::workbench::machine::{Machine, Runtime, Setup, write_file};
use gate_quest::workbench::open::{self, Opened};
use gate_quest::workbench::session::Session;
use gate_quest::workbench::{batch, suite, testing};
use serde_json::{Value, json};

use crate::args::{self, Args};

const USAGE: &str = "\
usage: gatequest <command> [args] [--json]

commands:
  run <workspace> [--circuit c] [--rom file] [--ticks N | --frames N] [--set in=v ...]
      [--load part=file ...] [--type TICK:TEXT ...] [--off pass,..] [--screen out.png]
      [--text] [--terminal out.png] [--audio out.wav] [--jit | --interp]
  test <workspace> [--circuit c] [--name t]
  bench [run|list|compare|merge|calibrate] [--tier quick|full] [--filter F] [--reps N]
      [--rounds N] [--out file] [--ab <other gatequest>]   (the scene runner; docs/performance.md)
  suite nes|gb [--filter P,..] [--workspace w] [--jit] [--jobs N]
  script <workspace> <batch.json> [--dry-run] [--save] [--out file]   (also: edit)
  info <workspace> [--circuit c]

<workspace> is a folder holding manifest.json, a workspace file, demo:<id>, or the
name of a workspace in the player's folder. See docs/cli.md.";

/// What a command has to say.
pub struct Output {
    pub human: String,
    pub json: Value,
    /// Whether every check passed (exit 0) or one failed (exit 1).
    pub ok: bool,
}

pub fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let json = argv.iter().any(|a| a == "--json");
    let rest: Vec<String> = argv.iter().filter(|a| *a != "--json").cloned().collect();
    let Some((command, rest)) = rest.split_first() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let result = match command.as_str() {
        "run" => run(rest),
        "test" => test(rest),
        "bench" => return crate::bench::main(rest, json),
        "suite" => suite_cmd(rest),
        "script" | "edit" => script(rest),
        "info" => info(rest),
        "help" | "--help" | "-h" => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        other => Err(format!("unknown command \"{other}\"\n{USAGE}")),
    };
    match result {
        Ok(out) => {
            if json {
                println!("{}", out.json);
            } else {
                print!("{}", out.human);
                if !out.human.ends_with('\n') {
                    println!();
                }
            }
            if out.ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err(e) => {
            eprintln!("gatequest {command}: {e}");
            if json {
                println!("{}", json!({ "error": e }));
            }
            ExitCode::from(2)
        }
    }
}

fn store() -> WorkspaceStore {
    WorkspaceStore::player()
}

fn one_workspace(a: &Args, what: &str) -> Result<Opened, String> {
    let spec = a
        .positional
        .first()
        .ok_or_else(|| format!("{what} needs a workspace"))?;
    open::workspace(spec, &store())
}

/// `1234567` as `1,234,567`.
pub fn grouped(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A rate in ticks per second, scaled.
pub fn rate(tps: f64) -> String {
    if tps >= 1e6 {
        format!("{:.2} Mticks/s", tps / 1e6)
    } else if tps >= 1e3 {
        format!("{:.1} kticks/s", tps / 1e3)
    } else {
        format!("{tps:.0} ticks/s")
    }
}

fn runtime_of(a: &Args) -> Result<Runtime, String> {
    match (a.flag("jit"), a.flag("interp")) {
        (true, true) => Err("--jit or --interp, not both".into()),
        (true, false) => Ok(Runtime::Jit),
        _ => Ok(Runtime::Interp),
    }
}

fn inputs_of(a: &Args) -> Result<Vec<(String, u64)>, String> {
    a.all("set")
        .iter()
        .map(|s| {
            let (k, v) = s
                .split_once('=')
                .ok_or_else(|| format!("--set takes input=value, not \"{s}\""))?;
            let v = args::parse_count(v.trim())
                .ok_or_else(|| format!("--set {k}: \"{v}\" is not a number"))?;
            Ok((k.trim().to_string(), v))
        })
        .collect()
}

fn rom_of(path: Option<&str>) -> Result<Option<(Vec<u8>, String)>, String> {
    path.map(|p| {
        let bytes = std::fs::read(p).map_err(|e| format!("{p}: {e}"))?;
        let name = Path::new(p)
            .file_name()
            .map_or_else(|| p.to_string(), |n| n.to_string_lossy().into_owned());
        Ok((bytes, name))
    })
    .transpose()
}

fn run(rest: &[String]) -> Result<Output, String> {
    let a = args::parse(
        rest,
        &[
            "circuit", "rom", "ticks", "frames", "screen", "audio", "set", "off", "load", "type",
            "terminal",
        ],
        &["jit", "interp", "text"],
    )?;
    if a.value("audio").is_some() && !a.all("type").is_empty() {
        // A recording runs in one piece: the typing would be lost.
        return Err(
            "--type cannot be used with --audio: a recording runs without \
                    stopping to type, so the typing would be lost"
                .into(),
        );
    }
    let opened = one_workspace(&a, "run")?;
    let setup = Setup {
        circuit: a.value("circuit").map(str::to_string),
        rom: rom_of(a.value("rom"))?,
        inputs: inputs_of(&a)?,
        off: a.list("off"),
        runtime: runtime_of(&a)?,
    };
    let mut m = Machine::build(&opened.workspace, &setup)?;
    // Files into memories (a program into a ROM), as a script's `load`.
    for spec in a.all("load") {
        let (part, file) = spec
            .split_once('=')
            .ok_or_else(|| format!("--load takes part=file, not \"{spec}\""))?;
        let memory = m.rig.memory(part.trim())?;
        let load =
            gate_quest::workbench::memfile::read(&json!({ "file": file.trim() }), memory.width)?;
        m.rig.load(&memory, &load)?;
    }
    // Text to type into the terminal, each at its tick.
    let mut typed: Vec<(u64, Vec<u8>)> = a
        .all("type")
        .iter()
        .map(|spec| {
            let (tick, text) = spec
                .split_once(':')
                .ok_or_else(|| format!("--type takes TICK:TEXT, not \"{spec}\""))?;
            let tick = args::parse_count(tick.trim())
                .ok_or_else(|| format!("--type: \"{tick}\" is not a tick"))?;
            Ok((tick, unescape(text)))
        })
        .collect::<Result<_, String>>()?;
    typed.sort_by_key(|(t, _)| *t);
    let (ticks, frames) = match (a.number("ticks")?, a.number("frames")?) {
        (Some(_), Some(_)) => return Err("--ticks or --frames, not both".into()),
        (Some(t), None) => (t, None),
        (None, Some(f)) => (m.frames(f)?, Some(f)),
        // A second of a console; a million ticks of anything else.
        (None, None) => match m.console {
            Some(k) => (60 * k.frame_ticks(), Some(60)),
            None => (1_000_000, None),
        },
    };
    let mut human = String::new();
    let console = m.console.map(|k| k.name());
    human.push_str(&format!(
        "{}{} on the {}: compiled in {:.0} ms\n",
        m.rig.circuit().name,
        console.map(|c| format!(" ({c})")).unwrap_or_default(),
        match setup.runtime {
            Runtime::Interp => "interpreter",
            Runtime::Jit => "JIT",
        },
        m.compile.as_secs_f64() * 1e3,
    ));
    for note in &m.notes {
        human.push_str(&format!("{note}\n"));
    }
    let mut audio_text = None;
    let timed = match a.value("audio") {
        None if !typed.is_empty() => {
            let terminal = m.rig.terminal(None)?;
            let mut done = gate_quest::workbench::machine::Timed {
                ticks: 0,
                elapsed: std::time::Duration::ZERO,
            };
            for (tick, bytes) in &typed {
                let to = (*tick).min(ticks);
                let t = m.run(to.saturating_sub(done.ticks), &[])?;
                done.ticks += t.ticks;
                done.elapsed += t.elapsed;
                m.rig.type_bytes(&terminal, bytes);
            }
            let t = m.run(ticks - done.ticks, &[])?;
            done.ticks += t.ticks;
            done.elapsed += t.elapsed;
            done
        }
        None => m.run(ticks, &[])?,
        Some(out) => {
            // The run is the recording: its time includes recording.
            let speaker_rate = m.real_rate.or(match opened.workspace.tick_rate {
                Some(gate_quest::sim::TickRate::Hz(hz)) => Some(hz),
                _ => None,
            });
            let (timed, text) = m.run_recording(ticks, speaker_rate, Path::new(out))?;
            audio_text = Some(text);
            timed
        }
    };
    let tps = timed.ticks_per_sec();
    let real = m.real_time(tps);
    human.push_str(&format!(
        "ran {} ticks{} in {:.2} s: {}{}{}\n",
        grouped(timed.ticks),
        frames.map(|f| format!(" ({f} frames)")).unwrap_or_default(),
        timed.elapsed.as_secs_f64(),
        rate(tps),
        real.map(|r| format!(", {:.1}% of real time", r * 100.0))
            .unwrap_or_default(),
        if audio_text.is_some() {
            " (recording speakers)"
        } else {
            ""
        },
    ));
    if let Some(text) = &audio_text {
        human.push_str(text);
    }
    let mut screen = Value::Null;
    if let Some(out) = a.value("screen") {
        let path = m.write_screen(Path::new(out))?;
        human.push_str(&format!("screen {path} written to {out}\n"));
        screen = json!({ "part": path, "file": out });
    }
    let mut terminal = Value::Null;
    if a.flag("text") || a.value("terminal").is_some() {
        let (part, text) = m.terminal_text(None)?;
        if a.flag("text") {
            human.push_str(&format!("{part} shows:\n{text}\n"));
        }
        let mut file = Value::Null;
        if let Some(out) = a.value("terminal") {
            let (_, png) = m.terminal_png(None)?;
            write_file(Path::new(out), &png)?;
            human.push_str(&format!("terminal {part} written to {out}\n"));
            file = out.into();
        }
        terminal = json!({ "part": part, "text": text, "file": file });
    }
    Ok(Output {
        human,
        json: json!({
            "terminal": terminal,
            "workspace": opened.name,
            "circuit": m.rig.circuit().name,
            "console": console,
            "runtime": setup.runtime.name(),
            "notes": m.notes,
            "compile_ms": m.compile.as_secs_f64() * 1e3,
            "ticks": timed.ticks,
            "frames": frames,
            "seconds": timed.elapsed.as_secs_f64(),
            "ticks_per_sec": tps,
            "real_time": real,
            "screen": screen,
            "audio": a.value("audio").map(|f| json!({ "file": f, "report": audio_text })),
        }),
        ok: true,
    })
}

fn test(rest: &[String]) -> Result<Output, String> {
    let a = args::parse(rest, &["circuit", "name"], &[])?;
    let opened = one_workspace(&a, "test")?;
    let report = testing::run_suite(&opened.workspace, a.value("circuit"), a.value("name"))?;
    let results: Vec<Value> = report
        .results
        .iter()
        .map(|r| {
            json!({
                "circuit": r.circuit,
                "name": r.name,
                "ok": r.outcome.is_ok(),
                "cases": r.outcome.as_ref().ok(),
                "failure": r.outcome.as_ref().err(),
            })
        })
        .collect();
    let failed = report.failed();
    Ok(Output {
        human: report.text(),
        json: json!({
            "workspace": opened.name,
            "ok": failed == 0,
            "passed": report.results.len() - failed,
            "failed": failed,
            "results": results,
            "untested": report.untested,
        }),
        ok: failed == 0,
    })
}

fn script(rest: &[String]) -> Result<Output, String> {
    let a = args::parse(rest, &["out"], &["dry-run", "save"])?;
    let [spec, file] = a.positional.as_slice() else {
        return Err("script takes a workspace and a batch file".into());
    };
    let opened = open::workspace(spec, &store())?;
    let mut session = Session::new(store());
    session.open_document(opened.name.clone(), opened.workspace.clone())?;
    let report = session.edit_tool(Default::default(), Some(Path::new(file)), a.flag("dry-run"))?;
    let edited = session
        .workspace()
        .cloned()
        .ok_or("no workspace after the edit")?;
    let changed = edited != opened.workspace;
    let mut human = report.clone();
    let mut written = Vec::new();
    if !a.flag("dry-run") {
        if let Some(out) = a.value("out") {
            written.push(write_workspace(&opened.name, &edited, Path::new(out))?);
        }
        if a.flag("save") {
            written.push(save_back(spec, &opened.name, &edited)?);
        }
    }
    for w in &written {
        if !human.ends_with('\n') {
            human.push('\n');
        }
        human.push_str(&format!("written to {w}\n"));
    }
    Ok(Output {
        human,
        json: json!({
            "workspace": opened.name,
            "changed": changed,
            "report": report,
            "written": written,
        }),
        ok: true,
    })
}

/// Write `ws` as a workspace file: `out` is a file, or a folder (its
/// `manifest.json`).
fn write_workspace(name: &str, ws: &WorkspaceDocument, out: &Path) -> Result<String, String> {
    let text =
        gate_quest::editor::workspace::workspace_to_json(name, ws).map_err(|e| e.to_string())?;
    let file = if out.is_dir() || out.extension().is_none() {
        out.join(gate_quest::editor::workspace::WORKSPACE_MANIFEST_FILE)
    } else {
        out.to_path_buf()
    };
    write_file(&file, text.as_bytes())?;
    Ok(file.display().to_string())
}

/// Write the edited workspace back where `spec` named it from.
fn save_back(spec: &str, name: &str, ws: &WorkspaceDocument) -> Result<String, String> {
    if spec.starts_with("demo:") {
        return Err("a demo is built in; write the copy with --out".into());
    }
    let p = Path::new(spec);
    if p.is_dir() {
        return write_workspace(name, ws, p);
    }
    if p.file_name()
        .is_some_and(|n| n == gate_quest::editor::workspace::WORKSPACE_MANIFEST_FILE)
    {
        return write_workspace(name, ws, p);
    }
    if p.exists() {
        return Err(format!(
            "{spec} is a workspace file in another form; --save would rewrite it as a \
             manifest, so write it with --out"
        ));
    }
    let store = store();
    let saved = store.save_open(
        name,
        name,
        ws.clone(),
        gate_quest::editor::workspace::OnConflict::Refuse,
    )?;
    Ok(format!("\"{}\" in {}", saved.name, store.location()))
}

fn info(rest: &[String]) -> Result<Output, String> {
    let a = args::parse(rest, &["circuit"], &[])?;
    let opened = one_workspace(&a, "info")?;
    let mut ws = opened.workspace.clone();
    if let Some(c) = a.value("circuit") {
        let place =
            batch::find_circuit(&ws, Some(c))?.ok_or_else(|| format!("no circuit \"{c}\""))?;
        ws.root = batch::circuit_at(&ws, place).clone();
    }
    let console = gate_quest::workbench::console::Console::of(&ws);
    let mut circuits: Vec<(&str, usize, usize, bool)> = vec![(
        ws.root.name.as_str(),
        ws.root.nodes.len(),
        ws.root.wires.len(),
        true,
    )];
    let mut defs: Vec<_> = ws.definitions.values().collect();
    defs.sort_by(|x, y| x.name.cmp(&y.name));
    circuits.extend(
        defs.iter()
            .map(|d| (d.name.as_str(), d.nodes.len(), d.wires.len(), false)),
    );
    let tests: usize = ws.tests.values().map(|t| t.len()).sum();
    let stats = gate_quest::sim::stats::analyze(&ws);
    let mut human = format!(
        "workspace {}: root {}, {} circuit(s), {} stored test(s){}\n",
        opened.name,
        ws.root.name,
        circuits.len(),
        tests,
        console
            .as_ref()
            .map(|c| format!(", the {} console ({})", c.kind().name(), c.describe(&ws)))
            .unwrap_or_default()
    );
    human.push_str("circuits (parts, wires):\n");
    for (name, parts, wires, root) in &circuits {
        human.push_str(&format!(
            "  {parts:>7} {wires:>7}  {name}{}\n",
            if *root { " (root)" } else { "" }
        ));
    }
    human.push_str(&stats.to_text());
    let program = match &stats.program {
        Ok(p) => json!({
            "instructions": p.instructions,
            "slots": p.slots,
            "memories": p.memories,
            "state_words": p.state_words,
            "ranks": p.ranks,
            "compile_us": p.compile_us,
            "by_op": p.by_op.iter().map(|(k, n)| json!([k, n])).collect::<Vec<_>>(),
        }),
        Err(e) => json!({ "error": e }),
    };
    Ok(Output {
        human,
        json: json!({
            "workspace": opened.name,
            "root": ws.root.name,
            "console": console.as_ref().map(|c| c.kind().name()),
            "tests": tests,
            "circuits": circuits.iter().map(|(n, p, w, r)| json!({
                "name": n, "parts": p, "wires": w, "root": r
            })).collect::<Vec<_>>(),
            "stats": {
                "top": stats.top.iter().map(|(k, n)| json!([k, n])).collect::<Vec<_>>(),
                "top_parts": stats.top_parts,
                "top_wires": stats.top_wires,
                "flat": stats.flat.iter().map(|(k, n)| json!([k, n])).collect::<Vec<_>>(),
                "flat_total": stats.flat_total,
                "flat_chips": stats.flat_chips,
                "nesting": stats.nesting,
                "chips": stats.chips.iter().map(|c| json!({
                    "name": c.name, "instances": c.instances, "primitives": c.primitives
                })).collect::<Vec<_>>(),
                "state_bits": {
                    "flops": stats.state.flops,
                    "ram": stats.state.ram,
                    "rom": stats.state.rom,
                    "screen": stats.state.screen,
                },
                "depth": stats.depth.as_ref().map(|d| d.levels),
                "program": program,
            },
        }),
        ok: true,
    })
}

fn suite_cmd(rest: &[String]) -> Result<Output, String> {
    let a = args::parse(
        rest,
        &["filter", "workspace", "jobs"],
        &["jit", "unoptimized"],
    )?;
    let which = a
        .positional
        .first()
        .map(String::as_str)
        .ok_or("suite takes nes or gb")?;
    let (dir, default_ws): (&str, Vec<&str>) = match which {
        "nes" => ("nes/tests", vec!["nes/workspace"]),
        // What gb/gen/build.sh makes (it has the test benches), else the
        // committed console.
        "gb" => (
            "gb/tests",
            vec!["gb/build/data/workspaces/gb", "gb/workspace"],
        ),
        other => return Err(format!("suite takes nes or gb, not \"{other}\"")),
    };
    let ws_path = match a.value("workspace") {
        Some(w) => PathBuf::from(w),
        None => default_ws
            .iter()
            .map(PathBuf::from)
            .find(|p| p.join("manifest.json").is_file())
            .ok_or_else(|| format!("no {which} workspace (run from the repository root)"))?,
    };
    let filters = a.list("filter");
    let mut configs = Vec::new();
    let mut stack = vec![PathBuf::from(dir)];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))? {
            let p = entry.map_err(|e| e.to_string())?.path();
            let name = p.to_string_lossy().into_owned();
            if p.is_dir() {
                if !name.contains(".report") {
                    stack.push(p);
                }
            } else if name.ends_with(".json") && !name.ends_with(".example.json") {
                let rel = p
                    .strip_prefix(dir)
                    .unwrap_or(&p)
                    .to_string_lossy()
                    .into_owned();
                let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned());
                if filters.is_empty()
                    || filters.iter().any(|f| {
                        suite::glob(f, &rel) || stem.as_deref().is_some_and(|s| suite::glob(f, s))
                    })
                {
                    configs.push(p);
                }
            }
        }
    }
    configs.sort();
    if configs.is_empty() {
        return Err(format!("no suite config in {dir} matches"));
    }
    let ws = suite::read_workspace(&ws_path)?;
    let jobs = match a.number("jobs")? {
        Some(n) => n.max(1) as usize,
        None => std::thread::available_parallelism().map_or(1, |n| n.get()),
    };
    // A Harte suite uses every core by itself; the program suites run side
    // by side, one each.
    let one = |config: &PathBuf, jobs: usize| -> (PathBuf, Result<suite::Report, String>) {
        let run = || {
            let c = suite::Config::read(config)?;
            let options = suite::RunOptions {
                jobs,
                jit: a.flag("jit"),
                unoptimized: a.flag("unoptimized"),
                ..Default::default()
            };
            suite::run(
                &ws,
                &c,
                &options,
                (
                    &ws_path.display().to_string(),
                    &config.display().to_string(),
                ),
            )
        };
        (config.clone(), run())
    };
    let is_harte = |c: &PathBuf| suite::Config::read(c).is_ok_and(|c| c.kind == suite::Kind::Harte);
    let (harte, programs): (Vec<&PathBuf>, Vec<&PathBuf>) =
        configs.iter().partition(|c| is_harte(c));
    let mut results: Vec<(PathBuf, Result<suite::Report, String>)> =
        harte.iter().map(|c| one(c, jobs)).collect();
    let queue = std::sync::Mutex::new(programs.into_iter());
    let done = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..jobs {
            s.spawn(|| {
                loop {
                    let next = queue.lock().expect("the queue").next();
                    let Some(c) = next else { break };
                    let r = one(c, 1);
                    done.lock().expect("the results").push(r);
                }
            });
        }
    });
    let mut done = done.into_inner().expect("the results");
    done.sort_by(|x, y| x.0.cmp(&y.0));
    results.extend(done);
    let (mut passed, mut failed, mut not_run) = (0, 0, 0);
    let mut human = String::new();
    let mut rows = Vec::new();
    for (config, r) in &results {
        let rel = config
            .strip_prefix(dir)
            .unwrap_or(config)
            .display()
            .to_string();
        match r {
            Ok(report) => {
                if report.ok() {
                    passed += 1;
                } else {
                    failed += 1;
                }
                let line = report
                    .summary()
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .to_string();
                human.push_str(&format!(
                    "{:<4} {rel:<48} {line}\n",
                    if report.ok() { "ok" } else { "FAIL" }
                ));
                rows.push(json!({ "config": rel, "ok": report.ok(), "summary": line, "report": report.json() }));
            }
            Err(e) => {
                not_run += 1;
                human.push_str(&format!("{:<4} {rel:<48} could not run: {e}\n", "--"));
                rows.push(json!({ "config": rel, "ok": false, "error": e }));
            }
        }
    }
    human.push_str(&format!(
        "{which}: {passed} passed, {failed} failed, {not_run} could not run, of {} config(s) on {}\n",
        results.len(),
        ws_path.display()
    ));
    if not_run > 0 {
        human.push_str(&format!(
            "(test ROMs are not committed: see {dir}/README.md for fetching them)\n"
        ));
    }
    Ok(Output {
        human,
        json: json!({
            "suite": which,
            "workspace": ws_path.display().to_string(),
            "passed": passed,
            "failed": failed,
            "not_run": not_run,
            "results": rows,
        }),
        ok: failed == 0 && not_run == 0,
    })
}

/// `\r`, `\n`, `\t`, `\e` (ESC), `\x41` and `\\` in a command-line text.
fn unescape(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            let mut buf = [0u8; 4];
            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            continue;
        }
        match chars.next() {
            Some('r') => out.push(b'\r'),
            Some('n') => out.push(b'\n'),
            Some('t') => out.push(b'\t'),
            Some('e') => out.push(0x1B),
            Some('x') => {
                let hex: String = chars.by_ref().take(2).collect();
                out.push(u8::from_str_radix(&hex, 16).unwrap_or(b'?'));
            }
            Some(other) => {
                let mut buf = [0u8; 4];
                out.extend_from_slice(other.encode_utf8(&mut buf).as_bytes());
            }
            None => out.push(b'\\'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_while_recording_is_refused() {
        let args: Vec<String> = ["ws", "--audio", "out.wav", "--type", "100:ls\\r"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let e = run(&args).err().expect("refused");
        assert!(e.contains("--type cannot be used with --audio"), "{e}");
    }
}
