//! Experiment scripts: one call runs a whole experiment on a private
//! simulation (`docs/mcp-server.md`, "`run`").
//!
//! ```json
//! {"signals": {"pc": "cpu/pc.q"},
//!  "steps": [
//!    {"load": {"part": "rom", "file": "test.bin"}},
//!    {"set": {"reset": 1}}, {"ticks": 2}, {"set": {"reset": 0}},
//!    {"poke": {"cpu/a": 0x12, "ram": [[0x1234, 5]]}},
//!    {"record": ["pc", "acc"], "when": "sync"},
//!    {"compare": {"file": "expected.log", "radix": 16}},
//!    {"until": "pc == 0x40", "max_ticks": 100000},
//!    {"read": ["acc", "ram@0x00..0x10"]}
//!  ],
//!  "trace": "out/run.csv"}
//! ```
//!
//! Every signal a script names is resolved before anything runs, so a
//! misspelt name costs no simulation. A run ends at the first failed
//! `expect`, `until` or `compare`, and says where.

use std::collections::{HashMap, VecDeque};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::memfile;
use super::rig::{Memory, Rig, Signal, Snapshot, StateTarget, Terminal};
use crate::sim::challenges::expr::Expr;
use crate::sim::source::{parse_int_text, valid_name};

/// Ticks one call may run unless it asks for more.
pub const DEFAULT_MAX_TICKS: u64 = 1_000_000;
/// The most ticks a call may ask for.
pub const MAX_TICKS: u64 = 1_000_000_000;
/// Rows a call may record.
pub const MAX_ROWS: u64 = 5_000_000;
/// Memory words one `read` item returns.
pub const MAX_READ_WORDS: usize = 256;
/// Recorded rows shown from each end of a recording.
const EXCERPT: usize = 5;
/// The most rows before a difference a `compare` may ask for
/// (`"context"`): they are kept while it runs and all go in the report.
pub const MAX_CONTEXT: u64 = 1_000;

/// A simulation that outlives a call: the rig, its named snapshots and
/// signal names.
pub struct RunState {
    pub rig: Rig,
    pub snapshots: HashMap<String, Snapshot>,
    pub aliases: HashMap<String, String>,
}

impl RunState {
    pub fn new(rig: Rig) -> Self {
        Self {
            rig,
            snapshots: HashMap::new(),
            aliases: HashMap::new(),
        }
    }
}

/// What a run did.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub text: String,
    /// An `expect`, `until` or `compare` failed.
    pub failed: bool,
    /// Comparisons that ended before their last expected row was recorded
    /// (the run ended, or another recording or comparison began): what
    /// was compared matched, the rest was never checked. An experiment
    /// reads the line; a stored test fails on it (`testing::run_test`).
    pub unfinished: Vec<String>,
}

/// An expression with the signals its names read.
struct Cond {
    text: String,
    expr: Expr,
    vars: Vec<(String, Signal)>,
}

impl Cond {
    fn eval(&self, rig: &Rig) -> u64 {
        let values: Vec<(&str, u64)> = self
            .vars
            .iter()
            .map(|(n, s)| (n.as_str(), rig.value(s)))
            .collect();
        self.expr.eval(&|name: &str| {
            values
                .iter()
                .find(|(n, _)| *n == name)
                .map_or(0, |(_, v)| *v)
        })
    }
}

enum ReadItem {
    Signal(Signal),
    Words {
        text: String,
        memory: Memory,
        from: usize,
        to: usize,
    },
}

/// Expected rows: per recorded column, the value or nothing to check.
pub(crate) struct Expected {
    pub(crate) what: String,
    pub(crate) rows: Vec<Vec<Option<u64>>>,
    pub(crate) context: usize,
}

enum Step {
    Set(Vec<(String, u64)>),
    /// State targets and their values, written together.
    Poke(Vec<(StateTarget, u64)>),
    Ticks(u64),
    Until {
        cond: Cond,
        max: u64,
    },
    Expect(Vec<(Signal, u64)>),
    Read(Vec<ReadItem>),
    Load {
        memory: Memory,
        load: memfile::Load,
    },
    Store {
        memory: Memory,
        file: PathBuf,
    },
    Record {
        signals: Vec<Signal>,
        when: Option<Cond>,
    },
    Compare(Expected),
    Snapshot(String),
    Restore(String),
    Reset,
    /// Bytes into a terminal's receive queue.
    Type(Terminal, Vec<u8>),
    /// Run until the terminal shows `text`, looking every
    /// [`TEXT_CHUNK`] ticks.
    UntilText {
        terminal: Terminal,
        text: String,
        max: u64,
    },
    ExpectText(Terminal, String),
}

/// Ticks between two looks at a terminal's text in `until_text`.
const TEXT_CHUNK: u64 = 1024;

fn number(v: &Value) -> Result<u64, String> {
    match v {
        Value::Number(n) => n.as_u64().ok_or_else(|| format!("{n} is not a value")),
        Value::String(s) => parse_int_text(s).ok_or_else(|| format!("\"{s}\" is not a value")),
        Value::Bool(b) => Ok(u64::from(*b)),
        other => Err(format!("{other} is not a value")),
    }
}

fn hex(value: u64, width: u8) -> String {
    if width <= 4 {
        value.to_string()
    } else {
        format!(
            "0x{value:0digits$X}",
            digits = usize::from(width).div_ceil(4)
        )
    }
}

struct Reader<'a> {
    state: &'a mut RunState,
    /// Every signal the script reads, to watch before running.
    watched: Vec<Signal>,
    /// The columns of the recording in force while reading the steps.
    recording: Vec<Signal>,
}

