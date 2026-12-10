# Suites of the `riscv-os` computer

As for `riscv` (riscv/tests/README.md): beside the tests stored in the
workspace, suites run on the whole computer through the native suite
runner (`docs/suite-runner.md`).

```sh
riscv-os/tests/build.sh     # fetch and build the ISA tests, run each on the model, write the configs
riscv-os/tests/run.sh       # run them all on riscv-os/workspace
```

Needs clang, ld.lld and llvm-objcopy.

## The official ISA tests

[riscv-tests](https://github.com/riscv-software-src/riscv-tests) (BSD
3-clause) is fetched into `riscv-os/tests/riscv-tests/` at the same
commit `riscv` uses, with its `env` submodule (for `encoding.h`); nothing
of it is kept in this repository. Built: `rv32ui` (40), `rv32um` (8) and
`rv32mi` (14), all for RV32IM with Zicsr and Zifencei.

The programs are written against an environment header. Ours,
`env/riscv_test.h`, follows the standard "p" environment (machine mode; a
trap vector that hands traps to a test's `mtvec_handler`; pass and fail by
ECALL, the case number in `gp`), with the two differences of this
machine:

- pass and fail end in jumps to themselves at fixed addresses, 8 and 4,
  which the runner's `klaus` kind watches;
- the program is in a ROM, so its data is copied to RAM first.

Not built, and why:

| Test | |
|---|---|
| `rv32ui fence_i` | rewrites its own code; the code is in a ROM |
| `rv32ui ma_data` | loads and stores across word boundaries, which this machine traps (rv32mi's `*-misaligned` and `ma_addr` check the traps) |
| `rv32mi pmpaddr` | needs PMP, which this machine does not have |
| `rv32mi breakpoint` | needs the debug triggers (`tselect`), which it does not have |

## Our own tests

`hand/*.S`, in the same environment, cover what the riscv-tests do not
on a machine without S-mode:

| Test | |
|---|---|
| `interrupts` | the CLINT (mtime counts, mtimecmp by halves and bytes, the `time` CSR), the timer and software interrupts, their priority, what a trap and MRET do to mstatus, WFI, mcycle and minstret (a divide is 34 ticks and one instruction) and writing them |
| `illegal` | 32 illegal encodings each trap with mtval the instruction and mepc its address; 13 close but legal ones do not; misa, the ID registers, the fields of mstatus, mie, mtvec and mepc |
| `external` | the external interrupt line (`external_irq` of the root), driven from outside: its first line says when. The suite runner cannot drive it, so it runs as a stored test of the workspace only |

Every test, ours and the official ones, must pass on the reference model
(`riscv-os/model/rv32os.py`) before its config is written. Changing a
line of the model (no MPIE on a trap, mtval 0 for an illegal instruction,
the interrupt priority, an allowed funct3) makes at least one of them
fail.

## Co-simulation

For `rv32mi` and `hand`, the sets with traps, `build.sh` also has the
model write the PC at the end of every instruction or trap, and the
runner's `nestest` kind checks that the circuit follows it tick for tick
(`cosim-*.json`).
