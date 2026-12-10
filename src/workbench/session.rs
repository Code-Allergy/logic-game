//! The tools as plain functions on one open workspace
//! (`docs/mcp-server.md`, "Tools"): what the server calls, with no
//! protocol in it, so that tests and other hosts can call it too.
//!
//! A [`Session`] holds the workspace it has open as a document. Edits
//! change that document; nothing reaches the disk until `save`.

use std::path::Path;

use serde_json::{Map, Value};

use super::batch::{self, Place};
use super::rig::Rig;
use super::run::{self, RunState};
use super::{compiled, testing, view};
use crate::editor::workspace::{OnConflict, WorkspaceStore};
use crate::sim::demos::catalog;
use crate::sim::source::Externals;
use crate::sim::{CircuitDocument, WorkspaceDocument};

/// Largest request file read, in bytes.
pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// The workspace open in a running app, as a document.
#[derive(Debug, Clone)]
pub struct AppWorkspace {
    pub name: String,
    /// The root circuit and every definition of the app's library.
    pub workspace: WorkspaceDocument,
    pub unsaved: bool,
    /// A built-in demo: it cannot be edited until it is copied.
    pub read_only: bool,
    /// Changes whenever the circuit is edited: a commit names the stamp
    /// it was computed from, and is refused if the circuit moved on.
    pub stamp: u64,
}

/// A running app (the game, or the same app with no window) whose open
/// workspace the session works on: `docs/mcp-server.md`, "How an edit
/// reaches the editor". Every call blocks until the app has answered.
pub trait AppLink: Send {
    /// The open workspace as it is now.
    fn read(&mut self) -> Result<AppWorkspace, String>;
    /// Make the open workspace `workspace` (one undo step), if it is
    /// still at `stamp`.
    fn commit(&mut self, workspace: WorkspaceDocument, stamp: u64) -> Result<(), String>;
    /// Replace the open workspace.
    fn open(
        &mut self,
        name: String,
        workspace: WorkspaceDocument,
        unsaved: bool,
    ) -> Result<(), String>;
    /// Save through the editor (`None`: under its own name).
    fn save(&mut self, name: Option<String>) -> Result<String, String>;
    /// Drive the simulation the editor shows.
    fn transport(&mut self, command: Map<String, Value>) -> Result<String, String>;
    /// What the editor shows, as text.
    fn state(&mut self) -> Result<String, String>;
}

struct Open {
    /// The name it is saved under (or will be).
    name: String,
    workspace: WorkspaceDocument,
    /// Changed since it was opened or saved.
    unsaved: bool,
}

/// Simulations kept between `run` calls, at most.
pub const MAX_SIM_SESSIONS: usize = 8;

/// A simulation kept between `run` calls.
struct SimSession {
    name: String,
    /// The circuit it simulates, and the workspace change it was built at.
    circuit: uuid::Uuid,
    generation: u64,
    /// The optimising passes it was compiled without (sorted; none: the
    /// compiler's defaults).
    off: Vec<String>,
    state: RunState,
}

/// How a session was compiled, for messages.
fn passes_off(off: &[String]) -> String {
    if off.is_empty() {
        "every pass on".to_string()
    } else {
        format!("{} off", off.join(", "))
    }
}

/// One client's state: the store it reads and saves in, the open
/// workspace, and the simulations kept between `run` calls.
pub struct Session {
    store: WorkspaceStore,
    open: Option<Open>,
    /// Counts changes of the open workspace: a kept simulation is of the
    /// workspace as it was at one of them.
    generation: u64,
    sims: Vec<SimSession>,
    /// The app whose open workspace this session works on, if any; else
    /// the session holds its workspace itself.
    link: Option<Box<dyn AppLink>>,
    /// Of the workspace last read from the app.
    stamp: u64,
    read_only: bool,
}

const NO_APP: &str = "this server runs without the game; this tool works on the simulation and \
                      the editor of a running game (start it with --mcp)";

fn externals() -> Externals<'static> {
    catalog().map(|c| c.externals()).unwrap_or_default()
}

