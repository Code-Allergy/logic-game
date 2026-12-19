# A Game Boy (DMG) as a showcase workspace

Status: milestones 1 to 5 are done (see "Where it stands" and "Next
steps" at the end).

The NES (`docs/nes-plan.md`, `nes/`) showed that the simulator can run a
whole console near real time. This is the same exercise for the original
Game Boy, as the stepping stone to a Game Boy Advance. It is a
**showcase**: the chips are imported from hand-written Verilog
(`import_rtl`) wherever that is fastest, and readability inside a chip
comes second to correctness and speed. Nothing is built from gates by hand.

Everything is under `gb/`, mirroring `nes/`:

| Folder | Holds |
|---|---|
| `gb/rtl/` | The Verilog: `sm83.v` (the CPU), `gb.v` (timer, PPU, the console), `mbc.v` (cartridge mappers) |
| `gb/gen/` | Generators of the workspace (`console.py`), the build script, the MCP client (`mcp.py`), `cartridge.py` (insert a `.gb` file), suite config generators |
| `gb/tests/` | Suite runner configs, one per test program, and `fetch.sh` (downloads the test programs) |
| `gb/workspace/` | The committed workspace (version 5), with one freely licensed game in the slot |
| `gb/roms/` | Downloads (ignored by git): nothing copyrighted or of unclear licence is committed |

## Architecture

```
root
├── clk        Clock, period 4: `ce`, the last dot of each M-cycle
├── gb         gameboy (gb/rtl/gb.v)
│   ├── cpu    sm83: the CPU, one bus access per M-cycle
│   ├── ppu    gb_ppu: registers, video RAM, OAM, timing, the pixel
│   │   ├── dec     gb_ppu_decode: dot and line predicates from two ROMs
│   │   └── s0..s9  gb_obj_slot: the ten sprites of a line, sorted by X
│   ├── timer  gb_timer: DIV, TIMA, TMA, TAC
│   └── (in gameboy itself) joypad, serial port, IF/IE, OAM DMA, work RAM,
│       high RAM, the start-up ROM, the address decode
├── cart       cart_rom | cart_mbc1 | cart_mbc3 | cart_mbc5 (same ports)
├── screen     Screen, Scanline mode, 256 x 256 of memory, Gray, showing
│              its top-left 160 x 144 (`"visible": [160, 144]`)
├── printer    serial_printer: logs the bytes the serial port sends
└── inputs     reset, and the eight buttons on keyboard keys
```

### Tick granularity: one tick is one dot

The machine has two natural clocks: 4,194,304 Hz dots (T-cycles) and
1,048,576 Hz M-cycles. The CPU, the timer and every memory access are
exact at M-cycle granularity (each M-cycle is at most one bus access, and
the timer's visible behaviour, falling-edge glitches included, can be
stated per M-cycle). The PPU cannot: it puts out one pixel per dot, and the
`Screen` takes one pixel per tick in every mode. So **one tick is one
dot**, as one tick is one PPU dot in the NES, and real time is 4.19 M
ticks/s (the NES needs 5.37 M and reaches about 80%).

The CPU side runs on a clock enable, `ce`, one tick in four, from a
`Clock` primitive (a function of the tick count, so the compiler knows the
CPU's registers hold on the other three ticks and skips their logic, as
`div3` does in the NES). Only the PPU's dot counter, the pixel path, the
interrupt flags and the screen are live on every tick.

### CPU (`sm83.v`)

M-cycle exact: the address, data and direction of every cycle match the
real CPU's, which is what the SingleStepTests vectors check. The real core
overlaps fetch and execute (the last step of an instruction happens during
the next opcode fetch); this one decodes `din` in the fetch cycle instead,
so a one-cycle instruction completes in its own fetch and no state carries
over. The bus cannot tell the difference. `addr`, `dout`, `rd`, `wr` are
Moore outputs (state only), which keeps the combinational read path
CPU → decode → memory → CPU free of loops (NES design rule 3).

Interrupts: `irq` = IE & IF; a dispatch is the dropped fetch plus four
cycles, the vector is chosen in the last one (so a push that overwrites IE
cancels to $0000, as on hardware), `iack` clears the flag. A request is
seen in the cycle it is made (`irq` includes this tick's requests), and a
pending interrupt ends HALT in that same cycle. HALT (with the
"halt bug" when an interrupt is already pending with IME off), EI's
one-instruction delay. STOP is treated as HALT. The eleven undefined
opcodes do nothing (hardware locks up).

### Memory map and the bus (`gameboy`)

| Range | What |
|---|---|
| $0000-$7FFF | cartridge ROM (the start-up ROM over $0000-$00FF until $FF50 is written) |
| $8000-$9FFF | video RAM (in the PPU) |
| $A000-$BFFF | cartridge RAM |
| $C000-$DFFF, echo to $FDFF | work RAM |
| $FE00-$FE9F | OAM (in the PPU); $FEA0-$FEFF reads 0 |
| $FF00-$FF7F | I/O: P1, SB/SC, DIV/TIMA/TMA/TAC, IF, the PPU's $FF40-$FF4B, DMA, $FF50 |
| $FF80-$FFFE, $FFFF | high RAM, IE |

Each M-cycle is "peripherals tick, then the CPU's access", so reads of the
timer and IF return the values after that cycle's tick (the convention the
mooneye timing tests are written against).

OAM DMA: one idle cycle after the write, then 160 cycles. There are two
buses, the external one (cartridge, work RAM) and video RAM's; the one the
DMA's source is on carries its address while it runs (a CPU read there
gets the DMA's byte, a write is lost), the other and $FF00-$FFFF work as
usual, and OAM reads $FF. (mooneye's instruction timing tests run code
from work RAM during a DMA from video RAM, so the split matters.)

The APU is `gb/rtl/apu.v` (`gb_apu`, `gb_pulse` twice, `gb_wave`,
`gb_noise`; docs/audio.md, "The Game Boy's sound"): four channels, the
frame sequencer clocked by DIV, NR50 to NR52, wave RAM, two Speaker parts
at 4 194 304 Hz panned left and right. It passes blargg's `dmg_sound`
and costs 35% of the console's speed (measured in docs/audio.md). Not
built: the link cable
(a transfer with the internal clock completes with $FF), CGB features,
OAM corruption, the STOP mode.

### PPU (`gb_ppu`)

160 x 144, four shades, background, window and sprites (8x8 and 8x16, ten
per line, DMG priority: lower X first, then OAM order), LY/LYC, STAT with
its four interrupt sources on one edge-detected line, vertical blank.

Line timing is fixed: OAM scan (mode 2) in dots 0-79, drawing (mode 3) in
80-251, horizontal blank after; pixel x is put out at dot 92 + x. The real
mode 3 is 172 to 289 dots long depending on sprites, scroll and window;
here it is always 172. That is exact enough for `dmg-acid2` (which is
written to need only line-accurate rendering) and for games; it is not
enough for the mooneye and mealybug PPU timing tests, which are out of
scope for now.

There is no pixel FIFO. The simulator's RAM has up to eight combinational
read ports, so a background or window pixel is computed in its own dot
(tile number, then both bit planes: three reads), with the scroll
registers as they are in that dot. Video RAM is 16-bit words (a tile row's
two bit planes are one read) and OAM 32-bit words (one sprite per read);
the CPU's byte writes merge into the word. Sprites are found during mode
2, one OAM entry per two dots, into ten slots kept sorted by X, so
priority is "first slot that has an opaque pixel here"; the first ten
dots of mode 3 read each slot's tile row, with the object size as it is
then (`dmg-acid2` switches to 8x16 in an LY=LYC handler and expects that
line to show it).

Dot and line predicates come from two ROMs (`gb_ppu_decode`), the NES's
`ppu_decode` trick, from the start.

Video: `Screen` in Scanline mode with the Gray palette (3 = white, so a
shade is inverted). The beam gets one sync per visible line at dot 91
(`vsync` on line 0, `hsync` on the others) and paints black outside the
picture. The screen component's memory has only power-of-two sides (the
address of a pixel is y and x side by side), so the PPU writes 256-word
lines of a 256 x 256 memory; the screen's `visible` part shows only the
top-left 160 x 144 of it, so the picture fills the display at the LCD's
aspect ratio.