impl Reader<'_> {
    fn signal(&mut self, name: &str) -> Result<Signal, String> {
        let path = self
            .state
            .aliases
            .get(name)
            .cloned()
            .unwrap_or_else(|| name.to_string());
        let mut signal = self.state.rig.resolve(&path)?;
        signal.text = name.to_string();
        self.watched.push(signal.clone());
        Ok(signal)
    }

    fn cond(&mut self, text: &str) -> Result<Cond, String> {
        let expr = Expr::parse(text).map_err(|e| format!("\"{text}\": {e}"))?;
        let mut vars = Vec::new();
        for name in expr.names() {
            if !vars.iter().any(|(n, _)| n == name) {
                vars.push((name.to_string(), self.signal(name)?));
            }
        }
        Ok(Cond {
            text: text.to_string(),
            expr,
            vars,
        })
    }

    fn step(&mut self, step: &Value) -> Result<Step, String> {
        let Value::Object(step) = step else {
            return Err("a step is an object, e.g. {\"ticks\": 10}".into());
        };
        let mut map = step.clone();
        let take = |map: &mut Map<String, Value>, key: &str| map.shift_remove(key);
        let done = |map: &Map<String, Value>| match map.keys().next() {
            None => Ok(()),
            Some(k) => Err(format!("unknown field \"{k}\"")),
        };
        let strings = |v: &Value, what: &str| -> Result<Vec<String>, String> {
            match v {
                Value::String(s) => Ok(vec![s.clone()]),
                Value::Array(items) => items
                    .iter()
                    .map(|v| {
                        v.as_str()
                            .map(str::to_string)
                            .ok_or_else(|| format!("\"{what}\" takes signal names (strings)"))
                    })
                    .collect(),
                _ => Err(format!("\"{what}\" takes an array of signal names")),
            }
        };

        if let Some(v) = take(&mut map, "set") {
            done(&map)?;
            let Value::Object(pairs) = v else {
                return Err("\"set\" takes {input: value, ...}".into());
            };
            let pairs = pairs
                .iter()
                .map(|(k, v)| {
                    let value = number(v).map_err(|e| format!("\"{k}\": {e}"))?;
                    // Checked now, so that a bad `set` costs no simulation.
                    self.state.rig.check_input(k, value)?;
                    Ok((k.clone(), value))
                })
                .collect::<Result<_, String>>()?;
            Ok(Step::Set(pairs))
        } else if let Some(v) = take(&mut map, "poke") {
            done(&map)?;
            let Value::Object(pairs) = v else {
                return Err(
                    "\"poke\" takes {state: value, ..., memory: [[address, value], ...]}".into(),
                );
            };
            let mut list = Vec::new();
            for (name, v) in &pairs {
                let path = self
                    .state
                    .aliases
                    .get(name)
                    .cloned()
                    .unwrap_or_else(|| name.clone());
                if let Value::Array(words) = v {
                    let memory = self.state.rig.memory(&path)?;
                    for (i, pair) in words.iter().enumerate() {
                        let at = |e: String| format!("\"{name}\"[{i}]: {e}");
                        let (Some(addr), Some(value), 2) = (
                            pair.get(0),
                            pair.get(1),
                            pair.as_array().map_or(0, Vec::len),
                        ) else {
                            return Err(at("a word is [address, value]".into()));
                        };
                        let addr = number(addr).map_err(at)? as usize;
                        let mut target = self.state.rig.word_target(&memory, addr).map_err(at)?;
                        target.text = format!("{name}@0x{addr:X}");
                        let value = number(value).map_err(at)?;
                        target.fits(value)?;
                        list.push((target, value));
                    }
                } else {
                    let mut target = self.state.rig.target(&path)?;
                    target.text = name.clone();
                    let value = number(v).map_err(|e| format!("\"{name}\": {e}"))?;
                    target.fits(value)?;
                    list.push((target, value));
                }
            }
            Ok(Step::Poke(list))
        } else if let Some(v) = take(&mut map, "ticks") {
            done(&map)?;
            Ok(Step::Ticks(number(&v)?))
        } else if let Some(v) = take(&mut map, "until") {
            let max = match take(&mut map, "max_ticks") {
                Some(v) => number(&v)?,
                None => return Err("\"until\" needs \"max_ticks\"".into()),
            };
            done(&map)?;
            let Value::String(text) = v else {
                return Err("\"until\" takes an expression (a string)".into());
            };
            Ok(Step::Until {
                cond: self.cond(&text)?,
                max,
            })
        } else if let Some(v) = take(&mut map, "expect") {
            done(&map)?;
            let Value::Object(pairs) = v else {
                return Err("\"expect\" takes {signal: value, ...}".into());
            };
            let mut list = Vec::new();
            for (k, v) in &pairs {
                let signal = self.signal(k)?;
                list.push((signal, number(v)?));
            }
            Ok(Step::Expect(list))
        } else if let Some(v) = take(&mut map, "read") {
            done(&map)?;
            let mut items = Vec::new();
            for text in strings(&v, "read")? {
                items.push(self.read_item(&text)?);
            }
            Ok(Step::Read(items))
        } else if let Some(v) = take(&mut map, "load") {
            done(&map)?;
            let Value::Object(mut spec) = v else {
                return Err("\"load\" takes {\"part\": memory, \"file\": path, ...}".into());
            };
            let Some(Value::String(part)) = spec.shift_remove("part") else {
                return Err("\"load\" needs \"part\" (a memory)".into());
            };
            let memory = self.state.rig.memory(&part)?;
            let load = memfile::read(&Value::Object(spec), memory.width)?;
            // Checked now, so that a load that does not fit costs no
            // simulation.
            memfile::end(memory.addr_bits, &load)?;
            Ok(Step::Load { memory, load })
        } else if let Some(v) = take(&mut map, "store") {
            done(&map)?;
            let (Some(Value::String(part)), Some(Value::String(file))) =
                (v.get("part"), v.get("file"))
            else {
                return Err("\"store\" takes {\"part\": memory, \"file\": path}".into());
            };
            Ok(Step::Store {
                memory: self.state.rig.memory(part)?,
                file: PathBuf::from(file),
            })
        } else if let Some(v) = take(&mut map, "record") {
            let when = match take(&mut map, "when") {
                None => None,
                Some(Value::String(text)) => Some(self.cond(&text)?),
                Some(_) => return Err("\"when\" takes an expression (a string)".into()),
            };
            done(&map)?;
            let mut signals = Vec::new();
            for name in strings(&v, "record")? {
                signals.push(self.signal(&name)?);
            }
            self.recording = signals.clone();
            Ok(Step::Record { signals, when })
        } else if let Some(v) = take(&mut map, "compare") {
            done(&map)?;
            if self.recording.is_empty() {
                return Err("\"compare\" checks recorded rows; put a \"record\" step first".into());
            }
            Ok(Step::Compare(expected(&v, &self.recording)?))
        } else if let Some(v) = take(&mut map, "snapshot") {
            done(&map)?;
            match v {
                Value::String(name) => Ok(Step::Snapshot(name)),
                _ => Err("\"snapshot\" takes a name".into()),
            }
        } else if let Some(v) = take(&mut map, "restore") {
            done(&map)?;
            match v {
                Value::String(name) => Ok(Step::Restore(name)),
                _ => Err("\"restore\" takes a name".into()),
            }
        } else if take(&mut map, "reset").is_some() {
            done(&map)?;
            Ok(Step::Reset)
        } else if let Some(v) = take(&mut map, "type") {
            let terminal = self.terminal(&mut map)?;
            done(&map)?;
            let Value::String(text) = v else {
                return Err("\"type\" takes the text to type (a string; \\r is Enter)".into());
            };
            Ok(Step::Type(terminal, text.into_bytes()))
        } else if let Some(v) = take(&mut map, "until_text") {
            let terminal = self.terminal(&mut map)?;
            let max = match take(&mut map, "max_ticks") {
                Some(v) => number(&v)?,
                None => return Err("\"until_text\" needs \"max_ticks\"".into()),
            };
            done(&map)?;
            let Value::String(text) = v else {
                return Err("\"until_text\" takes the text to wait for (a string)".into());
            };
            Ok(Step::UntilText {
                terminal,
                text,
                max,
            })
        } else if let Some(v) = take(&mut map, "expect_text") {
            let terminal = self.terminal(&mut map)?;
            done(&map)?;
            let Value::String(text) = v else {
                return Err("\"expect_text\" takes the text the terminal shows (a string)".into());
            };
            Ok(Step::ExpectText(terminal, text))
        } else {
            Err(
                "unknown step (steps: set, poke, ticks, until, expect, read, load, store, \
                 record, compare, snapshot, restore, reset, type, until_text, expect_text)"
                    .into(),
            )
        }
    }

    /// The step's `"terminal"`, or the only terminal of the circuit.
    fn terminal(&mut self, map: &mut Map<String, Value>) -> Result<Terminal, String> {
        match map.shift_remove("terminal") {
            Some(Value::String(name)) => {
                let path = self.state.aliases.get(&name).cloned().unwrap_or(name);
                self.state.rig.terminal(Some(&path))
            }
            Some(_) => Err("\"terminal\" takes a part name".into()),
            None => self.state.rig.terminal(None),
        }
    }

    fn read_item(&mut self, text: &str) -> Result<ReadItem, String> {
        if let Some((part, range)) = text.split_once('@')
            && let Some((a, b)) = range.split_once("..")
        {
            let memory = self.state.rig.memory(part.trim())?;
            let (Some(from), Some(to)) = (parse_int_text(a.trim()), parse_int_text(b.trim()))
            else {
                return Err(format!("\"{text}\": the range is not two addresses"));
            };
            let (from, to) = (from as usize, to as usize);
            if from >= to || to > 1usize << memory.addr_bits {
                return Err(format!(
                    "\"{text}\": the range must be inside the memory's {} words",
                    1usize << memory.addr_bits
                ));
            }
            if to - from > MAX_READ_WORDS {
                return Err(format!(
                    "\"{text}\": {} words; a read returns at most {MAX_READ_WORDS} (use \
                     \"store\" for more)",
                    to - from
                ));
            }
            return Ok(ReadItem::Words {
                text: text.to_string(),
                memory,
                from,
                to,
            });
        }
        self.signal(text).map(ReadItem::Signal)
    }
}

