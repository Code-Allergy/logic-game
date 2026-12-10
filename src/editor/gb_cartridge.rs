//! Game Boy cartridges: a `.gb` ROM image put into the Game Boy workspace
//! (`gb/workspace`), as `gb/gen/cartridge.py insert` does outside the
//! game, with the same chips and the same refusals.
//!
//! The console's root circuit has a cartridge *slot* (the gate `cart`):
//! an instance of one of the cartridge chips `cart_rom` (32 KiB, no
//! mapper), `cart_mbc1`, `cart_mbc3` (without its clock) and `cart_mbc5`.
//! Each holds the image in `rom` (an 8-bit `Rom`; the MBC chips have 1 MiB
//! there and the next MiB in `rom_hi`) and its sizes in the one-word ROMs
//! `rom_mask` (ROM banks − 1) and `ram_mask` (8 KiB RAM banks − 1, or
//! [`NO_RAM`]).
//! Inserting a ROM:
//!
//! - checks the header (see [`parse`]): the Nintendo logo that every
//!   cartridge carries, the header checksum, a DMG-compatible game, the
//!   ROM size at $0148 against the file, the cartridge type at $0147 (the
//!   chip; MBC2, MMM01, HuC1 and the like are refused by name) and the
//!   RAM size at $0149 against the chip's RAM;
//! - empties every cartridge chip (a workspace holds one ROM image);
//! - fills the one for the type and sets its masks;
//! - and plugs it into the slot.
//!
//! The console is found by structure ([`find_console`]), as the NES one
//! is ([`super::cartridge::find_console`]); the editor applies the result
//! ([`super::romload`]), and the reset after it is the NES one's.

use std::ops::Range;
use std::sync::Arc;

use uuid::Uuid;

use super::cartridge::Insertion;
use crate::sim::{CircuitDocument, CircuitLibrary, GateKind};

/// Where the Nintendo logo sits in the header.
pub const LOGO: Range<usize> = 0x104..0x134;
/// The logo's FNV-1a hash (the logo itself is Nintendo's, so it is not
/// copied here; every cartridge carries it, and the boot ROM refuses one
/// without it).
const LOGO_FNV1A: u64 = 0x0E13_F858_5A99_F41F;
/// The header ends at $014F; the program starts at $0150.
pub const HEADER_END: usize = 0x150;
/// The bytes the header checksum at $014D covers.
const CHECKED: Range<usize> = 0x134..0x14D;
/// ROM comes in 16 KiB banks; 32 KiB at least.
pub const BANK: usize = 16 * 1024;
const MIB: usize = 1 << 20;

/// The cartridge chips, by name.
pub const CARTS: [&str; 4] = ["cart_rom", "cart_mbc1", "cart_mbc3", "cart_mbc5"];

/// The chip for the cartridge type at $0147, for the types that run.
pub fn chip_for(kind: u8) -> Option<&'static str> {
    Some(match kind {
        0x00 => "cart_rom",
        0x01..=0x03 => "cart_mbc1",
        0x0F..=0x13 => "cart_mbc3",
        0x19..=0x1E => "cart_mbc5",
        _ => return None,
    })
}

/// What a refused cartridge type is.
fn type_name(kind: u8) -> &'static str {
    match kind {
        0x05 => "MBC2",
        0x06 => "MBC2 with battery",
        0x08 => "ROM with RAM",
        0x09 => "ROM with RAM and battery",
        0x0B => "MMM01",
        0x0C => "MMM01 with RAM",
        0x0D => "MMM01 with RAM and battery",
        0x20 => "MBC6",
        0x22 => "MBC7",
        0xFC => "Pocket Camera",
        0xFD => "Bandai TAMA5",
        0xFE => "HuC3",
        0xFF => "HuC1",
        _ => "unknown",
    }
}

/// The MBC3 types with a real-time clock: they run, but the clock's
/// registers read $FF.
fn has_clock(kind: u8) -> bool {
    matches!(kind, 0x0F | 0x10)
}

