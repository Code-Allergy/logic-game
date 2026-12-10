# Plan: Linux on the RISC-V computer (`riscv-linux`)

The request: "Can we build a very simple stripped down RISC-V Linux in our
riscv environment, maybe as a riscv-linux? This also involves supporting
direct keyboard capture, maybe through a terminal focus or something
similar."

Short answer: **yes, and it boots in seconds, not minutes.** The smallest
target is mainline Linux built without an MMU (`CONFIG_MMU=n`), running in
machine mode on an RV32IMA CPU with 16 MiB of RAM, a timer and a serial
port, with a busybox initramfs. Published counts put it at about **40
million instructions from kernel entry to a shell prompt**. That is
roughly **50 million ticks** on this CPU, where a multiply or divide takes
34 ticks. At today's 19 to 23 million ticks a second that is **about 3 to
5 seconds natively** at "Max", allowing for the CPU getting slower as it
grows. The web build should land in the same range or up to twice as long.
At the workspace's nominal 1 MHz rate, boot would take **about a minute**.

The work is real but it splits into stages, and every stage is worth
merging on its own:

- the CPU gains traps and CSRs;
- the machine gains one big memory shared by code and data;
- a terminal part that captures the keyboard;
- bare-metal programs;
- then Linux.

The simulator needs no new engine for any of it. Three things are new:

- a FIFO input primitive for the keyboard;
- a compact way to save big memory contents;
- optionally, a higher cap on memory size.

This is a plan only: nothing in it is built yet.

