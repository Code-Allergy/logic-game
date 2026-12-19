# Generators of the `gb` workspace

The workspace is generated, never edited by hand: change the Verilog or a
script, rebuild (docs/gameboy-plan.md has the design).

```sh
cargo build --release --features mcp,jit --bin gatequest-mcp --example nes_suite
gb/gen/build.sh                 # needs yosys on PATH; writes gb/build/data/workspaces/gb
```

`build.sh` drives the MCP server through `mcp.py` (a small stdio client),
in its own data folder `gb/build/data` (never the player's workspaces),
and fails if any step fails:

| Step | Call | Makes |
|---|---|---|
| 1 | `workspace new gb` | an empty workspace |
| 2 | `import_rtl gb/build/gameboy.v` (top `gameboy`) | `sm83`, `gb_timer`, `gb_ppu`, `gb_ppu_decode`, `gb_obj_slot`, `gb_apu`, `gb_pulse`, `gb_wave`, `gb_noise`, `gameboy` (`gb/rtl/sm83.v`, `apu.v` and `gb.v`, concatenated) |
| 3 | `import_rtl gb/rtl/mbc.v`, three times | `gb_mbc1`, `gb_mbc3`, `gb_mbc5` |
| 4 | `edit gb/build/console.json` (`console.py`) | `cpu_tb`, `tb_div` (the timer's DIV write against the sound's frame sequencer, tested against the model) and `tb_apu` (the sound chip with a clock enable of its own, and the stored tests that compare it with `gb/model/apu.py`, written by `apu_tests.py`), the cartridges `cart_rom`, `cart_mbc1`, `cart_mbc3`, `cart_mbc5`, `serial_printer`, the test benches `tb_*`, and the root |
| 5 | `test` | every stored test (the interrupt-enable cases on `cpu_tb`) |
| 6 | `workspace save` | `gb/build/data/workspaces/gb/manifest.json` |

Yosys 0.71 is what the imports were made with (`pip install yowasp-yosys`
and a `yosys` link to `yowasp-yosys` works where there is no package).

## The committed workspace and cartridges

`gb/workspace/manifest.json` is the result of the steps above. `cartridge.py`
moves between it and a playable copy:

```sh
python3 gb/gen/cartridge.py install --into .gatequest/workspaces/gb   # then open "gb" in the game
python3 gb/gen/cartridge.py insert .gatequest/workspaces/gb game.gb
python3 gb/gen/cartridge.py strip gb/build/data/workspaces/gb --rom gb/roms/games/libbet.gb   # after a rebuild
```

`insert` picks the cartridge chip by the header's type byte and plugs it
into the root's `cart` slot (see the script's header for the steps). In
the game, the Library drawer's "Insert cartridge…" does the same.

Buttons while the simulation runs: arrows, X (A), Z (B), Enter (Start),
right Shift (Select).

## Other scripts

- `suite_configs.py`: one suite runner config per test program, under
  `gb/tests/` (see `gb/tests/README.md`).
- `apu_tests.py`: random register traffic through the Python model of the sound hardware (`gb/model/apu.py`), as stored tests of `tb_apu`.
- `acid2_expect.py`: the `dmg-acid2` reference picture as screen memory.
- `screen_png.py`: a stored screen memory to a PNG.