/// The most ROM a chip holds.
fn rom_limit(chip: &str) -> usize {
    if chip == "cart_rom" {
        2 * BANK
    } else {
        2 * MIB
    }
}

/// The most 8 KiB RAM banks a chip has.
fn ram_limit(chip: &str) -> usize {
    match chip {
        "cart_rom" => 0,
        "cart_mbc5" => 16,
        _ => 4,
    }
}

/// 8 KiB RAM banks for the RAM size code at $0149 (2 KiB counts as one).
fn ram_banks(code: u8) -> Option<usize> {
    Some(match code {
        0 => 0,
        1 | 2 => 1,
        3 => 4,
        4 => 16,
        5 => 8,
        _ => return None,
    })
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xCBF2_9CE4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3)
    })
}

/// Whether `bytes` carry a Game Boy cartridge header (the Nintendo logo
/// at $0104).
pub fn is_gb(bytes: &[u8]) -> bool {
    bytes
        .get(LOGO)
        .is_some_and(|logo| fnv1a(logo) == LOGO_FNV1A)
}

/// The header checksum of `bytes` as the boot ROM computes it (`None`
/// for a file that ends before $014D).
pub fn header_checksum(bytes: &[u8]) -> Option<u8> {
    Some(
        bytes
            .get(CHECKED)?
            .iter()
            .fold(0u8, |x, &b| x.wrapping_sub(b).wrapping_sub(1)),
    )
}

/// A Game Boy ROM image whose header was checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GbRom {
    /// The title at $0134 (up to 16 characters, printable ASCII).
    pub title: String,
    /// The cartridge type at $0147.
    pub kind: u8,
    /// The chip that runs it.
    pub chip: &'static str,
    /// The image, as long as its header says.
    pub image: Vec<u8>,
    /// 16 KiB ROM banks and 8 KiB RAM banks.
    pub banks: usize,
    pub ram_banks: usize,
    /// What the player should know (loaded all the same).
    pub warnings: Vec<String>,
}

/// The title at $0134: printable ASCII up to the first other byte
/// (empty for a file that ends before it).
fn title(bytes: &[u8]) -> String {
    bytes
        .get(0x134..0x144)
        .unwrap_or_default()
        .iter()
        .take_while(|b| b.is_ascii_graphic() || **b == b' ')
        .map(|&b| char::from(b))
        .collect::<String>()
        .trim()
        .to_string()
}

/// Read and check a `.gb` image (see the module docs). Errors say what
/// is wrong and, for a cartridge type, which ones there are chips for.
pub fn parse(bytes: &[u8]) -> Result<GbRom, String> {
    if !is_gb(bytes) {
        return Err(
            "not a Game Boy ROM (it has no cartridge header: the Nintendo logo is not at $0104)"
                .into(),
        );
    }
    // The whole header ($0100-$014F) before any field of it is read: a
    // file can carry the logo and end inside the header.
    if bytes.len() < HEADER_END {
        return Err(format!(
            "not a Game Boy ROM (the file is {} bytes and ends inside the cartridge header, \
             $0100-$014F: it is cut short)",
            bytes.len()
        ));
    }
    let sum = header_checksum(bytes).unwrap_or_default();
    if sum != bytes[0x14D] {
        return Err(format!(
            "the header checksum is ${:02X}, but the header adds up to ${sum:02X}: the file is \
             damaged (a Game Boy would not start it)",
            bytes[0x14D]
        ));
    }
    if bytes[0x143] == 0xC0 {
        return Err(
            "it is a Game Boy Color game (only for the Color), and this is the original \
                    Game Boy"
                .into(),
        );
    }
    let code = bytes[0x148];
    if code > 8 {
        return Err(format!("unknown ROM size code ${code:02X} in the header"));
    }
    let size = (2 * BANK) << code;
    if bytes.len() < size {
        return Err(format!(
            "the header says {} KiB of ROM, but the file is {} KiB: it is cut short",
            size / 1024,
            bytes.len() / 1024
        ));
    }
    let mut warnings = Vec::new();
    if bytes.len() > size {
        warnings.push(format!(
            "the file has {} bytes past the {} KiB its header says, left out",
            bytes.len() - size,
            size / 1024
        ));
    }
    let kind = bytes[0x147];
    let Some(chip) = chip_for(kind) else {
        return Err(format!(
            "cartridge type ${kind:02X} ({}) is not supported: there are chips for ROM only \
             ($00), MBC1 ($01-$03), MBC3 ($0F-$13) and MBC5 ($19-$1E)",
            type_name(kind)
        ));
    };
    let limit = rom_limit(chip);
    if size > limit {
        return Err(format!(
            "{chip} holds at most {} KiB of ROM; this one has {} KiB",
            limit / 1024,
            size / 1024
        ));
    }
    let Some(ram) = ram_banks(bytes[0x149]) else {
        return Err(format!(
            "unknown RAM size code ${:02X} in the header",
            bytes[0x149]
        ));
    };
    // A ROM-only cartridge has no RAM, whatever its size byte says.
    let ram = if chip == "cart_rom" { 0 } else { ram };
    if ram > ram_limit(chip) {
        return Err(format!(
            "the header asks for {} KiB of RAM; {chip} has {} KiB",
            ram * 8,
            ram_limit(chip) * 8
        ));
    }
    if has_clock(kind) {
        warnings.push(
            "this cartridge has a real-time clock, which cart_mbc3 lacks: its registers read $FF"
                .into(),
        );
    }
    Ok(GbRom {
        title: title(bytes),
        kind,
        chip,
        image: bytes[..size].to_vec(),
        banks: size / BANK,
        ram_banks: ram,
        warnings,
    })
}

