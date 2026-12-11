#!/usr/bin/env python3
"""The committed Game Boy workspace and its cartridges.

`gb/workspace/manifest.json` is the whole `gb` workspace (version 5, as
the editor saves it). The only ROM image in it is "Libbet and the Magic
Floor" by Damian Yerrick (zlib licence, 32 KiB), in `cart_rom`, plugged
in; the other cartridges are empty. No other ROM is ever committed. This
script moves between it and a playable copy.

    # A playable copy for the game (or the suite runner), then a ROM in it:
    python3 gb/gen/cartridge.py install [--into .gatequest/workspaces/gb]
    python3 gb/gen/cartridge.py insert .gatequest/workspaces/gb game.gb

    # After changing the workspace (a rebuild, MCP edits): update the
    # committed copy from a saved one, its cartridges emptied.
    python3 gb/gen/cartridge.py strip gb/build/data/workspaces/gb --rom gb/roms/games/libbet.gb

`insert` reads the cartridge header: the type at $0147 picks the chip
(`cart_rom`, `cart_mbc1`, `cart_mbc3` without its clock, `cart_mbc5`; any
other type, such as MBC2 or ROM with RAM, is refused, as is an image over
2 MiB or one that wants more RAM than the chip has), the
image goes into its `rom` (and `rom_hi` past 1 MiB; 2 MiB at most), and
the one-word ROMs `rom_mask` and `ram_mask` get the bank counts - 1 that
the sizes at $0148/$0149 give (`ram_mask` $80 for no RAM: the mapper then
answers $FF at $A000-$BFFF). The chip is plugged into the root's `cart`
slot and the other cartridges are emptied, so a workspace holds one ROM.
The game's own loader (`src/editor/gb_cartridge.rs`, "Insert cartridge…"
in the Library drawer) takes exactly these steps and refuses the same
types; keep the two in step.
"""

import argparse
import json
import os
import shutil
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
COMMITTED = os.path.normpath(os.path.join(HERE, "../workspace"))
# Header byte $0147 -> the cartridge chip, for the types that really run.
CART_OF = {0x00: "cart_rom",
           0x01: "cart_mbc1", 0x02: "cart_mbc1", 0x03: "cart_mbc1",
           0x0F: "cart_mbc3", 0x10: "cart_mbc3", 0x11: "cart_mbc3", 0x12: "cart_mbc3",
           0x13: "cart_mbc3",
           0x19: "cart_mbc5", 0x1A: "cart_mbc5", 0x1B: "cart_mbc5", 0x1C: "cart_mbc5",
           0x1D: "cart_mbc5", 0x1E: "cart_mbc5"}
# MBC3 with a real-time clock: runs, but the clock registers read $FF.
NO_CLOCK = {0x0F, 0x10}
# Types that are refused, by name. $08/$09 would need RAM that is always
# enabled, which `cart_rom` does not have (no known game uses them).
UNSUPPORTED = {0x05: "MBC2", 0x06: "MBC2 with battery",
               0x08: "ROM with RAM", 0x09: "ROM with RAM and battery",
               0x0B: "MMM01", 0x0C: "MMM01 with RAM", 0x0D: "MMM01 with RAM and battery",
               0x20: "MBC6", 0x22: "MBC7", 0xFC: "Pocket Camera", 0xFD: "Bandai TAMA5",
               0xFE: "HuC3", 0xFF: "HuC1"}
# The most 8 KiB RAM banks each chip has.
RAM_LIMIT = {"cart_rom": 0, "cart_mbc1": 4, "cart_mbc3": 4, "cart_mbc5": 16}
CARTS = ["cart_rom", "cart_mbc1", "cart_mbc3", "cart_mbc5"]
# Header byte $0149 -> 8 KiB RAM banks (0: no RAM; 2 KiB counts as one).
RAM_BANKS = {0: 0, 1: 1, 2: 1, 3: 4, 4: 16, 5: 8}
MIB = 1 << 20


def load(folder):
    with open(os.path.join(folder, "manifest.json")) as f:
        return json.load(f)


def save(folder, doc):
    os.makedirs(folder, exist_ok=True)
    path = os.path.join(folder, "manifest.json")
    tmp = path + ".tmp"
    with open(tmp, "w") as f:
        json.dump(doc, f, indent=2)
        f.write("\n")
    os.replace(tmp, path)


# The rate the committed workspace opens with: one dot a tick, the console's real time.
TICK_RATE = 4194304.0

def with_tick_rate(doc, hz):
    """`doc` with its `tick_rate` (docs/save-format.md, "Tick rate") set to
    `hz`, placed after `root` as the editor writes it."""
    out = {}
    for k, v in doc.items():
        if k != "tick_rate":
            out[k] = v
        if k == "root":
            out["tick_rate"] = hz
    return out


def circuit(doc, name):
    for c in doc["circuits"]:
        if c["name"] == name:
            return c
    raise SystemExit(f"the workspace has no circuit \"{name}\"")


def part(c, label, missing_ok=False):
    for n in c["nodes"]:
        if n.get("label") == label:
            return n
    if missing_ok:
        return None
    raise SystemExit(f"circuit \"{c['name']}\" has no part \"{label}\"")


def root(doc):
    return next(c for c in doc["circuits"] if c["id"] == doc["root"])


