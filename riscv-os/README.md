# A RISC-V computer that can run an operating system

`riscv-os` is the [`riscv`](../riscv/README.md) computer grown by what an
operating system needs from its CPU: control and status registers, traps
and interrupts. It is the first stage of the plan in
[docs/riscv-linux-plan.md](../docs/riscv-linux-plan.md): Apache NuttX with
its shell first, Linux later. Today it runs programs written for it, and
the official RISC-V privileged-architecture tests, talks to you through a
UART and a serial terminal you can type into, and boots **Apache NuttX**
with its shell, NSH, out of its ROM ([nuttx/README.md](nuttx/README.md)).

Everything in `riscv` is still here and works the same way: the RV32IM
CPU that does one instruction per tick (a multiply or divide 34), 64 KiB
of RAM, the screen, the terminal, the buttons, the loudspeaker. The
program ROM is larger: 256 KiB (`0x0000_0000` to `0x0003_FFFF`), for
NuttX.
Read the [`riscv` guide](../riscv/README.md) first: this one only adds to
it. The `riscv` workspace itself is unchanged; this one is built from the
same generators (riscv/gen) plus its own (riscv-os/gen).

## What is new

### Machine mode, CSRs and traps

The CPU runs in **machine mode**, the most privileged of RISC-V's modes
and the only one it has (no user mode, no virtual memory: none of that is
needed by NuttX). It implements **Zicsr**, the six instructions that read
and write control and status registers (CSRs), and these CSRs:

| CSR | Number | |
|---|---|---|
| `mstatus` | 0x300 | MIE (bit 3, interrupts on), MPIE (bit 7, MIE before the last trap); MPP (bits 12..11) always reads 3, machine mode |
| `misa` | 0x301 | 0x40001100: 32 bits, I, M. Writes are ignored |
| `mie` | 0x304 | which interrupts are enabled: MSIE (3), MTIE (7), MEIE (11) |
| `mip` | 0x344 | which are pending: MSIP from the CLINT, MTIP from the CLINT's timer, MEIP from the `external_irq` input. Read only |
| `mtvec` | 0x305 | where traps go (direct mode only: every trap to the same address) |
| `mscratch` | 0x340 | a word for the trap handler |
| `mepc` | 0x341 | the address of the instruction that trapped |
| `mcause` | 0x342 | why (below); bit 31 is set for an interrupt |
| `mtval` | 0x343 | the bad address, or the illegal instruction itself |
| `mcycle`, `mcycleh` | 0xB00, 0xB80 | ticks since power-on, 64 bits; writable |
| `minstret`, `minstreth` | 0xB02, 0xB82 | instructions finished, 64 bits; writable |
| `cycle`, `time`, `instret` (and `…h`) | 0xC00–0xC02, 0xC80–0xC82 | read-only copies; `time` is the CLINT's `mtime` |
| `mstatush`, `mvendorid`, `marchid`, `mimpid`, `mhartid`, `mconfigptr` | | read 0 |

Any other CSR does not exist: naming it is an illegal instruction, and so
is writing a read-only one (numbers 0xC00 and up).

A **trap** stops the instruction where it is: it writes nothing, `mepc`
gets its address, `mcause` and `mtval` say why, MIE goes to MPIE and
turns off, and the next instruction is at `mtvec`. **MRET** goes back: the
PC to `mepc`, MIE from MPIE. The causes:

| `mcause` | | `mtval` |
|---|---|---|
| 0 | a jump or branch to an address that is not a multiple of 4 | the address |
| 2 | an illegal instruction (not RV32IM, Zicsr, Zifencei, ECALL, EBREAK, MRET or WFI; a bad CSR) | the instruction |
| 3 | EBREAK | its address |
| 4, 6 | a load, a store at an address its size does not divide | the address |
| 11 | ECALL | 0 |
| 0x80000003, 0x80000007, 0x8000000B | the software, timer and external interrupts | 0 |

An interrupt is taken when it is pending, enabled in `mie`, and MIE is
on, on the last tick of an instruction, which then does not happen; when
several are pending the external one goes first, then software, then
timer. WFI does nothing (the next instruction runs at once); FENCE and
FENCE.I do nothing either, as there is no cache.

### The CLINT

| Address | Register | |
|---|---|---|
| `0x5000_0000` | `msip` | bit 0: the software interrupt, pending while it is 1 |
| `0x5000_4000`, `_4004` | `mtimecmp` | 64 bits: the timer interrupt is pending while `mtime >= mtimecmp` |
| `0x5000_BFF8`, `_BFFC` | `mtime` | 64 bits: ticks since power-on, read only |

It has the layout of SiFive's CLINT, which NuttX and Linux know, and is
decoded by address bits 15 and 14 and 2. The rest of the memory map is
`riscv`'s, and the UART's.

### The UART and the terminal

At `0x6000_0000` is a UART with the registers of a 16550, as far as a
driver needs them (NuttX's and Linux's 16550 drivers, and `os.h`'s
`uart_putc` and `uart_getc`). Registers are bytes, one per address; a load
of a word reads four of them.

| Offset | Register | |
|---|---|---|
| 0 | RBR (read) | the next byte typed; reading it takes it |
| 0 | THR (write) | a byte to send: it goes to the terminal at once |
| 1 | IER | bit 0: the interrupt while a byte is waiting; the rest read 0 |
| 2 | IIR (read) | 0x04 while that interrupt is pending, 0x01 otherwise |
| 3 | LCR | kept; bit 7 (DLAB) puts the divisor latches at 0 and 1, which read 0 and keep nothing |
| 5 | LSR (read) | bit 0: a byte is waiting; bits 5 and 6: always room to send |
| 6 | MSR (read) | 0xB0: CTS, DSR and DCD on |
| 7 | SCR | a byte kept for the driver |

