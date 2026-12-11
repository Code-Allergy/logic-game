# Game Boy test suites

Configs for the native suite runner (`docs/suite-runner.md`). The test
programs are not in the repository: `gb/tests/fetch.sh` downloads them
into `gb/roms/` (ignored by git).

```sh
gb/tests/fetch.sh
cargo build --release --features mcp,jit --bin gatequest-mcp --example nes_suite
gb/gen/build.sh                                  # writes gb/build/data/workspaces/gb
python3 gb/gen/acid2_expect.py gb/roms/suites/dmg-acid2/dmg-acid2-dmg.png gb/roms/acid2.bin
python3 gb/tests/run.py                          # everything; or name configs or folders
```

| Config | Suite | Licence | Checks |
|---|---|---|---|
| `sm83.json` | SingleStepTests `sm83` v1, 500 opcodes x 1000 cases, on `cpu_tb` | MIT | every M-cycle's address, data and direction; registers and RAM after |
| `blargg/*.json` | blargg `cpu_instrs` (11), `instr_timing`, `mem_timing` (3), `dmg_sound` (the 12 singles) | none stated; freely distributed | the serial output contains `Passed`; `dmg_sound` does not print on the serial port, it leaves its verdict in cartridge RAM (`$A000` is 0, `$DE $B0 $61` after it): the runner's `blargg` kind |
| `mooneye/<group>/*.json` | mooneye-test-suite `acceptance` and `emulator-only/mbc1`, `mbc5`, the programs for the DMG | MIT | the serial port sends 3, 5, 8, 13, 21, 34 |
| `acid2.json` | `dmg-acid2` | MIT | the screen equals the reference picture when the program reaches `LD B,B` |

The configs (but `sm83.json`) are written by `gb/gen/suite_configs.py`.
They run on the test benches `tb_mbc1` and `tb_mbc5` (the console with
that cartridge), so they do not depend on what is in the root's slot.

## Where it stands

| Group | Passed | Not passing |
|---|---|---|
| `sm83.json` | 500,000 of 500,000 | |
| `blargg` | 27 of 27 | (15 `cpu_instrs`, `instr_timing`, `mem_timing`, and the 12 `dmg_sound` singles: registers, length counter, trigger, sweep and its details, overflow on trigger, length/sweep sync, length during power, wave read, trigger and write while on, registers after power) |
| `acid2.json` | pixel-exact | |
| `mooneye/timer` | 13 of 13 | |
| `mooneye/interrupts` | 1 of 1 | |
| `mooneye/oam_dma` | 3 of 3 | |
| `mooneye/instr` | 1 of 1 | |
| `mooneye/cpu` (the top of `acceptance`) | 30 of 32 | `boot_div`, `boot_hwio`: the state Nintendo's boot ROM leaves after its two seconds; ours takes 44 M-cycles |
| `mooneye/mbc1` | 12 of 13 | `multicart_rom_8Mb`: another board (MBC1M) |
| `mooneye/mbc5` | 6 of 6 | (`rom_32Mb`, `rom_64Mb` have no config: over the cartridge chips' 2 MiB) |
| `mooneye/bits` | 3 of 3 | (`unused_hwio-GS`, the sound registers' unused bits, passes with the APU) |
| `mooneye/serial` | 0 of 1 | `boot_sclk_align`: the serial clock's phase after boot |
| `mooneye/ppu` | 5 of 12 | dot-exact STAT timing with sprites, LCD-on timing: mode 3 is a fixed 172 dots here (docs/gameboy-plan.md) |
