# Performance

How fast Gate Quest is, how to measure it, and how regressions are caught
(issue #110). Everything goes through one entry point:

```sh
cargo xtask perf <command>     # alias for: cargo run -q -p xtask -- perf <command>
```

| command | what it does |
|---|---|
| `perf list` | the benchmark suites |
| `perf bench [--quick] [--suite S] [--filter RE]` | run the criterion suites, write `<target>/perf/results/<label>.json` and `<target>/perf/latest.json` |
| `perf compare <base> [<head>]` | compare two result files or two git revisions: a table with % change and noise bounds |
| `perf check` | measure the deterministic metrics and fail if they regressed against `perf/baseline.json` |
| `perf bless [--instructions]` | measure and rewrite `perf/baseline.json` |
| `perf flamegraph <target> [-- args]` | `perf record -g` and an SVG flamegraph |
| `perf stat <target> [-- args]` | hardware counters with `perf stat` |

`<target>` is cargo's target directory: `$CARGO_TARGET_DIR` if set,
otherwise `target/`. Nothing here is a dependency of the game: the
benchmarks live in `logi-sim/benches` (dev-dependencies) and in the `perf`
and `perf-metrics` workspace crates, the orchestration in `xtask`; the game
links none of them.

For the simulator's tick loop itself (what the time goes into, and what
was tried), see [`logi-sim/PROFILING.md`](../logi-sim/PROFILING.md).

## Layout

```
logi-sim/benches/sim.rs     suite "sim": tick throughput, compile time, passes, threads
logi-sim/benches/engine.rs  suite "engine": engine overhead
perf/                       crate `perf`: shared fixtures + app-side suites
  src/lib.rs                catalog, gallery designs, headless Bevy app
  benches/gallery.rs        suite "gallery": cpu16 / cpu16_rtl ticks and compile
  benches/app.rs            suite "app": documents, design_of, routing, edits, undo, Check, Make chip
  benches/frame.rs          suite "frame": headless frame time
  metrics/                  crate `perf-metrics`: deterministic metrics (for perf check)
  baseline.json             the checked-in baseline
xtask/                      crate `xtask`: the `perf` commands
examples/cpu_bench.rs       one-shot CPU report (also a profiling target)
```

The `perf-metrics` crate is separate from `perf` so that only it turns on
logi-sim's `counters` feature: the benchmarks and the game build without
it. (A workspace-wide command such as `cargo test --workspace` builds
logi-sim once with the feature on for everyone; that only adds a few
integer additions per settle.)

## Benchmarks

| suite | group | what |
|---|---|---|
| sim | `sim/dag32/{10000,100000,1000000}` | one tick of a random word-level DAG, inputs changing every tick (instructions/s) |
| sim | `sim/gates1/{10000,…}` | the same, 1-bit gates |
| sim | `sim/sequential/{cpu,cpu_bitblasted,datapath32,…}` | the testkit CPU and a sequential datapath, word-level and bit-blasted |
| sim | `sim/compile/gates1/{100000,1000000}` | a full compile |
| sim | `sim/compile_pass/<design>/<pass>` | one compiler pass (validate, elaborate, loop_check, lower, simplify, lift, levelize, pack, renumber), via `compile_observed` |
| sim | `sim/threads/<design>/{1t,2t,4t}` | one tick on 1, 2 and 4 threads |
| engine | `engine/batch/{sim_run_1000,core_step_1000}` | 1000 ticks directly and through `EngineCore` (chunking, clock reads) |
| engine | `engine/publish/{0,16,all}` | one probe frame |
| engine | `engine/mem_probe/{changed,unchanged}` | a frame with a memory probe |
| engine | `engine/reset`, `engine/install` | power-on reset, program swap with state carry-over |
| engine | `engine/threaded/step_{1,1000}_sync` | a round trip to the worker thread |
| gallery | `gallery/tick/{cpu16,cpu16_rtl}/{default,editor}` | one tick of the gallery CPUs, compiler defaults and the editor's options |
| gallery | `gallery/compile/{cpu16,cpu16_rtl}/{default,editor}` | compiling them |
| app | `doc/parse_v6/<id>`, `doc/expand_v6/<id>` | version 6 text → `SourceFile` → documents |
| app | `doc/write_v5/<id>`, `doc/read_v5/<id>` | the version 5 save, both ways |
| app | `design_of/<id>` | workspace → `logi_sim` design |
| app | `routing/full/<id>`, `routing/drag/<id>` | routing every wire, and the incremental route of one dragged part |
| app | `routing/rubber_band/<id>` | the rubber band while drawing a wire (`wiring::band_route`) |
| app | `bridge/edit/cpu16` | one design edit through ECS, bridge, inline compile and the undo snapshot |
| app | `history/undo_redo/cpu16` | undo + redo of one step |
| app | `challenges/check/adder8` | the Check of a challenge |
| app | `chip/plan/<id>` | `plan_chip` of every part of a root circuit |
| mcp | `mcp/{build,edit,outline,make_chip,expand,test}` | the MCP server's document tools on one circuit of 10,000 parts (`src/workbench`): the request that makes it, a small edit, its outline, a chip of 1,000 of its parts, a 64-bit adder expanded to gates, a stored test |
| frame | `frame/idle/<id>` | one `App::update` of a large circuit, paused |
| frame | `frame/drag/cpu16` | a frame while dragging a part |
| frame | `frame/running/{cpu16,cpu16_rtl}` | a frame while the CPU runs unlimited on the worker thread |

