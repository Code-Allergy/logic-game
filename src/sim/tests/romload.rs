//! Memory contents and cartridges from files (`crate::editor::romload`),
//! applied to a running simulation.

use super::*;
use crate::editor::romload::{CartridgeReset, FileTarget, PickedFile, PickedFiles, RomLoadPlugin};
use crate::sim::{AuthoringFeedback, CircuitLibrary, InputDrive, WorkspaceRevision};

fn hand(app: &mut App, target: FileTarget, name: &str, bytes: Vec<u8>) {
    app.world_mut()
        .resource_mut::<PickedFiles>()
        .0
        .push(PickedFile {
            target,
            name: name.into(),
            bytes: Ok(bytes),
        });
}

fn feedback(app: &App) -> String {
    app.world()
        .resource::<AuthoringFeedback>()
        .message
        .clone()
        .unwrap_or_default()
}

/// Update until `done` holds (or fail after a while).
fn until(app: &mut App, what: &str, mut done: impl FnMut(&mut App) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !done(app) {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        app.update();
    }
}

#[test]
fn a_rom_loaded_from_a_file_changes_a_running_simulation() {
    let mut app = app();
    app.add_plugins(RomLoadPlugin);
    let addr = create_gate(&mut app, GateKind::Input { w: 4 }, "addr");
    let rom = create_gate(
        &mut app,
        GateKind::Rom {
            addr_bits: 4,
            w: 16,
            contents: (0..16).collect(),
        },
        "rom",
    );
    let out = create_gate(&mut app, GateKind::Output { w: 16 }, "out");
    create_wire(&mut app, addr, 0, rom, 0);
    create_wire(&mut app, rom, 0, out, 0);
    set_input(&mut app, "addr", 2);
    app.world_mut()
        .resource_mut::<SimBridge>()
        .set_running(true);
    until(&mut app, "the old contents", |app| {
        value_at(app, "out") == 2 && app.world().resource::<SimBridge>().tick_count() > 3
    });
    let ticks = app.world().resource::<SimBridge>().tick_count();

    // A 16-bit ROM: two bytes a word, low byte first, after a 4-byte
    // header that is skipped.
    let mut file = vec![0xEE; 4];
    for w in [0x1111u16, 0x2222, 0xBEEF, 0x4444] {
        file.extend(w.to_le_bytes());
    }
    let gate = uuid(&app, rom);
    hand(
        &mut app,
        FileTarget::Memory { gate, skip: 4 },
        "prog.bin",
        file,
    );
    until(&mut app, "the new contents", |app| {
        value_at(app, "out") == 0xBEEF
    });
    // No reset: the count never goes back (a reset would restart it at 0),
    // and it goes on from where it was. The new design may show its output
    // before its first tick, so the count can still be the old one here.
    assert!(
        app.world().resource::<SimBridge>().tick_count() >= ticks,
        "the tick count was kept (no reset)"
    );
    until(&mut app, "it keeps running", |app| {
        app.world().resource::<SimBridge>().tick_count() > ticks
    });
    assert!(feedback(&app).starts_with("Loaded prog.bin into \"rom\": 4 words"));
    let kind = app.world().get::<GateType>(rom).unwrap().kind.clone();
    assert_eq!(
        kind,
        GateKind::Rom {
            addr_bits: 4,
            w: 16,
            contents: vec![0x1111, 0x2222, 0xBEEF, 0x4444],
        },
        "the part itself holds them, so they are saved"
    );
    assert!(app.world().resource::<WorkspaceRevision>().is_dirty());
    // Past the file: 0.
    set_input(&mut app, "addr", 5);
    until(&mut app, "a word past the file", |app| {
        value_at(app, "out") == 0
    });

    // A file dropped with no memory selected (headless: no selection) is
    // refused with a reason; so is a gate that is gone.
    hand(&mut app, FileTarget::Dropped, "x.bin", vec![1, 2, 3]);
    settle(&mut app);
    assert!(
        feedback(&app).contains("select a ROM"),
        "{}",
        feedback(&app)
    );
    hand(
        &mut app,
        FileTarget::Memory {
            gate: Uuid::new_v4(),
            skip: 0,
        },
        "y.bin",
        vec![1],
    );
    settle(&mut app);
    assert!(feedback(&app).contains("not in the open circuit"));
}

