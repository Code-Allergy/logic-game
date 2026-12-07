//! NES cartridges: an iNES ROM file put into the NES console workspace
//! (`nes/workspace`), as `nes/gen/cartridge.py insert` does outside the
//! game.
//!
//! The console's root circuit has a cartridge *slot*: an instance of one
//! of the cartridge chips. `cart_nrom` (mapper 0) holds 32 KiB of PRG ROM
//! (`prg_rom`, a 15-bit `Rom`) and 8 KiB of CHR (`chr`, a `Ram2` whose
//! `init` is the CHR ROM); `cart_mmc3` (mapper 4) holds up to 512 KiB of
//! PRG and 256 KiB of CHR, with the bank masks `prg_mask` (8 KiB banks)
//! and `chr_mask` (1 KiB banks) as constants. Inserting a ROM:
//!
//! - empties both cartridges (a workspace holds one ROM image);
//! - fills the one for the ROM's mapper: NROM's 16 KiB of PRG is mirrored
//!   to 32 KiB; MMC3's masks are set from the ROM's size;
//! - plugs that cartridge into the slot;
//! - and, for NROM, gives the mirroring (iNES flags 6 bit 0, 1 for
//!   vertical) for the root input `vertical`, which is not stored in the
//!   workspace.
//!
//! The console is found by structure ([`find_console`]): a root gate
//! instancing a cartridge chip, where a cartridge chip is a definition
//! named for its mapper that also has the memories (and, for MMC3, the
//! masks) of the right kinds and sizes. Everything here works on
//! documents; the editor applies the result ([`super::romload`]).

use std::sync::Arc;

use uuid::Uuid;

use crate::sim::{CircuitDocument, CircuitLibrary, GateKind};

/// The first four bytes of an iNES file.
pub const INES_MAGIC: &[u8; 4] = b"NES\x1a";
/// The iNES header, before the (optional trainer and the) PRG ROM.
pub const HEADER_LEN: usize = 16;
/// A trainer (flags 6 bit 2) sits between the header and the PRG ROM.
pub const TRAINER_LEN: usize = 512;
/// PRG ROM comes in 16 KiB units, CHR ROM in 8 KiB units.
pub const PRG_UNIT: usize = 16 * 1024;
pub const CHR_UNIT: usize = 8 * 1024;

/// The cartridge chips by mapper number, and their names.
pub const CARTS: [(u8, &str); 2] = [(0, "cart_nrom"), (4, "cart_mmc3")];

/// NROM: 16 or 32 KiB of PRG (16 is mirrored), at most 8 KiB of CHR.
const NROM_PRG: usize = 32 * 1024;
const NROM_CHR: usize = 8 * 1024;
/// MMC3: at most 512 KiB of PRG and 256 KiB of CHR.
const MMC3_PRG: usize = 512 * 1024;
const MMC3_CHR: usize = 256 * 1024;
/// The CHR RAM of an MMC3 board without CHR ROM: 8 KiB (eight 1 KiB
/// banks).
const MMC3_CHR_RAM: usize = 8 * 1024;

/// A parsed iNES file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ines {
    pub mapper: u8,
    pub prg: Vec<u8>,
    pub chr: Vec<u8>,
    /// Flags 6 bit 0: vertical mirroring (NROM's `vertical` input).
    pub vertical: bool,
}

/// Whether `bytes` start like an iNES file.
pub fn is_ines(bytes: &[u8]) -> bool {
    bytes.starts_with(INES_MAGIC)
}