There is no baud rate and no FIFO to set up: FCR writes are ignored. The
UART's interrupt is ORed with the `external_irq` input into MEIP.

Its other side is the root's `tty`, a [Terminal](../docs/terminal.md)
part: what the program sends shows there, and while the simulation runs a
click on it takes the keyboard, so what you type comes in through RBR
(Ctrl+] or a click elsewhere gives the keyboard back). The workspace
ships with NuttX in its ROM: open `riscv-os` from the workspace list (it
is built into the game), run, click the terminal and type at `nsh>`. From
the command line:

```sh
gatequest run riscv-os/workspace --ticks 600000 --type '150000:ls /proc\r' --text
```

`sw/programs/echo.c`, a line editor driven by the interrupt, is a smaller
example: another program goes in with `--load program/rom=file.bin`, or by
loading it into the program ROM in the editor.

## The chips

`riscv-os/gen/cpu.py` reuses every chip of `riscv/gen/cpu.py` and makes a
new `cpu` with these:

| Chip | |
|---|---|
| `system_decode` | the SYSTEM opcode: ECALL, EBREAK, MRET, WFI (each one exact word) and the CSR instructions; whether a CSR instruction writes (CSRRW always; CSRRS, CSRRC only when rs1 or the immediate is not 0) |
| `legality` | whether an instruction is one at all: a small ROM of the funct3 values each class allows, and the funct7 rules of arithmetic |
| `align_check` | a half at an odd address, a word at one not a multiple of 4 |
| `csr_alu` | the value a CSR instruction writes: the source, or the old value with the source's bits set or cleared |
| `csr_index` | one ROM of 4096 words, indexed by the CSR number: whether it exists, which value it reads (a code for `csr_read`), which register it writes; read-only is the number's top two bits |
| `csr_regs` | the CSRs that are registers, and how a trap, MRET and a CSR write change them |
| `counters` | `mcycle` and `minstret`, two 64-bit counters a CSR write can replace |
| `csr_read` | a tree of muxes that picks the CSR's value by its code, one level per bit |
| `csr_file` | the four above, `mip`, and the interrupts that are pending and enabled |
| `trap_unit` | whether this instruction traps, its cause and `mtval`: a chain of muxes, lowest priority first |
| `cpu` | the `riscv` CPU with all of that: the next PC is `mtvec` on a trap, `mepc` on MRET |

and `riscv-os/gen/computer.py` adds `clint`, `uart`, `masked_write` (a word with
only the masked bits replaced: `mtimecmp` by bytes) and a seven-device
`address_decoder`. The decoder's `halt` of `riscv` is not used: an
unknown instruction traps instead.

## How it is built and tested

```sh
cargo build --release -p gate_quest --features mcp --bin gatequest-mcp
riscv-os/tests/build.sh        # the ISA tests and ours, each run on the model first
riscv-os/sw/build.sh           # the programs (echo), with clang and ld.lld
riscv-os/nuttx/build.sh        # NuttX, the image the ROM ships (nuttx/README.md)
python3 riscv-os/gen/build.py  # the workspace: generate, apply, NuttX in the ROM, run every stored test, save
riscv-os/tests/run.sh          # the suites on the saved workspace
```

- `riscv-os/model/rv32os.py` is the reference model, tick for tick. Every
  new chip's stored tests are generated from it.
- The root's stored tests run nine programs to the end and compare the
  registers, `mtime`, `mcycle`, `minstret`, `mepc`, `mcause` and `mtval`
  with the model. `echo` types three lines into the terminal (one with a
  backspace, one longer than its buffer) and checks what it answers;
  `nuttx` boots the shipped ROM to `nsh>`, runs `echo hi`, `ls /` and
  `free`, and checks the screen, at 1.3 million ticks.
- The suites: riscv-tests `rv32ui`, `rv32um`, `rv32mi`, our own tests of
  interrupts and illegal instructions, and co-simulation of the PC against
  the model ([tests/README.md](tests/README.md)).

## Speed

The same program (riscv's `plasma`) on `riscv` and on `riscv-os` before
and after `csr_index` became a ROM, measured with the scene runner,
interleaved, 5 rounds of 5 repetitions each (`cargo xtask perf scenes run
--filter 'riscv.plasma,riscv-os.' --rounds 5`) on a shared 4-core x86
machine. Medians, with the range of all 25 repetitions:

| | `riscv` | `riscv-os`, before | `riscv-os` |
|---|---|---|---|
| simulator instructions per tick | 317 | 583 | 562 |
| ticks a second, JIT | 19.1 M (10.2 to 23.4) | 8.8 M (5.7 to 13.5) | 10.7 M (5.9 to 13.0) |
| ticks a second, interpreter | 1.11 M (0.84 to 1.35) | 0.92 M (0.61 to 1.18) | 0.79 M (0.47 to 0.98) |

The instruction count is exact; the rates on this machine are not (a
third of the median either way), and the interpreter's apparent loss
after the change is inside that noise. So it is a 10 MIPS RISC-V at
"Max", ten times its nominal 1 MHz, about half as fast as `riscv`.

Where the 245 extra instructions a tick go (each chip compiled on its
own as a root, `view compiled`): `csr_file` 114 (`csr_regs` 46, `csr_read`
30, `counters` 18, `csr_index` 17), `legality` 39, `clint` 33,
`trap_unit` 27, `system_decode` 23, `align_check` 8, `csr_alu` 7. All of
it depends on the instruction or counts every tick, so none of it sits
idle behind a guard. A ROM for `legality` and `system_decode` together,
indexed by the opcode and funct3, is the next saving worth trying.
