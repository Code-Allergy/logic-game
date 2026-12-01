# A small RISC-V computer (the `riscv` workspace)

Status: plan, kept up to date as milestones land ("Where it stands" at the
end). The NES (`docs/nes-plan.md`) is the showcase for scale; this one is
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
- **M extension: planned as a separate multi-tick unit**, after the
  games (M5 below). Games multiply rarely and mostly by constants (the
  compiler shifts and adds); the runtime has `__mulsi3`, `__udivsi3` and
  friends in C so `rv32i` code can multiply and divide today. A
  single-tick array multiplier would put some 70 more word operations
  (130 for the high half) into every tick of a machine of about 250; a
  shift-and-add unit that stalls the CPU for 32 ticks costs a few per
  tick, and is something to watch working.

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
- later, the multiply/divide unit.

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
| `logic_unit` | AND, OR, XOR |
| `alu` | the four above and the result mux |
| `branch_unit` | `funct3` and the comparator flags to `taken` |
| `next_pc` | pc + 4, the jump/branch target adder, the mux between them |
| `store_unit` | moves a byte, half or word into its lane of the 32-bit bus and makes the write mask |
| `load_unit` | picks the byte, half or word back out and sign- or zero-extends it |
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
  riscv32i-unknown-none-elf` and `rustc --target …` with the same linker
  script; one demo is in Rust to show it.
- **Runtime** (`riscv/sw/rt/`): `crt0.S` (stack, copy `.data`, zero
  `.bss`, call `main`, `ebreak`), `link.ld`, `gq.h` (the map above as
  C, pixel/rect/text helpers, keys, `wait_until`), `libc.c` (`memcpy`,
  `memset`, multiply and divide helpers).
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

## Verification

1. **Stored tests in every chip** (`test {}`): tables generated from the
   Python model for the decoder, immediates, ALU, branch unit, load and
   store units; sequences for the stateful ones.
2. **ISA tests**: the official `riscv-tests` `rv32ui` programs (BSD
   3-clause, fetched into the gitignored `riscv/tests/riscv-tests/`, not
   vendored), built with our own small environment header
   (`riscv/tests/env/`: pass and fail are two fixed trap addresses) and
   run through the native suite runner (`klaus` kind) on the `cpu_tb`
   circuit. `fence_i` (self-modifying code, Zifencei) and `ma_data`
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

Measured with `logi-sim/examples/engine_bench.rs`; the numbers go in
`riscv/README.md` and below once M2 exists. Target: at least 1 M
instructions per second natively, so the nominal 1 MHz clock holds with
room to spare.

## Milestones

| | What | Done when |
|---|---|---|
| M1 | CPU | chip tests and the rv32ui suite pass |
| M2 | computer | memory map, screen, terminal, keypad, timer; `hello` and `plasma` run |
| M3 | software | runtime, build script, ROM tool, two games playable |
| M4 | reading | layout pass, player guide, speed numbers, web build entry |
| M5 | M extension | `muldiv` unit, rv32um suite |

## Where it stands

Nothing built yet.