/// An iNES image with `prg_banks` × 16 KiB and `chr_banks` × 8 KiB of a
/// pattern.
fn ines(mapper: u8, prg_banks: u8, chr_banks: u8, vertical: bool) -> Vec<u8> {
    let mut rom = vec![
        b'N',
        b'E',
        b'S',
        0x1A,
        prg_banks,
        chr_banks,
        (mapper << 4) | u8::from(vertical),
        mapper & 0xF0,
    ];
    rom.resize(16, 0);
    rom.extend((0..usize::from(prg_banks) * 16384).map(|i| (i % 251) as u8));
    rom.extend((0..usize::from(chr_banks) * 8192).map(|i| (i % 241) as u8));
    rom
}

fn def_named(app: &App, name: &str) -> Arc<CircuitDocument> {
    app.world()
        .resource::<CircuitLibrary>()
        .definitions
        .values()
        .find(|d| d.name == name)
        .cloned()
        .unwrap_or_else(|| panic!("no {name}"))
}

fn slot_definition(app: &mut App) -> Uuid {
    let slot = gate(app, "cart");
    match app.world().get::<GateType>(slot).unwrap().kind {
        GateKind::SubCircuit { definition } => definition,
        _ => panic!("the slot is a chip"),
    }
}

#[test]
fn a_cartridge_goes_into_the_running_nes_and_resets_it() {
    let mut app = app();
    app.add_plugins(RomLoadPlugin);
    let ws = crate::editor::workspace::parse_workspace_text(
        "nes",
        include_str!("../../../nes/workspace/manifest.json"),
    )
    .unwrap();
    load(&mut app, ws);
    let nrom = def_named(&app, "cart_nrom");
    let mmc3 = def_named(&app, "cart_mmc3");
    assert_eq!(slot_definition(&mut app), nrom.id);
    run(&mut app, 20);
    assert!(app.world().resource::<SimBridge>().tick_count() >= 20);
    // It ships with an empty cartridge slot, and says what to do.
    assert!(
        feedback(&app).starts_with("Insert a cartridge (.nes) to play"),
        "{}",
        feedback(&app)
    );

    // MMC3: 256 KiB of PRG, 128 KiB of CHR.
    let file = ines(4, 16, 16, false);
    hand(&mut app, FileTarget::Cartridge, "big.nes", file.clone());
    settle(&mut app);
    assert!(
        feedback(&app)
            .starts_with("Inserted big.nes: mapper 4 (cart_mmc3), 256 KiB PRG, 128 KiB CHR."),
        "{}",
        feedback(&app)
    );
    assert_eq!(slot_definition(&mut app), mmc3.id);
    let new = def_named(&app, "cart_mmc3");
    assert_eq!(new.revision, mmc3.revision + 1);
    let prg = new
        .nodes
        .iter()
        .find_map(|n| match &n.kind {
            GateKind::Rom { contents, .. } => Some(contents.len()),
            _ => None,
        })
        .unwrap();
    assert_eq!(prg, 256 * 1024);
    // The reset waits for the engine to run the new design.
    until(&mut app, "the reset", |app| {
        *app.world().resource::<CartridgeReset>() == CartridgeReset::Idle
    });
    let bridge = app.world().resource::<SimBridge>();
    let running = app.world().resource::<SimDiagnostics>().running_revision;
    assert_eq!(running, Some(bridge.revision()), "runs the new cartridge");
    assert_eq!(bridge.tick_count(), 0, "and was reset");

    // Back to NROM, vertical mirroring: the root input follows.
    let vertical = gate(&mut app, "vertical");
    assert_eq!(app.world().get::<InputDrive>(vertical).unwrap().value, 0);
    hand(&mut app, FileTarget::Dropped, "v.nes", ines(0, 1, 1, true));
    settle(&mut app);
    assert_eq!(slot_definition(&mut app), nrom.id);
    assert_eq!(app.world().get::<InputDrive>(vertical).unwrap().value, 1);
    assert!(feedback(&app).contains("vertical mirroring"));

    // A Game Boy ROM is not an NES cartridge: nothing changes.
    hand(
        &mut app,
        FileTarget::Cartridge,
        "tetris.gb",
        gb_rom(0x00, 2),
    );
    settle(&mut app);
    assert!(
        feedback(&app).contains("is a Game Boy ROM, and the open workspace is the NES console"),
        "{}",
        feedback(&app)
    );
    assert_eq!(slot_definition(&mut app), nrom.id);

    // Mapper 1 has no cartridge: nothing changes.
    hand(
        &mut app,
        FileTarget::Cartridge,
        "zelda.nes",
        ines(1, 8, 0, false),
    );
    settle(&mut app);
    assert!(feedback(&app).contains("mapper 1"), "{}", feedback(&app));
    assert_eq!(slot_definition(&mut app), nrom.id);
}