### Cartridges

Four chips with the same ports (`a[16] d[8] wr res` in, `q[8]` out), so
the slot `cart` in the root takes any of them: `cart_rom` (32 KiB),
`cart_mbc1`, `cart_mbc3` (no real-time clock), `cart_mbc5`. Each holds
`rom` and `rom_hi` (two `Rom`s of 1 MiB, the simulator's limit for one
memory: 2 MiB in all), `ram`, and two one-word ROMs `rom_mask` and `ram_mask`: the board's
bank-number masks, which follow from the image's size. They are ROMs
rather than constants so that a suite config can `load` them along with
the image. The mapper logic is `gb/rtl/mbc.v`.

`gb/gen/cartridge.py insert <workspace> <file.gb>` reads the header
(type at $0147, sizes at $0148/$0149), fills the right chip and plugs it
in. The game does the same (`src/editor/gb_cartridge.rs`): with the Game
Boy workspace open, the Library drawer's "Insert cartridge…" (or a `.gb`
file dropped on the window) checks the header (the Nintendo logo, the
header checksum, not a Color-only game, the ROM size against the file,
the type, the RAM size), refuses the types without a chip by name, fills
the chip, plugs it in and resets the console. An NES file there, or a
`.gb` file in the NES console, is refused with the workspace that takes
it.

