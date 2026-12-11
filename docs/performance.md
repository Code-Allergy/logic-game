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
| `perf scenes <run\|list\|compare\|ab\|calibrate\|web>` | the scene catalog: ~110 situations in one process, per-commit results, interleaved A/B (see [Scenes](#scenes-many-situations-one-run)) |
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
perf/scenes/*.json          the scene catalog; its runner is src/workbench/scenes/ in the game crate
                            (perf/src/bin/scenes.rs and `gatequest bench` are its front ends)
perf/roms.sh                fetches / builds the ROMs the console scenes load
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

## Scenes: many situations, one run

The criterion suites above measure one function each, with statistical
rigour and a long run. **Scenes** are the other half: a catalog of ~110
situations (consoles, gallery circuits, pathological designs, editor-path
costs), each a small declarative JSON entry, measured in **one process**
so that a design is read, flattened and compiled once for every scene that
starts from it. The quick tier runs the 95 quick scenes in about
1½–2 minutes on a 4-core machine, each tick scene for at least 200 ms per
repetition and five repetitions; the full tier adds the long and
option-sweep scenes and measures four times as long.

```sh
sh perf/roms.sh                          # once: test ROMs for the console scenes (optional)
cargo xtask perf scenes run              # quick tier: table + <target>/perf/scenes/quick-<rev>.json
cargo xtask perf scenes run --tier full
cargo xtask perf scenes run --filter 'nes.*,editor.wave'    # `x*`: prefix, otherwise substring
cargo xtask perf scenes list [--tier full]
cargo xtask perf scenes ab origin/dev/sim-v2             # A/B of the working tree against a revision
cargo xtask perf scenes compare <base> [<head>]          # two stored results
```

The runner is one module of the game crate (`src/workbench/scenes/`), with
two front ends: the perf crate's `scenes` program, which the `xtask`
commands build and drive, and `gatequest bench` (`docs/cli.md`), which takes
the same arguments (`gatequest bench --filter 'nes.*'`, `gatequest bench
compare a.json b.json`) and writes the same result file.

Output, one line per scene: the **median** of the repetitions, the
**noise** (half the min-to-max range as a share of the median) and the
range. Ticks scenes report ticks/s (higher is better); the compile, edit,
analysis and first-frame scenes report milliseconds (lower is better).
Beside the headline the JSON keeps every repetition and extras: setup time
(for the JIT that is its compile), program size (`instrs`, `work`, `slots`,
`depth`), resident-memory delta, state bytes.

### The catalog

| file | scenes | what |
|---|---|---|
| `nes.json` | 22 | NES console: committed cartridge, nestest, the seeded APU register-script ROM; interpreter, JIT, guards/superstep/fusion off, M3 baseline, 4 threads, editor options, a game starting (Start held), the threaded engine (tiered JIT, adaptive spec), `LocalEngine`; compile (default, editor, unoptimized), JIT compile, first frame |
| `gb.json` | 9 | Game Boy: Libbet title and playing, blargg `cpu_instrs` 01, interpreter and JIT, threaded engine, compile |
| `riscv.json` | 8 | RISC-V computer: snake, plasma, tune; interpreter and JIT; compile and JIT compile |
| `riscv-os.json` | 4 | the RISC-V computer with CSRs, traps and the CLINT (riscv-os): riscv's plasma, interpreter and JIT, to compare with `riscv.plasma.*`; compile and JIT compile |
| `gallery.json` | 24 | `cpu16` (gates) against `cpu16_rtl` (word primitives), each interpreter / editor options / JIT; fibonacci CPU, screens, tiny sequential circuits (per-tick overhead), combinational circuits driven by random inputs; compile times |
| `demos.json` | 3 | curriculum ALU, register file, small CPU |
| `stress.json` | 29 | generated shapes (below), the testkit's random DAGs, compile time against size (1M gates), JIT compile time against size |
| `editor.json` | 15 | compile after an edit (full, and with the function-match cache kept: the incremental path), `design_of`, the circuit statistics (`analyze`), waveform recording at 0/1/16 watched nets, first-frame latency |
| `web.json` | 3 | the browser path (`cargo xtask perf scenes web`, below) |

Generated stress designs (`src/workbench/scenes/stress.rs`): `chain` (a deep
combinational path: dependent add/xor stages), `bus` (64-bit words split to
bits, mixed, collected: the bus expand/collect of RTL), `wide` (many
parallel word accumulators), `regs` (thousands of registers on one enable:
what enable guards skip), `fanout` (one bit read by 20,000 registers),
`rings` (inverter rings broken by a `Delay`: loops the compiler accepts), and
the testkit's `dag` / `gates` / `cpu`. They are free-running (a Weyl +
xorshift register feeds them), so `Sim::run` has real activity.

### ROMs

No ROM is committed. `perf/roms.sh` fetches nestest (christopherpow/nes-test-roms)
and a blargg Game Boy ROM, generates a seeded APU register-script ROM
(`nes/model/apu_rom.py`) and builds RISC-V `plasma` and `tune` with
clang + lld (`riscv/sw/build.sh`). Libbet and snake are inside the committed
workspaces. A scene whose file is missing is **skipped** with the reason
(its entry says `"optional": true`); `scenes run --require-roms` turns that
into a failure for a run that must be complete.

### Reading a result

Compare two results with `cargo xtask perf scenes compare` or A/B two builds
with `scenes ab` (below). A change is reported only when it is beyond the
**noise band** `max(floor, hypot(rangeₐ, range_b))`, where each range is
half the min-to-max spread over the median *and* the two sets of
repetitions do not overlap; the floor is 3% (`--floor`). Changes within it
print `~`. Wall-clock numbers on a shared machine drift between runs by
more than a run's own spread, so:

- **Compare like with like**: same machine, nothing else running, and for a
  decision use `scenes ab`, which interleaves the two builds.
- A single `scenes run` against an old file is a hint, not a verdict; repeat
  a surprising result (`--rounds 3` runs the whole selection three times,
  interleaved, and keeps every repetition).

### A/B, interleaved

```sh
cargo xtask perf scenes ab origin/dev/sim-v2             # working tree against that revision
cargo xtask perf scenes ab main HEAD --rounds 4 --reps 3 --filter 'nes.*'
cargo xtask perf scenes ab <rev> --md                    # a markdown table (CI uses it)
```

Both sides are built (the base in a git worktree) and run in alternating
rounds, `A B | B A | A B ...`, each round the whole selection with `--reps`
repetitions; the repetitions of all rounds are merged per side and compared
as above. The runner and the catalog of the head are copied into the base
checkout (`--no-overlay` keeps the base's own), so a revision from before
the catalog exists can be measured with the same harness; the code under
test is each checkout's own. The runner reaches the game crate only
through `crate::sim` and `crate::mcp::{memfile, suite}`, which older
revisions have too, and the overlay declares its module in the base
(`src/workbench/mod.rs`, or an inline `workbench` module in `src/lib.rs`
before there was one). Each revision given by name is checked out in a worktree and built
into a target directory of its own, `<target>/perf/targets/<side>-<sha>`,
never the main one: a build script of an older revision can bake its
checkout's path into a binary that cargo would otherwise reuse for the main
checkout. That costs a full profiling build per revision the first time
(several GB of disk each, kept so that the next run against the same
revision is incremental); `rm -rf target/perf/targets` reclaims it.

### Where results are kept

One JSON file per commit and tier, `<target>/perf/scenes/<tier>-<rev>.json`
(`-dirty` for a tree with changes; `latest-<tier>.json` is the last run), not
git notes and not a committed baseline: scene times depend on the machine,
so a number shared through the repository would compare unlike things, and
notes need extra fetch/push configuration that CI and clones do not have.
What CI needs is a comparison, not a stored number: it builds base and head
on the same runner and runs `scenes ab` (below). `scenes compare <rev>` finds
the stored result of a revision you ran earlier on this machine. The
deterministic gate (`perf check`) stays the only committed baseline.

Result file (`kind: "scenes"`, `schema: 1`): per scene `status`
(`ok`/`skipped`/`failed`), `metric`, `unit`, `better`, `samples` (every
repetition), `median`, `min`, `max`, `mad`, `extras`, `wall_ms`, plus the
revision, tier and host (cpus, CPU model, `jit`).

### CI

`.github/workflows/perf.yml` has a `perf-scenes` job that runs
`cargo xtask perf scenes ab <base> HEAD --md` on pull requests and writes
the table to the job summary. It is **report-only** (`continue-on-error`): a
shared runner's noise is not low enough to gate on, and an A/A run of the
same build on the 4-core development VM called some scenes changed (see
"Noise" below). Gate on the deterministic metrics (`perf check`) and read
the table.

### Perf history

History is kept without any hosted service:

- **Job summary.** The `perf-scenes` job of `perf.yml` writes the A/B table
  to `$GITHUB_STEP_SUMMARY` (base, head, change and noise band per scene;
  slower scenes first, then faster, then the unchanged).
- **Data.** On pushes to `dev/sim-v2` (not PRs) the `perf-history` job runs the
  quick tier and appends **one JSON line** to `history.jsonl` on the orphan
  `perf-data` branch, committed with the workflow's `GITHUB_TOKEN` (the job has
  `contents: write`, nothing else has). A line is `{"rev", "time", "tier",
  "runner": {"id", "cpus", "model", "os", "arch", "jit"}, "scenes": {"<name>":
  [median, min, max]}}`: only the headline metric per scene, about 5 KB.
  `scenes history-line <result.json> --runner <text>` makes the line from any
  result file.
- **Chart.** `perf/history.html` is one self-contained page (inline SVG, no
  libraries). Per scene: the median of each run, the min-to-max band of that
  run (the noise), and a dashed line where the runner changed. Filter by group
  or name, or the last N runs. Opened from disk it asks for a file: download
  `history.jsonl` from the `perf-data` branch and pick or drop it. On GitHub
  Pages it is at `/perf/` and reads `history.jsonl` beside it.
- **Pages.** The job publishes `perf/` into the `gh-pages` branch with
  `target-folder: perf`, which writes and cleans only that folder. The game's
  deploy (`deploy-page.yaml`) keeps it: its deploy step has
  `clean-exclude: perf` and the same `concurrency` group (`gh-pages-push`) so
  the two never push `gh-pages` at once.

Caveat: these are shared-runner numbers. A runner's CPU, neighbours and image
change between runs, so read the chart as a **trend**, not as exact values;
a step that lines up with a dashed runner-change marker is the runner. Do
not gate on it (`perf check` is the gate).

### Noise

Measured on a 4-vCPU VM with nothing else running: an A/A comparison of
the same code (`scenes ab`, 3 interleaved rounds of 3 repetitions) over 83
common scenes called 3 slower and none faster (about 4% false positives);
two plain `run`s of one binary, not interleaved, flagged 12 of 95. So
read a flagged scene as a lead and repeat it with more rounds; gate only on
`perf check`. Millisecond-scale compile and first-frame scenes and the
threaded-engine scenes are the noisiest (bands of 20-40%); ticks scenes of the
JIT and the interpreter are mostly within 1-5%.

### Adding a scene

1. Pick the file by group (`perf/scenes/<group>.json`; a scene's name starts
   with `<group>.`) and add one entry:

   ```json
   {"name": "gallery.lfsr.interp", "about": "tiny: a linear feedback shift register",
    "workspace": "demo:lfsr", "measure": {"ticks": 8000000}}
   ```

2. `cargo xtask perf scenes list --filter gallery.lfsr` to see it parse
   (an unknown key is an error), then `cargo xtask perf scenes calibrate
   --filter gallery.lfsr` and put the suggested `ticks` into `measure`: it
   makes one repetition take about 220 ms, so a result is stable and the
   quick tier stays fast. Tick counts are fixed in the file, not calibrated at
   run time, so two builds do exactly the same work.
3. `cargo xtask perf scenes run --filter gallery.lfsr` and look at the
   noise column; a scene noisier than ~5% needs more ticks or `reps`.
4. A scene that takes more than a few seconds or only sweeps options belongs
   to the full tier (`"tier": "full"`).

### The format

Scenes are the `gatequest-scene` version 1 format of
`docs/cli.md` (the CLI session's proposal) (`name`, `about`, `workspace`, `inputs`, `press`,
`warmup`, `measure`, `runtime`, `off`, `tags`, `optional`), paths relative
to the catalog file, `"workspace": "demo:<id>"` for a built-in. The catalog
files are catalogs (`{"format": "gatequest-scene", "version": 1, "scenes":
[...]}`). Extensions the performance catalog adds (an unknown key is an error
for any reader, so a reader that wants to run the catalog must know them):

| key | meaning |
|---|---|
| `defaults`, `presets`, `use` | `defaults` is merged under every scene of the file (objects merge key by key); `presets` are named fragments a scene `use`s: `"use": ["nestest"]` |
| `kind` | what is measured: `ticks` (default; ticks/s), `compile`, `jit_compile`, `first_frame`, `edit`, `wave`, `analyze`, `design_of` (milliseconds) |
| `runtime` | `interp`, `jit`, `both` (two scenes `<name>@interp`, `<name>@jit`) as in the CLI, plus `local` (`LocalEngine`) and `engine` (the threaded `Engine`) |
| `measure` | `{"ticks": N}` or `{"frames": N}` is the length of **one repetition** (calibrated); frames only for the NES and the Game Boy |
| `warmup` | untimed ticks; at least one repetition's worth is always run first |
| `reps`, `rep_ms` | repetitions (the result is their median); wall time of a repetition of an engine scene |
| `gen` | instead of `workspace`: a generated design, `{"kind": "chain", "len": 2000, "w": 32}` |
| `load` | ROM images into parts: `{"circuit": "cart_nrom", "part": "prg_rom", "file": "../../nes/roms/other/nestest.nes", "skip": 16, "length": 16384, "at": 0}` (the part is the node labelled `part` in the circuit named `circuit`; `file` as in the MCP memory-file format) |
| `type` | text typed into the root's terminal part at a tick: `[{"tick": 300000, "text": "ls\r"}]` (or `frame`; `"terminal"` names the part when the root has several); it goes in as the circuit takes it, like the app's typing ([terminal.md](terminal.md)) |
| `preset`, `off`, `pack`, `partitions` | compiler options: `default`, `editor` (`Options::debug`), `unoptimized`; `off` is a list of `Options` fields to turn off |
| `sim` | `SimOptions` overrides by field name (`guard`, `fuse`, `superstep`, `threads`, `known_bits`, `spec`: `off`/`default`/`interactive`, ...) |
| `stim` | random root inputs every tick (combinational circuits and the simulator's throughput benchmarks) |
| `halt` | a root output that goes to 1 when a program ends; the run restarts from reset (the gallery CPUs) |
| `watches` | `wave`: nets recorded |
| `cache` | `edit`: keep the function-match cache between edits (incremental) |
| `tier` | `quick` (default), `full` or `web` |

Not supported by the scene runner: `rom` (use `load`) and `circuit`.
`press` ticks count from the start of the run (the warm-up included), so a
press after the warm-up gives its tick explicitly. The `local`, `engine`
and `wave` runtimes set inputs between frames, not at a tick: a held
press lands at the first frame boundary at or after its tick, and a press
with a length (`ticks`, `frames`) is refused there (it could start and end
within one frame); use the `interp` or `jit` runtime for those. Typed text
goes in at its tick on `interp` and `jit`, at the first frame boundary at
or after it on `local`, and on `engine` as the run passes it (looked at
every millisecond, warm-up included; `typed_late_ticks` says by how many
ticks at most). A scene that types reports `terminal_sent`, the bytes
its terminals sent, to compare backends.

### The browser tier

`cargo xtask perf scenes web` builds `examples/web_sim_bench` for
`wasm32-unknown-unknown`, runs `wasm-bindgen`, and drives it in headless
Chromium with `examples/web_sim_bench/run.js` (interpreter against the wasm
JIT, interleaved), writing a result with the same scene names
(`web.<name>@interp` / `@jit`) so `scenes compare` reads it. It needs the wasm
target, the `wasm-bindgen` CLI of the lockfile's version, node and
Playwright, and runs for minutes: it is its own tier, not part of the quick
run.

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
| Static code of the NES superstep | 12 724 to 12 450 instructions (-2.2%) | | |
| Executed instructions per tick (valgrind, both programs) | 4 946 to 4 852 (-1.9%) | 9 771 to 9 633 (-1.4%) | 2 042 to 1 998 (-2.2%) |
| k ticks/s, median of 5 interleaved runs (range) | 7 171 (6 951-7 258) to 7 238 (6 422-7 399), +0.9% | 2 304 (2 266-2 411) to 2 380 (2 266-2 425), +3.3% | 21 986 (20 996-22 778) to 23 375 (22 674-23 420), +6.3% |
| The same on the NES workspace with APU stage B (`dev/sim-v2` at `dd5b06f`): executed per tick | 5 117 to 5 001 (-2.3%) | | |
| k ticks/s there | 6 903 (6 030-7 081) to 6 779 (6 249-6 994), -1.8% | | |

So about 2% fewer instructions on every console, which wall-clock runs on
this host resolve only on the RISC-V computer.

Tried and dropped: computing `Mux` in 64 bits so that a stored result
needs no zero extension after its 32-bit `cmov` (325 such `mov`s in the
NES superstep): extending its operands cost more (13 027 instructions).

(Static counts are instructions in `objdump -D` of the superstep's
functions, from a temporary dump of Cranelift's code buffers; the first
figures published here counted objdump's continuation lines too.)

### Commits in the superstep

A register's commit (`Commit::Copy`, `state = next`) ran after its
body's settle, but `next` is computed somewhere in the settle, mostly in
an earlier chunk: it was stored there and loaded back by the commit, and
the commit stored the state. In the NES superstep 135 of 159 copies
loaded their `next` (Game Boy: 183 of 217). Inside the superstep's
stream, each copy of a settle whose commits follow it now goes right
after the later of the last write of its `next` and the last read of
its state (`superstep::early_copies`; never inside a guarded range), so
that `next` is usually still in a register (NES: 111 of 159, Game Boy:
143 of 217). And the slots stored at the end of a superstep (`live_end`)
are now every state slot and what the commits of its last settle read,
not every commit's reads: the other phases' commits read what their own
settle writes first.

Measured 2026-12-10 against the rorx change alone, NES workspace with
APU stage B:

| | NES | Game Boy | RISC-V |
|---|---|---|---|
| Static code of the superstep | 14 817 to 14 547 (-1.8%) | 31 847 to 31 886 (+0.1%; where the chunks cut guarded ranges moves it by more: 31 400 to 31 886 for chunks of 120 to 136 items) | 1 222, unchanged (its copies all commit phase 0, at the start) |
| Executed instructions per tick (valgrind) | 5 002 to 4 865 (-2.8%) | 9 633 to 9 544 (-0.9%) | 1 998, unchanged |
| k ticks/s, interleaved, median (range) | 14 rounds: 6 826 (5 987-7 048) to 7 040 (5 944-7 268), +3.1% | 6 rounds: 2 269 (2 157-2 315) to 2 244 (2 080-2 347), -1.1% | 4 rounds: 19 280 (18 066-21 736) to 20 784 (20 485-22 578), +7.8%, with identical code: the noise |

### Depth-first settles in the superstep

Where a superstep's memory traffic comes from, measured 2026-12-11. This VM
has no hardware counters, so cache misses come from cachegrind's simulated
caches (`valgrind --tool=cachegrind --cache-sim=yes`, the difference of
two run lengths, both programs of nes_bench), and the causes of slot loads
and stores from a temporary count in the code generator:

| per tick | NES (nestest) | Game Boy (Libbet) | RISC-V (snake) |
|---|---|---|---|
| Slots | 2 971 (23 KiB) | 4 871 (38 KiB) | 408 (3 KiB) |
| Data references / instructions | 51% | 46% | 44% |
| L1d misses per tick (rate) | about 1 (0.04%) | about 3 (0.07%) | about 0 |

The slots fit the 48 KiB L1d, and memories are read about a hundred times
per superstep, so the cost is the number of loads and stores, not misses
or bytes: a slot layout for locality, or packing bits to touch fewer
bytes, cannot pay. Per superstep, about half of the slot loads and stores
were a value stored in one chunk function and loaded back in a later one
(Game Boy: 2 140 of 3 596 stores, 2 922 of 5 670 loads; NES: 1 263 of
1 820 and 1 505 of 2 664), then values written in a guarded range and
read after it, and remat reloads. The cause was the order: a body runs
rank by rank, every item of a rank before any of the next, which puts a
value far from its readers.

So every body now runs in depth-first order (`jit/order.rs`, in its
settle chunks and in a superstep alike): from the items nothing in the settle reads, each
item after the items it reads, and before whatever rewrites a slot it
reads. A guarded range moves as a whole, after what its conditions read.
Settle items are pure (memories change only in commits), so the order
computes the same values; `depth_first_keeps_every_read_after_its_write`
checks the order of every body, and the JIT-against-interpreter tests run
with it. `LOGI_JIT_SCHEDULE=0` turns it off.

| | NES | Game Boy | RISC-V |
|---|---|---|---|
| Slot loads / stores per superstep (static) | 2 664 / 1 820 to 2 103 / 1 382 | 5 670 / 3 596 to 4 196 / 2 788 | 212 / 114 to 172 / 92 |
| Executed instructions per tick (valgrind, both programs) | 5 543 to 4 723 (-14.8%) | 9 545 to 8 236 (-13.7%) | 1 997 to 1 817 (-9.0%) |
| `scenes ab`, 4 interleaved rounds of 3, M ticks/s median (range) | nestest 6.36 (5.24-6.60) to 7.21 (5.85-7.49), +13%; apu_script 6.24 (4.71-6.51) to 7.27 (7.20-7.45), +17% | Libbet 2.35 (2.14-2.46) to 3.31 (3.19-3.40), +41%; blargg 2.43 (2.39-2.52) to 3.43 (3.32-3.50), +41% | snake 22.6 (19.7-23.3) to 24.9 (22.7-25.5), +10%; plasma 23.3 (22.2-23.9) to 25.3 (25.1-26.1), +9% |
| Browser (wasm JIT, `web_sim_bench`, 4 interleaved rounds), k ticks/s | 5 459 (5 344-5 614) to 6 357 (6 196-6 501), +16% | 1 962 (1 924-1 974) to 3 016 (2 932-3 096), +54% | 17 737 (17 600-18 073) to 19 228 (18 687-19 456), +8% |

No scene of the A/B (27 JIT scenes: consoles, gallery, stress, JIT
compile) was slower beyond noise; `stress.bus` +79%,
`stress.regs2k.jit-noguard` +56%, `gallery.cpu16.jit` +21%. That first
step reordered only the superstep's settles; scenes without a superstep
were unchanged. The same order in every body's settle chunks then gave,
against it (4 interleaved rounds of 3, M ticks/s): `nes.engine.jit-spec`
(the threaded engine with specialized bodies, what the game runs) 10.39
(9.85-10.54) to 11.62 (11.03-11.83), +12%; `nes.nestest.jit-nosuper` 5.20
(4.83-5.28) to 5.74 (5.71-5.79), +10%; the other 26 scenes within noise.

### Tried after the reorder

Measured 2026-12-11 on the depth-first order, nothing kept. Per GB
superstep (static), 1 220 of 2 788 stores are values written inside a
guarded range and read after it (NES: 338 of 1 382). Carrying them to
their readers through block parameters at the range's end, instead of
storing and loading them, would save their store only when the range
runs, and most do not (the Game Boy's skip 70-90% of ticks): about 2-3%
of executed instructions on the Game Boy, less on the NES, below what an
A/B on these hosts resolves, for phi merges in both backends and a
change to the store plan's rule for a previous value that lives on. Not
built; nor fewer commit copies (under 3%: copies are about 3% of items,
and most find `next` in a register).

Native superstep chunks and `REMAT`, executed instructions per tick
(valgrind, both programs of nes_bench):

| | NES | Game Boy | RISC-V |
|---|---|---|---|
| chunk 128, remat 16 (default) | 4 725 | 8 235 | 1 817 |
| chunk 256 | 4 631 (-2.0%) | 7 999 (-2.9%) | 1 845 (+1.5%) |
| chunk 512 | 4 617 | 7 976 | 1 835 |
| remat 0 | 4 902 | 8 620 | 1 895 |
| remat 32 | 4 761 | 8 406 | 1 825 |

Chunks of 256 against 128, `scenes ab`, 6 interleaved rounds of 3: no
scene beyond noise (medians: NES +4 to +5%, Game Boy +2 to +3%, RISC-V
-0.4 to +0.1%, `stress.bus` -4.8%), so the default stays 128, and
`REMAT` stays 16.

### 32-bit stores: not safe

A 32-bit `cmov` result is zero-extended (`mov r32, r32`) before its
64-bit store: 325 such moves in the NES superstep. Storing 32 bits would
leave the slot's upper half as it was, which is safe only if no writer
ever leaves bits there. Known-bits fused bodies (`SimOptions::known_bits`,
on by default) break that: they compute values exact only on the bits
their readers demand (`compile::spec`, "Exactness"), and the interpreter
writes them unmasked whenever it runs them (before the JIT is installed,
on a key's fallback, after a ROM write). Today the JIT's 64-bit stores
clear such bits; with 32-bit stores they would stay, and `Sim::read`
would show them after a full settle wrote the slot. A `Mux` in 64 bits
only when both operands are already 64 bits (or constants) never applies
on the three consoles (identical code).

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