impl Session {
    pub fn new(store: WorkspaceStore) -> Self {
        Self {
            store,
            open: None,
            generation: 0,
            sims: Vec::new(),
            link: None,
            stamp: 0,
            read_only: false,
        }
    }

    /// A session on the workspace open in a running app.
    pub fn with_app(store: WorkspaceStore, link: Box<dyn AppLink>) -> Self {
        Self {
            link: Some(link),
            ..Self::new(store)
        }
    }

    /// With an app: take its open workspace as ours, as it is now.
    fn sync(&mut self) -> Result<(), String> {
        let Some(link) = &mut self.link else {
            return Ok(());
        };
        let app = link.read()?;
        let same = self
            .open
            .as_ref()
            .is_some_and(|o| o.name == app.name && o.workspace == app.workspace);
        if !same {
            self.generation += 1;
        }
        self.stamp = app.stamp;
        self.read_only = app.read_only;
        self.open = Some(Open {
            name: app.name,
            workspace: app.workspace,
            unsaved: app.unsaved,
        });
        Ok(())
    }

    /// Make `workspace` the open workspace's content: in the app as one
    /// undo step, or here.
    fn commit(&mut self, workspace: WorkspaceDocument) -> Result<(), String> {
        if let Some(link) = &mut self.link {
            if self.read_only {
                return Err(
                    "this is a read-only demo; open an editable copy with workspace \
                     {\"action\": \"open_demo\"}"
                        .into(),
                );
            }
            link.commit(workspace.clone(), self.stamp)?;
        }
        let open = self.open.as_mut().ok_or("no workspace is open")?;
        open.workspace = workspace;
        open.unsaved = true;
        self.generation += 1;
        Ok(())
    }

    /// Replace the open workspace: in the app, or here.
    fn replace(
        &mut self,
        name: String,
        workspace: WorkspaceDocument,
        unsaved: bool,
    ) -> Result<(), String> {
        if let Some(link) = &mut self.link {
            link.open(name.clone(), workspace.clone(), unsaved)?;
        }
        self.generation += 1;
        self.open = Some(Open {
            name,
            workspace,
            unsaved,
        });
        Ok(())
    }

    /// The `transport` tool: the simulation the editor shows.
    pub fn transport_tool(&mut self, command: Map<String, Value>) -> Result<String, String> {
        self.link.as_mut().ok_or(NO_APP)?.transport(command)
    }

    /// The `app` tool: `state`, what the editor shows as text.
    pub fn app_tool(&mut self, what: &str) -> Result<String, String> {
        let link = self.link.as_mut().ok_or(NO_APP)?;
        match what {
            "state" => link.state(),
            other => Err(format!(
                "unknown \"{other}\" (the app tool has: state; screenshots and input are not \
                 built yet)"
            )),
        }
    }

    /// Open `workspace` under `name`, as a host that read it itself does
    /// (the command line, from a path). Replaces what is open, unsaved or
    /// not.
    pub fn open_document(
        &mut self,
        name: String,
        workspace: WorkspaceDocument,
    ) -> Result<(), String> {
        self.replace(name, workspace, false)
    }

    /// The open workspace, for hosts and tests.
    pub fn workspace(&self) -> Option<&WorkspaceDocument> {
        self.open.as_ref().map(|o| &o.workspace)
    }

    fn opened(&self) -> Result<&Open, String> {
        self.open.as_ref().ok_or_else(|| {
            "no workspace is open; call workspace with action \"open\" or \"new\" first".to_string()
        })
    }

    fn may_replace(&self, discard: bool) -> Result<(), String> {
        match &self.open {
            Some(open) if open.unsaved && !discard => Err(format!(
                "\"{}\" has unsaved changes; save it first, or pass \"discard\": true",
                open.name
            )),
            _ => Ok(()),
        }
    }