def empty_carts(doc):
    for cart in CARTS:
        c = circuit(doc, cart)
        for label in ("rom", "rom_hi"):
            p = part(c, label, missing_ok=True)
            if p:
                p["kind"]["contents"] = []
        part(c, "rom_mask")["kind"]["contents"] = [1]
        part(c, "ram_mask")["kind"]["contents"] = [0]


def strip(args):
    doc = load(args.workspace)
    empty_carts(doc)
    doc["name"] = "gb"
    root(doc)["name"] = "gb"
    doc = with_tick_rate(doc, TICK_RATE)
    save(COMMITTED, doc)
    print(f"wrote {COMMITTED}/manifest.json (cartridges empty)")
    if args.rom:
        args.workspace = COMMITTED
        insert(args)


def install(args):
    target = os.path.join(args.into, "manifest.json")
    if os.path.exists(target) and not args.force:
        raise SystemExit(f"{args.into} exists; pass --force to replace it (its .bak is kept)")
    if os.path.exists(target):
        shutil.copy(target, target + ".bak")
    save(args.into, load(COMMITTED))
    print(f"installed the committed workspace in {args.into} (Libbet in the slot; insert puts another ROM in)")


def plan(rom):
    """Which chip a ROM image goes into and its masks: (chip, ROM banks,
    RAM banks, warning or None). Raises ValueError, with the reason, for
    an image no chip can run."""
    if len(rom) < 0x8000 or len(rom) % 16384:
        raise ValueError("not a Game Boy ROM image (32 KiB or more, a multiple of 16 KiB)")
    kind = rom[0x147]
    if kind not in CART_OF:
        what = UNSUPPORTED.get(kind, "unknown")
        raise ValueError(f"cartridge type ${kind:02X} ({what}) is not supported: there are chips for "
                         "ROM only ($00), MBC1 ($01-$03), MBC3 ($0F-$13) and MBC5 ($19-$1E)")
    name = CART_OF[kind]
    limit = 32768 if name == "cart_rom" else 2 * MIB
    if len(rom) > limit:
        raise ValueError(f"{name} holds at most {limit // 1024} KiB of ROM; this image is "
                         f"{len(rom) // 1024} KiB")
    banks = len(rom) // 16384
    if banks & (banks - 1):
        raise ValueError(f"{banks} ROM banks is not a power of two: the bank mask cannot mirror it")
    if rom[0x149] not in RAM_BANKS:
        raise ValueError(f"unknown RAM size code ${rom[0x149]:02X} in the header")
    # (A ROM-only cartridge has no RAM, whatever its size byte says.)
    ram_banks = 0 if name == "cart_rom" else RAM_BANKS[rom[0x149]]
    if ram_banks > RAM_LIMIT[name]:
        raise ValueError(f"the header asks for {ram_banks * 8} KiB of RAM; {name} has "
                         f"{RAM_LIMIT[name] * 8} KiB")
    warning = None
    if kind in NO_CLOCK:
        warning = "this cartridge has a real-time clock, which cart_mbc3 lacks: its registers read $FF"
    return name, banks, ram_banks, warning


def ram_mask(ram_banks):
    """`ram_mask` for a cartridge with `ram_banks` 8 KiB banks: the count
    - 1, or $80 (bit 7, which the mappers read as "no RAM") for none."""
    return ram_banks - 1 if ram_banks else 0x80


def insert(args):
    rom = open(args.rom, "rb").read()
    try:
        name, banks, ram_banks, warning = plan(rom)
    except ValueError as e:
        raise SystemExit(f"{args.rom}: {e}")
    doc = load(args.workspace)
    empty_carts(doc)
    cart = circuit(doc, name)
    part(cart, "rom")["kind"]["contents"] = list(rom[:MIB])
    if len(rom) > MIB:
        part(cart, "rom_hi")["kind"]["contents"] = list(rom[MIB:])
    part(cart, "rom_mask")["kind"]["contents"] = [banks - 1]
    part(cart, "ram_mask")["kind"]["contents"] = [ram_mask(ram_banks)]
    part(root(doc), "cart")["kind"]["definition"] = cart["id"]
    save(args.workspace, doc)
    title = rom[0x134:0x144].split(b"\0")[0].decode("ascii", "replace")
    print(f"{os.path.basename(args.rom)}: \"{title}\", type ${rom[0x147]:02X}, {len(rom) // 1024} KiB ROM "
          f"({banks} banks), {ram_banks} RAM bank(s), in {name}")
    if warning:
        print(f"warning: {warning}")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("strip", help="update gb/workspace from a saved workspace, cartridges emptied")
    s.add_argument("workspace")
    s.add_argument("--rom", help="then insert this ROM into the committed copy (only one whose "
                                 "licence allows redistribution)")
    s.set_defaults(fn=strip)
    i = sub.add_parser("install", help="copy gb/workspace to a workspace folder")
    i.add_argument("--into", default=".gatequest/workspaces/gb")
    i.add_argument("--force", action="store_true")
    i.set_defaults(fn=install)
    r = sub.add_parser("insert", help="put a .gb ROM into a workspace's cartridge slot")
    r.add_argument("workspace")
    r.add_argument("rom")
    r.set_defaults(fn=insert)
    args = ap.parse_args()
    args.fn(args)


if __name__ == "__main__":
    sys.exit(main())
