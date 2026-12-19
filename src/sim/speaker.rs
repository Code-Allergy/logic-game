//! The Speaker part as the editor has it: its parameters, and finding the
//! speakers of a whole design (every instance of every chip, not only
//! the circuit that is open).
//!
//! The simulator's node ([`logi_sim::netlist::NodeKind::Speaker`]) knows
//! the sample's width and mode; what a tick is in real time, the volume
//! and the pan are the game's ([`SpeakerParams`]) and go to the audio
//! side ([`crate::audio::speaker`]).

use std::collections::HashMap;

use bevy::prelude::*;
use logi_sim::netlist::{DefId, Design, NodeId, NodeKind};
use serde::{Deserialize, Serialize};

/// Address bits of a speaker's event ring in the simulator: 2^14 events
/// (128 KiB) is more than the quarter millisecond between two drains of
/// even the busiest console speaker.
pub const RING_BITS: u8 = 14;

/// Widest sample a speaker takes, in bits.
pub const MAX_WIDTH: u8 = logi_sim::netlist::MAX_SPEAKER_WIDTH;

/// The default volume, in percent.
pub const DEFAULT_VOLUME: u8 = 100;

pub fn default_width() -> u8 {
    1
}

pub fn default_volume() -> u8 {
    DEFAULT_VOLUME
}

/// When a [`super::GateKind::Speaker`] takes a sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, Reflect)]
pub enum SpeakerMode {
    /// Pin `value`: every change of the pin is a step of the sound (a
    /// beeper; a mixer that changes when it changes).
    #[default]
    Level,
    /// Pins `value`, `strobe`: every tick `strobe` is 1 takes a sample (a
    /// DAC written at the circuit's own sample rate).
    Strobe,
}

impl SpeakerMode {
    pub const ALL: [SpeakerMode; 2] = [SpeakerMode::Level, SpeakerMode::Strobe];

    pub fn name(self) -> &'static str {
        match self {
            SpeakerMode::Level => "Level",
            SpeakerMode::Strobe => "Strobe",
        }
    }

    pub(super) fn netlist(self) -> logi_sim::netlist::SpeakerMode {
        match self {
            SpeakerMode::Level => logi_sim::netlist::SpeakerMode::Level,
            SpeakerMode::Strobe => logi_sim::netlist::SpeakerMode::Strobe,
        }
    }
}

/// What the game knows of a speaker beyond the simulator's node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeakerParams {
    pub mode: SpeakerMode,
    /// Bits of a sample.
    pub w: u8,
    /// Two's complement, or unsigned (centred on half scale).
    pub signed: bool,
    /// The design's clock in Hz, or 0 to follow the transport's rate.
    pub clock_hz: u32,
    /// Percent.
    pub volume: u8,
    /// Percent, -100 left to 100 right.
    pub pan: i8,
}

/// A speaker of a design.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeakerSite {
    /// The instance nodes from the root to the circuit that has it.
    pub path: Vec<NodeId>,
    pub node: NodeId,
    pub params: SpeakerParams,
}

/// Every speaker of `design`, in every instance of every chip, in a
/// fixed order (the stream numbers follow it). `params_of` gives the
/// editor's parameters of a speaker node of a definition; a speaker it
/// knows nothing of is left out.
pub fn find_speakers(
    design: &Design,
    params_of: &dyn Fn(DefId, NodeId) -> Option<SpeakerParams>,
) -> Vec<SpeakerSite> {
    // Which definitions hold a speaker, in themselves or in an instance:
    // a design without speakers (a console) is scanned once and its
    // instance tree is not walked.
    fn holds(
        design: &Design,
        def: DefId,
        memo: &mut HashMap<DefId, bool>,
        params_of: &dyn Fn(DefId, NodeId) -> Option<SpeakerParams>,
    ) -> bool {
        if let Some(&known) = memo.get(&def) {
            return known;
        }
        // A definition cannot hold itself (the design is validated), but
        // a cycle would end here rather than recurse for ever.
        memo.insert(def, false);
        let Ok(d) = design.def(def) else { return false };
        let mut found = false;
        for (node, n) in &d.nodes {
            found |= match n.kind {
                NodeKind::Speaker { .. } => params_of(def, node).is_some(),
                NodeKind::Instance(child) => holds(design, child, memo, params_of),
                _ => false,
            };
        }
        memo.insert(def, found);
        found
    }
    let mut memo = HashMap::new();
    let mut found = Vec::new();
    if !holds(design, design.root, &mut memo, params_of) {
        return found;
    }
    let mut stack = vec![(design.root, Vec::<NodeId>::new())];
    // Depth first, nodes in id order within a circuit, so that the order
    // does not depend on a hash map.
    while let Some((def, path)) = stack.pop() {
        let Ok(d) = design.def(def) else { continue };
        let mut nodes: Vec<NodeId> = d.nodes.keys().collect();
        nodes.sort();
        let mut children = Vec::new();
        for node in nodes {
            match d.nodes[node].kind {
                NodeKind::Speaker { .. } => {
                    if let Some(params) = params_of(def, node) {
                        found.push(SpeakerSite {
                            path: path.clone(),
                            node,
                            params,
                        });
                    }
                }
                NodeKind::Instance(child) if memo.get(&child).copied().unwrap_or(false) => {
                    let mut p = path.clone();
                    p.push(node);
                    children.push((child, p));
                }
                _ => {}
            }
        }
        // Pushed in reverse so that the first instance is visited first.
        stack.extend(children.into_iter().rev());
    }
    found
}

/// The clock the design declares: the first speaker's that has one.
pub fn declared_clock(sites: &[SpeakerSite]) -> Option<f64> {
    sites
        .iter()
        .find(|s| s.params.clock_hz > 0)
        .map(|s| f64::from(s.params.clock_hz))
}
