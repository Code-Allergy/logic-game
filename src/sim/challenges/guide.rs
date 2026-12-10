//! The steps of a guided challenge: the first lesson walks a new player
//! through placing parts, wiring them and trying the circuit, one
//! sentence at a time.
//!
//! In the manifest a challenge's `guide` is a list of steps, each a
//! sentence (`say`) and the condition (`when`) that meets it:
//!
//! - `{"count": {"Input": 2}}`: the circuit has at least that many parts
//!   of each primitive `type`;
//! - `{"wired": {"from": "Input", "to": "And", "inputs": 2}}`: some part
//!   of type `to` has `inputs` (default 1) of its input pins wired from
//!   as many different parts of type `from`;
//! - `{"seen": [1, 0]}`: the circuit's Output has shown these values in
//!   this order while the player tried it (the editor keeps that log,
//!   [`watching`] says when).
//!
//! The steps are met in any order (a player who wires before placing the
//! Output sees both ticked); the card shows the first one not met. The
//! conditions read only the root circuit and the log, so a whole lesson
//! runs in tests on documents built step by step.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::{PRIMITIVE_TYPES, type_name};
use crate::sim::CircuitDocument;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StepSpec {
    say: String,
    when: ConditionSpec,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
enum ConditionSpec {
    Count(BTreeMap<String, usize>),
    Wired {
        from: String,
        to: String,
        #[serde(default = "one")]
        inputs: usize,
    },
    Seen(Vec<u64>),
}

fn one() -> usize {
    1
}

/// One step of a guide.
#[derive(Debug, Clone, PartialEq)]
pub struct GuideStep {
    /// What the card says.
    pub say: String,
    pub when: Condition,
}

/// What meets a step.
#[derive(Debug, Clone, PartialEq)]
pub enum Condition {
    /// At least this many parts of each primitive type.
    Count(Vec<(String, usize)>),
    /// A part of type `to` with `inputs` input pins wired from parts of
    /// type `from`.
    Wired {
        from: String,
        to: String,
        inputs: usize,
    },
    /// The Output has shown these values, in this order.
    Seen(Vec<u64>),
}

impl Condition {
    /// Whether `root`, with the Output values seen so far, meets it.
    pub fn met(&self, root: &CircuitDocument, seen: &[u64]) -> bool {
        match self {
            Condition::Count(counts) => counts.iter().all(|(t, n)| count_of(root, t) >= *n),
            Condition::Wired { from, to, inputs } => root
                .nodes
                .iter()
                .filter(|n| is_type(&n.kind, to))
                .any(|sink| {
                    let wires: Vec<_> = root
                        .wires
                        .iter()
                        .filter(|w| w.to.node == sink.id)
                        .filter(|w| {
                            root.nodes
                                .iter()
                                .any(|n| n.id == w.from.node && is_type(&n.kind, from))
                        })
                        .collect();
                    // As many pins, from as many parts: one Input on both
                    // pins of the AND is not two Inputs wired.
                    let distinct = |mut v: Vec<String>| {
                        v.sort_unstable();
                        v.dedup();
                        v.len()
                    };
                    let pins = distinct(wires.iter().map(|w| w.to.pin.to_string()).collect());
                    let sources = distinct(wires.iter().map(|w| w.from.node.to_string()).collect());
                    pins.min(sources) >= *inputs
                }),
            Condition::Seen(want) => in_order(want, seen),
        }
    }

    /// The primitive type the step asks the player to place, if any: the
    /// first of a `count` the circuit is still short of (the parts bar
    /// points at it).
    pub fn part_to_place(&self, root: &CircuitDocument) -> Option<&str> {
        match self {
            Condition::Count(counts) => counts
                .iter()
                .find(|(t, n)| count_of(root, t) < *n)
                .map(|(t, _)| t.as_str()),
            _ => None,
        }
    }
}

fn is_type(kind: &crate::sim::GateKind, t: &str) -> bool {
    type_name(kind).as_deref() == Some(t)
}

fn count_of(root: &CircuitDocument, t: &str) -> usize {
    root.nodes.iter().filter(|n| is_type(&n.kind, t)).count()
}

/// Whether `want` appears in `log` in order (not necessarily next to
/// each other).
pub fn in_order(want: &[u64], log: &[u64]) -> bool {
    let mut log = log.iter();
    want.iter().all(|w| log.any(|v| v == w))
}

/// Which steps `root` and the log `seen` meet.
pub fn met(steps: &[GuideStep], root: &CircuitDocument, seen: &[u64]) -> Vec<bool> {
    steps.iter().map(|s| s.when.met(root, seen)).collect()
}

/// The first step not met: the one the card shows. `None` once all are.
pub fn current(steps: &[GuideStep], root: &CircuitDocument, seen: &[u64]) -> Option<usize> {
    steps.iter().position(|s| !s.when.met(root, seen))
}

/// Whether the editor should log the Output's values: every step that is
/// not a `seen` is met, so the circuit is built and the player is trying
/// it. Until then the log is kept empty, so values shown while building
/// do not count.
pub fn watching(steps: &[GuideStep], root: &CircuitDocument) -> bool {
    steps
        .iter()
        .filter(|s| !matches!(s.when, Condition::Seen(_)))
        .all(|s| s.when.met(root, &[]))
}

/// Add `value` to the log when it differs from the last one.
pub fn record(log: &mut Vec<u64>, value: u64) {
    if log.last() != Some(&value) {
        log.push(value);
    }
}

/// The loaded steps of a guide, or why they are refused.
pub(super) fn load(specs: Vec<StepSpec>) -> Result<Vec<GuideStep>, String> {
    let primitive = |t: &str| -> Result<String, String> {
        if PRIMITIVE_TYPES.contains(&t) {
            Ok(t.to_string())
        } else {
            Err(format!("\"guide\": \"{t}\" is not a primitive type"))
        }
    };
    specs
        .into_iter()
        .enumerate()
        .map(|(i, spec)| {
            if spec.say.trim().is_empty() {
                return Err(format!("\"guide\": step {} says nothing", i + 1));
            }
            let when = match spec.when {
                ConditionSpec::Count(counts) => {
                    if counts.is_empty() {
                        return Err(format!("\"guide\": step {} counts nothing", i + 1));
                    }
                    Condition::Count(
                        counts
                            .into_iter()
                            .map(|(t, n)| Ok((primitive(&t)?, n)))
                            .collect::<Result<_, String>>()?,
                    )
                }
                ConditionSpec::Wired { from, to, inputs } => Condition::Wired {
                    from: primitive(&from)?,
                    to: primitive(&to)?,
                    inputs,
                },
                ConditionSpec::Seen(values) => {
                    if values.is_empty() {
                        return Err(format!("\"guide\": step {} sees nothing", i + 1));
                    }
                    Condition::Seen(values)
                }
            };
            Ok(GuideStep {
                say: spec.say,
                when,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_seen_in_order() {
        assert!(in_order(&[1, 0], &[0, 1, 0]));
        assert!(in_order(&[1, 0], &[1, 3, 0]));
        assert!(!in_order(&[1, 0], &[0, 1]));
        assert!(!in_order(&[1, 0], &[]));
        assert!(in_order(&[], &[]));
        let mut log = Vec::new();
        for v in [0, 0, 1, 1, 0] {
            record(&mut log, v);
        }
        assert_eq!(log, [0, 1, 0]);
    }

    #[test]
    fn bad_steps_are_refused() {
        let parse = |text: &str| -> Result<Vec<GuideStep>, String> {
            load(serde_json::from_str(text).map_err(|e| e.to_string())?)
        };
        assert!(parse(r#"[{"say": "Place it", "when": {"count": {"And": 1}}}]"#).is_ok());
        let e = parse(r#"[{"say": "x", "when": {"count": {"Andd": 1}}}]"#).unwrap_err();
        assert!(e.contains("\"Andd\" is not a primitive type"), "{e}");
        let e = parse(r#"[{"say": " ", "when": {"seen": [1]}}]"#).unwrap_err();
        assert!(e.contains("step 1 says nothing"), "{e}");
        let e = parse(r#"[{"say": "x", "when": {"seen": []}}]"#).unwrap_err();
        assert!(e.contains("sees nothing"), "{e}");
        let e = parse(r#"[{"say": "x", "when": {"count": {}}}]"#).unwrap_err();
        assert!(e.contains("counts nothing"), "{e}");
        assert!(parse(r#"[{"say": "x", "when": {"lit": 1}}]"#).is_err());
        let wired =
            parse(r#"[{"say": "x", "when": {"wired": {"from": "Input", "to": "And"}}}]"#).unwrap();
        assert_eq!(
            wired[0].when,
            Condition::Wired {
                from: "Input".into(),
                to: "And".into(),
                inputs: 1
            }
        );
    }
}