`<id>` is `cpu16` and `cpu16_rtl`, plus `cpu_fibonacci`, `screen_text` and
`multiplier` outside quick mode. Every case is deterministic: fixed
seeds, fixed designs, fixed inputs.

Not covered yet: the circuit statistics of issue #107 (add `stats/<id>`
to `app.rs` and, if they are deterministic, their counts to
`perf-metrics`).

### Running

```sh
cargo xtask perf bench                      # everything (tens of minutes)
cargo xtask perf bench --quick              # criterion --quick, no 1M-node cases (a few minutes)
cargo xtask perf bench --suite gallery      # one suite
cargo xtask perf bench --filter 'gallery/tick/cpu16/'   # criterion's regex filter
```

`--quick` passes criterion's `--quick` (sample until significant, not
for a fixed time) and sets `PERF_QUICK=1`, which the suites read to leave
out their largest cases. Plain `cargo bench -p logi-sim` / `-p perf`
works too; results then land in criterion's usual `<target>/criterion`.

Each run writes one JSON file: per benchmark the typical time of one
iteration in ns with its 95% confidence interval and the declared
throughput, plus the deterministic metrics, the git revision and the
host.

### Comparing

```sh
cargo xtask perf compare HEAD~ HEAD          # two revisions
cargo xtask perf compare main                # a revision against the working tree
cargo xtask perf compare old.json new.json   # two result files
cargo xtask perf compare old.json            # a result file against latest.json
cargo xtask perf compare HEAD~ HEAD --quick --suite gallery
```

A revision is checked out with `git worktree add` under
`<target>/perf/worktrees/<sha>`, benchmarked there (with the suite list of
the checkout you run from; suites missing in that revision are skipped),
and the worktree is removed afterwards. Both sides build into the same
target directory, so dependencies are compiled once. Results of revisions
are kept in `<target>/perf/results/rev-<sha>.json` and reused by later
comparisons with the same settings.

The table shows, per benchmark, both times, the change, and its noise
bounds: from the base's upper to the head's lower confidence bound, and
from the base's lower to the head's upper one. A change is called
`faster`/`slower` only when the whole range is beyond `--noise` (2% by
default); otherwise `~`. Changed deterministic metrics are listed below.
Compare runs on the same, quiet machine: a laptop on battery or a busy CI
runner moves wall-clock times by more than 2%. `--quick` samples little,
so its intervals are optimistic: on a loaded 4-vCPU VM, `perf compare
HEAD~ HEAD --quick --suite engine` over two revisions with the same
simulator code called five of eleven benchmarks changed, one by 73%.
Use full runs, and repeat a surprising result, before believing it.

## The regression gate

