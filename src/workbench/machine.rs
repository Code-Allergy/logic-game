//! One circuit run for a while, timed: what the command line's `run` and
//! `bench` do (`docs/cli.md`). Compile time is measured apart from run
//! time; a known console ([`super::console`]) gets frames and a real-time
//! rate, and takes a cartridge.

use std::path::Path;
use std::time::{Duration, Instant};

use logi_sim::sim::SimOptions;

use super::batch::{self, Place, circuit_at, names_of};
use super::console::{self, Console, Kind};
use super::rig::Rig;
use crate::sim::{CircuitLibrary, GateKind, WorkspaceDocument};

/// Which simulator runs the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Runtime {
    /// The block interpreter.
    Interp,
    /// Native code (logi-sim's Cranelift JIT; feature `jit`).
    Jit,
}

impl Runtime {
    pub fn name(self) -> &'static str {
        match self {
            Runtime::Interp => "interp",
            Runtime::Jit => "jit",
        }
    }

    /// Whether this build can run it.
    pub fn available(self) -> bool {
        match self {
            Runtime::Interp => true,
            Runtime::Jit => cfg!(feature = "jit"),
        }
    }
}

/// An input held at 1 from tick `at` for `ticks` ticks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Press {
    pub input: String,
    pub at: u64,
    pub ticks: u64,
}

/// How to set a circuit up.
#[derive(Debug, Clone)]
pub struct Setup {
    /// The circuit to run as the root (`None`: the workspace's root).
    pub circuit: Option<String>,
    /// A cartridge image and the name of its file.
    pub rom: Option<(Vec<u8>, String)>,
    /// Root inputs held from tick 0.
    pub inputs: Vec<(String, u64)>,
    /// Compiler passes turned off ([`super::compiled::PASSES`]).
    pub off: Vec<String>,
    pub runtime: Runtime,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            circuit: None,
            rom: None,
            inputs: Vec::new(),
            off: Vec::new(),
            runtime: Runtime::Interp,
        }
    }
}

/// A screen part of the circuit: where it is and what it is.
#[derive(Debug, Clone)]
pub struct ScreenPart {
    /// Its path from the root (`ppu/screen`).
    pub path: String,
    pub kind: GateKind,
}

/// A compiled circuit, ready to run.
pub struct Machine {
    pub rig: Rig,
    /// The console it is, if it is one.
    pub console: Option<Kind>,
    /// Ticks per second in real time (a known console's), if known.
    pub real_rate: Option<f64>,
    /// From document to a runnable simulation (with the JIT, until its
    /// code is compiled).
    pub compile: Duration,
    /// What setting it up did (the cartridge inserted), for people.
    pub notes: Vec<String>,
    /// Ticks run so far, and the input values held between presses.
    held: Vec<(String, u64)>,
}

/// Ticks run, and how long they took.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timed {
    pub ticks: u64,
    pub elapsed: Duration,
}

impl Timed {
    pub fn ticks_per_sec(&self) -> f64 {
        let s = self.elapsed.as_secs_f64();
        if s > 0.0 { self.ticks as f64 / s } else { 0.0 }
    }
}

impl Machine {
    /// Compile the circuit `setup` names in `ws`, with its cartridge in.
    pub fn build(ws: &WorkspaceDocument, setup: &Setup) -> Result<Machine, String> {
        if !setup.runtime.available() {
            return Err(format!(
                "this build has no {} runtime (build with --features jit)",
                setup.runtime.name()
            ));
        }
        let place = batch::find_circuit(ws, setup.circuit.as_deref())?.ok_or_else(|| {
            format!(
                "no circuit \"{}\"",
                setup.circuit.clone().unwrap_or_default()
            )
        })?;
        let mut ws = ws.clone();
        if let Place::Definition(_) = place {
            ws.root = circuit_at(&ws, place).clone();
        }
        let found = Console::of(&ws);
        let mut notes = Vec::new();
        let mut held = setup.inputs.clone();
        if let Some((bytes, name)) = &setup.rom {
            let console = found.as_ref().ok_or_else(|| {
                format!(
                    "{name}: \"{}\" has no cartridge slot (a ROM goes into the NES or Game \
                     Boy console)",
                    ws.root.name
                )
            })?;
            let inserted = console.insert(&mut ws, bytes, name)?;
            notes.push(inserted.summary);
            if let Some((input, value)) = inserted.hold
                && !held.iter().any(|(n, _)| *n == input)
            {
                held.push((input, value));
            }
        }
        let kind = found.as_ref().map(Console::kind);
        let real_rate = console::real_time_rate(&ws, kind);
        let start = Instant::now();
        let mut rig = Rig::with_options(ws, super::compiled::options_without(&setup.off))?;
        if setup.runtime == Runtime::Jit {
            rig.set_sim_options(SimOptions::jit())?;
        }
        let compile = start.elapsed();
        if setup.runtime == Runtime::Jit && !rig.sim().jit_active() {
            // A body the JIT cannot compile runs interpreted: say so,
            // since the timing is then the interpreter's.
            notes.push("the JIT did not compile this program; it runs interpreted".into());
        }
        for (name, value) in &held {
            rig.set(name, *value)?;
        }
        Ok(Machine {
            rig,
            console: kind,
            real_rate,
            compile,
            notes,
            held,
        })
    }