    /// The `workspace` tool: `list`, `open`, `new`, `save`, `status`,
    /// `demos`, `open_demo`.
    pub fn workspace_tool(
        &mut self,
        action: &str,
        name: Option<&str>,
        discard: bool,
    ) -> Result<String, String> {
        self.sync()?;
        let named = || {
            name.map(str::trim)
                .filter(|n| !n.is_empty())
                .ok_or_else(|| format!("\"{action}\" needs a \"name\""))
        };
        match action {
            "list" => {
                let names = self.store.list().map_err(|e| e.to_string())?;
                let mut out = format!("workspaces in {}:\n", self.store.location());
                for n in &names {
                    out.push_str(&format!("  {n}\n"));
                }
                if names.is_empty() {
                    out.push_str("  (none)\n");
                }
                if let Some(open) = &self.open {
                    out.push_str(&format!(
                        "open: {}{}\n",
                        open.name,
                        if open.unsaved {
                            " (unsaved changes)"
                        } else {
                            ""
                        }
                    ));
                }
                Ok(out)
            }
            "open" => {
                let name = named()?;
                self.may_replace(discard)?;
                let workspace = self.store.read(name).map_err(|e| e.to_string())?;
                let out = format!("opened \"{name}\"\n{}", view::status(&workspace));
                self.replace(name.to_string(), workspace, false)?;
                Ok(out)
            }
            "demos" => {
                let catalog = catalog().map_err(str::to_string)?;
                let mut out = String::from("demos and gallery items (open one with open_demo):\n");
                for demo in catalog.all() {
                    out.push_str(&format!("  {}  {}\n", demo.id, demo.title));
                }
                Ok(out)
            }
            "open_demo" => {
                let id = named()?;
                self.may_replace(discard)?;
                let catalog = catalog().map_err(str::to_string)?;
                let demo = catalog
                    .get(id)
                    .ok_or_else(|| format!("no demo \"{id}\" (list them with action \"demos\")"))?;
                let name = self.store.unique_name(id);
                let workspace = crate::sim::demos::editable_copy(&demo.workspace, &name);
                let out = format!(
                    "opened a copy of \"{id}\" as \"{name}\" (not saved yet)\n{}",
                    view::status(&workspace)
                );
                self.replace(name, workspace, true)?;
                Ok(out)
            }
            "new" => {
                let name = named()?;
                self.may_replace(discard)?;
                if self.store.contains(name) {
                    return Err(format!(
                        "a workspace named \"{name}\" is already saved; open it, or pick another name"
                    ));
                }
                self.replace(
                    name.to_string(),
                    WorkspaceDocument::new(CircuitDocument::new(name)),
                    true,
                )?;
                Ok(format!("new workspace \"{name}\" (not saved yet)\n"))
            }
            "save" if self.link.is_some() => {
                // The editor saves: its rules, its messages.
                let requested = name.map(str::trim).filter(|n| !n.is_empty());
                let link = self.link.as_mut().expect("checked above");
                let said = link.save(requested.map(str::to_string))?;
                Ok(format!("{said}\n"))
            }
            "save" => {
                let open = self.open.as_mut().ok_or("no workspace is open")?;
                let requested = name.map(str::trim).filter(|n| !n.is_empty());
                let saved = self.store.save_open(
                    requested.unwrap_or(&open.name),
                    &open.name,
                    open.workspace.clone(),
                    OnConflict::Refuse,
                )?;
                // A Save As gave the root a new id: its tests follow it, as
                // in the saved file.
                let old_root = std::mem::replace(&mut open.workspace.root.id, saved.root);
                if old_root != saved.root
                    && let Some(tests) = open.workspace.tests.remove(&old_root)
                {
                    open.workspace.tests.insert(saved.root, tests);
                }
                open.workspace.root.name = saved.name.clone();
                open.name = saved.name.clone();
                open.unsaved = false;
                let mut out = format!("saved \"{}\" in {}\n", saved.name, self.store.location());
                for port in saved.report.named_ports {
                    out.push_str(&format!("  named port {port}\n"));
                }
                Ok(out)
            }
            "status" => {
                let open = self.opened()?;
                Ok(format!(
                    "workspace \"{}\"{}\n{}",
                    open.name,
                    if open.unsaved {
                        " (unsaved changes)"
                    } else {
                        ""
                    },
                    view::status(&open.workspace)
                ))
            }
            other => Err(format!(
                "unknown action \"{other}\" (actions: list, open, new, save, status, demos, open_demo)"
            )),
        }
    }