fn node<'a>(doc: &'a CircuitDocument, label: &str) -> Option<&'a GateKind> {
    doc.nodes
        .iter()
        .find(|n| n.label.as_deref() == Some(label))
        .map(|n| &n.kind)
}

/// Whether `doc` is a cartridge chip, and which: its name is one of
/// [`CARTS`] and it has the memories that hold an image (with room for
/// the largest its chip takes) and the two masks.
pub fn cart_chip(doc: &CircuitDocument) -> Option<&'static str> {
    let &chip = CARTS.iter().find(|n| **n == doc.name)?;
    let rom_ok = |label: &str, len: usize| {
        matches!(node(doc, label),
            Some(GateKind::Rom { addr_bits, w: 8, .. }) if (1usize << (*addr_bits).min(40)) >= len)
    };
    let image_ok = if chip == "cart_rom" {
        rom_ok("rom", 2 * BANK)
    } else {
        rom_ok("rom", MIB) && rom_ok("rom_hi", MIB)
    };
    (image_ok && rom_ok("rom_mask", 1) && rom_ok("ram_mask", 1)).then_some(chip)
}

/// The Game Boy in an open workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GbConsole {
    /// The root gate that is the cartridge slot.
    pub slot: Uuid,
    /// The definition plugged into it.
    pub plugged: Uuid,
    /// The cartridge chips the library has.
    pub carts: Vec<(&'static str, Uuid)>,
}

fn rom_bytes(doc: &CircuitDocument, label: &str) -> Vec<u8> {
    match node(doc, label) {
        Some(GateKind::Rom { contents, .. }) => contents.iter().map(|&w| w as u8).collect(),
        _ => Vec::new(),
    }
}

impl GbConsole {
    /// Whether the plugged-in cartridge holds no ROM (or there is none).
    pub fn is_empty(&self, library: &CircuitLibrary) -> bool {
        library.get(self.plugged).is_none_or(|doc| {
            rom_bytes(doc, "rom").is_empty() && rom_bytes(doc, "rom_hi").is_empty()
        })
    }

    /// A line for the player: which chip is in, the game's title and how
    /// much ROM it holds.
    pub fn describe(&self, library: &CircuitLibrary) -> String {
        let Some(doc) = library.get(self.plugged) else {
            return "No cartridge".into();
        };
        let mut rom = rom_bytes(doc, "rom");
        rom.extend(rom_bytes(doc, "rom_hi"));
        if rom.is_empty() {
            return format!("{} (empty)", doc.name);
        }
        let name = if rom.len() >= HEADER_END {
            title(&rom)
        } else {
            String::new()
        };
        let kib = rom.len() / 1024;
        if name.is_empty() {
            format!("{}: {kib} KiB ROM", doc.name)
        } else {
            format!("{}: \"{name}\", {kib} KiB ROM", doc.name)
        }
    }
}