/// Read the rows a `compare` step expects, as values per recorded column
/// (only the columns' `text` is used). The native suite runner reads
/// CPU logs with it too.
pub(crate) fn expected(spec: &Value, columns: &[Signal]) -> Result<Expected, String> {
    let Value::Object(spec) = spec else {
        return Err("\"compare\" takes {\"file\": path} or {\"rows\": [[...]]}".into());
    };
    let mut map = spec.clone();
    let context = match map.shift_remove("context") {
        Some(v) => match number(&v)? {
            n if n <= MAX_CONTEXT => n as usize,
            n => {
                return Err(format!(
                    "\"context\" is at most {MAX_CONTEXT} rows before the difference, not {n}"
                ));
            }
        },
        None => 5,
    };
    let radix16 = match map.shift_remove("radix") {
        None => false,
        Some(v) => match number(&v)? {
            16 => true,
            10 => false,
            _ => return Err("\"radix\" is 10 or 16".into()),
        },
    };
    let skip_lines = match map.shift_remove("skip_lines") {
        Some(v) => number(&v)? as usize,
        None => 0,
    };
    // A recorded signal by name: exactly, or, for the names of CPU logs
    // (`A:`, `SP:`), whatever the case where that says one signal. Names
    // are case-sensitive, so `A` and `a` may both be recorded.
    let column = |name: &str| {
        columns.iter().position(|c| c.text == name).or_else(|| {
            let mut alike = columns
                .iter()
                .enumerate()
                .filter(|(_, c)| c.text.eq_ignore_ascii_case(name));
            let first = alike.next()?;
            alike.next().is_none().then_some(first.0)
        })
    };
    // Which recorded column each position of a row holds.
    let positions: Option<Vec<Option<usize>>> = match map.shift_remove("columns") {
        None => None,
        Some(Value::Array(names)) => Some(
            names
                .iter()
                .map(|n| match n {
                    Value::Null => Ok(None),
                    Value::String(s) => column(s)
                        .map(Some)
                        .ok_or_else(|| format!("\"columns\": \"{s}\" is not a recorded signal")),
                    _ => Err("\"columns\" holds signal names, or null to skip one".to_string()),
                })
                .collect::<Result<_, _>>()?,
        ),
        Some(_) => return Err("\"columns\" must be an array".into()),
    };
    let file = map.shift_remove("file");
    let rows = map.shift_remove("rows");
    if let Some(k) = map.keys().next() {
        return Err(format!(
            "unknown field \"{k}\" (a compare has file or rows, columns, radix, skip_lines, \
             context)"
        ));
    }
    let value = |token: &str| -> Option<u64> {
        let t = token.trim_start_matches('$');
        if radix16 {
            let t = t.trim_start_matches("0x").trim_start_matches("0X");
            u64::from_str_radix(t, 16).ok()
        } else {
            parse_int_text(t)
        }
    };
    let blank = || vec![None; columns.len()];
    match (file, rows) {
        (Some(Value::String(path)), None) => {
            let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
            let mut positions = positions;
            let mut out = Vec::new();
            for (n, line) in text.lines().enumerate().skip(skip_lines) {
                let line = line.split('#').next().unwrap_or_default();
                let tokens: Vec<&str> = line
                    .split(|c: char| c.is_whitespace() || c == ',')
                    .filter(|t| !t.is_empty())
                    .collect();
                if tokens.is_empty() {
                    continue;
                }
                // A first line of signal names says what the columns are.
                // A recorded signal's name is a name even where it reads
                // as a value (`A` in hex).
                if positions.is_none()
                    && out.is_empty()
                    && tokens
                        .iter()
                        .all(|t| !t.contains(':') && (value(t).is_none() || column(t).is_some()))
                {
                    let named: Vec<Option<usize>> = tokens.iter().map(|t| column(t)).collect();
                    if named.iter().all(Option::is_none) {
                        return Err(format!(
                            "{path}: line {}: none of these names is a recorded signal",
                            n + 1
                        ));
                    }
                    positions = Some(named);
                    continue;
                }
                let mut row = blank();
                let mut seen = false;
                let mut position = 0;
                // The column a `NAME:` without a value named: its value is
                // the next token (`PPU:  0`, `A: 1F`).
                let mut named: Option<usize> = None;
                for token in &tokens {
                    // `A:1F` names its column.
                    if let Some((name, v)) = token.split_once(':')
                        && let Some(c) = column(name)
                    {
                        named = None;
                        if v.is_empty() {
                            named = Some(c);
                        } else {
                            row[c] = Some(value(v).ok_or_else(|| {
                                format!("{path}: line {}: \"{token}\" is not a value", n + 1)
                            })?);
                            seen = true;
                        }
                        continue;
                    }
                    if let Some(c) = named.take() {
                        row[c] = Some(value(token).ok_or_else(|| {
                            format!("{path}: line {}: \"{token}\" is not a value", n + 1)
                        })?);
                        seen = true;
                        continue;
                    }
                    let target = match &positions {
                        Some(p) => p.get(position).copied().flatten(),
                        None => (position < columns.len()).then_some(position),
                    };
                    position += 1;
                    if let Some(c) = target {
                        row[c] = Some(value(token).ok_or_else(|| {
                            format!("{path}: line {}: \"{token}\" is not a value", n + 1)
                        })?);
                        seen = true;
                    }
                }
                if seen {
                    out.push(row);
                }
            }
            if out.is_empty() {
                return Err(format!("{path}: no rows to compare with"));
            }
            Ok(Expected {
                what: path,
                rows: out,
                context,
            })
        }
        (None, Some(Value::Array(items))) => {
            let positions = positions.unwrap_or_else(|| (0..columns.len()).map(Some).collect());
            let mut out = Vec::new();
            for (i, item) in items.iter().enumerate() {
                let Value::Array(values) = item else {
                    return Err(format!("rows[{i}] must be an array of values"));
                };
                let mut row = blank();
                for (v, c) in values.iter().zip(&positions) {
                    if let (Some(c), false) = (c, v.is_null()) {
                        row[*c] = Some(number(v).map_err(|e| format!("rows[{i}]: {e}"))?);
                    }
                }
                out.push(row);
            }
            if out.is_empty() {
                return Err("\"rows\" is empty: there is nothing to compare with".into());
            }
            // Wildcards (null, or a row shorter than the columns) skip a
            // cell; a comparison of nothing but wildcards checks nothing
            // and would always match, as a file of no values is refused.
            if out.iter().flatten().all(Option::is_none) {
                return Err("\"rows\" gives no values: there is nothing to compare with".into());
            }
            Ok(Expected {
                what: "rows".into(),
                rows: out,
                context,
            })
        }
        _ => Err("\"compare\" takes {\"file\": path} or {\"rows\": [[...]]}".into()),
    }
}