- [1. What the hardware must gain](#1-what-the-hardware-must-gain)
- [2. Boot time](#2-boot-time)
- [3. How to build it in this project's style](#3-how-to-build-it-in-this-projects-style)
- [4. Keyboard capture: terminal focus](#4-keyboard-capture-terminal-focus)
- [5. Licensing and shipping](#5-licensing-and-shipping)
- [6. Staged plan](#6-staged-plan)
- [7. Questions for the user](#7-questions-for-the-user)
- [Sources and method](#sources-and-method)

## Where we start

This is the `riscv` computer today (`riscv/README.md`,
`riscv/gen/computer.py`, `docs/riscv-plan.md`):

| | Today | Linux needs |
|---|---|---|
| ISA | RV32IM; ECALL, EBREAK and unknown opcodes halt (`control.halt`) | RV32IMA + Zicsr + Zifencei, traps instead of halt |
| Privilege | none (one mode, no CSRs) | M-mode and U-mode, `mret`, `wfi` |
| Memory | Harvard: 64 KiB program ROM (`ROM_BITS = 14`) and 64 KiB RAM (`RAM_BITS = 14`, `Ram2`, 1 read port, masked writes). A data load from the ROM takes 2 ticks (`rom_port`) | one memory for code and data, **16 MiB** (12 MiB is the reported floor) |
| Timer | `TICKS` register (read-only counter) | CLINT `mtime`/`mtimecmp` and a machine timer interrupt |
| Serial | `CONSOLE` byte output on the root; write-only 32 x 16 text screen | UART with TX and **RX** (a 16550 subset), and a terminal that scrolls |
| Input | 8 buttons as `Input` parts with `key=` (`src/sim/keybind.rs`) | a byte stream from the real keyboard |
| Speed | 290 simulator instructions per tick; 19 to 23 M ticks/s with the JIT (`docs/performance.md`, 2026-12-10 tables); 1 tick = 1 instruction, mul/div = 34 ticks | 4.5 to 6.5 x 10^7 ticks to a shell |

## 1. What the hardware must gain

### (a) Mainline Linux, nommu, M-mode, rv32. **The target.**

**Is it still supported?** Yes:

- RISC-V nommu went into Linux 5.5 (Christoph Hellwig's series, 2019).
- It is still used on rv32 in 2026. A recent project boots **vanilla Linux
  6.18.60 nommu** on NEORV32, an RV32IMAC soft core with no S-mode, at
  50 MHz. It has no kernel patches, an out-of-tree UART driver, and a
  `CONFIG_MMU=n`, `CONFIG_HZ_100` defconfig. Its first bring-up on 6.6
  needed 16 patches; on 6.18 it needed none.
- mini-rv32ima boots 5.18, 6.1.14, 6.5.12 and 6.8-rc1 rv32 nommu images
  built with buildroot and uClibc.

Kernel config to start from, to be confirmed against the kernel tree when
we build it (kernel.org is not reachable from this container, see
[Sources](#sources-and-method)):

- `ARCH=riscv`, `CONFIG_32BIT=y`, `CONFIG_MMU=n`. On riscv, `MMU=n`
  selects `RISCV_M_MODE`, so there is no SBI and no firmware: the kernel
  is entered at reset in M-mode with `a0` = hart id and `a1` = the device
  tree's address.
- `CONFIG_NONPORTABLE=y` is needed for the 32-bit/nommu choices on
  current kernels.
- `CONFIG_HZ_100`, not 250: NEORV32 livelocked in the scheduler at HZ=250
  until it changed both HZ and its I-cache.
- `CONFIG_BINFMT_FLAT=y` (bFLT userland, what the mini-rv32ima images
  use) or `CONFIG_BINFMT_ELF_FDPIC=y` (static PIE ELF on nommu, available
  on riscv in recent kernels).
- `CONFIG_BLK_DEV_INITRD=y` with an initramfs, no block devices, no
  networking, no modules, `CONFIG_PRINTK=y`, `CONFIG_SERIAL_8250=y` +
  `SERIAL_OF_PLATFORM` (or `earlycon`).
- `riscv,isa = "rv32ima"` in the device tree; build without
  `CONFIG_RISCV_ISA_C` and without FPU support.

Userland: busybox (`ash`, coreutils applets) with uClibc-ng, or musl,
built by buildroot's `riscv32` nommu toolchain. mini-rv32ima's
`configs/buildroot_config` is a working example.

What the hardware needs:

| | Needed | Notes |
|---|---|---|
| RV32I + M | have | |
| **A** (LR/SC + 9 AMOs) | yes | The kernel's atomics use AMOs. NEORV32 enables Zaamo and Zalrsc. With one hart an AMO is read, op, write in one tick on a `Ram2` (read the old word, write the new at the tick). LR/SC needs a reservation bit that a trap or SC clears. |
| **Zicsr** | yes | `csrrw/s/c` and their immediate forms |
| CSRs | `mstatus` (MIE, MPIE, MPP), `misa`, `mie`, `mip` (MTIP, MEIP, MSIP), `mtvec` (direct mode is enough), `mscratch`, `mepc`, `mcause`, `mtval`, `mhartid` (0), `cycle`/`instret`/`time`(h) reads for user code; `mvendorid` and friends read as 0 | about 12 registers, mostly 32-bit `Register` parts |
| **Zifencei** | yes, as a no-op | There is no cache, so `fence.i` does nothing, like `fence` today. |
| C | **no** | The kernel and userland can be built for `rv32ima`. C would make the decoder much bigger for nothing that matters here. |
| Privilege | **M and U** | nommu Linux returns to user programs with `mret` and `MPP = U`, so it needs a mode bit, `mstatus.MPP`, and an ECALL cause that depends on the mode (8 from U, 11 from M). There is no PMP: U-mode can reach all memory, as on every nommu system. |
| Traps | ECALL, EBREAK, illegal instruction (the decoder's `halt` becomes a trap), misaligned load/store (the kernel's M-mode handler emulates them), timer interrupt, external interrupt (optional) | One trap mux into `pc` and the writes to `mepc`/`mcause`/`mtval`/`mstatus`. `mret` reverses it. `wfi` can be a no-op that falls through. |
| Timer | CLINT subset: `mtime` (64-bit, +1 per tick), `mtimecmp` (64-bit); MTIP = `mtime >= mtimecmp` | sifive,clint0 layout (`mtimecmp` at +0x4000, `mtime` at +0xBFF8), as mini-rv32ima and NEORV32 use. In M-mode the kernel reads `mtime` through MMIO. |
| Interrupt controller | **none needed** | The CPU-local MTIP is enough. The UART can be polled: mini-rv32ima's UART is registered with `irq = 0`, and NEORV32 polls from a kthread. A PLIC can be added later for an RX interrupt. |
| UART | **16550 subset** at one base: RBR/THR (+0), IER (+1, writes ignored), LSR (+5: bit 0 data ready, bits 5 and 6 transmitter empty = always 1) | The kernel's `8250` driver and `earlycon=uart8250,mmio,...` work with this subset; it is what mini-rv32ima implements. TX goes to the terminal (section 4); RX comes from the keyboard FIFO. |
| Power-off / reboot | syscon word (write 0x5555 to stop, 0x7777 to reset) | `syscon-poweroff` and `syscon-reboot` in the device tree. The circuit maps them to `halted` and `reset`. |
| Memory | **one memory for code and data, 16 MiB** at `0x8000_0000` | Reported floor: 12 MiB for a busybox shell. At 8 MiB, bFLT fails with `Unable to allocate RAM for process text/data`. The Harvard split must go: the kernel loads user programs into RAM and runs them. |
| Device tree | about 1.5 KB, built into the boot ROM | memory, cpu (`mmu-type = "riscv,none"`, `riscv,isa = "rv32ima"`, `timebase-frequency = 1000000`), cpu-intc, clint, uart, syscon. `chosen/bootargs = "earlycon=uart8250,mmio,0x10000000 console=ttyS0"`. A small Python FDT writer in the generator avoids needing `dtc`. |

### (b) Linux with an MMU: Sv32, S-mode, SBI firmware

Everything in (a), plus:

- **S-mode** and its CSRs: `sstatus`, `sie`/`sip`, `stvec`, `sepc`,
  `scause`, `stval`, `sscratch`, `satp`, and delegation (`medeleg`,
  `mideleg`). The kernel runs in S, firmware in M.
- **Sv32 translation** on every fetch and every data access:
  - two-level page walk with A/D bits, permissions, SUM/MXR, page
    faults (causes 12, 13, 15);
  - a TLB, or the walk costs two extra memory reads per access;
  - `sfence.vma`.

  In this single-cycle design a TLB miss has to stall the CPU for 2 to 3
  ticks, like `muldiv` and `rom_port` do. The walker is a state machine
  about the size of `muldiv`. The TLB is a small associative memory
  (8 to 16 entries) checked on two ports every tick, which is the costly
  part per tick.
- **SBI firmware** (OpenSBI, or a small SBI of our own) for the timer,
  console and IPI calls. The reported cost from reset to S-mode entry is
  about 3.2 x 10^6 instructions.
- **Userland**: normal ELF, with glibc or musl and `fork`.

Cost: roughly double the CPU work of (a). Boot is unmeasured: one report
puts Sv32 kernel init at 2.8 x 10^7 instructions and guesses x1.4 to a
shell. The MMU also adds simulator work to every tick (the TLB compare).
It is only worth doing after (a) works, if the user wants `fork` and
memory protection. It is a stretch goal, not a requirement.

### (c) Small Unix-likes instead of Linux

- **xv6-riscv** is the obvious teaching Unix. It is rv64 and needs
  S-mode with paging (Sv39); 32-bit ports need Sv32. That is all of (b)'s
  hardware for a smaller result.
- **Our own tiny monitor/OS in C**: traps, a timer, a UART shell, a few
  commands. It needs only the hardware of stage S1, and it is worth
  having anyway as the bare-metal test of stage S4, but it is not Linux.
- FUZIX and ELKS have no RISC-V port worth using here.

So (a) is also the smallest *Unix*: nommu Linux asks for less hardware
than xv6. **Recommendation: (a), with the stage S4 monitor as a stepping
stone. (b) is optional.**

## 2. Boot time

### Instruction counts

These counts are external and not reproduced here. The one run I tried
was refused by this session's permission layer (see
[Sources](#sources-and-method)).

| Milestone | Instructions | Source |
|---|---|---|
| kernel entry to console alive | 3.6 x 10^5 | JLS #494, mini-rv32ima patched to stamp each UART byte with the retired-instruction count; Linux 6.5.12 rv32ima nommu, 16 MiB, busybox initramfs |
| to `Run /init` (kernel done) | 2.93 x 10^7 | same |
| to the userspace banner | 3.99 x 10^7 | same |
| to a shell after `root` login | 4.18 x 10^7 | same |
| 6.1.14 at 64 MiB, to the login prompt | 5.68 x 10^7 | same (more RAM: more pages to initialize) |
| NEORV32, 6.18, HZ=100, kernel start to shell | about 4 s at 50 MHz with a 16 KB I-cache; `Run /init` went from 5.6 s to 4.1 s with the cache | see_neorv32_run_linux (real hardware, multi-cycle CPU, CPI well above 1) |

The two agree. NEORV32 at 50 MHz with a CPI of about 4 to 5 executes
4 to 5 x 10^7 instructions in about 4 s.

### Converted to ticks on this CPU

- **Base**: 4.2 x 10^7 instructions to a shell, at 1 tick each.
- **Multiply and divide**: 34 ticks each, so each one costs 33 extra.
  The kernel's mix is unmeasured. Hashing, `do_div` and printk number
  formatting use them; on most code mul/div is 0.3% to 1.5% of
  instructions. That makes the total x1.1 to x1.5. The first measurement
  stage records the exact share. If it is high, an early-out divider (stop
  when the remaining dividend is smaller than the divisor) or a 2-bit-per-tick
  multiplier would halve it.
- **Copying the image**: about 3 MB from the image ROM to RAM is about
  0.8 M words at 3 instructions per word, so 2.4 x 10^6 ticks. Zero if
  the loader preloads RAM instead (section 3).
- **Idle**: `mtime` counts ticks, so the kernel's delays cost exactly
  what they say. The default `timebase-frequency = 1000000` makes a
  kernel millisecond 1000 ticks. Boot has few sleeps. A wall-clock-driven
  `mtime` would be a mistake: one report measured 1.5 x 10^10
  instructions of idle spin that way.
- **Memory hierarchy: none needed.** A simulator memory reads in one tick
  at any size (dense `Vec`, O(1) index; see section 3), so there is no
  reason to model caches. The NEORV32 cache result is about real SDRAM
  latency, which this machine does not have.

**Total: about 4.5 x 10^7 to 6.5 x 10^7 ticks to a shell; 5 x 10^7 as a
central figure.**

### Converted to wall time

Today's computer runs 19 to 23 M ticks/s (290 simulator instructions per
tick, JIT, native; `docs/performance.md`). The M unit added 30% per tick
(223 to 290). Expect CSRs, traps, the A extension, a two-port memory and
the UART to add another 30% to 60%, which gives about **12 to 17 M ticks/s
natively**. Per #193 the web build is similar to native for the RISC-V
computer; I did not re-measure it here and assume 0.5x to 1x native.

| Rate | Time to a shell (4.5 to 6.5 x 10^7 ticks) |
|---|---|
| native, "Max", 12 to 17 M ticks/s | **about 3 to 5 s** |
| web, "Max", 6 to 17 M ticks/s | **about 3 to 11 s** |
| paced at the nominal 1 MHz | **45 to 65 s** |
| paced at 10 MHz | 4.5 to 6.5 s, if the host keeps up |

So boot is **seconds at full speed**. Only at the `riscv` workspace's
saved rate of 1 MHz does it become a minute. The new workspace should be
saved at "Max", or at a nominal rate such as 10 MHz (question 7). Guest
time then runs faster than wall time; Linux does not mind.

Interactive use afterwards: a shell command such as `ls` is a few 10^5
to 10^6 instructions, under 0.1 s at "Max". At 100 Hz the timer interrupt
costs a few thousand instructions every 10 000 ticks, a few percent.

### What to measure (stage S0)

Once an emulator run is allowed, on mini-rv32ima with `-l` (time locked to
instructions, like `mtime` = ticks), count:

- instructions to `Run /init` and to the prompt;
- the mul/div share;
- loads and stores, and AMOs;
- trap count;
- WFI ticks.

Do it for the exact kernel and busybox we will ship instructions for. The
patch is about 15 lines of counters in its step loop. These numbers turn
the ranges above into one figure.

## 3. How to build it in this project's style

### A new workspace, `riscv-linux/`, beside `riscv/`

`riscv` is built to be read ("every chip fits on one screen"). Traps,
CSRs, a 16 MiB memory and a UART would double it and bury the
walkthrough. So `riscv-linux/` is a new workspace that reuses `riscv`'s
generators:

```
riscv-linux/
  README.md            the guide, like riscv/README.md
  model/rv32priv.py    reference model: rv32.py + A, Zicsr, M/U, traps, CLINT, UART, syscon
  gen/                 imports riscv/gen/{lib,cpu,muldiv}.py; adds csr.py, trap.py, amo.py,
                       clint.py, uart.py, memory.py, boot.py (boot ROM + FDT), computer.py, build.py
  sw/                  bare-metal programs (trap tests, UART echo, a tiny monitor)
  linux/               kernel config fragment, buildroot defconfig, busybox config, inittab,
                       build-image.sh (fetches sources at build time; nothing GPL committed)
  tests/               riscv-tests rv32ui/um/ua/mi in the standard "p" env; boot-to-prompt suite
  workspace/           the committed workspace (empty image slot)
```

`riscv/gen/cpu.py` gets switches (`priv=False` by default) so that the
`riscv` workspace stays byte-for-byte the same. A test checks that its
manifest does not change.

### Model first, then the circuit, compared tick for tick

This follows `riscv/`. `riscv/model/rv32.py` is the reference, its pure
functions generate the chip tests, and the suite runner compares PC
traces (`--trace`, `riscv/tests/README.md`).

- `rv32priv.py` extends `rv32.py` with the new state. Its trap and CSR
  functions generate the stored tests of the `csr`, `trap` and `amo`
  chips, as `alu` and `muldiv` are generated today.
- The ISA tests:
  - **riscv-tests in the standard `p` environment**: `rv32ui`, `rv32um`,
    `rv32ua` and `rv32mi`, which needs CSRs and traps. That replaces our
    custom `env/riscv_test.h` with the real one. The suite runner's
    `klaus` pass/fail kind watches `tohost`, or the `ecall` that ends
    each test.
  - Optionally riscof (the architectural test framework) for the same
    extensions. It is a Python tool, not a project dependency.
- Linux itself is too long to trace in full in Python. CPython runs a few
  10^5 instructions a second, so 5 x 10^7 would take minutes to tens of
  minutes. Instead, compare the circuit with the model on:
  - the first 10^6 to 10^7 ticks of the boot, by PC trace;
  - the whole boot, by register-file and CSR hashes every 2^20 ticks.

  That is the same shape as the NES and Game Boy suites, where the
  generated reference (Verilog from the model, `nes/gen/verilog.py`;
  `gb/gen/trace.py`) and the gate version are compared on long runs.

### Memory: a unified 16 MiB RAM

What the simulator supports today, checked in the code:

- **Cap**: `MAX_ADDR_BITS = 20` (`logi-sim/src/netlist/kind.rs:12-14`).
  The largest single memory is 2^20 words. With 32-bit words that is
  4 MiB.
- **Storage**: dense `Vec<u64>` per memory, allocated in full
  (`logi-sim/src/sim/mod.rs:680, 745-752`). A 32-bit word costs 8 host
  bytes, so 16 MiB of guest RAM is 32 MiB of host RAM. Reads and writes
  are O(1) in the interpreter and the JIT: one pointer per memory and a
  masked index (`sim/jit/clif/mod.rs:1299`, `sim/jit/wasm/mod.rs:450`).
  Memory size does not change the generated code, so **big RAM costs no
  speed per tick**.
- **O(size) costs**:
  - reset (`fill(0)` and copying `init`, `sim/mod.rs:2094`);
  - every install, which happens after every edit: `export_state` clones
    every memory and `import_state` copies them back
    (`engine/mod.rs:477-514`);
  - workbench snapshots (`src/workbench/rig.rs`).

  A 32 MiB copy is about 10 ms, acceptable but worth measuring. Memory
  probes copy a whole memory each frame it changed
  (`engine/mod.rs:820`). The game probes only `Screen` parts, so the big
  RAM must never be probed.

Plan:

1. **Four banks of 2^20 x 32-bit `Ram2`** (4 MiB each), chosen by address
   bits 23..22, at `0x8000_0000`. This works today without changing the
   simulator. Each bank has 2 read ports: fetch and data in the same tick,
   which removes `rom_port`'s 2-tick load. It also has masked writes for
   the byte lanes, as `riscv`'s RAM has. The fetch and the data access
   each pick their bank's output with a mux.
2. Later, optionally: raise `MAX_ADDR_BITS` to 22 and use one memory.
   This touches the editor's checks (`src/sim/systems.rs:1233, 1253,
   1342`). Storing narrow words in narrower host words is a separate
   optimization that would also help the NES and Game Boy.
3. A small **boot ROM** at `0x0000_1000`, generated: about 16
   instructions and the FDT. It sets `a0 = 0` and `a1 = DTB` and jumps
   to `0x8000_0000`.

### Getting the kernel and initramfs into the machine

The image is the kernel `Image` with the initramfs linked in
(`CONFIG_INITRAMFS_SOURCE`), or kept separate with `linux,initrd-start`
in the FDT. It is 1.7 to 3.5 MB.

Recommended: **an image "cartridge"**, like the NES's empty cartridge
after #185. A `Rom` part `image`, 2^20 x 32 bits = 4 MiB (within today's
cap), sits at `0x2000_0000` and is loaded by the editor's existing "Load
from file…" (`src/editor/romload.rs`; 64 MiB limit, `MAX_BYTES` in
`src/workbench/memfile.rs:22`). The boot ROM copies it to RAM: 2.4 x 10^6
ticks, a fraction of a second. The committed workspace ships it empty,
and the guide says how to build or get an image.

That runs into one real problem: **saves**. Memory contents are saved as
JSON integer arrays, one number per line (`to_string_pretty`,
`src/editor/workspace.rs:1555`), and autosave runs every 30 s
(`src/editor/autosave.rs:70`). Sizes:

- a 1M-word ROM: about 26 MB of JSON;
- 16 MiB of RAM with an `init`: about 70 MB;
- on the web, each design `Load` to the worker carries the ROM again as
  postcard varints (`logi-sim/src/wire.rs:62, 226`), up to 5 MB per edit,
  with 6 to 8 copies held during an install.

So stage S2 includes:

- **A compact encoding for big memory contents in the save format**: a
  hex string, base64 written by hand (no new crate), or a run-length form
  of `[start, words]` blocks that drops zeros. It is chosen by size, so
  small memories keep today's readable arrays. This is a save-format
  version bump (`docs/save-format.md`) and the one change in the plan
  that touches every workspace.
- **Sending memory contents to the web worker only when they change**,
  not on every design edit. For example a content hash in the design,
  with the words sent once.
- RAM itself has no `init` (zeros), so it adds nothing to saves.

The alternative is an image that is never saved: a "media slot" that
holds the loaded file for the session only. It avoids the save problem
but means loading the image every time the workspace is opened
(question 6).

### Speed

- Expect 30% to 60% more simulator instructions per tick: about 12 to
  17 M ticks/s (section 2).
- Measure with `engine_bench` and add `riscv-linux` scenes to
  `perf/scenes/` (boot to `Run /init`, a busybox command), as `riscv.json`
  does for snake.
- The CSR file should keep its rarely-written registers behind enable
  guards, which the JIT already skips (`regs` stress scene).

## 4. Keyboard capture: terminal focus

### How input works today (checked)

- **Buttons**: any root `Input` with a `key` property
  (`src/sim/keybind.rs:24`) is driven by `key_binding_system`
  (`keybind.rs:117-171`, `PreUpdate`). The riscv buttons, the NES pads
  and the Game Boy pad all work this way (`riscv/gen/computer.py:24-26`,
  `nes/gen/console.py:232`, `gb/gen/console.py:199`). While the
  simulation runs, a bound key is taken out of `ButtonInput`
  (`keys.reset`, `keybind.rs:155`), so editor shortcuts never see it.
- **Path into the simulator**: `SetInputValue`, then `InputDrive`, then
  `bridge.set_input`, then one of:
  - native: `Msg::SetInput`, applied between 2 ms engine batches;
  - web: `ToWorker::SetInputs`, posted once per frame.
- **The catch**: `take_outgoing` keeps **only the last value per input
  per frame** (`logi-sim/src/wire.rs:444-467`), and the ECS holds one
  value per input. Two characters typed in one frame would merge into
  one, and a paste would lose almost everything. **A level input cannot
  carry a byte stream.**
- **The terminal** is a `Screen` in `Text` mode: write-only character
  cells, no focus, no cursor, no scrolling (`src/sim/kind.rs:142-251`,
  `src/sim/screen.rs:206`).
- There is a UART **transmitter** demo (`assets/gallery/uart_tx.json`)
  and no receiver anywhere.

### Proposal: a `Terminal` part with a keyboard FIFO

One new part kind, a simulator primitive like `Screen`:

- **Output side, as a teletype**: pins `tx` (8 bits) and `tx_write`. It
  draws a scrolling 80 x 25 text grid with a cursor. It handles CR, LF,
  BS, TAB and BEL, plus the small VT100 subset busybox uses: cursor
  movement, erase in line and display, `ESC[...m` ignored or reverse
  video. Linux's console writes a byte stream; scrolling built from gates
  would be a memory copy of 2000 cells per line. The existing 32 x 16
  text `Screen` stays for programs that address cells.
- **Input side, as a FIFO**: pins `rx` (8 bits), `rx_ready`, and input
  `rx_take`. The host appends bytes. The circuit sees the head byte while
  `rx_ready` is 1 and pops it on a tick where `rx_take` is 1. The UART's
  RBR read drives `rx_take`, and LSR bit 0 is `rx_ready`.
- **Messages**: a new message `PushBytes { node, bytes }` on all three
  engines: local, threaded (`Msg`), and web (`ToWorker`). It is never
  merged, so bytes cannot be lost, and they are applied in order at the
  next batch boundary. 256 bytes of FIFO; when full, extra bytes are
  dropped with a counter, as a real UART overruns.
- **State**: the FIFO and the text grid are simulator state, so they are
  part of reset, snapshots and `export_state`.

This keeps "built from the game's parts" honest. The CPU, UART registers,
CLINT and decoder are circuits; the terminal is a device, as the screen
and speaker are. Question 2 offers the gates-only alternative.

### Focus: how capturing works in the editor

- **Enter**: click the terminal part while the simulation runs, or press
  Enter while it is selected. It gets a highlighted border and a
  "keyboard captured — click outside or Ctrl+] to release" hint.
- **Release**:
  - a click anywhere outside the terminal;
  - pausing or stopping the simulation;
  - losing window focus (`KeyboardFocusLost`, which `keybind.rs` already
    handles);
  - a release chord.

  **Escape is not the release key**: shells, `vi` and arrow keys need
  ESC. The chord is `Ctrl+]`, the telnet escape character, with a
  setting to change it (question 3).
- **While captured**, a `PreUpdate` system after `InputSystems`:
  - reads `KeyboardInput` events and turns them into bytes:
    - printable characters from `KeyboardInput.text` (layout- and
      shift-aware; IME commits come the same way, sent as UTF-8);
    - Enter becomes `\r`, Backspace 0x7F, Tab `\t`, Escape 0x1B;
    - arrows become `ESC [ A/B/C/D`, and Home, End and Delete their
      VT100 sequences;
    - `Ctrl+letter` becomes 0x01 to 0x1A, so `Ctrl+C` interrupts and
      `Ctrl+D` is EOF.
  - sends them as one `PushBytes` per frame;
  - calls `ButtonInput::reset_all()`, so **every editor shortcut is
    off**: undo, copy and paste, delete, Space run/pause, R reset, W,
    F, T, Ctrl+S, number keys. `Ctrl+Z` sends 0x1A to the guest, and
    nothing is undone. It also sets a `keyboard_captured` flag beside
    `UiPointerState.wants_keyboard` (`src/lib.rs:52`) for the camera's
    arrow-key pan (`src/camera.rs:235`) and the Escape handlers
    (`src/sim/systems.rs:493`, `src/editor/hud.rs:1505`). F11 and
    Alt+Enter (`src/settings.rs:580`) can stay.
  - turns key-bound `Input` parts off, so the riscv-style buttons don't
    also fire.
- **Paste**: `Ctrl+Shift+V` pushes the in-game clipboard. On the web the
  clipboard is in-game only (`src/editor/clipboard.rs:101`), so reading
  the browser clipboard needs a `paste` event listener, a small
  follow-up.
- **Web**:
  - `prevent_default_event_handling: true` is already set on the canvas
    (`src/main.rs:58`), so Tab, Backspace and `/` reach the game.
  - The browser keeps `Ctrl+W`, `Ctrl+T`, `Ctrl+N` and `Ctrl+Tab`; the
    hint should say so (`Ctrl+W` is "delete word" in a shell).
  - IME composition arrives as `Ime::Commit`. Mobile soft keyboards need
    a hidden text field to appear at all; that is out of scope for the
    first version.
- **Undo history**: bytes typed are simulator input, not edits, so
  history is untouched, as it is for button presses.

### MCP, CLI and tests

- MCP `run` scripts (`src/workbench/run.rs`) gain a `type` step:
  `{"type": "ls\n", "part": "tty"}` pushes bytes at that tick, which is
  deterministic. They also gain an `until` on terminal text: "until the
  terminal shows `# `".
- MCP `transport` gains `type`.
- The CLI's `run` gains `--type @file` (`docs/cli.md`).
- A suite kind "boots to prompt" checks the terminal or the UART stream
  for a string within N ticks. It records the tick count, which is the
  boot-time regression number.
- Perf scenes gain a `type` event, as `press` exists today
  (`src/workbench/scenes/spec.rs:74`).

## 5. Licensing and shipping

- Linux is GPL-2.0-only; busybox is GPL-2.0; uClibc-ng is LGPL-2.1, musl
  is MIT. A shipped image is a GPL binary: whoever distributes it must
  give the complete corresponding source, or a written offer valid for
  3 years. Our own code (the circuit, generators, boot ROM, monitor) is
  not affected; running a GPL program on a simulated CPU does not make
  the simulator GPL.
- Today `THIRD-PARTY.txt` ships with every release and lists what is
  built in. The NES workspace ships **empty cartridges** ("no ROM image
  ships with it (the player inserts one)", after #185). The Game Boy
  ships Libbet under zlib, with its notice.

Options:

1. **Ship no image** (recommended, the simplest).
   - The committed workspace has an empty image slot.
   - `riscv-linux/linux/build-image.sh` fetches the kernel, busybox and
     buildroot at pinned versions and builds `riscv-linux.img`, as
     `riscv/tests/build.sh` fetches riscv-tests and `perf/roms.sh`
     fetches test ROMs today.
   - The guide explains it. Nothing GPL enters the repository or the
     release, and `THIRD-PARTY.txt` does not change.
   - CI can build the image on a schedule only to run the boot test,
     with a cached artifact that is not published.
2. **Publish a prebuilt image as a separate release asset** with its
   source tarball (kernel, busybox, buildroot config, toolchain versions)
   attached beside it, and a notice in THIRD-PARTY.txt. Players get
   one-click Linux, but every release must carry the source, and the
   release workflow (`.github/workflows/release.yml`) gains a job.
3. **Built into the web build**, as the `riscv` workspace is. Same
   obligations as 2, plus the image (2 to 3 MB) in the page's download.

A middle ground for players without a toolchain: the bare-metal monitor
of stage S4 (our own code, MIT like the rest) ships **in** the
workspace. It boots instantly, so the computer does something useful out
of the box, and Linux is the next step for those who build it.

## 6. Staged plan

Each stage is a branch off `dev/sim-v2`, mergeable and useful alone.
Effort is in focused working days for one person or session, rough.

| Stage | What | Useful alone because | Tests and measurements | Effort |
|---|---|---|---|---|
| **S0** Measure | Count, on a reference emulator with `mtime` = instructions, the instructions to `Run /init` and to the prompt for our chosen kernel and busybox; the mul/div, load/store, AMO, trap and WFI counts; the minimum RAM. Write `linux/` configs and `build-image.sh`. | turns section 2's ranges into numbers; fixes the kernel config | a table in this doc | 0.5 to 1 |
| **S1** Privileged CPU | Model first (`rv32priv.py`), then chips. Zicsr and about 12 M-mode CSRs, M/U mode, traps (ECALL, EBREAK, illegal, misaligned, timer, external), `mret`, `wfi`, A (AMOs + LR/SC), `fence.i`. The decoder's `halt` becomes a trap. | a CPU that runs the standard riscv-tests `p` env; programs get exceptions and interrupts | chip tests from the model; rv32ui, um, **ua, mi** in the `p` env; riscof optional; ticks/s before and after | 4 to 6 |
| **S2** Memory | The `riscv-linux` workspace: 4 x 4 MiB two-port RAM banks at `0x8000_0000`, the boot ROM with FDT, an image cartridge ROM, unified fetch. Compact memory encoding in the save format; the web worker sends memory contents only when they change. | big programs; no Harvard split; big ROMs (also NES and Game Boy cartridges) save in a fraction of the size | save and load round-trip of a 4 MiB ROM: file size, time, web install time; reset and install time with 16 MiB; ticks/s | 3 to 5 |
| **S3** Devices and keyboard | CLINT (`mtime`, `mtimecmp`, MTIP), 16550-subset UART, syscon; the `Terminal` part (teletype + RX FIFO, `PushBytes` on all three engines), focus and capture in the editor, `type` in MCP, CLI and scenes | a serial terminal any circuit can use, with real typing, including on the existing `riscv` computer (an `RX` register) | FIFO ordering under 100 bytes in one frame (native, threaded, web); shortcut suppression; release paths; web IME check by hand | 4 to 6 |
| **S4** Bare metal | `sw/`: a timer-interrupt test, UART echo, U-mode ECALL round-trip, and a tiny monitor (`peek`, `poke`, `load`, `go`, `help`) that ships in the workspace | the computer is interactive out of the box; checks every S1 to S3 piece together before Linux | co-simulation against the model, tick for tick; MCP `run` with `type` | 1 to 2 |
| **S5** Linux nommu | Boot the S0 image to a busybox prompt; `poweroff` and `reboot` through syscon; the guide (`riscv-linux/README.md`); boot-to-prompt suite in CI with a cached image | **Linux in Gate Quest** | ticks and seconds to `Run /init` and to `# ` (native, web); register and CSR hashes against the model every 2^20 ticks; `ls`, `echo` and `cat /proc/cpuinfo` typed through `run` | 3 to 5 |
| **S6** *(optional)* MMU | S-mode, delegation, Sv32 walker, TLB, `sfence.vma`, OpenSBI or our own small SBI, glibc/musl userland | `fork`, memory protection, standard distributions | riscv-tests `rv32si`, `v` env; boot time against S5; ticks/s cost of the TLB | 8 to 12 |

Total to a Linux prompt (S0 to S5): **about 3 to 5 weeks** of focused
work. S1 and S3 are the largest stages.

### Risks

- **Instruction count**: the 4 x 10^7 figure is one external measurement
  that I could not reproduce here. Mitigation: S0 measures it first.
  Even 2x worse is under 15 s natively.
- **Mul/div share**: if it is high, 34-tick ops could add 50%. A faster
  divider is a contained fix inside `muldiv`.
- **Simulator per-tick cost**: the CSRs and the trap mux sit on every
  tick's path. Measure after S1. Guards keep idle CSRs cheap.
- **Saves and the web with megabyte memories**: this is the one
  cross-cutting change (save-format version, wire protocol), so it needs
  review from whoever owns `docs/save-format.md`. The fallback is the
  session-only media slot (question 6).
- **Kernel drift**: rv32 nommu is a niche configuration. Pin a kernel
  version (6.18 LTS boots unpatched on NEORV32) and test it in CI.
- **The userland toolchain**: buildroot takes 30 to 60 minutes to build
  its first toolchain. That cost falls on players who build their own
  image (option 5.1) and on CI once, cached.
- **Web keyboard**: browser-reserved shortcuts and mobile keyboards.
  Document them; desktop first.

## 7. Questions for the user

1. **Separate workspace or extend `riscv`?**
   - (a) a new `riscv-linux` workspace that shares generators;
   - (b) grow `riscv` itself.

   *Recommended: (a).* `riscv` stays the small readable computer; the
   Linux machine is twice its size.
2. **How is the terminal built?**
   - (a) a new `Terminal` part (teletype with scrolling and a minimal
     VT100, plus the keyboard FIFO) as a simulator primitive, like
     `Screen`;
   - (b) the FIFO primitive only, with scrolling and escape codes built
     from gates and a cell `Screen`;
   - (c) (a) now, and a gates-only version later as a showcase.

   *Recommended: (a).* Scrolling a cell screen in gates is slow and adds
   no insight about Linux.
3. **Releasing the keyboard**:
   - (a) click outside, pause, or `Ctrl+]`, and Escape goes to the guest;
   - (b) Escape releases, so the guest cannot receive ESC: no arrow keys
     or `vi`;
   - (c) double-Escape releases.

   *Recommended: (a).*
4. **Shipping the Linux image**:
   - (a) none: a build script and a guide, like the empty NES cartridge;
   - (b) a prebuilt image as a release asset with its source;
   - (c) built into the web build.

   *Recommended: (a)*, with the S4 monitor shipped built in so the
   workspace works out of the box. (b) can follow if players ask.
5. **Is the MMU (S6) in scope?**
   - (a) no, nommu is the goal;
   - (b) yes, after S5;
   - (c) yes, aim straight for Sv32.

   *Recommended: (a).* Decide again after S5 with real speed numbers.
6. **Big memory contents in saves**:
   - (a) a compact encoding in the save format, which bumps the version;
   - (b) a session-only media slot (the image is loaded again each time
     the workspace opens; saves are unchanged);
   - (c) both.

   *Recommended: (a).* It also shrinks NES and Game Boy cartridges.
7. **Speed the workspace is saved at**:
   - (a) "Max";
   - (b) a nominal 10 MHz (`timebase-frequency` stays 1 MHz in ticks,
     so guest time runs 10x fast);
   - (c) 1 MHz like `riscv`, where boot takes about a minute.

   *Recommended: (a).* Linux has no real-time needs here.

## Sources and method

- **Repository**: `riscv/README.md`, `riscv/gen/computer.py`,
  `riscv/model/rv32.py`, `riscv/tests/README.md`, `docs/riscv-plan.md`,
  `docs/performance.md` (RISC-V 19.3 to 23.4 M ticks/s, 1 998 executed
  host instructions per tick, 2026-12-10), `logi-sim/src/netlist/kind.rs`,
  `logi-sim/src/sim/mod.rs`, `logi-sim/src/engine/mod.rs`,
  `logi-sim/src/wire.rs`, `src/sim/keybind.rs`, `src/sim/kind.rs`,
  `src/editor/{romload,workspace,autosave,undo,clipboard,hud}.rs`,
  `src/main.rs`, `THIRD-PARTY.txt`, `nes/gen/README.md`. File and line
  references are as of `b471750`.
- **mini-rv32ima** (cnlohr, MIT) and **mini-rv32ima-images**
  (GitHub): the minimal SoC (`configs/minimal.dts`: UART 8250 subset at
  `0x1000_0000`, CLINT at `0x1100_0000`, syscon at `0x1110_0000`,
  `rv32ima`, `mmu-type = "riscv,none"`, `timebase-frequency = 1000000`),
  the buildroot, kernel and busybox configs, and prebuilt images
  (5.18, 6.1.14, 6.5.12, 6.8-rc1; 2.5 to 3.5 MB each).
- **Instruction counts**: github.com/anadon/JLS issue #494 (mini-rv32ima
  with each UART byte stamped by the retired-instruction count; Linux
  6.5.12, 16 MiB, busybox). This is external and unverified; the method
  is described there but no script is committed.
- **NEORV32 Linux**: github.com/14sea/see_neorv32_run_linux (vanilla
  6.18.60 nommu on RV32IMAC + U at 50 MHz, 32 MB, CLINT, polled UART,
  `CONFIG_HZ_100`, Image 1.7 MB, about 4 s kernel start to shell).
- **RISC-V nommu origin**: Christoph Hellwig's "RISC-V nommu support"
  series (LWN, 2019; Linux 5.5).
- **Measuring here**: I cloned mini-rv32ima and its prebuilt images from
  GitHub into a scratch directory (not the repository) and patched in
  counters (instructions, mul/div, loads, stores, AMOs) plus markers at
  the first UART byte, at `Run /` and at `# `. Running the prebuilt kernel
  image in it was **refused by this session's permission layer**, so the
  table in section 2 uses the published figures. kernel.org, busybox.net
  and musl.libc.org are not reachable from this container, so the kernel
  was not built here either. Stage S0 repeats the measurement where it is
  allowed; it needs only gcc and the steps above, no project dependency.
