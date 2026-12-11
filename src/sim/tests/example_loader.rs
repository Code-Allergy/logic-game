//! The workspace loader the `logi-sim` examples share
//! (`logi-sim/examples/workspace/mod.rs`, issue #190) reads what the game
//! saves: every part kind becomes the simulator node the game builds
//! ([`GateKind::to_netlist`]), and every shipped console workspace loads
//! into the same design as [`design_map_of`](crate::sim::netlist::design_map_of).

use std::collections::HashMap;
use std::path::Path;

use logi_sim::netlist::{Design, NodeKind};

use super::*;
use crate::editor::workspace::read_workspace_at;
use crate::sim::netlist::design_of;
use crate::sim::speaker::{self, SpeakerMode};
use crate::sim::teletype;
use crate::sim::{ScreenMode, ScreenPalette};

#[allow(dead_code)]
#[path = "../../../logi-sim/examples/workspace/mod.rs"]
mod loader;

/// The committed workspaces (`WEB_WORKSPACES`, staged into releases).
const SHIPPED: [&str; 4] = [
    "nes/workspace",
    "gb/workspace",
    "riscv/workspace",
    "riscv-os/workspace",
];

/// One of every part kind, in every mode that changes the simulator's
/// node. The match below has no catch-all, so a new kind fails to compile
/// here until it is added.
fn every_kind() -> Vec<GateKind> {
    let mut kinds: Vec<GateKind> = GateKind::palette(8)
        .into_iter()
        .flat_map(|(_, kinds)| kinds)
        .collect();
    for mode in ScreenMode::ALL {
        for palette in ScreenPalette::ALL {
            kinds.push(GateKind::Screen {
                mode,
                width: 64,
                height: 32,
                palette,
                scale: 2,
                visible: None,
            });
        }
    }
    for (mode, w) in [(SpeakerMode::Level, 1), (SpeakerMode::Strobe, 8)] {
        kinds.push(GateKind::Speaker {
            mode,
            w,
            signed: true,
            clock: 44_100,
            volume: speaker::DEFAULT_VOLUME,
            pan: -3,
        });
    }
    kinds.extend([
        GateKind::Terminal {
            cols: teletype::DEFAULT_COLS,
            rows: teletype::DEFAULT_ROWS,
            scale: 2,
        },
        GateKind::Rom {
            addr_bits: 2,
            w: 8,
            contents: vec![1, 2, 3, 4],
        },
        GateKind::Ram2 {
            addr_bits: 3,
            w: 16,
            reads: 2,
            mask: true,
            init: vec![7, 8, 9],
        },
        GateKind::Extend {
            from: 4,
            to: 8,
            signed: true,
        },
        GateKind::Const { w: 8, value: 0xA5 },
    ]);
    for kind in &kinds {
        use GateKind as G;
        match kind {
            G::Input { .. }
            | G::Output { .. }
            | G::Display { .. }
            | G::Const { .. }
            | G::Not { .. }
            | G::And { .. }
            | G::Or { .. }
            | G::Xor { .. }
            | G::Nand { .. }
            | G::Nor { .. }
            | G::Xnor { .. }
            | G::Mux { .. }
            | G::Switch { .. }
            | G::Add { .. }
            | G::Eq { .. }
            | G::LtU { .. }
            | G::ReduceOr { .. }
            | G::ReduceAnd { .. }
            | G::ReduceXor { .. }
            | G::Split { .. }
            | G::Merge { .. }
            | G::Extend { .. }
            | G::Clock { .. }
            | G::Rom { .. }
            | G::Delay { .. }
            | G::Register { .. }
            | G::DLatch { .. }
            | G::SrLatch
            | G::Ram { .. }
            | G::Ram2 { .. }
            | G::Screen { .. }
            | G::Speaker { .. }
            | G::Terminal { .. }
            | G::SubCircuit { .. } => {}
        }
    }
    kinds
}

#[test]
fn the_examples_loader_reads_every_part_kind() {
    let kinds = every_kind();
    for want in [
        "Display", "Screen", "Speaker", "Terminal", "Rom", "Ram2", "Clock",
    ] {
        assert!(
            kinds.iter().any(|k| format!("{k:?}").starts_with(want)),
            "{want} is not covered"
        );
    }
    for kind in kinds {
        let json = serde_json::to_string(&kind).unwrap();
        let parsed = loader::parse(&json).unwrap();
        let got = loader::kind_of(&parsed).unwrap_or_else(|e| panic!("{json}: {e}"));
        assert_eq!(got, kind.to_netlist(), "{json}");
    }
    // A speaker saved with nothing but its type is a one-bit level
    // beeper, as in the game (`docs/save-format.md`).
    let bare = loader::parse(r#"{"type": "Speaker"}"#).unwrap();
    let game: GateKind = serde_json::from_str(r#"{"type": "Speaker"}"#).unwrap();
    assert_eq!(loader::kind_of(&bare).unwrap(), game.to_netlist());
}

/// A definition as a comparable value: its name and, per node in order,
/// its kind (an instance by its definition's name) and what drives each of
/// its inputs (node index and pin), with its ports.
fn shape(design: &Design) -> Vec<String> {
    let mut defs: Vec<String> = design
        .defs
        .values()
        .map(|d| {
            let index: HashMap<_, _> = d.nodes.keys().enumerate().map(|(i, k)| (k, i)).collect();
            let nodes: Vec<String> = d
                .nodes
                .values()
                .map(|n| {
                    let kind = match &n.kind {
                        NodeKind::Instance(child) => {
                            format!("Instance({})", design.defs[*child].name)
                        }
                        k => format!("{k:?}"),
                    };
                    let inputs: Vec<_> = n
                        .inputs
                        .iter()
                        .map(|net| {
                            net.map(|net| {
                                let (node, pin) = d.nets[net].driver;
                                (index[&node], pin)
                            })
                        })
                        .collect();
                    format!("{kind} <- {inputs:?}")
                })
                .collect();
            let ports = |p: &[_]| p.iter().map(|n| index[n]).collect::<Vec<_>>();
            format!(
                "{}: in {:?} out {:?}\n{}",
                d.name,
                ports(&d.inputs),
                ports(&d.outputs),
                nodes.join("\n")
            )
        })
        .collect();
    defs.sort();
    defs
}

#[test]
fn the_examples_loader_loads_every_shipped_workspace_as_the_game_does() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for dir in SHIPPED {
        let folder = root.join(dir);
        let loaded = loader::load(&folder).unwrap_or_else(|e| panic!("{dir}: {e}"));
        loaded
            .design
            .validate()
            .unwrap_or_else(|e| panic!("{dir}: {e:?}"));
        let doc = read_workspace_at(&folder, dir).unwrap();
        let game = design_of(&doc).unwrap();
        let (ours, theirs) = (shape(&loaded.design), shape(&game));
        assert_eq!(ours.len(), theirs.len(), "{dir}: definitions");
        for (a, b) in ours.iter().zip(&theirs) {
            assert!(a == b, "{dir}: the loaders differ:\n{a}\n---\n{b}");
        }
        assert_eq!(
            game.defs[game.root].name, loaded.design.defs[loaded.design.root].name,
            "{dir}"
        );
    }
}