/// Where recorded rows go besides the excerpt: a CSV or VCD file.
enum Trace {
    Csv(std::io::BufWriter<std::fs::File>),
    Vcd {
        out: std::io::BufWriter<std::fs::File>,
        last: Vec<Option<u64>>,
        declared: bool,
        /// The simulation's tick at the last row, and its time in the
        /// trace. A VCD's times never go back, and a `reset` or `restore`
        /// takes the tick back: the trace then goes on one time unit
        /// later. Without one, the time is the tick.
        at: Option<(u64, u64)>,
        /// The last time written (`#t`). [`Trace::finish`] writes the
        /// time of the last row when it is later, so a viewer shows the
        /// recording to its end and not to its last change.
        stamped: Option<u64>,
    },
}

const ONE_VCD_RECORD: &str =
    "a VCD trace holds one set of signals; use one \"record\" step, or a .csv trace";

fn is_vcd(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()) == Some("vcd")
}

fn vcd_id(i: usize) -> String {
    // Printable ASCII from '!' on, as VCD identifiers are.
    let mut i = i;
    let mut id = String::new();
    loop {
        id.push((b'!' + (i % 94) as u8) as char);
        i /= 94;
        if i == 0 {
            return id;
        }
    }
}

/// The names a VCD trace declares its signals by: each one's text with
/// anything but letters, digits and `_` made `_`, and a `_<column>` added
/// where that leaves two the same (`foo.y` and `foo_y`), so a waveform
/// viewer can tell them apart by name.
fn vcd_names<'a>(texts: impl Iterator<Item = &'a str>) -> Vec<String> {
    let plain: Vec<String> = texts
        .map(|t| {
            t.chars()
                .map(|ch| {
                    if ch.is_ascii_alphanumeric() || ch == '_' {
                        ch
                    } else {
                        '_'
                    }
                })
                .collect()
        })
        .collect();
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for n in &plain {
        *seen.entry(n.as_str()).or_default() += 1;
    }
    let mut taken: std::collections::HashSet<String> = plain
        .iter()
        .filter(|n| seen[n.as_str()] == 1)
        .cloned()
        .collect();
    let mut names = Vec::with_capacity(plain.len());
    for (i, n) in plain.iter().enumerate() {
        if seen[n.as_str()] == 1 {
            names.push(n.clone());
            continue;
        }
        let mut name = format!("{n}_{i}");
        while taken.contains(&name) {
            name.push('_');
        }
        taken.insert(name.clone());
        names.push(name);
    }
    names
}