/// Read an iNES file: the header, then the trainer if flags 6 bit 2 says
/// there is one (skipped), then the PRG and CHR ROM. The mapper number is
/// flags 6's high nibble with flags 7's high nibble above it, except in
/// an archaic header ([`mapper_high`]).
pub fn parse(bytes: &[u8]) -> Result<Ines, String> {
    if !is_ines(bytes) || bytes.len() < HEADER_LEN {
        return Err("not an iNES file (it does not start with \"NES\" and 0x1A)".into());
    }
    let flags6 = bytes[6];
    let nes2 = bytes[7] & 0x0C == 0x08;
    if nes2 && (bytes[8] & 0x0F != 0 || bytes[9] != 0) {
        // NES 2.0: a mapper above 255, or ROM sizes beyond byte 4 and 5.
        return Err(
            "the NES 2.0 header names a mapper above 255 or a ROM larger than 4 MiB; no \
             cartridge takes it"
                .into(),
        );
    }
    let mapper = (flags6 >> 4) | mapper_high(bytes);
    let prg_len = usize::from(bytes[4]) * PRG_UNIT;
    let chr_len = usize::from(bytes[5]) * CHR_UNIT;
    if prg_len == 0 {
        return Err("the iNES header has no PRG ROM".into());
    }
    let start = HEADER_LEN + if flags6 & 0x04 != 0 { TRAINER_LEN } else { 0 };
    let need = start + prg_len + chr_len;
    if bytes.len() < need {
        return Err(format!(
            "the file is {} bytes, but its iNES header says {} KiB of PRG and {} KiB of CHR \
             ({need} bytes with the header)",
            bytes.len(),
            prg_len / 1024,
            chr_len / 1024
        ));
    }
    Ok(Ines {
        mapper,
        prg: bytes[start..start + prg_len].to_vec(),
        chr: bytes[start + prg_len..need].to_vec(),
        vertical: flags6 & 1 != 0,
    })
}

/// The high nibble of the mapper number, from flags 7. An iNES header
/// whose bytes 12 to 15 are not all 0 (and that is not NES 2.0, which
/// uses them) is an archaic one: old dumping tools wrote their name over
/// bytes 7 to 15 ("DiskDude!"), so flags 7 is text, and emulators take
/// the mapper from flags 6 alone.
fn mapper_high(header: &[u8]) -> u8 {
    let nes2 = header[7] & 0x0C == 0x08;
    if !nes2 && header[12..HEADER_LEN].iter().any(|&b| b != 0) {
        0
    } else {
        header[7] & 0xF0
    }
}

/// The cartridge chip's name for `mapper`, if there is one.
pub fn cart_name(mapper: u8) -> Option<&'static str> {
    CARTS.iter().find(|(m, _)| *m == mapper).map(|(_, n)| *n)
}

fn node<'a>(doc: &'a CircuitDocument, label: &str) -> Option<&'a GateKind> {
    doc.nodes
        .iter()
        .find(|n| n.label.as_deref() == Some(label))
        .map(|n| &n.kind)
}

/// The mapper of a cartridge chip: its name is one of [`CARTS`] and it
/// has the memories that hold a ROM image (and, for MMC3, the bank
/// masks), with room for the largest image its mapper takes.
pub fn cart_mapper(doc: &CircuitDocument) -> Option<u8> {
    let &(mapper, _) = CARTS.iter().find(|(_, n)| *n == doc.name)?;
    let (prg, chr) = if mapper == 0 {
        (NROM_PRG, NROM_CHR)
    } else {
        (MMC3_PRG, MMC3_CHR)
    };
    let fits = |addr_bits: u8, len: usize| (1usize << addr_bits.min(40)) >= len;
    let prg_ok = matches!(node(doc, "prg_rom"),
        Some(GateKind::Rom { addr_bits, w: 8, .. }) if fits(*addr_bits, prg));
    let chr_ok = matches!(node(doc, "chr"),
        Some(GateKind::Ram2 { addr_bits, w: 8, .. }) if fits(*addr_bits, chr));
    let masks_ok = mapper == 0
        || ["prg_mask", "chr_mask"]
            .iter()
            .all(|m| matches!(node(doc, m), Some(GateKind::Const { .. })));
    (prg_ok && chr_ok && masks_ok).then_some(mapper)
}

/// The NES console in an open workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Console {
    /// The root gate that is the cartridge slot.
    pub slot: Uuid,
    /// The definition plugged into it.
    pub plugged: Uuid,
    /// The cartridge chips the library has, by mapper.
    pub carts: Vec<(u8, Uuid)>,
    /// The root input `vertical` (NROM's mirroring), if there is one.
    pub vertical: Option<Uuid>,
}

impl Console {
    /// The mapper of the plugged-in cartridge.
    pub fn plugged_mapper(&self) -> Option<u8> {
        self.carts
            .iter()
            .find(|(_, id)| *id == self.plugged)
            .map(|(m, _)| *m)
    }