/// A Game Boy ROM with Libbet's header (taken from the committed
/// workspace's `cart_rom`), of cartridge type `kind`, `banks` × 16 KiB,
/// with its size byte and checksum to match.
fn gb_rom(kind: u8, banks: usize) -> Vec<u8> {
    use crate::editor::gb_cartridge::{HEADER_END, header_checksum};
    let ws = crate::editor::workspace::parse_workspace_text(
        "gb",
        include_str!("../../../gb/workspace/manifest.json"),
    )
    .unwrap();
    let libbet: Vec<u8> = ws
        .definitions
        .values()
        .find(|d| d.name == "cart_rom")
        .and_then(|d| {
            d.nodes.iter().find_map(|n| match &n.kind {
                GateKind::Rom { contents, .. } if n.label.as_deref() == Some("rom") => {
                    Some(contents.iter().map(|&w| w as u8).collect())
                }
                _ => None,
            })
        })
        .unwrap();
    let mut rom: Vec<u8> = (0..banks * 16384).map(|i| (i % 253) as u8).collect();
    rom[..HEADER_END].copy_from_slice(&libbet[..HEADER_END]);
    rom[0x147] = kind;
    rom[0x148] = (banks / 2).trailing_zeros() as u8;
    rom[0x14D] = header_checksum(&rom).unwrap();
    rom
}

fn rom_len(doc: &CircuitDocument, label: &str) -> usize {
    doc.nodes
        .iter()
        .find_map(|n| match &n.kind {
            GateKind::Rom { contents, .. } if n.label.as_deref() == Some(label) => {
                Some(contents.len())
            }
            _ => None,
        })
        .unwrap()
}

#[test]
fn a_game_boy_rom_goes_into_the_running_game_boy_and_resets_it() {
    let mut app = app();
    app.add_plugins(RomLoadPlugin);
    let ws = crate::editor::workspace::parse_workspace_text(
        "gb",
        include_str!("../../../gb/workspace/manifest.json"),
    )
    .unwrap();
    load(&mut app, ws);
    run(&mut app, 2);
    assert!(
        !feedback(&app).contains("Insert a cartridge"),
        "Libbet is in: no hint ({})",
        feedback(&app)
    );
    let cart_rom = def_named(&app, "cart_rom");
    let mbc1 = def_named(&app, "cart_mbc1");
    assert_eq!(slot_definition(&mut app), cart_rom.id);
    run(&mut app, 20);
    assert!(app.world().resource::<SimBridge>().tick_count() >= 20);

    // MBC1, 128 KiB.
    let file = gb_rom(0x01, 8);
    hand(&mut app, FileTarget::Cartridge, "game.gb", file.clone());
    settle(&mut app);
    assert!(
        feedback(&app).starts_with(
            "Inserted game.gb: \"LIBBET\", type $01, 128 KiB ROM (8 banks), 0 KiB RAM, in \
             cart_mbc1."
        ),
        "{}",
        feedback(&app)
    );
    assert_eq!(slot_definition(&mut app), mbc1.id);
    let new = def_named(&app, "cart_mbc1");
    assert_eq!(new.revision, mbc1.revision + 1);
    assert_eq!(rom_len(&new, "rom"), file.len());
    assert_eq!(rom_len(&def_named(&app, "cart_rom"), "rom"), 0, "emptied");
    assert!(app.world().resource::<WorkspaceRevision>().is_dirty());
    until(&mut app, "the reset", |app| {
        *app.world().resource::<CartridgeReset>() == CartridgeReset::Idle
    });
    let bridge = app.world().resource::<SimBridge>();
    let running = app.world().resource::<SimDiagnostics>().running_revision;
    assert_eq!(running, Some(bridge.revision()), "runs the new cartridge");
    assert_eq!(bridge.tick_count(), 0, "and was reset");

    // A dropped .gb goes into the slot too: back to ROM only.
    hand(&mut app, FileTarget::Dropped, "small.gb", gb_rom(0x00, 2));
    settle(&mut app);
    assert_eq!(slot_definition(&mut app), cart_rom.id);
    assert_eq!(rom_len(&def_named(&app, "cart_mbc1"), "rom"), 0);

    // An NES cartridge in the Game Boy, an MBC2 game, a file that is no
    // ROM at all: refused, and the slot keeps its cartridge.
    for (name, bytes, says) in [
        (
            "smb.nes",
            ines(0, 2, 1, false),
            "is an NES cartridge (iNES)",
        ),
        ("mbc2.gb", gb_rom(0x05, 2), "$05 (MBC2) is not supported"),
        ("notes.txt", b"hello".to_vec(), "not a Game Boy ROM"),
    ] {
        hand(&mut app, FileTarget::Cartridge, name, bytes);
        settle(&mut app);
        assert!(feedback(&app).contains(says), "{name}: {}", feedback(&app));
        assert!(feedback(&app).starts_with(&format!("Cannot insert {name}")));
        assert_eq!(slot_definition(&mut app), cart_rom.id);
    }
}

