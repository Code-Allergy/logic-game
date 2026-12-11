# A small RISC-V computer (the `riscv` workspace)

Status: milestones 1 to 5 are built, the M extension included ("Where
it stands" and "Next steps" at the end). The NES (`docs/nes-plan.md`) is the showcase for scale; this one is
the showcase for **reading**: a 32-bit computer a player can open chip by
chip, and then write software for in C or Rust.

Everything lives under `riscv/`, mirroring `nes/`:

| Folder | Holds |
|---|---|
| `riscv/gen/` | Python generators of the workspace (`edit` requests for the MCP server), the build driver, the ROM insert tool |
| `riscv/model/` | a Python reference interpreter of the machine (test tables, traces to compare with) |
| `riscv/sw/` | the runtime (`crt0`, linker script, `gq.h`), the build script, the programs and games |
| `riscv/tests/` | suite configs and the ISA test environment; fetched test sources go in a gitignored folder |
| `riscv/workspace/` | the committed workspace (`manifest.json`), with a game in its ROM |
| `riscv/README.md` | the player's guide |

## CPU

**Instruction set: RV32I**, the 32-bit base integer set, unprivileged, all
of it (37 instructions; `FENCE` is a no-op, `ECALL` and `EBREAK` stop the
machine and light `halted`).

- **No CSRs, no interrupts.** I/O is polled: a game reads the keypad and
  the tick counter when it wants them. Interrupts would add a trap
  path (CSR file, `mepc`, `mret`, a cause mux) to every diagram for
  something a game loop does not need, and they are the part of a CPU
  that is hardest to follow.
- **M extension: a separate multi-tick unit** (`muldiv`, M5 below):
  shift-and-add multiply and restoring divide on magnitudes, one adder,
  34 ticks, holding the CPU through `ready`. Games multiply rarely and
  mostly by constants; the runtime still has `__mulsi3`, `__udivsi3` and
  friends in C so `rv32i` builds work. The alternative, a single-tick
  array multiplier, would have put some 70 more word operations (130
  for the high half) into every tick of a machine of about 250, for
  something a game does once in thousands of instructions; the unit
  chosen adds 67 (a third of that again for control) and is something to
  watch working. Measured: 223 to 290 simulator instructions per tick,
  and the unpaced rate about 12% lower (15 to 13 million ticks a second).

**Microarchitecture: single cycle.** One instruction per simulator tick:
the ROM, the register file and the RAM all read combinationally and
write at the tick, which is exactly the textbook single-cycle datapath.
The simulator's cost is operations per tick times ticks, so one tick per
instruction is the fastest shape as well as the simplest to explain: no
sequencer, no instruction register, no pipeline hazards.

The one exception is a `ready` input. When the bus says "not ready" the
CPU holds its PC and writes nothing, and tries the same instruction
again next tick. Two things use it:

- reading *data* out of the program ROM (constants, initialised data).
  The ROM has one address port and the fetch is using it, so such a load
  takes a second tick (the `rom_port` chip keeps the instruction and the
  address for it). The runtime copies `.data` and `.rodata` to RAM at
  start, so a running game never pays for this;
- the multiply/divide unit, whose `busy` is joined with `ready`.

**Level of detail.** Word-level parts on 32-bit buses (`Add`, `Mux`,
`Xor`, `Register`, memories) for the datapath, single gates for control.
Every chip is small enough to read on one screen, has ports named for
what they carry, and can be `expand`ed to gates by a curious player. The
register file is one two-read-port memory (`Ram2`), not 992 flip-flops.

### Chips

| Chip | What it does |
|---|---|
| `decoder` | cuts an instruction into `opcode`, `rd`, `funct3`, `rs1`, `rs2`, `funct7`, and raises one line per instruction class (`is_load`, `is_branch`, ...) |
| `imm_i`, `imm_s`, `imm_b`, `imm_u`, `imm_j` | the five immediate layouts: wiring only |
| `imm_gen` | the five above and the mux that picks one |
| `control` | instruction class to the datapath's selects (`alu_b_imm`, `wb_sel`, `reg_write`, ...) |
| `regfile` | x0..x31: two read ports, one write port, x0 always 0 |
| `adder` | a + b or a - b (invert and carry in), with carry out |
| `shift_left`, `shift_right` | barrel shifters: five mux stages of 1, 2, 4, 8, 16 |
| `comparator` | `eq`, `lt` (signed), `ltu` from the subtraction |
| `alu` | the four above, AND, OR, XOR, and the result mux |
| `branch_unit` | `funct3` and the comparator flags to `taken` |
| `next_pc` | pc + 4, the jump/branch target adder, the mux between them |
| `lanes_up`, `lanes_down` | shift a word by 0 to 3 whole bytes |
| `store_unit` | moves a byte, half or word into its lane of the 32-bit bus and makes the write mask |
| `load_unit` | picks the byte, half or word back out and sign- or zero-extends it |
| `negate_if` | x, or minus x (inverted bits plus a carry in) |
| `muldiv` | the M extension: MUL MULH MULHSU MULHU DIV DIVU REM REMU, 34 ticks, signs fixed before and after |
| `cpu` | all of the above, laid out left to right in the order an instruction flows |

### The computer

| Chip | What it does |
|---|---|
| `rom_port` | the program ROM's one port shared between fetch and data |
| `address_decoder` | top address bits to one select line per device |
| `keypad` | eight buttons as one word |
| `timer` | a 32-bit counter of ticks |
| `random` | a 32-bit xorshift generator, stepping every tick |
| `console_port` | the last byte written and a strobe: test output |
| `io` | the four above and the LEDs register: the words at `0x4000_0000` |
| `pick_byte` | the byte a store put in its lane, for the screens |
| `main` (root) | CPU, ROM, RAM, screen, terminal and the devices |

## Memory map

The top hex digit of an address picks the device.

| Address | Device | Access |
|---|---|---|
| `0x0000_0000` | program ROM, 64 KiB (16384 words of 32 bits) | execute; read (2 ticks) |
| `0x1000_0000` | RAM, 64 KiB | read, write (bytes, halves, words) |
| `0x2000_0000` | screen: 128 x 128 pixels, one byte each (RGB 3-3-2), pixel (x, y) at `y * 128 + x` | write only |
| `0x3000_0000` | terminal: 32 x 16 characters, one byte each | write only |
| `0x4000_0000` | `KEYS`: bit 0 up, 1 down, 2 left, 3 right, 4 A, 5 B, 6 start, 7 select | read |
| `0x4000_0004` | `TICKS`: ticks since power-on | read |
| `0x4000_0008` | `RANDOM` | read |
| `0x4000_000C` | `CONSOLE`: a byte for the test bench (root outputs `console`, `console_write`) | write |
| `0x4000_0010` | `LEDS`: 32 bits shown on the root as a number | write |

The screen is the `Screen` part in `Framebuffer` mode with the `Rgb332`
palette, the terminal a `Screen` in `Text` mode. Neither can be read
back (the part has no output), so a game keeps its own state in RAM.
A store to the screen writes one pixel whatever its size.

**Time.** There is no wall clock in a deterministic simulator: `TICKS`
counts simulator ticks, one per instruction. Games pace themselves by it
assuming the **nominal clock of 1 MHz** (the transport's "…" rate set to
1000000); at "Max" they run as fast as the machine simulates.

## Software

- **Toolchain: clang + lld** (`clang --target=riscv32-unknown-elf
  -march=rv32i -mabi=ilp32`, `ld.lld`, `llvm-objcopy -O binary`). It is
  one package on every platform, needs no cross GCC, and is what is
  installed here (clang 18). Rust works too: `rustup target add
  riscv32i-unknown-none-elf`, `rustc --emit obj` and the same runtime and
  linker script; one demo is in Rust to show it.
- **Runtime** (`riscv/sw/rt/`): `crt0.S` (stack, copy `.data`, zero
  `.bss`, call `main`, `ebreak`), `link.ld`, `gq.h` (the map above as
  C), `gq.c` (pixel, rectangle and text helpers, the terminal,
  `wait_frame`), `libc.c` (`memcpy`, `memset`, multiply and divide
  helpers).
- **Build**: `riscv/sw/build.sh [program]` writes `riscv/sw/build/<name>.bin`,
  a flat little-endian image of the ROM from address 0.
- **Loading**: `python3 riscv/gen/rom.py insert <workspace> game.bin`
  writes the image into the `rom` part of a saved workspace. In the game,
  the "load ROM from file" feature being added on `claude/rom-load` fills
  any ROM part from a binary file: the program ROM is one `Rom` of 32-bit
  words named `rom` inside `rom_port`, so `game.bin` goes straight in.

**Programs shipped** (original work, small):

| Program | What |
|---|---|
| `hello` | text on the terminal |
| `plasma` | a graphics demo on the bitmap screen |
| `snake` | steer, eat, grow |
| `blocks` | falling blocks |
| `hello_rs` | the Rust example |
| `selftest` | loads, stores, arithmetic and the devices, checked from C |

## Verification

1. **Stored tests in every chip** (`test {}`): tables generated from the
   Python model for the decoder, immediates, ALU, branch unit, load and
   store units; sequences for the stateful ones.
2. **ISA tests**: the official `riscv-tests` `rv32ui` programs (BSD
   3-clause, fetched into the gitignored `riscv/tests/riscv-tests/`, not
   vendored), built with our own small environment header
   (`riscv/tests/env/`: pass and fail are two fixed trap addresses) and
   run through the native suite runner (`klaus` kind) on the root
   circuit, the whole computer. `fence_i` (self-modifying code, Zifencei) and `ma_data`
   (misaligned access) are outside RV32I-without-traps and not built.
3. **Co-simulation**: the Python model writes a PC trace of a program;
   the suite runner's log comparison (`nestest` kind) checks the circuit
   follows it instruction for instruction.
4. **Programs as tests**: `hello` and friends run in stored `script`
   tests of the root (the console port's bytes, the halt).

## Readability

- Signal flows left to right; inputs in a column on the left, outputs on
  the right, one idea per chip, nothing over about 40 parts.
- Every part has a name that says what it is for (`pick_rs2_or_imm`, not
  `m3`); every chip has a title.
- Positions are written by the generators on a column/row grid; nothing
  in the committed workspace is auto-laid-out.
- `riscv/README.md` walks the CPU chip by chip, gives the memory map and
  ends with "write your first program".

## Speed

With the M extension the computer is 290 simulator instructions per tick
and runs 13 to 15 million ticks a second unpaced (the figures below are
from before it: 223, and 19 to 22 million), still 1.00 million paced at
1 MHz.

Measured with `logi-sim/examples/engine_bench.rs` on `riscv/workspace`
(JIT, one thread of a shared 4-core x86 machine): the computer is 223
simulator instructions per tick and runs **19 to 22 million ticks a
second** unpaced (24 million per CPU-second), so about 20 million RISC-V
instructions a second; paced at the nominal 1 MHz it holds 1.00 million
using 6% of a core. At 1 MHz `snake` steps every 120 to 50 ms, `blocks`
runs 50 frames a second and `plasma` 12 (83 000 instructions a frame).
The target was 1 million.

## Milestones

| | What | State |
|---|---|---|
| M1 | CPU | done: chip tests, 40 of 40 rv32ui programs |
| M2 | computer | done: memory map, screen, terminal, keypad, timer, random, console; `hello`, `plasma` |
| M3 | software | done: runtime, build script, ROM tool, `snake` and `blocks`, a Rust example |
| M4 | reading | done: layout on a grid with a check, the player guide, speed numbers, the web build entry |
| M5 | M extension | done: `muldiv`, 8 of 8 rv32um programs, `mtest` and `primes` |

## Where it stands

Built as planned, with these differences from the plan above:

- The chip list grew two helpers, `lanes_up` and `lanes_down` (shift by
  whole bytes; the store and load units and `pick_byte` use them), and
  `io` (the registers at `0x4000_0000` in one chip). There is no
  `logic_unit`: AND, OR and XOR are three parts inside `alu`.
- `halt` is "not one of the ten known opcodes", so an empty ROM (all
  zeros) halts at once instead of running through 64 KiB of nothing.
- Reads of I/O words 3 and up return `RANDOM` or `KEYS` again (the read
  mux looks at two address bits); the model does the same.

Verification, all re-runnable:

| Suite | How | Result |
|---|---|---|
| stored tests | `python3 riscv/gen/build.py` (the MCP server's `test`), and `cargo test the_committed_riscv_workspace` in CI | 63 of 63 in 32 circuits |
| rv32ui, rv32um | `riscv/tests/build.sh && riscv/tests/build.sh rv32um && riscv/tests/run.sh` | 40 of 40 and 8 of 8, also with `--unoptimized` |
| co-simulation | the same scripts (`cosim-*`): the PC of every instruction against the model | 5 of 5 (hello, selftest, hello_rs, mtest, primes; the boundary skips the stall ticks) |
| games | `riscv/tests/games.py` (run by `run.sh`): the snake's head into its departing tail cell, a row clearing in `blocks`, on the model | 2 of 2 |
| layout | `riscv/gen/check_layout.py` (run by `build.py`) | no overlaps, all on the grid |

`build.py` works in `riscv/build/data`, a data folder of its own that it
empties on every run; it never touches `.gatequest` or the player's
workspaces (where `rom.py install` puts the copy to play with).

The root's stored tests run `selftest`, `hello`, `hello_rs` to their halt
and `plasma` for 250 000 ticks, and compare the console bytes, the PC,
the LEDs, the tick counter, the terminal's characters and 200 of the
screen's pixels with the model.

## Next steps

1. **Seen in the game.** Everything here was checked on private
   simulations and on PNGs of the model's screen; nobody has yet watched
   the workspace in the game window. Things to look at there: the two
   screens' place beside the circuit, the keys, and how the editor routes
   the wires of `cpu` and `control` (their tiles have many pins).
2. **Loading a program in the game**: with `claude/rom-load` merged,
   check that `game.bin` loads into `program/rom` as 32-bit little-endian
   words (the format `riscv/sw/build.sh` writes), and replace the
   `rom.py insert` step of the guide with it.
3. **The tick rate**: the games assume 1 MHz and the workspace cannot
   say so; a way to store a rate with a workspace (or a "real time"
   device) would let it open ready to play.
5. More software: sound has no device; a second player's keys; a text
   adventure on the terminal.