/// Find the Game Boy among the root circuit's gates (`(id, kind,
/// label)`): a gate instancing a cartridge chip is the slot (the one
/// labelled `cart` if there are several). `None` when there is no slot.
pub fn find_console<'a>(
    root: impl IntoIterator<Item = (Uuid, &'a GateKind, &'a str)>,
    library: &CircuitLibrary,
) -> Option<GbConsole> {
    let mut carts: Vec<(&'static str, Uuid)> = library
        .definitions
        .iter()
        .filter_map(|(id, doc)| cart_chip(doc).map(|c| (c, *id)))
        .collect();
    carts.sort();
    let mut slot = None;
    for (id, kind, label) in root {
        if let GateKind::SubCircuit { definition } = kind
            && carts.iter().any(|(_, c)| c == definition)
            && (slot.is_none() || label == "cart")
        {
            slot = Some((id, *definition));
        }
    }
    let (slot, plugged) = slot?;
    // One chip per name: the plugged-in one, else the first by id.
    let mut chosen: Vec<(&'static str, Uuid)> = Vec::new();
    for &(chip, id) in &carts {
        match chosen.iter_mut().find(|(have, _)| *have == chip) {
            Some(entry) if id == plugged => entry.1 = id,
            Some(_) => {}
            None => chosen.push((chip, id)),
        }
    }
    Some(GbConsole {
        slot,
        plugged,
        carts: chosen,
    })
}

fn set_rom(doc: &mut CircuitDocument, label: &str, words: Vec<u64>) {
    for n in &mut doc.nodes {
        if n.label.as_deref() == Some(label)
            && let GateKind::Rom { contents, .. } = &mut n.kind
        {
            *contents = words;
            return;
        }
    }
}

/// `ram_mask` for a cartridge without RAM: bit 7, which the mappers
/// (`gb/rtl/mbc.v`) read as "no RAM", so $A000-$BFFF answers $FF even
/// when the program enables RAM.
const NO_RAM: u64 = 0x80;

/// `ram_mask` for `banks` 8 KiB RAM banks (as `cartridge.py`'s `ram_mask`).
fn ram_mask(banks: usize) -> u64 {
    if banks == 0 { NO_RAM } else { banks as u64 - 1 }
}

fn words(bytes: &[u8]) -> Vec<u64> {
    bytes.iter().map(|&b| u64::from(b)).collect()
}

/// Plan inserting `rom` (from a file called `name`) into `console`: the
/// changed chips, the one to plug in, and what to tell the player.
pub fn insert(
    console: &GbConsole,
    library: &CircuitLibrary,
    rom: &GbRom,
    name: &str,
) -> Result<Insertion, String> {
    let Some(&(_, target)) = console.carts.iter().find(|(c, _)| *c == rom.chip) else {
        return Err(format!(
            "{name} needs the {} cartridge, which this workspace does not have (a workspace \
             saved by the game keeps only the plugged-in cartridge; `gb/gen/cartridge.py \
             install` puts them all back)",
            rom.chip
        ));
    };
    let mut definitions = Vec::new();
    for &(_, id) in &console.carts {
        let Some(old) = library.get(id) else { continue };
        let mut doc = (**old).clone();
        // `cartridge.py`'s empty cartridge: no image, one bank of each.
        let (lo, hi, rom_mask, ram_mask) = if id == target {
            let split = rom.image.len().min(MIB);
            (
                words(&rom.image[..split]),
                words(&rom.image[split..]),
                rom.banks as u64 - 1,
                ram_mask(rom.ram_banks),
            )
        } else {
            (Vec::new(), Vec::new(), 1, 0)
        };
        set_rom(&mut doc, "rom", lo);
        set_rom(&mut doc, "rom_hi", hi);
        set_rom(&mut doc, "rom_mask", vec![rom_mask]);
        set_rom(&mut doc, "ram_mask", vec![ram_mask]);
        if !old.same_content(&doc) {
            doc.revision = old.revision + 1;
            definitions.push(Arc::new(doc));
        }
    }
    let title = if rom.title.is_empty() {
        String::new()
    } else {
        format!("\"{}\", ", rom.title)
    };
    let mut summary = format!(
        "Inserted {name}: {title}type ${:02X}, {} KiB ROM ({} banks), {} KiB RAM, in {}.",
        rom.kind,
        rom.image.len() / 1024,
        rom.banks,
        rom.ram_banks * 8,
        rom.chip
    );
    for w in &rom.warnings {
        summary.push_str(&format!(" Note: {w}."));
    }
    Ok(Insertion {
        definitions,
        plug: target,
        vertical: None,
        summary,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::workspace::parse_workspace_text;
    use crate::sim::WorkspaceDocument;

    /// The committed Game Boy workspace: Libbet in `cart_rom`, put there
    /// by `cartridge.py strip --rom libbet.gb`.
    fn gb() -> WorkspaceDocument {
        parse_workspace_text("gb", include_str!("../../gb/workspace/manifest.json"))
            .expect("the Game Boy workspace loads")
    }

    fn library(ws: &WorkspaceDocument) -> CircuitLibrary {
        CircuitLibrary {
            definitions: ws.definitions.clone(),
        }
    }

    fn console(ws: &WorkspaceDocument) -> GbConsole {
        let root = ws
            .root
            .nodes
            .iter()
            .map(|n| (n.id, &n.kind, n.label.as_deref().unwrap_or_default()));
        find_console(root, &library(ws)).expect("the Game Boy is found")
    }

    fn by_name(lib: &CircuitLibrary, name: &str) -> Arc<CircuitDocument> {
        lib.definitions
            .values()
            .find(|d| d.name == name)
            .cloned()
            .unwrap()
    }

    fn rom_words(doc: &CircuitDocument, label: &str) -> Vec<u64> {
        match node(doc, label) {
            Some(GateKind::Rom { contents, .. }) => contents.clone(),
            _ => panic!("no {label}"),
        }
    }

    /// Libbet, from the committed workspace.
    fn libbet() -> Vec<u8> {
        let ws = gb();
        rom_bytes(&by_name(&library(&ws), "cart_rom"), "rom")
    }

    /// A ROM image with Libbet's header (logo included), of type `kind`,
    /// ROM size code `size` and RAM size code `ram`, `len` bytes long,
    /// with its checksum fixed.
    fn image(kind: u8, size: u8, ram: u8, len: usize) -> Vec<u8> {
        let mut rom: Vec<u8> = (0..len).map(|i| (i * 7 + i / BANK) as u8).collect();
        rom[..HEADER_END].copy_from_slice(&libbet()[..HEADER_END]);
        rom[0x147] = kind;
        rom[0x148] = size;
        rom[0x149] = ram;
        rom[0x14D] = header_checksum(&rom).unwrap();
        rom
    }

    #[test]
    fn the_game_boy_is_found_by_its_cartridge_slot() {
        let ws = gb();
        let c = console(&ws);
        let lib = library(&ws);
        assert_eq!(c.carts.len(), 4);
        assert_eq!(c.plugged, by_name(&lib, "cart_rom").id);
        let slot = ws.root.nodes.iter().find(|n| n.id == c.slot).unwrap();
        assert_eq!(slot.label.as_deref(), Some("cart"));
        assert_eq!(c.describe(&lib), "cart_rom: \"LIBBET\", 32 KiB ROM");
        // The NES console is not a Game Boy, nor the reverse.
        let nes =
            parse_workspace_text("nes", include_str!("../../nes/workspace/manifest.json")).unwrap();
        let root = nes
            .root
            .nodes
            .iter()
            .map(|n| (n.id, &n.kind, n.label.as_deref().unwrap_or_default()));
        assert_eq!(find_console(root, &library(&nes)), None);
        let root = ws
            .root
            .nodes
            .iter()
            .map(|n| (n.id, &n.kind, n.label.as_deref().unwrap_or_default()));
        assert_eq!(super::super::cartridge::find_console(root, &lib), None);
        // A circuit called cart_rom without its ROM is not a chip.
        let mut fake = (*by_name(&lib, "cart_rom")).clone();
        fake.nodes.retain(|n| n.label.as_deref() != Some("rom"));
        assert_eq!(cart_chip(&fake), None);
    }

    #[test]
    fn libbets_header_is_recognised() {
        let rom = libbet();
        assert!(is_gb(&rom));
        let parsed = parse(&rom).unwrap();
        assert_eq!(parsed.title, "LIBBET");
        assert_eq!((parsed.kind, parsed.chip), (0, "cart_rom"));
        assert_eq!((parsed.banks, parsed.ram_banks), (2, 0));
        assert!(parsed.warnings.is_empty());
        assert_eq!(parsed.image, rom);
    }

    /// Libbet, inserted into emptied cartridges, gives back exactly what
    /// cartridge.py wrote; inserted again, nothing changes.
    #[test]
    fn libbet_goes_in_as_cartridge_py_puts_it() {
        let ws = gb();
        let committed = library(&ws);
        let c = console(&ws);
        // `cartridge.py strip`: every cartridge empty.
        let mut lib = library(&ws);
        for &(_, id) in &c.carts {
            let mut doc = (**lib.get(id).unwrap()).clone();
            set_rom(&mut doc, "rom", Vec::new());
            set_rom(&mut doc, "rom_hi", Vec::new());
            set_rom(&mut doc, "rom_mask", vec![1]);
            set_rom(&mut doc, "ram_mask", vec![0]);
            lib.replace(Arc::new(doc));
        }
        let rom = parse(&libbet()).unwrap();
        let ins = insert(&c, &lib, &rom, "libbet.gb").unwrap();
        assert_eq!(ins.plug, c.plugged);
        assert_eq!(ins.vertical, None);
        assert_eq!(
            ins.summary,
            "Inserted libbet.gb: \"LIBBET\", type $00, 32 KiB ROM (2 banks), 0 KiB RAM, in \
             cart_rom."
        );
        for d in &ins.definitions {
            lib.replace(Arc::clone(d));
        }
        for name in CARTS {
            let (got, want) = (by_name(&lib, name), by_name(&committed, name));
            assert!(
                got.same_content(&want),
                "{name} differs from cartridge.py's"
            );
        }
        let again = insert(&c, &committed, &rom, "libbet.gb").unwrap();
        assert!(again.definitions.is_empty());
    }

    /// An MBC5 image of 2 MiB: the first MiB in `rom`, the second in
    /// `rom_hi`, 127 for the bank mask and 16 RAM banks; `cart_rom` (and
    /// the others) emptied.
    #[test]
    fn a_big_mbc5_rom_fills_both_halves_and_sets_the_masks() {
        let ws = gb();
        let c = console(&ws);
        let mut lib = library(&ws);
        let file = image(0x1B, 6, 4, 2 * MIB);
        let rom = parse(&file).unwrap();
        assert_eq!((rom.chip, rom.banks, rom.ram_banks), ("cart_mbc5", 128, 16));
        let ins = insert(&c, &lib, &rom, "big.gb").unwrap();
        let mbc5 = by_name(&lib, "cart_mbc5");
        assert_eq!(ins.plug, mbc5.id);
        for d in &ins.definitions {
            lib.replace(Arc::clone(d));
        }
        let new = by_name(&lib, "cart_mbc5");
        assert_eq!(new.revision, mbc5.revision + 1);
        assert_eq!(rom_words(&new, "rom"), words(&file[..MIB]));
        assert_eq!(rom_words(&new, "rom_hi"), words(&file[MIB..]));
        assert_eq!(rom_words(&new, "rom_mask"), vec![127]);
        assert_eq!(rom_words(&new, "ram_mask"), vec![15]);
        let old = by_name(&lib, "cart_rom");
        assert!(rom_words(&old, "rom").is_empty());
        assert_eq!(rom_words(&old, "rom_mask"), vec![1]);
        assert!(
            ins.summary
                .contains("2048 KiB ROM (128 banks), 128 KiB RAM, in cart_mbc5")
        );

        // MBC1, 64 KiB, 8 KiB of RAM; MBC3 with a clock warns.
        let rom = parse(&image(0x03, 1, 2, 4 * BANK)).unwrap();
        let ins = insert(&c, &lib, &rom, "m1.gb").unwrap();
        let mbc1 = ins
            .definitions
            .iter()
            .find(|d| d.name == "cart_mbc1")
            .unwrap();
        assert_eq!(rom_words(mbc1, "rom_mask"), vec![3]);
        assert_eq!(rom_words(mbc1, "ram_mask"), vec![0]);
        // No RAM: bit 7.
        let rom = parse(&image(0x01, 1, 0, 4 * BANK)).unwrap();
        let ins = insert(&c, &lib, &rom, "none.gb").unwrap();
        let mbc1 = ins
            .definitions
            .iter()
            .find(|d| d.name == "cart_mbc1")
            .unwrap();
        assert_eq!(rom_words(mbc1, "ram_mask"), vec![NO_RAM]);
        assert!(rom_words(mbc1, "rom_hi").is_empty());
        let rom = parse(&image(0x10, 2, 3, 8 * BANK)).unwrap();
        assert_eq!(rom.chip, "cart_mbc3");
        let ins = insert(&c, &lib, &rom, "clock.gb").unwrap();
        assert!(ins.summary.contains("real-time clock"), "{}", ins.summary);
    }

    /// A mapper cartridge whose header has no RAM answers $FF at $A000
    /// with RAM enabled, and keeps nothing written there; with one bank,
    /// the byte is kept.
    #[cfg(feature = "mcp")]
    #[test]
    fn a_cartridge_without_ram_reads_ff_where_the_ram_would_be() {
        use crate::mcp::batch::Place;
        use crate::mcp::rig::Rig;
        use crate::mcp::run::{self, RunState};

        let ws = gb();
        let c = console(&ws);
        let lib = library(&ws);
        for (kind, ram, mapper) in [
            (0x01, 0, "cart_mbc1"),
            (0x03, 2, "cart_mbc1"),
            (0x11, 0, "cart_mbc3"),
            (0x13, 2, "cart_mbc3"),
            (0x19, 0, "cart_mbc5"),
            (0x1A, 2, "cart_mbc5"),
        ] {
            let rom = parse(&image(kind, 1, ram, 4 * BANK)).unwrap();
            let ins = insert(&c, &lib, &rom, "t.gb").unwrap();
            let cart = ins.definitions.iter().find(|d| d.name == mapper).unwrap();
            let mut chip = WorkspaceDocument::new((**cart).clone());
            chip.definitions = ws.definitions.clone();
            chip.definitions.remove(&cart.id);
            // Enable RAM ($0A to $0000), write $42 to $A000, read it back.
            let script = serde_json::json!({"steps": [
                {"set": {"res": 1}}, {"ticks": 1}, {"set": {"res": 0}},
                {"set": {"a": 0, "d": 10, "wr": 1}}, {"ticks": 1}, {"set": {"wr": 0}},
                {"set": {"a": 0xA000, "d": 0x42, "wr": 1}}, {"ticks": 1},
                {"set": {"wr": 0, "d": 0}}, {"ticks": 1},
                {"expect": {"q": if ram == 0 { 0xFF } else { 0x42 }}}
            ]});
            let serde_json::Value::Object(script) = script else {
                unreachable!()
            };
            let mut state = RunState::new(Rig::build(&chip, Place::Root).unwrap());
            let out = run::run(&mut state, &script).unwrap();
            assert!(!out.failed, "{mapper} with RAM code {ram}: {}", out.text);
        }
    }

    #[test]
    fn bad_files_and_cartridge_types_are_refused_with_a_reason() {
        let err = |bytes: &[u8]| parse(bytes).unwrap_err();
        // Not a Game Boy ROM: an iNES file, a short file, a broken logo.
        assert!(err(b"NES\x1a\x01\x01").contains("not a Game Boy ROM"));
        assert!(!is_gb(&[0; 0x100]));
        let mut logo = image(0, 0, 0, 2 * BANK);
        logo[0x110] ^= 1;
        assert!(err(&logo).contains("Nintendo logo"));
        // A damaged header.
        let mut sum = image(0, 0, 0, 2 * BANK);
        sum[0x14D] ^= 0x55;
        assert!(err(&sum).contains("header checksum"), "{}", err(&sum));
        // Game Boy Color only.
        let mut cgb = image(0, 0, 0, 2 * BANK);
        cgb[0x143] = 0xC0;
        cgb[0x14D] = header_checksum(&cgb).unwrap();
        assert!(err(&cgb).contains("Game Boy Color"));
        // Sizes: cut short, an unknown code, more than the chip holds.
        let e = err(&image(0x01, 2, 0, 4 * BANK));
        assert!(
            e.contains("128 KiB of ROM") && e.contains("cut short"),
            "{e}"
        );
        assert!(err(&image(0x01, 0x52, 0, 4 * BANK)).contains("ROM size code $52"));
        assert!(err(&image(0x00, 1, 0, 4 * BANK)).contains("cart_rom holds at most 32 KiB"));
        assert!(err(&image(0x19, 7, 0, 4 * MIB)).contains("at most 2048 KiB"));
        assert!(err(&image(0x01, 0, 4, 2 * BANK)).contains("128 KiB of RAM; cart_mbc1 has 32"));
        assert!(err(&image(0x01, 0, 9, 2 * BANK)).contains("RAM size code $09"));
        // Types without a chip, by name.
        for (kind, what) in [
            (0x05, "MBC2"),
            (0x08, "ROM with RAM"),
            (0x0B, "MMM01"),
            (0x22, "MBC7"),
            (0xFF, "HuC1"),
            (0x42, "unknown"),
        ] {
            let e = err(&image(kind, 0, 0, 2 * BANK));
            assert!(
                e.contains(&format!("${kind:02X} ({what}) is not supported")),
                "{e}"
            );
            assert!(e.contains("MBC5 ($19-$1E)"), "{e}");
        }
        // A file with the whole logo that ends inside the rest of the
        // header is refused, not read past its end.
        let whole = image(0, 0, 0, 2 * BANK);
        for end in [0x134, 0x140, 0x14D, 0x14E, 0x14F] {
            let cut = &whole[..end];
            assert!(is_gb(cut), "{end:#X}: the logo is whole");
            let e = err(cut);
            assert!(
                e.contains("not a Game Boy ROM") && e.contains("cut short"),
                "{end:#X}: {e}"
            );
            assert_eq!(header_checksum(cut).is_some(), end > 0x14C, "{end:#X}");
            assert_eq!(title(cut), if end >= 0x144 { "LIBBET" } else { "" });
        }
        // Ending inside the logo, or just after the header, is not a crash
        // either.
        assert!(err(&whole[..0x120]).contains("not a Game Boy ROM"));
        assert!(err(&whole[..HEADER_END]).contains("cut short"));

        // An over-long file loads its header's size, with a note.
        let mut long = image(0, 0, 0, 2 * BANK);
        long.extend([0xAA; 100]);
        let rom = parse(&long).unwrap();
        assert_eq!(rom.image.len(), 2 * BANK);
        assert!(rom.warnings[0].contains("100 bytes past"));
        // A workspace without the chip (as a saved copy would be).
        let ws = gb();
        let mut only_rom = console(&ws);
        only_rom.carts.retain(|(c, _)| *c == "cart_rom");
        let rom = parse(&image(0x01, 1, 0, 4 * BANK)).unwrap();
        let e = insert(&only_rom, &library(&ws), &rom, "m.gb").unwrap_err();
        assert!(e.contains("cart_mbc1") && e.contains("cartridge.py"), "{e}");
    }
}