/// A saved copy of the NES console keeps the cartridge that is not
/// plugged in. A save writes the definitions the root reaches, and only
/// the plugged-in cartridge is reached: the other one (the empty MMC3
/// board of the committed console, or NROM once an MMC3 game is in) was
/// dropped, and the copy could no longer take a game of that mapper.
#[test]
fn a_saved_copy_of_the_nes_keeps_the_cartridge_that_is_not_plugged_in() {
    use crate::editor::workspace::{read_workspace_in, save_workspace_in};
    let dir = temp_dir();
    let mut app = app();
    app.add_plugins(RomLoadPlugin);
    let ws = crate::editor::workspace::parse_workspace_text(
        "nes",
        include_str!("../../../nes/workspace/manifest.json"),
    )
    .unwrap();
    load(&mut app, ws.clone());
    let nrom = def_named(&app, "cart_nrom");
    let mmc3 = def_named(&app, "cart_mmc3");
    assert_eq!(slot_definition(&mut app), nrom.id);

    // NROM is plugged in: the copy has the empty MMC3 board too, as the
    // committed file does. (Of the other chips the root does not use, the
    // test benches and reference models, a save keeps none, as of any
    // workspace.)
    let saved = read_back(&mut app);
    assert_eq!(saved.definitions.get(&mmc3.id), Some(&mmc3));
    let library = CircuitLibrary {
        definitions: ws.definitions.clone(),
    };
    let mut want = library.reachable_from(&ws.root);
    assert!(!want.contains_key(&mmc3.id), "MMC3 is not plugged in");
    want.extend(library.reachable_from(&mmc3));
    want.insert(mmc3.id, Arc::clone(&mmc3));
    assert!(want.len() < ws.definitions.len());
    assert_eq!(
        saved.definitions, want,
        "what the root uses, and MMC3 with what it uses"
    );
    save_workspace_in(&dir, "nes copy", &saved).unwrap();
    let copy = read_workspace_in(&dir, "nes copy").unwrap();
    assert_eq!(copy, saved);

    // The copy, opened in a fresh game, takes an MMC3 game.
    let mut app = self::app();
    app.add_plugins(RomLoadPlugin);
    load(&mut app, copy);
    hand(
        &mut app,
        FileTarget::Cartridge,
        "big.nes",
        ines(4, 2, 1, false),
    );
    settle(&mut app);
    assert!(
        feedback(&app).starts_with("Inserted big.nes: mapper 4 (cart_mmc3)"),
        "{}",
        feedback(&app)
    );
    assert_eq!(slot_definition(&mut app), mmc3.id);

    // Now NROM is out (emptied): saved again, it is kept, and the copy of
    // the copy takes an NROM game.
    let saved = read_back(&mut app);
    let kept = saved
        .definitions
        .get(&nrom.id)
        .expect("the unplugged NROM board is saved");
    assert_eq!(kept.name, "cart_nrom");
    save_workspace_in(&dir, "nes copy", &saved).unwrap();
    let copy = read_workspace_in(&dir, "nes copy").unwrap();
    assert_eq!(copy, saved);
    let mut app = self::app();
    app.add_plugins(RomLoadPlugin);
    load(&mut app, copy);
    hand(&mut app, FileTarget::Dropped, "v.nes", ines(0, 1, 1, true));
    settle(&mut app);
    assert!(
        feedback(&app).starts_with("Inserted v.nes: mapper 0 (cart_nrom)"),
        "{}",
        feedback(&app)
    );
    assert_eq!(slot_definition(&mut app), nrom.id);
    std::fs::remove_dir_all(dir).ok();
}
