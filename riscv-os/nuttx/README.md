# NuttX on the riscv-os computer

The `riscv-os` workspace's program ROM holds [Apache NuttX](https://nuttx.apache.org)
12.13.0 with its shell, NSH: run the workspace, click its terminal and
type at `nsh>`. This folder is what it takes to build that image: a NuttX
chip and board for the computer, kept outside NuttX's tree, and a script.

```sh
riscv-os/nuttx/build.sh   # NuttX and its apps at nuttx-12.13.0, configured with ours, built
```

It clones `apache/nuttx` and `apache/nuttx-apps` at the tag into
`riscv-os/nuttx/build/` (not committed), configures them with
`board/configs/nsh` and builds `build/nuttx.bin`, the flat image from
address 0. It needs `riscv64-unknown-elf-gcc` 13.2.0 (with its `rv32im`
libraries), `kconfig-frontends`, `genromfs`, `xxd`, `make` and `git`, and
says what is missing. The build is reproducible: two builds from fresh
clones in different places give the same bytes, and the script checks
them against `nuttx.sha256`, the image `riscv-os/gen/build.py` puts in the
ROM (it refuses any other).

## The port

| | |
|---|---|
| CPU | RV32IM with Zicsr (`-march=rv32im_zicsr_zifencei`), machine mode only: no A, C or F extension, no S- or U-mode, no PMP, no MMU |
| Start | `chip/gq_head.S`: out of reset at address 0, the idle stack above `.bss`, traps to NuttX's common vector; `chip/gq_start.c` clears `.bss`, copies `.data` from the ROM to RAM and starts NuttX |
| Memory | code and read-only data run in place from the ROM (`0x0000_0000`, 256 KiB); `.data`, `.bss`, the stacks and the heap in RAM (`0x1000_0000`, 64 KiB) |
| Interrupts | no interrupt controller: the UART's line is the machine external interrupt itself (NuttX IRQ 27); `chip/gq_irq.c` switches the three interrupts in `mie` |
| Timer | NuttX's `riscv_mtimer` on the CLINT at `0x5000_0000`; `mtime` counts ticks and is taken as 1 MHz (`CONFIG_GQ_MTIME_FREQ`), the rate the workspace runs at; the system tick is 10 ms |
| Console | NuttX's 16550 driver on the UART at `0x6000_0000` (registers a byte apart), interrupt-driven |

It is derived from NuttX's `qemu-rv` chip and `rv-virt` board, and is
under their licence (Apache-2.0); every file keeps the ASF header. Nothing
in NuttX is patched.

The config (`board/configs/nsh/defconfig`) is NuttX's usual NSH: `procfs`
at `/proc`, the line editor, `ls`, `cat`, `echo`, `ps`, `free`, `uname`,
`help` and the rest of NSH's built-in commands, and six demo programs
that use the computer's own devices (`apps/gq`, built as NSH builtins; no
memory protection, so they read and write the device registers directly):

| Command | |
|---|---|
| `snake` | Snake on the screen: `w a s d` or the buttons steer, the LEDs fill as the score climbs, a beep when it eats; `q` or SELECT quits |
| `life` | Conway's Game of Life on the screen (a 64 x 64 torus); `r` or START a new soup, `q` or SELECT quits |
| `plasma` | moving colours on the screen; `q` or SELECT quits |
| `leds [knight\|count\|blink] [ms]` | the eight LEDs |
| `tune [notes...]` | Ode to Joy, or your own: `tune c e g c5/2` (a..g, `r` rest, `#`, octave digit, `/n` eighths) |
| `beep [hz [ms]]` | a tone on the loudspeaker |

`build.sh` copies `apps/gq` into NuttX's apps (`games/gq`); `CONFIG_GQ_DEMOS`
in the defconfig turns them on.

## What it costs

| | |
|---|---|
| image | 152,416 bytes (`text` 151,512, `data` 904; `bss` 9,136), 104 KB of the ROM free |
| RAM after boot | 50 KB of the heap free (`free`) |
| to the first `nsh>` | 88,474 ticks (74,000 instructions): 0.09 s at the workspace's 1 MHz |
| the same at Max, native | 0.008 s on the JIT (11.3 M ticks/s; it compiles in 14 ms first), 0.08 s on the interpreter (1.1 M ticks/s): `gatequest run riscv-os/workspace --ticks 88474 --jit` |
| the same at Max, in the browser | about 0.01 s on the wasm JIT (5 to 10 M ticks/s), 0.11 s on the interpreter (0.79 M ticks/s): the scene `web.riscv-os.nsh` in headless Chromium |
| a command | `uname -a` 58,000 ticks, `ls /proc` 122,000, `ps` 466,000, `help` 305,000 |

Measured on a shared 4-core x86 machine; the scenes `riscv-os.nsh.boot`
(native) and `web.riscv-os.nsh` (`cargo xtask perf scenes web`) run NSH
for as many ticks as its boot takes.

## Tests

- `riscv-os/gen/build.py` runs the image on the model first, then stores
  the test `runs nuttx`: from power-on to 1.3 million ticks, typing
  `echo hi`, `ls /` and `free`; it checks the registers, `mtime`, `mcycle`,
  `minstret` and the trap CSRs against the model, and what the terminal
  shows.
- `src/sim/tests/terminals.rs` (`typing_into_nsh_on_riscv_os`) boots the
  shipped workspace in the app, clicks its terminal and types a command
  with a Backspace in it.