Wall-clock times are too noisy to gate on. `perf check` gates on counts
that are the same on every machine and every run, measured by
`perf-metrics`:

| metric | kind | threshold |
|---|---|---|
| `nodes.<case>` | primitive nodes after flattening | +3% |
| `program.<case>.<opts>.{instrs,slots,packed_words,packed_lanes,commits,blocks}` | compiled program size | +3% |
| `tick.<case>.<opts>.ops` | operations executed per tick: instructions + packed words + commits (logi-sim feature `counters`) | +3% |
| `tick.<case>.<opts>.allocs` | heap allocations in 1000 ticks (counting global allocator in `perf-metrics`) | any increase |
| `engine.<case>.allocs` | heap allocations in 100 engine frames (100 ticks + a probe frame of every root net) | any increase |
| `instructions.<cpu>.default.per_tick` | instructions per tick from `perf stat` (optional) | +3% |

Cases: `cpu16` and `cpu16_rtl` (gallery; `<opts>` = `default` and
`editor`), `testkit_cpu`, `dag32_10k` and `gates1_100k` (`default`).
Thresholds are in `perf/baseline.json` (`thresholds`, per kind). A metric
that improved beyond its threshold passes with a note; bless it so it
cannot silently come back. A metric missing from the measurement fails.

```sh
cargo xtask perf check        # exit 1 on a regression
cargo xtask perf bless        # rewrite perf/baseline.json; review and commit it
```

Bless when a change is intended (a new compiler pass that trades size for
speed, a gallery circuit redesigned) and say why in the commit. The
`counters` feature is off by default and the counting code is compiled
out without it (`#[cfg(feature = "counters")]`); the allocation counter
exists only in the `perf-metrics` binary.

Instruction counts need hardware counters. Many VMs and containers do
not expose them (`perf stat` prints `<not supported>`), so the checked-in
baseline has none. On a machine that has them, `perf bless --instructions`
adds them; `perf check` then gates on them where they can be measured and
skips them, with a note, where they cannot.

CI: `.github/workflows/perf.yml` runs `cargo xtask perf check` (Linux) on
pull requests into `main`, pushes to `main` and manual runs
(`workflow_dispatch`), within the same runner budget as `ci.yml`. Run it
yourself before opening a PR into another branch.

## Profiling

`perf flamegraph` and `perf stat` need Linux `perf`. The xtask looks for
it on `PATH` (or `$PERF`) and explains how to get it when it is missing:

- **nix**: the dev shell has `perf`, `cargo-flamegraph` and `cargo-pgo`:
  `nix develop` in a normal checkout. Just perf:
  `nix shell --inputs-from . nixpkgs#perf`. Nix does not accept a git
  worktree as a flake reference; use the path form there:
  `nix shell --extra-experimental-features 'nix-command flakes' --inputs-from path:$PWD nixpkgs#perf -c cargo xtask perf flamegraph ...`
- **Debian/Ubuntu**: `sudo apt install linux-tools-common linux-tools-$(uname -r)`
- **Fedora**: `sudo dnf install perf`; **Arch**: `sudo pacman -S perf`

Sampling user space needs `kernel.perf_event_paranoid` ≤ 2 (the usual
default); kernel stacks need ≤ 1.

```sh
# The tick loop alone: perf-metrics' `ticks <case> <n> [default|editor|raw] [threads]`
# builds one design and runs n ticks, nothing else.
cargo xtask perf flamegraph bin:perf-metrics -- ticks cpu16 300000
cargo xtask perf flamegraph bin:perf-metrics -- ticks cpu16_rtl 20000000
cargo xtask perf flamegraph bin:perf-metrics -- ticks gates1_1m 300 raw 4
# The one-shot CPU report (includes compiling and the halt measurement):
cargo xtask perf flamegraph example:cpu_bench -- 500000 cpu16
# A criterion suite, run for 10 s without analysis (--profile-time). Its
# setup (building every design of the file) is in the profile too.
cargo xtask perf flamegraph bench:frame
# Hardware counters:
cargo xtask perf stat bin:perf-metrics -- ticks cpu16 100000
```