    /// The `view` tool: `outline` (the default), `diagnostics`, `stats`,
    /// `groups`, `status`, `compiled`.
    pub fn view_tool(
        &mut self,
        circuit: Option<&str>,
        what: Option<&str>,
        filter: Option<&str>,
        limit: Option<usize>,
    ) -> Result<String, String> {
        self.sync()?;
        let ws = &self.opened()?.workspace;
        let (place, doc) = match batch::find_circuit(ws, circuit)? {
            Some(place @ (Place::Root | Place::Definition(_))) => {
                (place, batch::circuit_at(ws, place))
            }
            None => {
                let mut names: Vec<&str> =
                    ws.definitions.values().map(|d| d.name.as_str()).collect();
                names.sort_unstable();
                return Err(format!(
                    "no circuit \"{}\" (circuits: main, {})",
                    circuit.unwrap_or_default(),
                    names.join(", ")
                ));
            }
        };
        match what.unwrap_or("outline") {
            "outline" => Ok(view::outline(
                ws,
                doc,
                filter,
                limit.unwrap_or(view::DEFAULT_LIMIT),
            )),
            "diagnostics" => Ok(view::diagnostics(ws)),
            "stats" => Ok(view::stats(ws, doc)),
            "groups" => Ok(view::groups(ws, doc)),
            "status" => Ok(view::status(ws)),
            "compiled" | "compile" => compiled::view(ws, place),
            other => Err(format!(
                "unknown view \"{other}\" (views: outline, diagnostics, stats, groups, status, \
                 compiled)"
            )),
        }
    }

    /// The `edit` tool. `request` holds `circuit` and `ops`, or `edits`;
    /// with `file` it is read from that JSON file instead. With `dry_run`
    /// the report is made and the workspace is left as it is.
    pub fn edit_tool(
        &mut self,
        mut request: Map<String, Value>,
        file: Option<&Path>,
        dry_run: bool,
    ) -> Result<String, String> {
        let request = match file {
            Some(path) => {
                if !request.is_empty() {
                    return Err("give \"file\", or \"circuit\"/\"ops\"/\"edits\", not both".into());
                }
                let size = std::fs::metadata(path)
                    .map_err(|e| format!("{}: {e}", path.display()))?
                    .len();
                if size > MAX_FILE_BYTES {
                    return Err(format!(
                        "{} is {size} bytes; the limit is {MAX_FILE_BYTES}",
                        path.display()
                    ));
                }
                let text = std::fs::read_to_string(path)
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                serde_json::from_str::<Value>(&text)
                    .map_err(|e| format!("{}: not valid JSON: {e}", path.display()))?
            }
            None => {
                request.retain(|_, v| !v.is_null());
                Value::Object(request)
            }
        };
        self.sync()?;
        let open = self.opened()?;
        let (workspace, report) =
            batch::apply(&open.workspace, &request, &externals()).map_err(|e| e.0)?;
        if dry_run {
            return Ok(format!("dry run, nothing changed\n{report}"));
        }
        if workspace != open.workspace {
            self.commit(workspace)?;
        }
        Ok(report.to_string())
    }