    /// `n` frames as ticks: only a known console has frames.
    pub fn frames(&self, n: u64) -> Result<u64, String> {
        self.console
            .map(|k| n * k.frame_ticks())
            .ok_or_else(|| "frames are for a known console (NES, Game Boy); give ticks".into())
    }

    /// Run `ticks` ticks from now, holding the `presses` (ticks counted
    /// from tick 0 of the simulation), and time them.
    pub fn run(&mut self, ticks: u64, presses: &[Press]) -> Result<Timed, String> {
        for p in presses {
            self.rig.check_input(&p.input, 1)?;
        }
        let from = self.rig.tick_count();
        let to = from + ticks;
        // Every tick where an input changes.
        let mut cuts: Vec<u64> = presses
            .iter()
            .flat_map(|p| [p.at, p.at + p.ticks])
            .filter(|t| (from..to).contains(t))
            .collect();
        cuts.push(to);
        cuts.sort_unstable();
        cuts.dedup();
        let start = Instant::now();
        let mut now = from;
        for cut in cuts {
            self.apply_presses(presses, now)?;
            self.rig.run(cut - now);
            now = cut;
        }
        Ok(Timed {
            ticks,
            elapsed: start.elapsed(),
        })
    }

    /// Set every pressed input as it is at tick `t`.
    fn apply_presses(&mut self, presses: &[Press], t: u64) -> Result<(), String> {
        let mut inputs: Vec<&str> = presses.iter().map(|p| p.input.as_str()).collect();
        inputs.sort_unstable();
        inputs.dedup();
        for input in inputs {
            let on = presses
                .iter()
                .any(|p| p.input == input && (p.at..p.at + p.ticks).contains(&t));
            let rest = self
                .held
                .iter()
                .find(|(n, _)| n == input)
                .map_or(0, |(_, v)| *v);
            self.rig.set(input, if on { 1 } else { rest })?;
        }
        Ok(())
    }

    /// Run `ticks` ticks from now while recording the speakers into the
    /// WAV file `out` ([`super::session::record_audio`]), and time them.
    /// A recording that reaches its limit of events stops there; the run
    /// does not: the rest of the ticks run unrecorded, so the timing and
    /// the state at the end are those of the whole run. Returns the
    /// recorder's report.
    pub fn run_recording(
        &mut self,
        ticks: u64,
        speaker_rate: Option<f64>,
        out: &Path,
    ) -> Result<(Timed, String), String> {
        let from = self.rig.tick_count();
        let start = Instant::now();
        let mut text =
            super::session::record_audio(&mut self.rig, None, Some(ticks), speaker_rate, out)?;
        let recorded = self.rig.tick_count() - from;
        if recorded < ticks {
            self.rig.run(ticks - recorded);
            text.push_str(&format!(
                "  the recording stopped after {recorded} ticks; the other {} ran unrecorded\n",
                ticks - recorded
            ));
        }
        let elapsed = start.elapsed();
        Ok((
            Timed {
                ticks: self.rig.tick_count() - from,
                elapsed,
            },
            text,
        ))
    }

    /// Real-time fraction for a rate of `ticks_per_sec`.
    pub fn real_time(&self, ticks_per_sec: f64) -> Option<f64> {
        self.real_rate
            .filter(|r| *r > 0.0)
            .map(|r| ticks_per_sec / r)
    }

    /// The screens of the circuit, the root's first.
    pub fn screens(&self) -> Vec<ScreenPart> {
        let ws = self.rig.workspace();
        let library = CircuitLibrary {
            definitions: ws.definitions.clone(),
        };
        let mut out = Vec::new();
        let mut stack = vec![(&ws.root, String::new(), 0usize)];
        while let Some((doc, prefix, depth)) = stack.pop() {
            let names = names_of(doc, &library);
            let mut chips = Vec::new();
            for node in &doc.nodes {
                let Some(name) = names.reference.get(&node.id) else {
                    continue;
                };
                match &node.kind {
                    GateKind::Screen { .. } => out.push(ScreenPart {
                        path: format!("{prefix}{name}"),
                        kind: node.kind.clone(),
                    }),
                    GateKind::SubCircuit { definition } if depth < 16 => {
                        if let Some(def) = ws.definitions.get(definition) {
                            chips.push((&**def, format!("{prefix}{name}/"), depth + 1));
                        }
                    }
                    _ => {}
                }
            }
            // Depth first, in the circuit's order.
            stack.extend(chips.into_iter().rev());
            if out.len() >= 16 {
                break;
            }
        }
        out
    }