impl Trace {
    fn open(path: &Path) -> Result<Trace, String> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let out = std::io::BufWriter::new(file);
        Ok(if is_vcd(path) {
            Trace::Vcd {
                out,
                last: Vec::new(),
                declared: false,
                at: None,
                stamped: None,
            }
        } else {
            Trace::Csv(out)
        })
    }

    fn columns(&mut self, columns: &[Signal]) -> Result<(), String> {
        let io = |e: std::io::Error| format!("trace: {e}");
        match self {
            Trace::Csv(out) => {
                let names: Vec<&str> = columns.iter().map(|c| c.text.as_str()).collect();
                writeln!(out, "tick,{}", names.join(",")).map_err(io)
            }
            Trace::Vcd {
                out,
                last,
                declared,
                ..
            } => {
                if *declared {
                    return Err(ONE_VCD_RECORD.into());
                }
                *declared = true;
                *last = vec![None; columns.len()];
                writeln!(out, "$timescale 1 ns $end\n$scope module gatequest $end").map_err(io)?;
                let names = vcd_names(columns.iter().map(|c| c.text.as_str()));
                for (i, (c, name)) in columns.iter().zip(names).enumerate() {
                    writeln!(out, "$var wire {} {} {name} $end", c.width, vcd_id(i)).map_err(io)?;
                }
                writeln!(out, "$upscope $end\n$enddefinitions $end").map_err(io)
            }
        }
    }

    fn row(&mut self, tick: u64, columns: &[Signal], row: &[u64]) -> Result<(), String> {
        let io = |e: std::io::Error| format!("trace: {e}");
        match self {
            Trace::Csv(out) => {
                write!(out, "{tick}").map_err(io)?;
                for (v, c) in row.iter().zip(columns) {
                    write!(out, ",{}", hex(*v, c.width)).map_err(io)?;
                }
                writeln!(out).map_err(io)
            }
            Trace::Vcd {
                out,
                last,
                at,
                stamped,
                ..
            } => {
                let time = match *at {
                    None => tick,
                    Some((before, time)) if tick > before => time + (tick - before),
                    Some((_, time)) => time + 1,
                };
                *at = Some((tick, time));
                for (i, (v, c)) in row.iter().zip(columns).enumerate() {
                    if last[i] == Some(*v) {
                        continue;
                    }
                    last[i] = Some(*v);
                    if *stamped != Some(time) {
                        writeln!(out, "#{time}").map_err(io)?;
                        *stamped = Some(time);
                    }
                    if c.width == 1 {
                        writeln!(out, "{v}{}", vcd_id(i)).map_err(io)?;
                    } else {
                        writeln!(out, "b{v:b} {}", vcd_id(i)).map_err(io)?;
                    }
                }
                Ok(())
            }
        }
    }

    fn finish(&mut self) -> Result<(), String> {
        let io = |e: std::io::Error| format!("trace: {e}");
        match self {
            Trace::Csv(out) => out.flush().map_err(io),
            Trace::Vcd {
                out, at, stamped, ..
            } => {
                if let Some((_, time)) = *at
                    && *stamped != Some(time)
                {
                    writeln!(out, "#{time}").map_err(io)?;
                    *stamped = Some(time);
                }
                out.flush().map_err(io)
            }
        }
    }
}

/// The recording in force while the steps run.
#[derive(Default)]
struct Recording {
    signals: Vec<Signal>,
    when: Option<Cond>,
    /// Rows of this recording, and of every recording of the call.
    rows: u64,
    total: u64,
    first: Vec<(u64, Vec<u64>)>,
    recent: VecDeque<(u64, Vec<u64>)>,
    expected: Option<Expected>,
    /// The next expected row.
    at: usize,
    compared: Vec<String>,
    /// See [`Outcome::unfinished`].
    unfinished: Vec<String>,
}

impl Recording {
    /// End a comparison that has expected rows left, saying so (`ended`:
    /// why). Its rows are those of the recording it was given for, so it
    /// does not go on into another.
    fn stop_comparing(&mut self, text: &mut String, ended: &str) {
        let Some(expected) = self.expected.take() else {
            return;
        };
        let line = format!(
            "compared {} of {} rows of {}: all match so far ({ended})",
            self.at,
            expected.rows.len(),
            expected.what
        );
        let _ = writeln!(text, "{line}");
        self.unfinished.push(line);
    }

    /// Say what was compared and recorded, then forget the rows: the next
    /// `record` step starts a recording of its own, with its own columns.
    /// `ended` says why a comparison stopped short, if it may have.
    fn report(&mut self, text: &mut String, ended: Option<&str>) {
        for line in self.compared.drain(..) {
            let _ = writeln!(text, "{line}");
        }
        if let Some(ended) = ended {
            self.stop_comparing(text, ended);
        }
        if self.rows > 0 {
            let _ = writeln!(text, "recorded {} rows:", self.rows);
            for (t, r) in &self.first {
                let _ = writeln!(text, "  {}", row_text(&self.signals, *t, r));
            }
            let shown = self.first.len() as u64;
            let tail: Vec<_> = self
                .recent
                .iter()
                .filter(|(t, _)| self.first.last().is_none_or(|(ft, _)| t > ft))
                .collect();
            let tail = &tail[tail.len().saturating_sub(EXCERPT)..];
            if self.rows > shown + tail.len() as u64 {
                let _ = writeln!(text, "  ...");
            }
            for (t, r) in tail {
                let _ = writeln!(text, "  {}", row_text(&self.signals, *t, r));
            }
        }
        self.rows = 0;
        self.first.clear();
        self.recent.clear();
        self.expected = None;
    }
}