    /// A line for the player: which cartridge is in, and how much ROM it
    /// holds.
    pub fn describe(&self, library: &CircuitLibrary) -> String {
        let Some(doc) = library.get(self.plugged) else {
            return "No cartridge".into();
        };
        let prg = match node(doc, "prg_rom") {
            Some(GateKind::Rom { contents, .. }) => contents.len(),
            _ => 0,
        };
        let chr = match node(doc, "chr") {
            Some(GateKind::Ram2 { init, .. }) => init.len(),
            _ => 0,
        };
        if prg == 0 {
            format!("{} (empty)", doc.name)
        } else {
            format!(
                "{}: {} KiB PRG, {} KiB CHR",
                doc.name,
                prg / 1024,
                chr / 1024
            )
        }
    }
}

/// Find the NES console among the root circuit's gates (`(id, kind,
/// label)`): a gate instancing a cartridge chip is the slot (the one
/// labelled `cart` if there are several), and the library's cartridge
/// chips are what can be plugged in. `None` when there is no slot.
pub fn find_console<'a>(
    root: impl IntoIterator<Item = (Uuid, &'a GateKind, &'a str)>,
    library: &CircuitLibrary,
) -> Option<Console> {
    let mut carts: Vec<(u8, Uuid)> = library
        .definitions
        .iter()
        .filter_map(|(id, doc)| cart_mapper(doc).map(|m| (m, *id)))
        .collect();
    carts.sort();
    let mut slot = None;
    let mut vertical = None;
    for (id, kind, label) in root {
        match kind {
            GateKind::SubCircuit { definition } if carts.iter().any(|(_, c)| c == definition) => {
                if slot.is_none() || label == "cart" {
                    slot = Some((id, *definition));
                }
            }
            GateKind::Input { w: 1 } if label == "vertical" => vertical = Some(id),
            _ => {}
        }
    }
    let (slot, plugged) = slot?;
    // One chip per mapper: the plugged-in one, else the first by id.
    let mut chosen: Vec<(u8, Uuid)> = Vec::new();
    for &(m, id) in &carts {
        match chosen.iter_mut().find(|(have, _)| *have == m) {
            Some(entry) if id == plugged => entry.1 = id,
            Some(_) => {}
            None => chosen.push((m, id)),
        }
    }
    Some(Console {
        slot,
        plugged,
        carts: chosen,
        vertical,
    })
}

/// What inserting a ROM changes: the cartridge chips (new revisions), the
/// definition to plug into the slot, and the `vertical` input for NROM.
#[derive(Debug, Clone)]
pub struct Insertion {
    pub definitions: Vec<Arc<CircuitDocument>>,
    pub plug: Uuid,
    pub vertical: Option<bool>,
    /// What to tell the player.
    pub summary: String,
}

fn set_memories(doc: &mut CircuitDocument, prg: Vec<u64>, chr: Vec<u64>) {
    for n in &mut doc.nodes {
        match (n.label.as_deref(), &mut n.kind) {
            (Some("prg_rom"), GateKind::Rom { contents, .. }) => *contents = prg.clone(),
            (Some("chr"), GateKind::Ram2 { init, .. }) => *init = chr.clone(),
            _ => {}
        }
    }
}

fn set_const(doc: &mut CircuitDocument, label: &str, v: u64) {
    for n in &mut doc.nodes {
        if n.label.as_deref() == Some(label)
            && let GateKind::Const { w, value } = &mut n.kind
        {
            *value = v & logi_sim::netlist::mask(*w);
        }
    }
}

fn words(bytes: &[u8]) -> Vec<u64> {
    bytes.iter().map(|&b| u64::from(b)).collect()
}