    /// The `import_rtl` tool: Verilog (`.v`, `.sv`; through Yosys) or a
    /// Yosys JSON netlist. `into` is `"new"` (a new workspace named `name`
    /// or after the top module) or `"open"` (the modules become chips of
    /// the open workspace; with `replace`, chips of the same name are
    /// replaced). The default is `"open"` when a workspace is open.
    pub fn import_rtl_tool(
        &mut self,
        file: &Path,
        top: Option<&str>,
        name: Option<&str>,
        into: Option<&str>,
        replace: bool,
        discard: bool,
    ) -> Result<String, String> {
        self.sync()?;
        let into = into.unwrap_or(if self.open.is_some() { "open" } else { "new" });
        if !matches!(into, "new" | "open") {
            return Err(format!("\"into\" is \"new\" or \"open\", not \"{into}\""));
        }
        if into == "new" {
            self.may_replace(discard)?;
        } else {
            self.opened()?;
        }
        let imported = super::import::file(file, top, name)?;
        let mut out = String::new();
        if into == "new" {
            let name = self.store.unique_name(&imported.workspace.root.name);
            let mut workspace = imported.workspace;
            workspace.root.name = name.clone();
            out.push_str(&format!(
                "imported {} as new workspace \"{name}\" (not saved yet)\n{}",
                file.display(),
                view::status(&workspace)
            ));
            self.replace(name, workspace, true)?;
        } else {
            let open = self.open.as_ref().expect("checked above");
            let mut workspace = open.workspace.clone();
            let done = super::import::add_as_chips(&mut workspace, &imported.workspace, replace)?;
            out.push_str(&format!(
                "imported {} into \"{}\"\n",
                file.display(),
                open.name
            ));
            for line in done {
                out.push_str(&line);
                out.push('\n');
            }
            out.push_str(&view::diagnostics(&workspace));
            self.commit(workspace)?;
        }
        for warning in imported.warnings {
            out.push_str(&format!("warning: {warning}\n"));
        }
        Ok(out)
    }

    /// The `record_audio` tool: run the circuit on a private simulation
    /// from power-on for `seconds` of simulated time (or `ticks` ticks),
    /// record what its speakers play, render it at exactly real speed and
    /// write it to `out` as a WAV file. The text says what was recorded
    /// and, as the sound report does, how it measures (peak, RMS, DC, the
    /// strongest frequency of its first, middle and last third).
    ///
    /// `tick_rate` is what a tick is for a speaker that follows the
    /// transport (the editor's default is 1000 Hz).
    pub fn record_audio_tool(
        &mut self,
        circuit: Option<&str>,
        seconds: Option<f64>,
        ticks: Option<u64>,
        tick_rate: Option<f64>,
        out: &Path,
    ) -> Result<String, String> {
        self.sync()?;
        let ws = &self.opened()?.workspace;
        let place = batch::find_circuit(ws, circuit)?
            .ok_or_else(|| format!("no circuit \"{}\"", circuit.unwrap_or_default()))?;
        let mut rig = Rig::build(ws, place)?;
        record_audio(&mut rig, seconds, ticks, tick_rate, out)
    }

    /// The `test` tool: run the stored tests of one circuit, or of every
    /// circuit of the workspace; with `name`, only tests of that name.
    /// `Err` holds the report when a test failed.
    pub fn test_tool(
        &mut self,
        circuit: Option<&str>,
        name: Option<&str>,
    ) -> Result<String, String> {
        self.sync()?;
        let report = testing::run_suite(&self.opened()?.workspace, circuit, name)?;
        if report.failed() > 0 {
            Err(report.text())
        } else {
            Ok(report.text())
        }
    }

