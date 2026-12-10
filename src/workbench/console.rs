//! Known consoles: the NES and the Game Boy workspaces (`nes/`, `gb/`),
//! found by structure, with their frame length and real-time rate, and
//! cartridges inserted into them as documents (as the editor does when a
//! ROM file is dropped on the window, `editor::romload`).

use std::sync::Arc;

use uuid::Uuid;

use crate::editor::cartridge::{self, Console as NesConsole, Insertion};
use crate::editor::gb_cartridge::{self, GbConsole};
use crate::sim::{CircuitLibrary, GateKind, TickRate, WorkspaceDocument};

/// Ticks of one NES frame: one tick per PPU dot, 341 x 262 dots (the odd
/// frame's skipped dot is not counted, as in `examples/nes_bench.rs`).
pub const NES_FRAME_TICKS: u64 = 89_342;
/// Ticks of one Game Boy frame: one tick per dot, 456 x 154 dots.
pub const GB_FRAME_TICKS: u64 = 70_224;
/// Real time of the NES: PPU dots per second.
pub const NES_TICK_RATE: f64 = 5_369_318.0;
/// Real time of the Game Boy: dots per second.
pub const GB_TICK_RATE: f64 = 4_194_304.0;

/// Which console a workspace is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Nes,
    Gb,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Nes => "NES",
            Kind::Gb => "Game Boy",
        }
    }

    pub fn frame_ticks(self) -> u64 {
        match self {
            Kind::Nes => NES_FRAME_TICKS,
            Kind::Gb => GB_FRAME_TICKS,
        }
    }

    /// The console's own rate, for a workspace that does not store one.
    pub fn tick_rate(self) -> f64 {
        match self {
            Kind::Nes => NES_TICK_RATE,
            Kind::Gb => GB_TICK_RATE,
        }
    }
}

/// A console found in a workspace's root circuit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Console {
    Nes(NesConsole),
    Gb(GbConsole),
}

/// What inserting a cartridge did.
#[derive(Debug, Clone, PartialEq)]
pub struct Inserted {
    /// What the editor would tell the player.
    pub summary: String,
    /// A root input to hold (the NES's `vertical`, NROM's mirroring).
    pub hold: Option<(String, u64)>,
}

impl Console {
    /// The console whose root circuit is `ws`'s root, if it is one.
    pub fn of(ws: &WorkspaceDocument) -> Option<Console> {
        let library = library_of(ws);
        let root = || {
            ws.root
                .nodes
                .iter()
                .map(|n| (n.id, &n.kind, n.label.as_deref().unwrap_or("")))
        };
        cartridge::find_console(root(), &library)
            .map(Console::Nes)
            .or_else(|| gb_cartridge::find_console(root(), &library).map(Console::Gb))
    }

    pub fn kind(&self) -> Kind {
        match self {
            Console::Nes(_) => Kind::Nes,
            Console::Gb(_) => Kind::Gb,
        }
    }

    fn slot(&self) -> Uuid {
        match self {
            Console::Nes(c) => c.slot,
            Console::Gb(c) => c.slot,
        }
    }

    /// Which cartridge is in.
    pub fn describe(&self, ws: &WorkspaceDocument) -> String {
        let library = library_of(ws);
        match self {
            Console::Nes(c) => c.describe(&library),
            Console::Gb(c) => c.describe(&library),
        }
    }

    /// Put the cartridge image `bytes` (from a file called `name`) into
    /// the console of `ws`: the cartridge chips get the image, and the slot
    /// takes the chip for its mapper. A file for the other console is
    /// refused.
    pub fn insert(
        &self,
        ws: &mut WorkspaceDocument,
        bytes: &[u8],
        name: &str,
    ) -> Result<Inserted, String> {
        let library = library_of(ws);
        let plan: Insertion = match self {
            Console::Nes(console) => {
                if gb_cartridge::is_gb(bytes) && !cartridge::is_ines(bytes) {
                    return Err(format!(
                        "{name} is a Game Boy ROM, and this workspace is the NES console"
                    ));
                }
                cartridge::parse(bytes)
                    .and_then(|rom| cartridge::insert(console, &library, &rom, name))?
            }
            Console::Gb(console) => {
                if cartridge::is_ines(bytes) {
                    return Err(format!(
                        "{name} is an NES cartridge (iNES), and this workspace is the Game Boy"
                    ));
                }
                gb_cartridge::parse(bytes)
                    .and_then(|rom| gb_cartridge::insert(console, &library, &rom, name))?
            }
        };
        for def in plan.definitions {
            ws.definitions.insert(def.id, Arc::clone(&def));
        }
        let slot = self.slot();
        for node in &mut ws.root.nodes {
            if node.id == slot {
                node.kind = GateKind::SubCircuit {
                    definition: plan.plug,
                };
            }
        }
        let hold = match (self, plan.vertical) {
            (Console::Nes(c), Some(v)) => c
                .vertical
                .and_then(|id| ws.root.node(id))
                .and_then(|n| n.label.clone())
                .map(|label| (label, u64::from(v))),
            _ => None,
        };
        Ok(Inserted {
            summary: plan.summary,
            hold,
        })
    }
}

fn library_of(ws: &WorkspaceDocument) -> CircuitLibrary {
    CircuitLibrary {
        definitions: ws.definitions.clone(),
    }
}

/// The rate `ws` runs at in real time: what the workspace stores, else
/// its console's own.
pub fn real_time_rate(ws: &WorkspaceDocument, console: Option<Kind>) -> Option<f64> {
    match ws.tick_rate {
        Some(TickRate::Hz(hz)) if console.is_some() => Some(hz),
        _ => console.map(Kind::tick_rate),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nes() -> WorkspaceDocument {
        crate::editor::workspace::parse_workspace_text(
            "nes",
            include_str!("../../nes/workspace/manifest.json"),
        )
        .expect("the NES workspace parses")
    }

    #[test]
    fn the_nes_workspace_is_a_console() {
        let ws = nes();
        let console = Console::of(&ws).expect("a console");
        assert_eq!(console.kind(), Kind::Nes);
        assert_eq!(
            real_time_rate(&ws, Some(console.kind())),
            Some(NES_TICK_RATE)
        );
    }

    #[test]
    fn a_demo_is_not_a_console() {
        let catalog = crate::sim::demos::catalog().expect("the demos load");
        let demo = catalog.get("counter").expect("the counter demo");
        assert!(Console::of(&demo.workspace).is_none());
        assert_eq!(real_time_rate(&demo.workspace, None), None);
    }

    #[test]
    fn an_nrom_cartridge_goes_into_the_slot() {
        let mut ws = nes();
        let console = Console::of(&ws).expect("a console");
        // 16 KiB of PRG, 8 KiB of CHR, mapper 0, vertical mirroring.
        let mut rom = cartridge::INES_MAGIC.to_vec();
        rom.extend([1, 1, 0x01, 0]);
        rom.resize(cartridge::HEADER_LEN, 0);
        rom.extend(std::iter::repeat_n(0xEA, cartridge::PRG_UNIT));
        rom.extend(std::iter::repeat_n(0x00, cartridge::CHR_UNIT));
        let inserted = console.insert(&mut ws, &rom, "test.nes").expect("inserts");
        assert_eq!(inserted.hold, Some(("vertical".to_string(), 1)));
        let after = Console::of(&ws).expect("still a console");
        assert!(
            after.describe(&ws).contains("32 KiB PRG"),
            "{}",
            after.describe(&ws)
        );
        let gb_rom = vec![0u8; 0x8000];
        assert!(console.insert(&mut ws, &gb_rom, "x.gb").is_err());
    }
}