The test benches `tb_rom`, `tb_mbc1`, `tb_mbc3`, `tb_mbc5` are the root
with a known cartridge in the slot: a suite config cannot swap the root's
cartridge, and the test programs need MBC1 or MBC5.

### Boot

No Nintendo boot ROM (it is copyrighted, logo included). `gameboy` has 34
bytes of our own at $0000: they set SP, LCDC, BGP, IF and the CPU
registers to the values the DMG boot ROM leaves, then write $FF50 at
$00FE and fall into the cartridge at $0100. It takes 44 M-cycles instead
of the real ROM's couple of seconds, so DIV and LY at $0100 are not the
real ones (mooneye's `boot_*` tests are out of scope).

## Verification ladder

Only freely licensed programs, downloaded by `gb/tests/fetch.sh` into
`gb/roms/` (ignored by git); none is committed.

| Step | Suite | Licence | Runner kind |
|---|---|---|---|
| CPU | SingleStepTests `sm83` v1: 500 opcodes x 1000 cases, every M-cycle's bus | MIT | `harte` (with the suite's `r-m`/`-wm`/`---` cycle kinds; idle cycles are not compared) |
| CPU | blargg `cpu_instrs` (11 singles), `instr_timing`, `mem_timing` | none stated; freely distributed, not committed | `serial`: pass when the serial output contains `Passed` |
| System | mooneye-test-suite `acceptance`: timer, interrupts, instruction timing, OAM DMA, `bits`; `emulator-only/mbc1`, `mbc5` | MIT | `serial`: pass on the bytes 3, 5, 8, 13, 21, 34 |
| PPU | `dmg-acid2` | MIT | `image`: the screen memory against the reference picture when the program reaches `LD B,B` |
| Game | a freely distributable homebrew cartridge | per game | by eye, plus a frame digest |

The suite runner (`docs/suite-runner.md`) gained what this needs: idle
cycles in Harte cases, and the `serial` and `image` program kinds.

## Milestones

1. **M1 CPU.** `sm83` imported; `cpu_tb` (CPU on 64 KiB of RAM); the
   single-step vectors at 100%; blargg `cpu_instrs` on the console.
2. **M2 System.** Bus, timer, interrupts, joypad, serial, OAM DMA,
   cartridge slot with ROM-only and MBC1; mooneye acceptance.
3. **M3 PPU.** `dmg-acid2` pixel-exact.
4. **M4 Game.** A homebrew cartridge playable in the game window with the
   keyboard; `cartridge.py`; MBC3 and MBC5.
5. **M5 Speed.** Operations per tick, ticks/s raw and through the engine,
   percent of real time; the cheap NES lessons applied.

## Risks