fn row_text(signals: &[Signal], tick: u64, row: &[u64]) -> String {
    let cells: Vec<String> = signals
        .iter()
        .zip(row)
        .map(|(s, v)| format!("{}={}", s.text, hex(*v, s.width)))
        .collect();
    format!("tick {tick}: {}", cells.join(" "))
}

struct Runner<'a> {
    state: &'a mut RunState,
    out: String,
    recording: Recording,
    trace: Option<Trace>,
    /// Ticks this call may still run.
    budget: u64,
    ran: u64,
}

impl Runner<'_> {
    /// Record the row of the tick just run; `Err` is a failed compare.
    fn record(&mut self) -> Result<Result<(), String>, String> {
        let rec = &mut self.recording;
        if rec.signals.is_empty() {
            return Ok(Ok(()));
        }
        let rig = &self.state.rig;
        if rec.when.as_ref().is_some_and(|w| w.eval(rig) == 0) {
            return Ok(Ok(()));
        }
        let tick = rig.tick_count();
        let row: Vec<u64> = rec.signals.iter().map(|s| rig.value(s)).collect();
        rec.rows += 1;
        rec.total += 1;
        if rec.total > MAX_ROWS {
            return Err(format!(
                "more than {MAX_ROWS} rows recorded; narrow the recording with \"when\""
            ));
        }
        if let Some(trace) = &mut self.trace {
            trace.row(tick, &rec.signals, &row)?;
        }
        if rec.first.len() < EXCERPT {
            rec.first.push((tick, row.clone()));
        }
        let keep = EXCERPT.max(rec.expected.as_ref().map_or(0, |e| e.context + 1));
        // `keep` shrinks when a comparison ends: drop down to it, or the
        // buffer would never be at the limit again and keep every row.
        while rec.recent.len() >= keep {
            rec.recent.pop_front();
        }
        rec.recent.push_back((tick, row.clone()));

        let Some(expected) = &rec.expected else {
            return Ok(Ok(()));
        };
        let want = &expected.rows[rec.at];
        let wrong: Vec<usize> = (0..row.len())
            .filter(|&c| want[c].is_some_and(|w| w != row[c]))
            .collect();
        if !wrong.is_empty() {
            let mut text = format!(
                "first difference at row {} of {} (tick {tick}):\n",
                rec.at + 1,
                expected.what
            );
            for &c in &wrong {
                let s = &rec.signals[c];
                let _ = writeln!(
                    text,
                    "  {}: expected {}, got {}",
                    s.text,
                    hex(want[c].unwrap_or(0), s.width),
                    hex(row[c], s.width)
                );
            }
            let _ = writeln!(text, "rows before it (and the differing one):");
            let from = rec.recent.len().saturating_sub(expected.context + 1);
            for (t, r) in rec.recent.iter().skip(from) {
                let _ = writeln!(text, "  {}", row_text(&rec.signals, *t, r));
            }
            return Ok(Err(text));
        }
        rec.at += 1;
        if rec.at == expected.rows.len() {
            rec.compared.push(format!(
                "compared {} rows with {}: all match",
                expected.rows.len(),
                expected.what
            ));
            rec.expected = None;
        }
        Ok(Ok(()))
    }

    /// Run up to `ticks` ticks, stopping when `until` holds. `Ok(Err)`
    /// is a failure of the experiment, `Err` a broken script or limit.
    fn advance(
        &mut self,
        ticks: u64,
        until: Option<&Cond>,
    ) -> Result<Result<bool, String>, String> {
        if until.is_some_and(|c| c.eval(&self.state.rig) != 0) {
            return Ok(Ok(true));
        }
        let over = |left: u64| {
            format!(
                "the call would pass its limit of ticks ({left} left); raise \"max_ticks\" of \
                 the script (at most {MAX_TICKS})"
            )
        };
        // An `until` may stop early, so only the ticks it runs count: it
        // starts even when its own maximum is more than what is left.
        if until.is_none() && ticks > self.budget {
            return Err(over(self.budget));
        }
        if until.is_none() && self.recording.signals.is_empty() {
            self.budget -= ticks;
            self.state.rig.run(ticks);
            self.ran += ticks;
            return Ok(Ok(false));
        }
        for _ in 0..ticks {
            if self.budget == 0 {
                return Err(over(0));
            }
            self.budget -= 1;
            self.state.rig.tick();
            self.ran += 1;
            if let Err(failure) = self.record()? {
                return Ok(Err(failure));
            }
            if until.is_some_and(|c| c.eval(&self.state.rig) != 0) {
                return Ok(Ok(true));
            }
        }
        Ok(Ok(false))
    }

    /// Run one step; `Ok(Err)` ends the run as failed.
    fn step(&mut self, step: Step) -> Result<Result<(), String>, String> {
        match step {
            Step::Set(pairs) => {
                for (name, value) in pairs {
                    self.state.rig.set(&name, value)?;
                }
            }
            Step::Poke(list) => {
                let pokes: Vec<(&StateTarget, u64)> = list.iter().map(|(t, v)| (t, *v)).collect();
                self.state.rig.poke(&pokes)?;
                let _ = writeln!(
                    self.out,
                    "poked {} value(s) at tick {}",
                    pokes.len(),
                    self.state.rig.tick_count()
                );
            }
            Step::Ticks(n) => {
                if let Err(f) = self.advance(n, None)? {
                    return Ok(Err(f));
                }
            }
            Step::Until { cond, max } => match self.advance(max, Some(&cond))? {
                Err(f) => return Ok(Err(f)),
                Ok(true) => {
                    let _ = writeln!(
                        self.out,
                        "until {}: reached at tick {}",
                        cond.text,
                        self.state.rig.tick_count()
                    );
                }
                Ok(false) => {
                    let values: Vec<String> = cond
                        .vars
                        .iter()
                        .map(|(n, s)| format!("{n}={}", hex(self.state.rig.value(s), s.width)))
                        .collect();
                    return Ok(Err(format!(
                        "until {}: not reached in {max} ticks (tick {}; {})",
                        cond.text,
                        self.state.rig.tick_count(),
                        values.join(" ")
                    )));
                }
            },
            Step::Expect(list) => {
                let wrong: Vec<String> = list
                    .iter()
                    .filter_map(|(s, want)| {
                        let got = self.state.rig.value(s);
                        (got != *want).then(|| {
                            format!(
                                "{}: expected {}, got {}",
                                s.text,
                                hex(*want, s.width),
                                hex(got, s.width)
                            )
                        })
                    })
                    .collect();
                if !wrong.is_empty() {
                    return Ok(Err(format!(
                        "expect at tick {}: {}",
                        self.state.rig.tick_count(),
                        wrong.join("; ")
                    )));
                }
            }
            Step::Read(items) => {
                let _ = writeln!(self.out, "read at tick {}:", self.state.rig.tick_count());
                for item in items {
                    match item {
                        ReadItem::Signal(s) => {
                            let v = self.state.rig.value(&s);
                            let _ = writeln!(self.out, "  {} = {} ({v})", s.text, hex(v, s.width));
                        }
                        ReadItem::Words {
                            text,
                            memory,
                            from,
                            to,
                        } => {
                            let words = self.state.rig.words(&memory);
                            let digits = usize::from(memory.width).div_ceil(4);
                            for (i, addr) in (from..to).enumerate() {
                                if i % 16 == 0 {
                                    if i > 0 {
                                        self.out.push('\n');
                                    }
                                    let _ = write!(self.out, "  {text} 0x{addr:04X}:");
                                }
                                let w = words.get(addr).copied().unwrap_or(0);
                                let _ = write!(self.out, " {w:0digits$X}");
                            }
                            self.out.push('\n');
                        }
                    }
                }
            }
            Step::Load { memory, load } => {
                self.state.rig.load(&memory, &load)?;
                let _ = writeln!(self.out, "loaded {} words at {}", load.words.len(), load.at);
            }
            Step::Store { memory, file } => {
                let words = self.state.rig.words(&memory);
                let hex_text = matches!(
                    file.extension().and_then(|e| e.to_str()),
                    Some("hex" | "txt")
                );
                let bytes: Vec<u8> = if hex_text {
                    let digits = usize::from(memory.width).div_ceil(4);
                    let mut text = String::new();
                    for (i, w) in words.iter().enumerate() {
                        let _ = write!(text, "{w:0digits$X}");
                        text.push(if i % 16 == 15 { '\n' } else { ' ' });
                    }
                    text.into_bytes()
                } else {
                    let n = usize::from(memory.width).div_ceil(8);
                    words
                        .iter()
                        .flat_map(|w| w.to_le_bytes().into_iter().take(n))
                        .collect()
                };
                if let Some(dir) = file.parent().filter(|d| !d.as_os_str().is_empty()) {
                    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                }
                std::fs::write(&file, bytes).map_err(|e| format!("{}: {e}", file.display()))?;
                let _ = writeln!(
                    self.out,
                    "stored {} words in {}",
                    words.len(),
                    file.display()
                );
            }
            Step::Record { signals, when } => {
                if let (Some(trace), false) = (&mut self.trace, signals.is_empty()) {
                    trace.columns(&signals)?;
                }
                // The rows so far have the columns of the recording before.
                let rec = &mut self.recording;
                rec.report(&mut self.out, Some("another recording began"));
                rec.signals = signals;
                rec.when = when;
            }
            Step::Compare(expected) => {
                self.recording
                    .stop_comparing(&mut self.out, "another comparison began");
                self.recording.expected = Some(expected);
                self.recording.at = 0;
            }
            Step::Snapshot(name) => {
                let snapshot = self.state.rig.snapshot();
                let _ = writeln!(
                    self.out,
                    "snapshot \"{name}\" at tick {}",
                    snapshot.state.tick
                );
                self.state.snapshots.insert(name, snapshot);
            }
            Step::Restore(name) => {
                let Some(snapshot) = self.state.snapshots.get(&name) else {
                    let mut names: Vec<&str> =
                        self.state.snapshots.keys().map(String::as_str).collect();
                    names.sort_unstable();
                    return Err(format!(
                        "no snapshot \"{name}\" (snapshots: {})",
                        if names.is_empty() {
                            "none".into()
                        } else {
                            names.join(", ")
                        }
                    ));
                };
                self.state.rig.restore(snapshot);
                let _ = writeln!(
                    self.out,
                    "restored \"{name}\" (tick {})",
                    snapshot.state.tick
                );
            }
            Step::Reset => self.state.rig.reset(),
            Step::Type(terminal, bytes) => {
                self.state.rig.type_bytes(&terminal, &bytes);
                let _ = writeln!(
                    self.out,
                    "typed {} byte(s) into {} at tick {}",
                    bytes.len(),
                    terminal.text,
                    self.state.rig.tick_count()
                );
            }
            Step::UntilText {
                terminal,
                text,
                max,
            } => {
                let mut ran = 0;
                loop {
                    if self.state.rig.terminal_text(&terminal)?.contains(&text) {
                        let _ = writeln!(
                            self.out,
                            "until_text {text:?}: shown at tick {}",
                            self.state.rig.tick_count()
                        );
                        break;
                    }
                    if ran >= max {
                        return Ok(Err(format!(
                            "until_text {text:?}: not shown in {max} ticks (tick {}); {} shows:\n{}",
                            self.state.rig.tick_count(),
                            terminal.text,
                            self.state.rig.terminal_text(&terminal)?
                        )));
                    }
                    // Looked at every TEXT_CHUNK ticks, and after the last
                    // ticks the script has left (as `until`, only the
                    // ticks run count). With none left, the run says so.
                    let n = TEXT_CHUNK.min(max - ran).min(self.budget.max(1));
                    if let Err(f) = self.advance(n, None)? {
                        return Ok(Err(f));
                    }
                    ran += n;
                }
            }
            Step::ExpectText(terminal, text) => {
                let shown = self.state.rig.terminal_text(&terminal)?;
                if !shown.contains(&text) {
                    return Ok(Err(format!(
                        "expect_text at tick {}: {} does not show {text:?}; it shows:\n{shown}",
                        self.state.rig.tick_count(),
                        terminal.text
                    )));
                }
            }
        }
        Ok(Ok(()))
    }
}

