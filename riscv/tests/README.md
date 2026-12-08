# Suites of the `riscv` computer

Beside the tests stored in the workspace (every chip has its own; the MCP
server's `test` runs them), two suites run on the whole computer through
the native suite runner (`docs/suite-runner.md`).

```sh
riscv/sw/build.sh        # the programs (for the co-simulation)
riscv/tests/build.sh     # fetch and build the ISA tests, write the configs
riscv/tests/run.sh       # run them all on riscv/workspace
riscv/tests/run.sh riscv/workspace -- --unoptimized   # the same with the simulator's word passes off
```

Needs clang, ld.lld and llvm-objcopy, as the programs do.

## The official ISA tests

[riscv-tests](https://github.com/riscv-software-src/riscv-tests) (BSD
3-clause, The Regents of the University of California) is fetched into
`riscv/tests/riscv-tests/` at a fixed commit; nothing of it is kept in
this repository. Its `rv32ui` programs test every RV32I instruction, a
few dozen cases each.

The programs are written against an "environment" header that says how a
test starts and reports. Ours is `env/riscv_test.h`: the test's data is
copied from the ROM to RAM (as `crt0.S` does), and pass and fail are two
jumps to themselves at fixed addresses, 8 and 4. The runner's `klaus`
kind watches the PC at every finished instruction (`boundary`:
`program.ready`) and passes when it stays at 8. On a failure, register
`gp` (x3, `cpu/registers/x@3`) holds the number of the failing case.

`rv32um` (`riscv/tests/build.sh rv32um`, built for `rv32im`) tests the
eight M instructions the same way, including division by zero and the
signed overflow. A multiply or divide holds the CPU for 34 ticks with the
PC unchanged, so the runner's boundary is `ready == 1 && busy == 0` (the
program ROM's `ready` and the M unit's `busy`), not `ready` alone.

Two programs of the set are not built, because they test what this
machine does not claim: `fence_i` (code that rewrites itself; the program
is in a ROM) and `ma_data` (loads and stores across word boundaries).

## Co-simulation

`riscv/model/rv32.py` is a model of the whole machine. `build.sh` has it
write the PC of every instruction of `selftest`, `hello` and `hello_rs`,
and the runner's `nestest` kind checks that the circuit executes the
same instructions in the same order, to the halt.

## The games

`games.py` plays `snake` and `blocks` on the model, holding keys by what
the screen shows, and checks two things a random game seldom shows: the
snake's head may enter the cell its tail is leaving (down, left, up with
the four-cell snake of a new game), and a full row of `blocks` clears
and brings the rows above it down (the well is written into the model's
RAM so that the falling piece completes the last row). `run.sh` runs it
last; it needs only Python and the built programs.

## Results

40 of 40 `rv32ui` programs, 8 of 8 `rv32um` programs and the 5 traces pass, with the simulator's
optimising passes on and off, and both game checks pass.