    /// The `run` tool: an experiment script on a private simulation of
    /// `circuit`. With `session` the simulation and its snapshots are
    /// kept for the next call with the same name. With `file` the script
    /// is read from that JSON file. `Err` holds the report when the
    /// experiment failed.
    pub fn run_tool(
        &mut self,
        circuit: Option<&str>,
        session: Option<&str>,
        mut script: Map<String, Value>,
        file: Option<&Path>,
    ) -> Result<String, String> {
        script.retain(|_, v| !v.is_null());
        if let Some(path) = file {
            let text =
                std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let Value::Object(from_file) = serde_json::from_str::<Value>(&text)
                .map_err(|e| format!("{}: not valid JSON: {e}", path.display()))?
            else {
                return Err(format!("{}: a script is an object", path.display()));
            };
            for (k, v) in from_file {
                script.entry(k).or_insert(v);
            }
        }
        // A script file may name its circuit and session too.
        let take = |script: &mut Map<String, Value>, key: &str| match script.shift_remove(key) {
            Some(Value::String(s)) => Some(s),
            _ => None,
        };
        let circuit = circuit
            .map(str::to_string)
            .or_else(|| take(&mut script, "circuit"));
        let session = session
            .map(str::to_string)
            .or_else(|| take(&mut script, "session"));
        script.shift_remove("circuit");
        script.shift_remove("session");
        // "off": compile without these optimising passes (true: all of
        // them), to tell a fault of the design from one of the compiler.
        // Asked for at all: a kept session is only continued with the
        // passes it was compiled with, and `"off": false` asks for all of
        // them on.
        let off_given = script.contains_key("off");
        let off: Option<Vec<String>> = match script.shift_remove("off") {
            None | Some(Value::Bool(false)) => None,
            Some(Value::Bool(true)) => Some(
                super::compiled::PASSES
                    .iter()
                    .map(|p| p.to_string())
                    .collect(),
            ),
            Some(Value::Array(names)) => {
                let mut off = Vec::new();
                for name in names {
                    match name.as_str() {
                        Some(n) if super::compiled::PASSES.contains(&n) => off.push(n.to_string()),
                        _ => {
                            return Err(format!(
                                "\"off\" takes true, or passes of {:?}; not {name}",
                                super::compiled::PASSES
                            ));
                        }
                    }
                }
                Some(off)
            }
            Some(other) => {
                return Err(format!(
                    "\"off\" takes true, or passes of {:?}; not {other}",
                    super::compiled::PASSES
                ));
            }
        };

        self.sync()?;
        let generation = self.generation;
        let ws = &self
            .open
            .as_ref()
            .ok_or("no workspace is open; call workspace with action \"open\" or \"new\" first")?
            .workspace;
        let place = batch::find_circuit(ws, circuit.as_deref())?
            .ok_or_else(|| format!("no circuit \"{}\"", circuit.clone().unwrap_or_default()))?;
        let circuit_id = batch::circuit_at(ws, place).id;

        let mut off: Vec<String> = off.unwrap_or_default();
        off.sort();
        off.dedup();
        let mut note = String::new();
        let kept = session.as_deref().and_then(|name| {
            let i = self.sims.iter().position(|s| s.name == name)?;
            let kept = self.sims.remove(i);
            if kept.circuit != circuit_id || kept.generation != generation {
                note = format!(
                    "session \"{name}\" was dropped (the workspace or the circuit changed); \
                     starting from power-on\n"
                );
                None
            } else if off_given && kept.off != off {
                // The same simulation cannot go on as another program.
                note = format!(
                    "session \"{name}\" was dropped (it was compiled with {}); starting from \
                     power-on\n",
                    passes_off(&kept.off)
                );
                None
            } else {
                note = format!(
                    "session \"{name}\" continues at tick {}{}\n",
                    kept.state.rig.tick_count(),
                    if kept.off.is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", passes_off(&kept.off))
                    }
                );
                // Without "off" in the call it goes on as it was compiled.
                off = kept.off;
                Some(kept.state)
            }
        });
        let mut state = match kept {
            Some(state) => state,
            None if off.is_empty() => RunState::new(Rig::build(ws, place)?),
            None => {
                note.push_str(&format!("compiled with {} off\n", off.join(", ")));
                RunState::new(Rig::build_with(
                    ws,
                    place,
                    super::compiled::options_without(&off),
                )?)
            }
        };
        let outcome = run::run(&mut state, &script);
        if let Some(name) = session {
            if self.sims.len() >= MAX_SIM_SESSIONS {
                let dropped = self.sims.remove(0);
                note.push_str(&format!(
                    "session \"{}\" was dropped (at most {MAX_SIM_SESSIONS} are kept)\n",
                    dropped.name
                ));
            }
            self.sims.push(SimSession {
                name,
                circuit: circuit_id,
                generation,
                off,
                state,
            });
        }
        let outcome = outcome?;
        let text = format!("{note}{}", outcome.text);
        if outcome.failed { Err(text) } else { Ok(text) }
    }
}