- **Importer limits.** No port or cell wider than 64 bits (the sprite
  slots are ten small chips rather than one wide register); memories with
  one write port only (OAM's CPU and DMA writes are muxed outside it).
- **Speed.** The pixel path is combinational every dot: three video RAM
  reads and ten sprite comparisons. If that is too slow, the comparisons
  can move behind an enable (no sprite on this line), or the sprites into
  a line buffer.
- **Fixed mode 3 length.** Games that time raster effects by polling STAT
  for mode 0 see it up to 117 dots early on lines with many sprites. Few
  care; the fix is a real fetcher and FIFO.
- **The APU's cost.** The sound hardware is about a third of the console's
  instructions (about 1 400 of 3 670): see docs/audio.md.

## Open questions (product decisions)

- **Screen size.** Done: a `Screen` can show only the top-left part of
  its memory (`visible`), and the Game Boy's shows 160 x 144. The NES
  (256 x 240) could do the same.
- **Audio.** Out of scope until the game has an audio output.

## Where it stands

All five milestones are done; `gb/tests/README.md` has the table and how
to run it.

| Suite | Result |
|---|---|
| SingleStepTests `sm83` | 500,000 of 500,000 cases |
| blargg `cpu_instrs` (11), `instr_timing`, `mem_timing` (3) | 15 of 15 |
| `dmg-acid2` | pixel-exact |
| mooneye timer, interrupts, OAM DMA (with `oam_dma_start`, `_restart`, `_timing`), `instr/daa` | 13/13, 1/1, 6/6, 1/1 |
| mooneye instruction and interrupt timing (the rest of `acceptance/`) | 27 of 27; `boot_div` and `boot_hwio` fail (no real boot ROM) |
| mooneye MBC1, MBC5 | 12 of 13 (the MBC1M multicart board is not built), 6 of 6 |
| mooneye `bits`, `serial`, `ppu` | 2/3, 0/1, 5/12: unused I/O bits, the serial clock's phase after boot, dot-exact STAT timing; out of scope |

The showcase cartridge is **Libbet and the Magic Floor** by Damian
Yerrick (zlib licence, 32 KiB, ROM only): title, menus and play work,
with background, window and sprites, on the keyboard (arrows, X, Z,
Enter, right Shift). Its image is in the committed workspace, which is
also a built-in workspace of the web build (`WEB_WORKSPACES`).

### Speed

One tick is one dot; real time is 4,194,304 ticks/s. Measured on a
4-core machine that three other builds were using (load average 10), so
the "per CPU second" column is the one to read; the NES console on the
same machine at the same time ran 6.8 M ticks/s raw (nestest).

| What | Ticks/s per CPU second | Of real time |
|---|---|---|
| `engine_bench gb/workspace --modes raw` (JIT, spec off), title | 3.0 M | 73% |
| the same, `engine` (threaded engine) | 2.9 M | 70% |
| `--spec --interactive`, `raw` / `engine` | 4.1 M / 4.6 M | 98% / 110% |
| `nes_suite --jit`, Libbet in play (sprites, window), `Sim::run(1M)` | 2.7 to 3.1 M | 64 to 73% |
| interpreter (the suite runner without `--jit`) | 0.26 M | 6% |

Instructions per tick (`nes_bench gb/workspace --attribute`): 2,240 on
the tick with `ce`, 682 on the other three (of which the ten sprite
slots are about 340 and the rest of the PPU 240; most of both sits in
guarded regions that run only on a pixel's dot). The first version had
1,627 on the idle ticks and ran 1.2 M ticks/s. What was applied:

- dot and line predicates from decode ROMs, from the start;
- reset sampled with `ce`. A register reset by a raw input has its
  next-state logic live on every tick, because the input may be 1; the
  whole CPU was;
- memory write address and data zeroed while the write enable is 0 (a
  `Ram2` write keeps its address and data cones alive otherwise);
- one AND-enable per PPU register instead of a `case` on the address
  (Yosys turns the case into `ReduceAnd` of a concatenation, which the
  phase variants do not fold when one bit is a constant 0);
- one 16-bit shift per sprite slot for both bit planes.

## Next steps

1. **Speed.** The tick with `ce` (2,240 instructions, a third of the
   time) is the Yosys mux trees of `sm83`: a control ROM addressed by
   {opcode, M-cycle}, as the NES CPU's, would shrink them. On the idle
   ticks, the sprite slots could become a line buffer. The two compiler
   gaps found above are fixed in `logi-sim`: a `ReduceAnd` with a bit
   known to be 0 (a concatenation with a constant 0 bit, in the base
   program or in a clock-phase variant) folds to 0, and a RAM write
   whose enable is constant 0 is dropped with its address and data
   cones (the phase variants already dropped it). The RTL keeps its
   forms: a `case` would now fold as well between M-cycles, but the one
   AND-enable per PPU register is no larger and needs no rebuild of the
   committed workspace; the zeroed write address and data still pay on
   the tick with `ce`, where the enable is not a constant but 0 on most
   M-cycles (a `Mux` arm is what the enable guards skip).
2. **Mode 3 length and STAT timing**: a real fetcher and FIFO, or at
   least mode 3 lengthened by sprites, window and SCX; then mooneye's
   `ppu` group and mealybug-tearoom.
3. ~~In-game ROM loading for `.gb` files~~: done (`src/editor/gb_cartridge.rs`).
4. ~~Screen~~: done, the screen shows 160 x 144 of its 256 x 256 memory.
5. MBC3's clock, MBC1M, ROMs over 2 MiB (a wider ROM word), battery RAM
   as a saved memory.
6. ~~The APU~~: done (`gb/rtl/apu.v`); its speed is milestone 9 of docs/console-audio-plan.md.
7. The GBA: the same method (a Verilog core imported, test benches as
   non-root circuits, the suite runner's `serial` and `image` kinds),
   with the tick at the 16.78 MHz CPU clock or a divided one.
