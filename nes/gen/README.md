# Generators of the `nes` workspace

The workspace is generated, never edited by hand: change a script, rebuild.
`./build.sh` writes every request into `nes/build/` (gitignored output);
then, through the gatequest MCP server, on a new workspace named `nes`:

| Step | Call | Makes |
|---|---|---|
| 1 | `edit {"file": "nes/build/cells.json"}` | the gate-level cell library (`cells.py`) |
| 2 | `edit {"file": "nes/build/probes.json"}` | `probe_<cell>` wrappers with `compiled` pins (`probes.py`) |
| 3 | `import_rtl {"file": "nes/build/cpu6502_ref.v", "into": "open", "top": "cpu6502_ref"}` | the reference CPU, generated from `nes/model` (`verilog.py`) |
| 4 | `edit {"file": "nes/build/alu.json"}` | the gate-level ALU and its blocks (`alu.py`) |
| 5 | `edit {"file": "nes/build/cpu.json"}` | `cpu6502`: the reference with gate blocks swapped in (`cpu.py`) |
| 6 | `edit {"file": "nes/build/tb.json"}` | `cpu_tb`, `cpu_tb_gates` (`tb.py`) |
| 7 | `edit {"file": "nes/build/video.json"}` | `ppu_timing`, `nes_palette`, the `video_test` demo (`video.py`) |
| 8 | `import_rtl {"file": "nes/rtl/ppu_ref.v", "into": "open", "top": "ppu_ref"}` | the reference PPU (hand-written: `nes/rtl/ppu_ref.v`) |
| 9 | `import_rtl {"file": "nes/rtl/mmc3_ref.v", "into": "open", "top": "mmc3_ref"}` | the MMC3 mapper logic |
| 10 | `import_rtl {"file": "nes/rtl/dma_ref.v", "into": "open", "top": "dma_ref"}` | the DMA unit: OAM DMA and the DMC's sample fetches |
| 11 | `import_rtl {"file": "nes/rtl/apu_ref.v", "into": "open", "top": "apu_ref"}` | the APU (stage A: pulses, frame counter, $4015, mixer; `nes/model/apu.py` is its model) |
| 12 | `edit {"file": "nes/build/console.json"}` | the cartridges and the console in the root circuit, the APU and its Speaker in it (`console.py`) |

`python3 nes/gen/build_workspace.py` runs all twelve (and `build.sh`) into a
data folder (`.gatequest/build` by default) with the built `gatequest-mcp`.
It makes an equal workspace with new part ids, so the committed
`nes/workspace/manifest.json` is changed in place instead (below).

Then `test {}` (every stored test) and the suites in `nes/tests/`
(`cargo run --release --example nes_suite -- .gatequest/workspaces/nes nes/tests/harte_gates.json`).

A chip of the open workspace cannot be deleted or replaced yet, so a
changed chip means rebuilding from step 1 (or reopening the last save and
re-applying the steps after it). For the APU: `cartridge.py install` the
manifest as it was before the APU (`git show <commit before>:nes/workspace/manifest.json`)
and `python3 nes/gen/build_workspace.py --add-apu --data .gatequest`, which
imports `apu_ref.v` and applies `console.py --apu-patch` (the new parts and
wires of the root, and the four sinks it detaches); after changing
`apu_ref.v` do it again from that same starting manifest.

To watch a ROM in the game, give the saved cartridge memories its contents
(the run tool's `load` only affects one simulation; an `edit` `set` with
`load` changes the part itself). For nestest (16 KiB PRG, mirrored):

```json
{"ops": [
  {"set": [{"part": "prg_rom", "load": {"file": "nes/roms/other/nestest.nes", "skip": 16, "length": 16384, "at": 0}}]},
  {"set": [{"part": "prg_rom", "load": {"file": "nes/roms/other/nestest.nes", "skip": 16, "length": 16384, "at": 16384}}]},
  {"set": [{"part": "chr", "load": {"file": "nes/roms/other/nestest.nes", "skip": 16400, "length": 8192, "at": 0}}]}
]}
```

and set the root input `vertical` to the header's mirroring (flags 6 bit 0;
nestest is horizontal, 0).

## The committed workspace

`nes/workspace/manifest.json` is the whole `nes` workspace, the result of
the steps above plus everything since (the editor's version 5 file), with
both cartridges empty (no ROM is committed or shipped; the game asks
for one when the console opens). It is the
copy to trust: a game window that saves an older copy on exit cannot lose
work that is committed. `cartridge.py` moves between it and a playable
copy:

```sh
python3 nes/gen/cartridge.py install --into .gatequest/workspaces/nes   # then open "nes" in the game
python3 nes/gen/cartridge.py insert .gatequest/workspaces/nes nes/roms/smb3.nes
python3 nes/gen/cartridge.py strip .gatequest/workspaces/nes   # after changes
```

The game does what `insert` does too (`src/editor/cartridge.rs`): with
the NES console open, the Library drawer's "NES cartridge" section
inserts an iNES file (a typed path natively, a file picker in the web
build), or drop a `.nes` file on the window. It also sets `vertical` for
NROM and resets the console. A workspace saved by the game keeps both
cartridge chips, the one that is not plugged in too, so a saved copy
takes a game of either mapper. (Copies saved by older versions kept only
the plugged-in one; `install` one again to switch mappers in it.) The
`vertical` input is not saved: after reopening a copy with a vertically
mirrored NROM game, set it again or insert the game again.

`examples/nes_bench.rs` measures a workspace (interpreter, JIT, clock-phase
variants, tick fusion) and with `--compare` checks the JIT against the
interpreter.