/// What the `record_audio` tool does once the circuit is compiled: run
/// `rig` from where it is for `seconds` of simulated time (or `ticks`
/// ticks), record what its speakers play, write it to `out` as a WAV file
/// and say how it measures. The command line's `run --audio` uses it too.
pub fn record_audio(
    rig: &mut Rig,
    seconds: Option<f64>,
    ticks: Option<u64>,
    tick_rate: Option<f64>,
    out: &Path,
) -> Result<String, String> {
    use crate::audio::analysis::metrics;
    use crate::audio::wav;
    use crate::editor::record;
    let sites = rig.speakers();
    if sites.is_empty() {
        return Err("the circuit has no speaker to record".into());
    }
    let tick_rate = tick_rate.unwrap_or(crate::sim::DEFAULT_TICK_RATE);
    if !tick_rate.is_finite() || tick_rate <= 0.0 {
        return Err("tick_rate is a number of Hz above 0".into());
    }
    let clocks: Vec<f64> = sites
        .iter()
        .map(|s| record::clock_of(s, tick_rate))
        .collect();
    let ticks = match (ticks, seconds) {
        (Some(t), _) => t,
        (None, Some(s)) if s.is_finite() && s > 0.0 => (s * clocks[0]).round() as u64,
        (None, Some(_)) => return Err("seconds is a number above 0".into()),
        (None, None) => return Err("say how long: seconds, or ticks".into()),
    };
    // What is rendered is as long as it is asked to be, at most.
    if ticks as f64 / clocks[0] > f64::from(record::MAX_SECONDS) {
        return Err(format!(
            "that is {:.0} s of sound at {:.0} Hz; at most {} s",
            ticks as f64 / clocks[0],
            clocks[0],
            record::MAX_SECONDS
        ));
    }
    if ticks == 0 || ticks > run::MAX_TICKS {
        return Err(format!("ticks is from 1 to {}", run::MAX_TICKS));
    }
    let rec = rig.record_speakers(&sites, ticks);
    let ticks = if rec.truncated {
        rec.end - rec.start
    } else {
        ticks
    };
    let frames = record::render(&sites, &clocks, &rec, ticks);
    let bytes = wav::encode_pcm16(&frames, 2, crate::audio::synth::SAMPLE_RATE);
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut text = format!(
        "recorded {} ticks ({:.3} s at {:.0} Hz) of {} speaker{} into {}: {} frames, {} bytes\n",
        ticks,
        ticks as f64 / clocks[0],
        clocks[0],
        sites.len(),
        if sites.len() == 1 { "" } else { "s" },
        out.display(),
        frames.len() / 2,
        bytes.len(),
    );
    for (k, site) in sites.iter().enumerate() {
        let n = rec.events.iter().filter(|e| usize::from(e.0) == k).count();
        text.push_str(&format!(
            "  speaker {k}: {} bit{}, {n} events, a tick is {:.0} Hz\n",
            site.params.w,
            if site.params.w == 1 { "" } else { "s" },
            clocks[k],
        ));
    }
    if rec.truncated {
        text.push_str(&format!(
            "  warning: stopped after {:.2} s: the recording kept as many events as it may\n",
            ticks as f64 / clocks[0]
        ));
    }
    if rec.lost > 0 {
        text.push_str(&format!("  warning: {} events were lost\n", rec.lost));
    }
    let pcm = wav::Pcm {
        channels: 2,
        sample_rate: crate::audio::synth::SAMPLE_RATE,
        samples: frames,
    };
    let m = metrics::analyze(&pcm);
    text.push_str(&format!(
        "peak {:.1} dBFS, rms {:.1} dBFS, dc offset {:.4}\n",
        m.peak_db, m.rms_db, m.dc_offset
    ));
    for (name, sp) in ["start", "middle", "end"].iter().zip(&m.spectral) {
        text.push_str(&format!(
            "  {name}: strongest {:.1} Hz ({}), centroid {:.0} Hz, flatness {:.2}\n",
            sp.dominant_hz,
            metrics::note_name(sp.dominant_hz),
            sp.centroid_hz,
            sp.flatness
        ));
    }
    Ok(text)
}