    /// The first screen as it shows now, as a PNG image.
    pub fn screen_png(&mut self) -> Result<(String, Vec<u8>), String> {
        let screen = self
            .screens()
            .into_iter()
            .next()
            .ok_or("the circuit has no screen")?;
        let memory = self.rig.memory(&screen.path)?;
        let words = self.rig.words(&memory);
        let (w, h) = crate::sim::screen::texture_size(&screen.kind)
            .ok_or_else(|| format!("{}: not a screen", screen.path))?;
        let mut rgba = Vec::new();
        crate::sim::screen::rasterize(&screen.kind, &words, &mut rgba);
        Ok((
            screen.path,
            crate::audio::analysis::png::encode_rgba(w, h, &rgba),
        ))
    }

    /// The text the circuit's terminal shows now (the only one of the
    /// root, or `part`), and the terminal.
    pub fn terminal_text(&mut self, part: Option<&str>) -> Result<(String, String), String> {
        let t = self.rig.terminal(part)?;
        Ok((t.text.clone(), self.rig.terminal_text(&t)?))
    }

    /// The terminal as it shows now, as a PNG image (with its cursor).
    pub fn terminal_png(&mut self, part: Option<&str>) -> Result<(String, Vec<u8>), String> {
        let t = self.rig.terminal(part)?;
        let tty = self.rig.terminal_screen(&t)?;
        let mut rgba = Vec::new();
        tty.rasterize(true, &mut rgba);
        let cell = u32::from(crate::sim::kind::TEXT_CELL);
        let (w, h) = (u32::from(tty.cols()) * cell, u32::from(tty.rows()) * cell);
        Ok((
            t.text,
            crate::audio::analysis::png::encode_rgba(w, h, &rgba),
        ))
    }

    /// Write [`Machine::screen_png`] to `out`.
    pub fn write_screen(&mut self, out: &Path) -> Result<String, String> {
        let (path, png) = self.screen_png()?;
        write_file(out, &png)?;
        Ok(path)
    }
}

/// Write `bytes` to `out`, making its folder.
pub fn write_file(out: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(out, bytes).map_err(|e| format!("{}: {e}", out.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo(id: &str) -> WorkspaceDocument {
        let catalog = crate::sim::demos::catalog().expect("the demos load");
        (*catalog.get(id).expect("the demo").workspace).clone()
    }

    #[test]
    fn a_demo_runs_and_is_timed() {
        let mut m = Machine::build(&demo("counter"), &Setup::default()).expect("builds");
        assert!(m.console.is_none());
        assert!(m.frames(1).is_err());
        let t = m.run(1000, &[]).expect("runs");
        assert_eq!(t.ticks, 1000);
        assert_eq!(m.rig.tick_count(), 1000);
        assert_eq!(m.real_time(1.0), None);
    }

    #[test]
    fn presses_need_real_inputs() {
        let mut m = Machine::build(&demo("counter"), &Setup::default()).expect("builds");
        let press = Press {
            input: "no_such_input".into(),
            at: 0,
            ticks: 5,
        };
        assert!(m.run(10, &[press]).is_err());
    }

    #[test]
    fn the_nes_has_frames_and_a_screen() {
        let ws = crate::editor::workspace::parse_workspace_text(
            "nes",
            include_str!("../../nes/workspace/manifest.json"),
        )
        .expect("parses");
        let mut m = Machine::build(&ws, &Setup::default()).expect("builds");
        assert_eq!(m.console, Some(Kind::Nes));
        assert_eq!(m.frames(2), Ok(2 * console::NES_FRAME_TICKS));
        assert!(m.real_time(console::NES_TICK_RATE).is_some());
        m.run(1000, &[]).expect("runs");
        let (path, png) = m.screen_png().expect("a screen");
        assert!(!path.is_empty());
        let info = crate::audio::analysis::png::inspect(&png).expect("a valid PNG");
        assert_eq!((info.width, info.height), (256, 256));
    }

    /// A recording that reaches its limit of events stops; the run goes on
    /// to the ticks asked for, and says so.
    #[test]
    fn a_recording_at_its_limit_still_runs_every_tick() {
        let ws = WorkspaceDocument::new(crate::sim::CircuitDocument::new("beeper"));
        let request = serde_json::json!({"ops": [
            {"add": [
                {"name": "clk", "type": "Clock", "period": 2, "duty": 1, "phase": 0},
                {"name": "spk", "type": "Speaker"}
            ]},
            {"wire": [["clk", "spk"]]}
        ]});
        let (ws, _) = batch::apply(&ws, &request, &Default::default()).expect("builds");
        let mut m = Machine::build(&ws, &Setup::default()).expect("compiles");
        // An event every tick: the limit is reached before the end.
        let limit = logi_sim::stream::MAX_RECORDED_EVENTS as u64;
        let ticks = limit + 50_000;
        let out = std::env::temp_dir().join(format!("gq-rec-limit-{}.wav", std::process::id()));
        let (timed, text) = m
            .run_recording(ticks, Some(1_000_000.0), &out)
            .expect("records");
        let _ = std::fs::remove_file(&out);
        assert_eq!(timed.ticks, ticks);
        assert_eq!(m.rig.tick_count(), ticks);
        assert!(text.contains("ran unrecorded"), "{text}");
    }
}