The JIT backend (logi-sim feature `jit`, issue #117) against the
interpreter: µs per tick, tick by tick and in `run` batches, µs per CPU
instruction for the gallery CPUs, and the JIT's compile time:

```sh
cargo build --profile profiling -p perf-metrics --features jit
target/profiling/perf-metrics jit cpu16        # any `ticks` case; [OPTIONS] [seconds]
```

JIT-compiled code shows up in a profile as `[JIT]` with its function
names (`super<k>`, `settle<k>`, `commit<k>`); `perf report --sort dso`
splits a run between generated code and the rest.

### SIMD code generation: measured, not built

The compiler orders a body into blocks of one op and rank whose
instructions never read each other, so a run of them could be one vector
operation. `LOGI_JIT_RUN_STATS=1` (see `sim/jit/tune.rs`) prints, for
every superstep compiled natively, how its live instructions group into
such runs and where their operands are. Measured 2026-12-10 with
`nes_bench <workspace> --only "JIT: run(n), variants + fusion"` (per
superstep: one NES CPU cycle of 3 ticks, one Game Boy M-cycle of 4):

| | NES (`nes/workspace`) | Game Boy (`gb/workspace`, Libbet) |
|---|---|---|
| Time in generated code (`perf`, `cpu-clock`) | 89% (glue, compile and the rest 11%) | 93% |
| Live instructions, unguarded / guarded | 1 300 / 1 376 | 3 376 / 2 775 |
| Unguarded in runs of ≥ 2 / ≥ 4 / ≥ 8 | 1 026 / 727 / 422 | 2 591 / 2 160 / 1 643 |
| Their operands: from memory / in a register | 1 432 / 450 | 3 938 / 1 315 |
| Operand lanes contiguous with the previous lane | 257 of 1 882 | 972 of 5 253 |
| Unguarded instructions a slot layout could vectorize, at most | 70 (5%) | 348 (10%) |

The runs are long enough; their operands are not where a vector can take
them. The largest runs are `Shr` of one word by a different literal per
lane (bit slices: a vector shift needs one amount, and Cranelift's x86
vector shifts take a scalar), `And`/`Not`/`Mux` of 1-bit values, and
`Mux` of bytes. Built from scattered slots, a 2-lane vector costs two
loads per operand and two stores, as many instructions as the two scalar
operations, which already read an operand from memory in the instruction
itself and keep forwarded results in registers. The upper bound in the
last row counts runs whose literal fields agree and whose every operand
is a splat, already contiguous, lane-aligned with one earlier run's
results, or read only from slots no settle writes (state, inputs,
constants), and ignores that one slot cannot sit next to several
different neighbours; even if all of it halved in cost, a tick would be
3 to 5% faster, below what these shared hosts can resolve (15 to 25%).
The generated code already runs under one machine cycle per instruction of
the program (the NES superstep is about 17 bytes of code per
item), so SIMD would have to remove instructions, not issue them faster.

### Counting executed instructions

Changes of a few percent are below what wall-clock runs on a shared host
resolve. Valgrind counts the instructions a run executes, deterministically,
JIT code included; the difference between two run lengths is the cost
per tick, without compile and set-up. Valgrind does not run AVX-512, so
build for x86-64-v3 into a target directory of its own (the JIT then
compiles for the CPU valgrind reports):

```sh
RUSTFLAGS="-C target-cpu=x86-64-v3" CARGO_TARGET_DIR=target-vg \
  cargo build --release --features jit --example nes_bench
for n in 200000 600000; do
  valgrind --tool=callgrind --smc-check=all-non-file --callgrind-out-file=/dev/null \
    target-vg/release/examples/nes_bench nes/workspace $n \
    --only "JIT: run(n), variants + fusion" 2>&1 | grep Collected
done   # (Ir(600000) - Ir(200000)) / 400000 = instructions per tick
```

(`--only` matches the headline run of both programs nes_bench compiles,
`default` and `debug (editor)`, so the figure is their sum.)

### Bit slices

`Shr` (a bit field of a word) is the largest group of instructions the
NES and Game Boy run on every tick (about 310 of the 1 300 unguarded
instructions of an NES superstep, 570 of 3 380 on the Game Boy; half of
them one bit wide). `LOGI_JIT_RUN_STATS` also lists who reads them. Most
are stored (191 of 310 on the NES, 433 of 566 on the Game Boy: a reader is
in a later chunk), so folding a slice into its reader (a bit test feeding
a `cmov`) would remove almost none of them: only 4 and 9 one-bit slices
are read in their chunk by a select alone. What they cost is the code
of each: a shift overwrites its register, so the many slices of one word
each began with a register copy (`mov`, `shr`, `and`). Native code now
takes a slice by rotating when the mask clears the bits a rotation wraps
around (`clif::shift_right`), which with BMI2 is one `rorx` into a new
register (`rorx`, `and`). Measured 2026-12-10 against `dev/sim-v2`:

| | NES | Game Boy | RISC-V |
|---|---|---|---|
| Static code of the NES superstep | 13 101 to 12 821 instructions (-2.1%) | | |
| Executed instructions per tick (valgrind, both programs) | 4 946 to 4 852 (-1.9%) | 9 771 to 9 633 (-1.4%) | 2 042 to 1 998 (-2.2%) |
| k ticks/s, median of 5 interleaved runs (range) | 7 171 (6 951-7 258) to 7 238 (6 422-7 399), +0.9% | 2 304 (2 266-2 411) to 2 380 (2 266-2 425), +3.3% | 21 986 (20 996-22 778) to 23 375 (22 674-23 420), +6.3% |
| The same on the NES workspace with APU stage B (`dev/sim-v2` at `dd5b06f`): executed per tick | 5 117 to 5 001 (-2.3%) | | |
| k ticks/s there | 6 903 (6 030-7 081) to 6 779 (6 249-6 994), -1.8% | | |

So about 2% fewer instructions on every console, which wall-clock runs on
this host resolve only on the RISC-V computer.

Tried and dropped: computing `Mux` in 64 bits so that a stored result
needs no zero extension after its 32-bit `cmov` (325 such `mov`s in the
NES superstep): extending its operands cost more (13 347 instructions).

`ticks` cases: the gated ones (`cpu16`, `cpu16_rtl`, `testkit_cpu`,
`dag32_10k`, `gates1_100k`) and the profiling-only `gates1_1m` and
`dag32_1m`. Findings from profiling the tick loop are in
[`logi-sim/PROFILING.md`](../logi-sim/PROFILING.md).

Targets are built with the `profiling` profile (release optimizations without
LTO, 16 codegen units but one for logi-sim, line tables kept), which
`perf bench` uses too, so profiling reuses the benchmark build. (The
default `bench` profile's fat LTO with one codegen unit and full debug
info needs more memory than a 16 GB machine has for the Bevy crates.)

The SVG lands in `<target>/perf/profiles/<target>-<args>.svg` with the
folded stacks (`.folded`, for diffing with `inferno-diff-folded`) and the
raw `perf.data` (`perf report -i ...`; large, delete it when done).
Stacks are unwound through frame pointers by default (`--call-graph fp`):
every sample keeps its leaf function, and the simulator's kernels are
inlined into `logi_sim::sim::code::exec` anyway, but callers in code built
without frame pointers may be cut short. `--call-graph dwarf` unwinds
fully; on the 600 MB binaries that link Bevy it lost most samples in
testing, so use it with small targets (or rebuild with
`RUSTFLAGS='-Ctarget-cpu=native -Cforce-frame-pointers=yes'`, a full
rebuild). Sampling works in VMs and containers; hardware counters often
do not (see `perf stat`).

### Reading a flamegraph

Each box is a function; its width is the share of samples in which it was
on the stack, and the boxes above it are what it called. The x order is
alphabetical, not time. Look for wide plateaus: a wide box with nothing
above it is where the time is spent itself (for the simulator usually
`logi_sim::sim::code::exec` and its kernels `seq`, `plain`, `packed`). Hover
for the sample count, click to zoom, Ctrl+F to highlight a name. For the
tick loop, compare the gate and word CPUs: the gate CPU spends its time in
1-bit `seq` blocks, the word CPU in fewer, wider instructions.

## Enable guards: why no static threshold fits every design

The compiler skips the cone of a mux arm when the select picks the other
arm (`logi-sim/src/compile/guard.rs`; the JIT turns each guarded range
into a test and a branch). What it keeps is tuned by two sizes: the
fewest instructions of a region (`MIN_REGION`, 12) and of a guarded
range (`MIN_RANGE`, 8: a region with nested regions or shared values is
cut into several ranges, and the ones under 8 instructions run
unguarded). Both were measured on the NES console and the Game Boy, and
they pull in opposite directions:

- On the Game Boy (Libbet, 1.05 to 1.5 M ticks/s) the ranges under 8
  instructions were 267 of the 337 in the fused phase that clocks the
  machine, and running them unguarded was 40% faster. Their conditions
  (the CPU's and the sound channels' enables) toggle every few ticks, so
  their branches mispredict, though they skip often (0.7 to 0.9).
- On the NES (`nes_bench`, `JIT: run(n), variants + fusion`) every
  variant that keeps fewer, larger ranges lost 8 to 22%: merging
  adjacent small ranges under their common conditions, folding a small
  range into a neighbour, a larger size for nested regions, and merging
  only ranges under 16 or 40 instructions (the last: Libbet +6 to 9%,
  `nes_bench` median 4450 to 3972 k ticks/s). Its small guards guard
  idle units with predictable conditions, so their branches are nearly
  free.

What separates the two is the toggle rate of a guard's condition, not
its size, its depth or its static skip rate, so a single static value (or
rule) trades one console against the other. The machine-independent part
(`MIN_RANGE`) is the one that is right for both, and is what is built.

Not built: a profiled layout. Sample the guards' condition slots over a
few thousand fused ticks (the specialization window already collects
settled slot rows), estimate each condition's toggle rate, run
`guard_with` again with a cost per condition (keep a range only when its
skip rate times its size exceeds the branch's cost times the toggle rate)
and install the bodies as the specialization layer does
(`sim/spec.rs`). It touches `sim/mod.rs`, `sim/spec.rs` and the JIT
rebuild; the expected gain is the 6 to 9% the merges gave on the Game Boy,
with the NES left as it is. The JIT's own knobs (`LOGI_JIT_REMAT`,
`LOGI_JIT_CHUNK`, 32-bit narrowing) sit on a plateau on Libbet. What is
left of the Game Boy's sound cost is mostly instructions no guard can
skip: about 700 of the 2,300 unguarded instructions of the fused phase are
the sound channels' next-state logic, whose nested `if` structure is
what gets cut into small ranges; rewriting the Verilog (decoding the write
strobes inside an arm, a read port of its own for the wave RAM, per-byte
enables for it) changed the executed operations by -1% to +1%.

## Adding a benchmark

1. Pick the suite: simulator-only code goes to `logi-sim/benches/` (no
   Bevy), anything that needs the app's types to `perf/benches/`. Shared
   inputs (catalog, gallery designs, the headless app) are in
   `perf/src/lib.rs`.
2. Write a criterion function in the file and add it to its
   `criterion_group!`. Name groups `<area>/<what>` and ids after the case
   (`BenchmarkId::new(case, variant)`), so filters and comparisons line
   up. Use fixed inputs and seeds; set `Throughput::Elements` where a rate
   means something.
3. Respect quick mode: leave the largest cases out when `perf::quick()`
   (or `PERF_QUICK`) is set.
4. A new bench file needs a `[[bench]]` entry (`harness = false`) in its
   crate's `Cargo.toml` and a `Suite` in `xtask/src/bench.rs`.
5. If the change has a count that is the same on every run (a size, an
   operation count, an allocation count), add it to
   `perf/metrics/src/main.rs` and bless the baseline, so `perf check`
   gates it.

## Updating the baseline

```sh
cargo xtask perf check     # see what moved
cargo xtask perf bless     # accept it
git diff perf/baseline.json
```

Commit the new baseline with the change that caused it, and say in the
message why the numbers moved.