/// Read `script` against `state`, running nothing: its steps, its trace
/// file and its tick budget, with every signal it reads made readable.
/// The script's `signals` are in `state.aliases` afterwards (the steps are
/// read with them); the caller takes them back out if this fails.
fn preflight(
    state: &mut RunState,
    script: &Map<String, Value>,
) -> Result<(Vec<Step>, Option<PathBuf>, u64), String> {
    let mut map = script.clone();
    if let Some(v) = map.shift_remove("signals") {
        let Value::Object(names) = v else {
            return Err("\"signals\" takes {name: signal path, ...}".into());
        };
        for (name, path) in names {
            let Value::String(path) = path else {
                return Err(format!(
                    "\"signals\": \"{name}\" must be a signal path (a string)"
                ));
            };
            if !valid_name(&name) {
                return Err(format!(
                    "\"signals\": \"{name}\" must be a name: letters, digits and '_'"
                ));
            }
            state.aliases.insert(name, path);
        }
    }
    let budget = match map.shift_remove("max_ticks") {
        None => DEFAULT_MAX_TICKS,
        Some(v) => number(&v)?.min(MAX_TICKS),
    };
    let trace_path = match map.shift_remove("trace") {
        None | Some(Value::Null) => None,
        Some(Value::String(path)) => Some(PathBuf::from(path)),
        Some(_) => return Err("\"trace\" takes a file path".into()),
    };
    let Some(Value::Array(steps)) = map.shift_remove("steps") else {
        return Err("a script needs \"steps\" (an array)".into());
    };
    if let Some(k) = map.keys().next() {
        return Err(format!(
            "unknown field \"{k}\" (a script has steps, signals, trace, max_ticks)"
        ));
    }

    // Read every step, then make every signal readable at once.
    let mut reader = Reader {
        state,
        watched: Vec::new(),
        recording: Vec::new(),
    };
    let mut read = Vec::new();
    for (i, step) in steps.iter().enumerate() {
        read.push(reader.step(step).map_err(|e| format!("steps[{i}]: {e}"))?);
    }
    let watched = std::mem::take(&mut reader.watched);
    // A `restore` names a snapshot the session has or an earlier step
    // takes: a misspelt one is refused here, not after the steps before
    // it have run.
    // Likewise a second `record` into a VCD trace, which holds one set
    // of signals.
    let vcd = trace_path.as_deref().is_some_and(is_vcd);
    let mut recorded = false;
    let mut taken: Vec<&str> = state.snapshots.keys().map(String::as_str).collect();
    for (i, step) in read.iter().enumerate() {
        match step {
            Step::Record { .. } if vcd && std::mem::replace(&mut recorded, true) => {
                return Err(format!("steps[{i}]: {ONE_VCD_RECORD}"));
            }
            Step::Snapshot(name) => taken.push(name),
            Step::Restore(name) if !taken.contains(&name.as_str()) => {
                taken.sort_unstable();
                taken.dedup();
                return Err(format!(
                    "steps[{i}]: no snapshot \"{name}\" (snapshots: {})",
                    if taken.is_empty() {
                        "none".into()
                    } else {
                        taken.join(", ")
                    }
                ));
            }
            _ => {}
        }
    }
    state.rig.watch(&watched)?;
    Ok((read, trace_path, budget))
}

