# A RISC-V computer you can read

The `riscv` workspace is a small 32-bit computer: a RISC-V CPU, 64 KiB of
ROM and of RAM, a 128 x 128 colour screen, a text terminal and eight
buttons. It runs programs written in C or Rust, compiled by an ordinary
compiler, and it is built to be opened: every chip fits on one screen,
every part has a name, and this guide walks through all of them.

- [Trying it](#trying-it)
- [How the CPU works, chip by chip](#how-the-cpu-works-chip-by-chip)
- [The computer around it](#the-computer-around-it)
- [Memory map](#memory-map)
- [Write your first program](#write-your-first-program)
- [The programs that come with it](#the-programs-that-come-with-it)
- [How it is built and tested](#how-it-is-built-and-tested)

## Trying it

```sh
python3 riscv/gen/rom.py install       # copies riscv/workspace to .gatequest/workspaces/riscv
GATEQUEST_DATA_DIR=.gatequest cargo run --release
```

Open the workspace `riscv`, set the tick rate (the "…" chip of the
transport) to **1000000**, and press Run. Snake is in the ROM:

| Key | Button |
|---|---|
| arrow keys | up, down, left, right |
| X | A |
| Z | B |
| Enter | start |
| right Shift | select |

One tick is one instruction, so 1 MHz is a million instructions a second;
the games time themselves for that. "Max" runs as fast as your machine
simulates (see [Speed](#speed)). The transport's Reset restarts the
program; the `reset` input of the root does the same without clearing
RAM.

The web build has the workspace built in: it is listed with the saved
workspaces.

## How the CPU works, chip by chip

The CPU implements **RV32I**, the base instruction set of RISC-V: 32
registers of 32 bits (`x0` is always 0), and 37 instructions that add,
compare, shift, load, store, branch and jump. Every instruction is one
32-bit word.

It is a **single-cycle** CPU: each tick it reads one instruction and does
all of it. Nothing is remembered between instructions except the
registers, the memory and the program counter. Open the chip `cpu` and
read it left to right:

```
            +---------+   +---------+   +-----------+   +-----+   +--------+
 pc ------> | program |-->| decode  |-->| registers |-->| alu |-->| memory |--+
  ^         |   ROM   |   | control |   |  rs1 rs2  |   |     |   | access |  |
  |         +---------+   +---------+   +-----------+   +-----+   +--------+  |
  |                                          ^ rd                             |
  +---- pc_logic (pc + 4, or the target) <---+------------- write back <------+
```

1. **Fetch.** The register `pc` holds the address of the instruction. It
   goes out of the CPU to the program ROM, and the instruction comes back
   on `inst`.
2. **Decode.** `decode` cuts the instruction into fields and says which
   class it is; `ctl` turns the class into select lines for everything
   to its right; `immediate` rebuilds the constant inside the instruction.
3. **Read registers.** `registers` reads `rs1` and `rs2`.
4. **Execute.** `pick_a` and `pick_b` choose the ALU's operands; `alu`
   computes. `branch` decides whether a branch is taken, and `pc_logic`
   what the next `pc` is.
5. **Memory.** For a load or a store, the ALU's result is the address.
   `store` puts the value on the bus; `load` cuts the value read out of
   the word that came back.
6. **Write back.** `wb_mem`, `wb_pc4` and `wb_imm` choose what goes into
   register `rd`: the ALU's result, the loaded value, the return address,
   or the immediate.

At the tick, three things change: `pc`, one register, and (for a store)
one word of memory.

### `decoder`

An instruction's fields are always in the same place:

```
 31      25 24   20 19   15 14  12 11    7 6      0
 | funct7  |  rs2  |  rs1  |funct3|  rd   | opcode |
```

The decoder is wiring (five outputs are just bits of `inst`) and ten
comparisons of the opcode with a constant. `is_load` is 1 when bits 6..0
are `0000011`, and so on:

| Line | Opcode | Instructions |
|---|---|---|
| `is_lui` | `0110111` | LUI |
| `is_auipc` | `0010111` | AUIPC |
| `is_jal` | `1101111` | JAL |
| `is_jalr` | `1100111` | JALR |
| `is_branch` | `1100011` | BEQ BNE BLT BGE BLTU BGEU |
| `is_load` | `0000011` | LB LH LW LBU LHU |
| `is_store` | `0100011` | SB SH SW |
| `is_op_imm` | `0010011` | ADDI SLTI SLTIU XORI ORI ANDI SLLI SRLI SRAI |
| `is_op` | `0110011` | ADD SUB SLL SLT SLTU XOR SRL SRA OR AND |
| `is_fence` | `0001111` | FENCE (does nothing here) |

`alt` is bit 30, the one bit of `funct7` that matters: it turns ADD into
SUB and a logical right shift into an arithmetic one.

### `imm_i`, `imm_s`, `imm_b`, `imm_u`, `imm_j` and `imm_gen`

The constant in an instruction (an offset, a small number, a jump
distance) is stored in pieces, in one of five layouts. Each `imm_*` chip
is one layout: nothing but wires, zeros and a sign extension. RISC-V
keeps the sign in bit 31 in every layout and each piece in as few places
as possible, which is why these chips are so small. `imm_gen` holds all
five and four muxes: the I layout unless `is_s`, `is_b`, `is_u` or
`is_j` says otherwise.

### `control`

OR gates. For example a register is written (`reg_write`) by LUI, AUIPC,
JAL, JALR, loads and arithmetic; the ALU's second operand is the
immediate (`alu_b_imm`) unless the instruction is register arithmetic or
a branch; `alu_op` is `funct3` for arithmetic and 0 (add) for everything
else, because loads, stores and AUIPC use the ALU to add an offset.

`halt` is 1 when the instruction is in none of the ten classes: ECALL,
EBREAK, or a word that is no instruction at all. An empty ROM is all
zeros, so a computer with no program halts at once.

### `regfile`

A memory of 32 words with two read ports (`rs1`, `rs2`) and one write
port (`rd`). `x0` is never written (`rd_is_not_x0`), so it stays 0.

### `alu` and its parts

`op` picks the result, with the same numbers `funct3` uses:

| `op` | Result | Chip |
|---|---|---|
| 0 | a + b, or a - b when `sub` | `adder` |
| 1 | a shifted left by b | `shift_left` |
| 2 | 1 if a < b, signed | `comparator` |
| 3 | 1 if a < b, unsigned | `comparator` |
| 4 | a XOR b | |
| 5 | a shifted right by b (`arithmetic`: copies of the sign come in) | `shift_right` |
| 6 | a OR b | |
| 7 | a AND b | |

All eight are computed every tick and a tree of muxes (`pick_0_to_1` ...
`pick_result`) keeps one.

- **`adder`** subtracts by adding: a - b is a + (not b) + 1. `sub`
  inverts every bit of b (the XOR) and is the carry into bit 0.
- **`shift_left`**, **`shift_right`** are barrel shifters. Any shift from
  0 to 31 is a sum of 1, 2, 4, 8 and 16, so five stages, each shifting by
  one of those or passing its input through, do all of them. A stage is
  one mux; "shifted" is only wires moved over.
- **`comparator`** gives `eq`, `lt` and `ltu`. Signed order is unsigned
  order with the sign bits flipped, so `lt` is the same comparison after
  an XOR with `0x80000000`. Branches read these flags.

### `branch_unit`

`funct3` of a branch picks a flag (`eq`, `lt` or `ltu`) with bits 2 and
1, and bit 0 inverts it: BEQ/BNE, BLT/BGE, BLTU/BGEU.

### `next_pc`

Two adders. `plus_4` is the next instruction in line. `target` is `pc +
imm` for JAL and branches, `rs1 + imm` for JALR (with bit 0 cleared).
`pick_next` takes the target when the instruction jumps or its branch is
taken.

### `store_unit`, `load_unit` and the byte lanes

Memory is made of 32-bit words but programs also use bytes and 16-bit
halves, at any byte address. The low two bits of the address (`offset`)
say where in the word the value sits.

- `store_unit` shifts the value up into place (`lanes_up`: by 0, 1, 2 or
  3 bytes) and makes `wmask`, a 1 for every bit to be written: `0xFF`,
  `0xFFFF` or all ones, shifted the same way. The RAM changes only the
  masked bits.
- `load_unit` shifts the word read back down (`lanes_down`) and extends
  the byte or half to 32 bits, with the sign (LB, LH) or with zeros (LBU,
  LHU).

### Running, waiting, halting

The gates at the bottom of `cpu` decide whether this tick counts:

- `halted_state` is set by `halt` and cleared by `reset`. A halted CPU
  holds its `pc` and writes nothing.
- `ready` comes from outside. When it is 0 the CPU also holds and writes
  nothing, and so does the same instruction again next tick. The program
  ROM uses this (below).

## The computer around it

Open the root circuit:

- **`program`** (`rom_port`) holds the ROM. A ROM has one address input.
  The fetch uses it every tick, so when an instruction wants to *read
  data* from the ROM (`lw` of a constant), there is a conflict. `rom_port`
  solves it by taking two ticks: on the first it says "not ready" and
  keeps the instruction and the address; on the second it gives the ROM
  the kept address and the CPU the kept instruction. Programs rarely pay
  for this: the start-up code copies all data to RAM once.
- **`device`** (`address_decoder`) looks at the top four bits of the
  address and raises one line: ROM, RAM, screen, terminal or I/O.
- **`ram`** is 16384 words. `ram_mask` passes the write mask only when
  the address is in RAM.
- **`screen`** and **`terminal`** each take one byte per store
  (`stored_byte` picks it out of its lane).
- **`devices`** (`io`) holds the small ones: `pad` (the eight buttons as
  one word), `time` (a counter of ticks), `dice` (a random number
  generator that steps every tick), `console_reg` and `leds_reg` (outputs
  of the root, for tests and for debugging).
- `read_ram_or_rom` and `read_io` choose what a load reads.

## Memory map

| Address | Device | |
|---|---|---|
| `0x0000_0000` – `0x0000_FFFF` | program ROM | code; data here takes 2 ticks to read |
| `0x1000_0000` – `0x1000_FFFF` | RAM | bytes, halves, words |
| `0x2000_0000` – `0x2000_3FFF` | screen | write only; pixel (x, y) is byte `y * 128 + x`; a byte is `RRRGGGBB` |
| `0x3000_0000` – `0x3000_01FF` | terminal | write only; character (column, row) is byte `row * 32 + column`; ASCII, bit 7 inverts |
| `0x4000_0000` | `KEYS` | read; bit 0 up, 1 down, 2 left, 3 right, 4 A, 5 B, 6 start, 7 select |
| `0x4000_0004` | `TICKS` | read; ticks since power-on |
| `0x4000_0008` | `RANDOM` | read; changes every tick |
| `0x4000_000C` | `CONSOLE` | write; a byte to the root outputs `console`, `console_write` |
| `0x4000_0010` | `LEDS` | write; shown on the root |

Accesses must be aligned (a half at an even address, a word at a
multiple of 4), as compilers make them. The screens cannot be read back.

## Write your first program

You need **clang with lld** (`apt install clang lld llvm`, `brew install
llvm`, or the LLVM installer on Windows). There is no RISC-V-specific
toolchain to install: clang compiles for every target. The repository's
Nix dev shell (`nix develop`, or direnv) has everything, the Rust target
too. The scripts take `RISCV_CC`, `RISCV_LD`, `RISCV_OBJCOPY`,
`RISCV_OBJDUMP` and `RISCV_NM` to use other tools (not `CC` and `LD`,
which name the host's compiler).

```c
// riscv/sw/programs/first.c (it is there already: change it)
#include "gq.h"

int main(void) {
  clear(BLACK);
  for (int i = 0; i < 100; i++) pixel(14 + i, 64, GREEN);
  draw_text(32, 50, "MY FIRST PROGRAM", WHITE);
  int x = 60, y = 80;
  for (;;) {
    uint32_t keys = KEYS;
    pixel(x, y, YELLOW);
    if (keys & KEY_LEFT && x > 0) x--;
    if (keys & KEY_RIGHT && x < SCREEN_W - 1) x++;
    if (keys & KEY_UP && y > 0) y--;
    if (keys & KEY_DOWN && y < SCREEN_H - 1) y++;
    sleep_ms(20);
  }
}
```

```sh
riscv/sw/build.sh first                                   # -> riscv/sw/build/first.bin
python3 riscv/gen/rom.py insert .gatequest/workspaces/riscv riscv/sw/build/first.bin
```

Reopen the workspace and run. (`first.bin` is the ROM's contents from
address 0, as little-endian 32-bit words: once the editor's "load ROM
from file" is in your build, select the `rom` part inside `program` and
load the file there instead.)

`riscv/sw/build/first.lst` is the disassembly: step the simulation one
tick at a time and watch `pc` walk through it.

What you have (`riscv/sw/rt/gq.h`):

| | |
|---|---|
| `pixel(x, y, c)`, `rect(x, y, w, h, c)`, `clear(c)` | the screen; `RGB(r, g, b)` with r, g 0..7 and b 0..3, or a named colour |
| `draw_text`, `draw_number`, `draw_char` | a 3 x 5 font: digits and capitals |
| `term_puts`, `term_putc`, `term_number`, `term_hex`, `term_at`, `term_clear` | the terminal |
| `KEYS` and `KEY_UP` ... | the buttons |
| `TICKS`, `MS(n)`, `sleep_ms(n)`, `wait_frame(&deadline, period)` | time |
| `RANDOM`, `random_below(n)` | chance |
| `CONSOLE`, `console_puts`, `LEDS` | outputs of the root circuit |

Things to know:

- There is no C library: no `printf`, no `malloc`. `memcpy`, `memset`
  and `memmove` exist (`rt/libc.c`).
- RV32I has no multiply or divide instruction. `*`, `/` and `%` work (the
  compiler calls loops in `rt/libc.c`), but each costs a hundred ticks or
  more unless one side is a constant the compiler can turn into shifts.
- The stack starts at the top of RAM and grows down; globals start at the
  bottom. 64 KiB is all there is.
- Returning from `main` stops the machine: `halted` lights up.
- In Rust: `riscv/sw/programs/hello_rs.rs` is a complete example
  (`rustup target add riscv32i-unknown-none-elf`, already in the Nix dev
  shell, then `riscv/sw/build.sh hello_rs`).

## The programs that come with it

| Program | |
|---|---|
| `snake.c` | steer with the arrows, eat the red squares; it speeds up as you grow |
| `blocks.c` | falling blocks: arrows move, up or A turns, B drops, a full row clears |
| `plasma.c` | moving colours from a table of 64 numbers |
| `first.c` | the guide's example: draw with the arrow keys |
| `hello.c` | text on the terminal |
| `hello_rs.rs` | the same idea in Rust |
| `selftest.c` | checks loads, stores, arithmetic and the devices; the root circuit's stored test runs it |

`riscv/sw/build.sh` builds them all.

## Speed

The whole computer compiles to 223 simulator instructions per tick, and
a tick is a CPU instruction. Measured with `engine_bench` (the JIT, one
thread of a shared 4-core x86 machine, `cargo run -p logi-sim --release
--features jit --example engine_bench -- riscv/workspace`):

| | |
|---|---|
| unlimited rate ("Max") | 19 to 22 million ticks a second (about 24 million per CPU-second): a 20 MIPS RISC-V |
| paced at the nominal 1 MHz | 1.00 million ticks a second, using 6% of one core |

So the nominal 1 MHz clock holds with a factor of twenty to spare, and
the games run as they were timed:

| Program | At 1 MHz | At "Max" |
|---|---|---|
| `snake` | a step every 120 ms, down to 50 ms | 20 times too fast to play |
| `blocks` | 50 frames a second | 20 times too fast to play |
| `plasma` | 12 frames a second (83 000 instructions redraw 4096 blocks) | about 250 frames a second |

A program that wants to run at "Max" on any machine cannot: `TICKS` is
the only clock, and it counts instructions, not seconds.

## How it is built and tested

The workspace is generated (`riscv/gen/`), like the NES. `python3
riscv/gen/build.py --rom riscv/sw/build/snake.bin` writes the chips
through the game's MCP server, runs every stored test and saves
`riscv/workspace/manifest.json`. It builds in a folder of its own
(`riscv/build/data`, emptied on every run), never in `.gatequest` or your
saved workspaces: the copy `rom.py install` gave you is yours to edit.

- Every chip stores its own tests (the ALU against a table from a
  reference model, the decoder on every class, and so on): the MCP
  server's `test` runs them.
- The official RISC-V instruction tests (`riscv-tests`, `rv32ui`) run on
  the whole computer: `riscv/tests/README.md`.
- `riscv/tests/games.py` plays the two games on the model and checks the
  cases a casual game misses.
- `riscv/model/rv32.py` is a reference model of the machine in Python. It
  runs any `.bin`: `python3 riscv/model/rv32.py riscv/sw/build/hello.bin`.

The design notes are in `docs/riscv-plan.md`.