/// Plan inserting `rom` (from a file called `name`) into `console`.
/// Errors name what is wrong: a mapper with no cartridge chip, sizes the
/// chip cannot take, or a workspace that lacks the chip.
pub fn insert(
    console: &Console,
    library: &CircuitLibrary,
    rom: &Ines,
    name: &str,
) -> Result<Insertion, String> {
    let Some(cart_name) = cart_name(rom.mapper) else {
        let known: Vec<String> = CARTS.iter().map(|(m, n)| format!("{m} ({n})")).collect();
        return Err(format!(
            "{name} uses mapper {}, which has no cartridge yet (there are mappers {})",
            rom.mapper,
            known.join(" and ")
        ));
    };
    let Some(&(_, target)) = console.carts.iter().find(|(m, _)| *m == rom.mapper) else {
        return Err(format!(
            "{name} needs the {cart_name} cartridge, which this workspace does not have (a \
             workspace saved by the game keeps only the plugged-in cartridge; \
             `nes/gen/cartridge.py install` puts both back)"
        ));
    };
    let (prg_len, chr_len) = (rom.prg.len(), rom.chr.len());
    let mut prg = words(&rom.prg);
    if rom.mapper == 0 {
        if !(prg_len == PRG_UNIT || prg_len == NROM_PRG) || chr_len > NROM_CHR {
            return Err(format!(
                "{name}: NROM is 16 or 32 KiB of PRG and at most 8 KiB of CHR (this one has {} \
                 KiB and {} KiB)",
                prg_len / 1024,
                chr_len / 1024
            ));
        }
        prg = prg.repeat(NROM_PRG / prg_len);
    } else if prg_len > MMC3_PRG || chr_len > MMC3_CHR {
        return Err(format!(
            "{name}: MMC3 is at most 512 KiB of PRG and 256 KiB of CHR (this one has {} KiB \
             and {} KiB)",
            prg_len / 1024,
            chr_len / 1024
        ));
    }
    let mut definitions = Vec::new();
    for &(mapper, id) in &console.carts {
        let Some(old) = library.get(id) else { continue };
        let mut doc = (**old).clone();
        if id == target {
            set_memories(&mut doc, prg.clone(), words(&rom.chr));
            if mapper == 4 {
                set_const(&mut doc, "prg_mask", (prg_len / 8192) as u64 - 1);
                // No CHR ROM: the board has CHR RAM, whose banks must not
                // all be one (a mask of 0 would alias them).
                let chr_banks = if chr_len == 0 {
                    MMC3_CHR_RAM / 1024
                } else {
                    chr_len / 1024
                };
                set_const(&mut doc, "chr_mask", chr_banks as u64 - 1);
            }
        } else {
            set_memories(&mut doc, Vec::new(), Vec::new());
        }
        if !old.same_content(&doc) {
            doc.revision = old.revision + 1;
            definitions.push(Arc::new(doc));
        }
    }
    let vertical = (rom.mapper == 0).then_some(rom.vertical);
    let mirroring = match vertical {
        Some(true) => ", vertical mirroring",
        Some(false) => ", horizontal mirroring",
        None => "",
    };
    Ok(Insertion {
        definitions,
        plug: target,
        vertical,
        summary: format!(
            "Inserted {name}: mapper {} ({cart_name}), {} KiB PRG, {} KiB CHR{mirroring}.",
            rom.mapper,
            prg_len / 1024,
            chr_len / 1024
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::workspace::parse_workspace_text;
    use crate::sim::WorkspaceDocument;

    /// The committed NES workspace: nestest in the NROM cartridge, put
    /// there by `cartridge.py strip --rom nestest.nes`.
    fn nes() -> WorkspaceDocument {
        parse_workspace_text("nes", include_str!("../../nes/workspace/manifest.json"))
            .expect("the NES workspace loads")
    }

    fn library(ws: &WorkspaceDocument) -> CircuitLibrary {
        CircuitLibrary {
            definitions: ws.definitions.clone(),
        }
    }

    fn console(ws: &WorkspaceDocument) -> Console {
        let root = ws
            .root
            .nodes
            .iter()
            .map(|n| (n.id, &n.kind, n.label.as_deref().unwrap_or_default()));
        find_console(root, &library(ws)).expect("the NES console is found")
    }

    fn by_name(lib: &CircuitLibrary, name: &str) -> Arc<CircuitDocument> {
        lib.definitions
            .values()
            .find(|d| d.name == name)
            .cloned()
            .unwrap()
    }

    fn memories(doc: &CircuitDocument) -> (Vec<u64>, Vec<u64>) {
        let prg = match node(doc, "prg_rom") {
            Some(GateKind::Rom { contents, .. }) => contents.clone(),
            _ => panic!("no prg_rom"),
        };
        let chr = match node(doc, "chr") {
            Some(GateKind::Ram2 { init, .. }) => init.clone(),
            _ => panic!("no chr"),
        };
        (prg, chr)
    }

    fn constant(doc: &CircuitDocument, label: &str) -> u64 {
        match node(doc, label) {
            Some(GateKind::Const { value, .. }) => *value,
            _ => panic!("no {label}"),
        }
    }

    /// An iNES image: header, then `prg` and `chr` banks of a pattern.
    fn image(mapper: u8, prg_banks: u8, chr_banks: u8, flags6_low: u8) -> Vec<u8> {
        let mut rom = vec![
            b'N',
            b'E',
            b'S',
            0x1A,
            prg_banks,
            chr_banks,
            (mapper << 4) | flags6_low,
            mapper & 0xF0,
        ];
        rom.resize(HEADER_LEN, 0);
        let prg = usize::from(prg_banks) * PRG_UNIT;
        let chr = usize::from(chr_banks) * CHR_UNIT;
        rom.extend((0..prg).map(|i| (i * 7 + i / 8192) as u8));
        rom.extend((0..chr).map(|i| (i * 13 + 5 + i / 1024) as u8));
        rom
    }

    /// Apply an insertion to a library and the root's slot, as the editor
    /// does.
    fn apply(lib: &mut CircuitLibrary, ins: &Insertion) {
        for d in &ins.definitions {
            lib.replace(Arc::clone(d));
        }
    }

    #[test]
    fn the_nes_console_is_found_by_its_cartridge_slot() {
        let ws = nes();
        let c = console(&ws);
        let lib = library(&ws);
        assert_eq!(c.carts.len(), 2);
        assert_eq!(c.plugged, by_name(&lib, "cart_nrom").id);
        assert_eq!(c.plugged_mapper(), Some(0));
        assert!(c.vertical.is_some());
        let slot = ws.root.nodes.iter().find(|n| n.id == c.slot).unwrap();
        assert_eq!(slot.label.as_deref(), Some("cart"));
        assert_eq!(c.describe(&lib), "cart_nrom: 32 KiB PRG, 8 KiB CHR");
    }

    #[test]
    fn a_name_alone_is_not_a_cartridge() {
        let ws = nes();
        let mut lib = library(&ws);
        let mut nrom = (*by_name(&lib, "cart_nrom")).clone();
        assert_eq!(cart_mapper(&nrom), Some(0));
        // Without its CHR memory it is just a circuit called cart_nrom.
        nrom.nodes.retain(|n| n.label.as_deref() != Some("chr"));
        assert_eq!(cart_mapper(&nrom), None);
        lib.replace(Arc::new(nrom));
        let root = ws
            .root
            .nodes
            .iter()
            .map(|n| (n.id, &n.kind, n.label.as_deref().unwrap_or_default()));
        // The slot holds the NROM chip, which no longer counts: no console.
        assert_eq!(find_console(root, &lib), None);
        // A workspace with no slot at all is not a console either.
        let empty = CircuitDocument::new("x");
        let root = empty
            .nodes
            .iter()
            .map(|n| (n.id, &n.kind, n.label.as_deref().unwrap_or_default()));
        assert_eq!(find_console(root, &library(&ws)), None);
    }

    /// nestest, rebuilt from the committed workspace (16 KiB of PRG,
    /// mirrored there by cartridge.py, and 8 KiB of CHR), inserted into
    /// emptied cartridges, gives back exactly what cartridge.py wrote.
    #[test]
    fn nestest_goes_in_as_cartridge_py_puts_it() {
        let ws = nes();
        let committed = library(&ws);
        let (prg, chr) = memories(&by_name(&committed, "cart_nrom"));
        assert_eq!((prg.len(), chr.len()), (32768, 8192));
        assert_eq!(prg[..16384], prg[16384..], "16 KiB mirrored to 32");
        let mut file = vec![b'N', b'E', b'S', 0x1A, 1, 1, 0, 0];
        file.resize(HEADER_LEN, 0);
        file.extend(prg[..16384].iter().map(|&w| w as u8));
        file.extend(chr.iter().map(|&w| w as u8));

        // `cartridge.py strip`: both cartridges empty.
        let c = console(&ws);
        let mut lib = CircuitLibrary {
            definitions: committed.definitions.clone(),
        };
        for &(_, id) in &c.carts {
            let mut doc = (**lib.get(id).unwrap()).clone();
            set_memories(&mut doc, Vec::new(), Vec::new());
            lib.replace(Arc::new(doc));
        }
        let rom = parse(&file).unwrap();
        assert_eq!((rom.mapper, rom.vertical), (0, false));
        let ins = insert(&c, &lib, &rom, "nestest.nes").unwrap();
        assert_eq!(ins.plug, c.plugged);
        assert_eq!(ins.vertical, Some(false));
        assert_eq!(
            ins.summary,
            "Inserted nestest.nes: mapper 0 (cart_nrom), 16 KiB PRG, 8 KiB CHR, horizontal \
             mirroring."
        );
        apply(&mut lib, &ins);
        for name in ["cart_nrom", "cart_mmc3"] {
            let (got, want) = (by_name(&lib, name), by_name(&committed, name));
            assert!(
                got.same_content(&want),
                "{name} differs from cartridge.py's"
            );
        }
        // Inserting it again into the committed workspace changes nothing.
        let again = insert(&c, &committed, &rom, "nestest.nes").unwrap();
        assert!(again.definitions.is_empty());
    }

    #[test]
    fn mmc3_gets_its_banks_and_masks_and_nrom_is_emptied() {
        let ws = nes();
        let c = console(&ws);
        let mut lib = library(&ws);
        let file = image(4, 16, 16, 1); // 256 KiB PRG, 128 KiB CHR
        let rom = parse(&file).unwrap();
        assert_eq!(rom.mapper, 4);
        let ins = insert(&c, &lib, &rom, "big.nes").unwrap();
        let mmc3 = by_name(&lib, "cart_mmc3");
        assert_eq!(ins.plug, mmc3.id);
        assert_eq!(ins.vertical, None, "MMC3 sets its own mirroring");
        assert_eq!(ins.definitions.len(), 2);
        apply(&mut lib, &ins);
        let mmc3_new = by_name(&lib, "cart_mmc3");
        assert_eq!(mmc3_new.revision, mmc3.revision + 1);
        let (prg, chr) = memories(&mmc3_new);
        assert_eq!(prg, words(&file[16..16 + 262144]));
        assert_eq!(chr, words(&file[16 + 262144..]));
        // cartridge.py: prg_len // 8192 - 1, max(chr_len // 1024, 1) - 1.
        assert_eq!(constant(&mmc3_new, "prg_mask"), 31);
        assert_eq!(constant(&mmc3_new, "chr_mask"), 127);
        let (prg, chr) = memories(&by_name(&lib, "cart_nrom"));
        assert!(prg.is_empty() && chr.is_empty());

        // 512 KiB of PRG and CHR RAM (no CHR ROM).
        let rom = parse(&image(4, 32, 0, 0)).unwrap();
        let ins = insert(&c, &lib, &rom, "ram.nes").unwrap();
        apply(&mut lib, &ins);
        let mmc3_new = by_name(&lib, "cart_mmc3");
        assert_eq!(constant(&mmc3_new, "prg_mask"), 63);
        // Eight 1 KiB banks of CHR RAM (a mask of 0 would make them one).
        assert_eq!(constant(&mmc3_new, "chr_mask"), 7);
        assert!(memories(&mmc3_new).1.is_empty());
    }

    #[test]
    fn nrom_mirrors_16k_and_takes_mirroring_from_flags_6() {
        let ws = nes();
        let c = console(&ws);
        let lib = library(&ws);
        let file = image(0, 1, 1, 1);
        let rom = parse(&file).unwrap();
        assert!(rom.vertical);
        let ins = insert(&c, &lib, &rom, "v.nes").unwrap();
        assert_eq!(ins.vertical, Some(true));
        let nrom = ins
            .definitions
            .iter()
            .find(|d| d.name == "cart_nrom")
            .unwrap();
        let (prg, chr) = memories(nrom);
        let bank = words(&file[16..16 + 16384]);
        assert_eq!(prg[..16384], bank[..]);
        assert_eq!(prg[16384..], bank[..]);
        assert_eq!(chr, words(&file[16 + 16384..]));
        // 32 KiB goes in as it is.
        let file = image(0, 2, 1, 0);
        let ins = insert(&c, &lib, &parse(&file).unwrap(), "w.nes").unwrap();
        let nrom = ins
            .definitions
            .iter()
            .find(|d| d.name == "cart_nrom")
            .unwrap();
        assert_eq!(memories(nrom).0, words(&file[16..16 + 32768]));
    }

    #[test]
    fn bad_files_and_mappers_are_refused_with_a_reason() {
        let ws = nes();
        let c = console(&ws);
        let lib = library(&ws);
        assert!(
            parse(b"PK\x03\x04 a zip")
                .unwrap_err()
                .contains("not an iNES")
        );
        assert!(parse(b"NES\x1a").unwrap_err().contains("not an iNES"));
        let mut short = image(0, 1, 1, 0);
        short.truncate(1000);
        assert!(parse(&short).unwrap_err().contains("1000 bytes"));
        assert!(parse(&image(0, 0, 1, 0)).unwrap_err().contains("no PRG"));
        // Mapper 1 (MMC1): no cartridge.
        let mmc1 = parse(&image(1, 2, 1, 0)).unwrap();
        let err = insert(&c, &lib, &mmc1, "zelda.nes").unwrap_err();
        assert!(err.contains("mapper 1"), "{err}");
        assert!(err.contains("0 (cart_nrom) and 4 (cart_mmc3)"), "{err}");
        // Flags 7's high nibble is the mapper's high nibble.
        let mut high = image(0, 1, 1, 0);
        high[7] = 0x40;
        assert_eq!(parse(&high).unwrap().mapper, 0x40);
        // NROM sizes.
        let err = insert(&c, &lib, &parse(&image(0, 4, 1, 0)).unwrap(), "x.nes").unwrap_err();
        assert!(err.contains("NROM is 16 or 32 KiB"), "{err}");
        let err = insert(&c, &lib, &parse(&image(0, 1, 2, 0)).unwrap(), "x.nes").unwrap_err();
        assert!(err.contains("at most 8 KiB of CHR"), "{err}");
        // A workspace without the MMC3 chip (as a saved copy would be).
        let mut only_nrom = c.clone();
        only_nrom.carts.retain(|(m, _)| *m == 0);
        let err = insert(
            &only_nrom,
            &lib,
            &parse(&image(4, 2, 1, 0)).unwrap(),
            "y.nes",
        )
        .unwrap_err();
        assert!(err.contains("cart_mmc3"), "{err}");
    }

    #[test]
    fn a_trainer_is_skipped() {
        let mut file = image(0, 1, 1, 0);
        file[6] |= 0x04;
        let body = file.split_off(HEADER_LEN);
        file.extend(std::iter::repeat_n(0xEE, TRAINER_LEN));
        file.extend(&body);
        let rom = parse(&file).unwrap();
        assert_eq!(rom.prg, body[..PRG_UNIT]);
        assert_eq!(rom.chr, body[PRG_UNIT..]);
    }

    /// "DiskDude!" over bytes 7 to 15: flags 7 is text, the mapper is
    /// flags 6's alone (an MMC3 dump read as mapper 68 before).
    #[test]
    fn an_archaic_header_takes_the_mapper_from_flags_6() {
        let mut file = image(4, 2, 1, 0);
        file[7..HEADER_LEN].copy_from_slice(b"DiskDude!");
        assert_eq!(file[7] & 0xF0, 0x40);
        let rom = parse(&file).unwrap();
        assert_eq!(rom.mapper, 4);
        assert_eq!(rom.prg.len(), 2 * PRG_UNIT);
    }

    /// NES 2.0 keeps flags 7's mapper bits, whatever bytes 12 to 15 hold,
    /// and a mapper or size it extends past iNES is refused.
    #[test]
    fn a_nes_2_header_is_read_as_one() {
        let mut file = image(0, 1, 1, 0);
        file[7] |= 0x08;
        file[12] = 1;
        assert_eq!(parse(&file).unwrap().mapper, 0);
        file[6] |= 0x40;
        assert_eq!(parse(&file).unwrap().mapper, 4);
        file[9] = 0x01;
        assert!(parse(&file).unwrap_err().contains("NES 2.0"));
        file[9] = 0;
        file[8] = 0x01;
        assert!(parse(&file).unwrap_err().contains("NES 2.0"));
    }
}