/// Run `script` on `state`. `Err` is a script that could not be read or
/// run (nothing was simulated if it could not be read); a failed
/// `expect`, `until` or `compare` is an [`Outcome`] with `failed`.
pub fn run(state: &mut RunState, script: &Map<String, Value>) -> Result<Outcome, String> {
    // The names this script gives are kept for the session's later
    // scripts only if it could be read: a refused script changes nothing.
    let aliases = state.aliases.clone();
    let (steps, trace_path, budget) = match preflight(state, script) {
        Ok(read) => read,
        Err(e) => {
            state.aliases = aliases;
            return Err(e);
        }
    };

    let mut runner = Runner {
        state,
        out: String::new(),
        recording: Recording::default(),
        trace: trace_path.as_deref().map(Trace::open).transpose()?,
        budget,
        ran: 0,
    };
    let mut failure = None;
    for (i, step) in steps.into_iter().enumerate() {
        match runner.step(step).map_err(|e| format!("steps[{i}]: {e}"))? {
            Ok(()) => {}
            Err(f) => {
                failure = Some(format!("steps[{i}]: {f}"));
                break;
            }
        }
    }
    if let Some(trace) = &mut runner.trace {
        trace.finish()?;
    }

    let mut text = std::mem::take(&mut runner.out);
    let ended = failure.is_none().then_some("the run ended first");
    runner.recording.report(&mut text, ended);
    if let Some(path) = &trace_path {
        let _ = writeln!(text, "trace: {}", path.display());
    }
    let _ = writeln!(
        text,
        "ran {} ticks; now at tick {}",
        runner.ran,
        runner.state.rig.tick_count()
    );
    let failed = failure.is_some();
    match failure {
        Some(f) => {
            let _ = writeln!(text, "FAILED {f}");
        }
        None => text.push_str("ok\n"),
    }
    let unfinished = std::mem::take(&mut runner.recording.unfinished);
    Ok(Outcome {
        text,
        failed,
        unfinished,
    })
}

#[cfg(test)]
mod tests {
    use super::vcd_names;

    /// Signals whose names differ only by punctuation, or recorded twice,
    /// are still declared by different names; the rest keep theirs.
    #[test]
    fn a_vcd_trace_declares_each_signal_by_its_own_name() {
        let names = vcd_names(["foo.y", "foo_y", "Go", "x[0]", "x_0_", "x_0__4", "Go"].into_iter());
        assert_eq!(
            names,
            [
                "foo_y_0", "foo_y_1", "Go_2", "x_0__3", "x_0__4_", "x_0__4", "Go_6"
            ]
        );
        let unique: std::collections::HashSet<_> = names.iter().collect();
        assert_eq!(unique.len(), names.len(), "{names:?}");
        assert_eq!(vcd_names(["a.b", "c"].into_iter()), ["a_b", "c"]);
    }
}
