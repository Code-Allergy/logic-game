# The `gatequest` command line

`gatequest` is a command-line program over the same core as the MCP server
(`docs/mcp-server.md`, "Layers"): open a workspace, edit it with an
MCP-style batch, run it, test it, benchmark it, run the test-ROM suites.
It holds no window and starts no Bevy app. The commands are a thin
adapter over `gate_quest::workbench` (`src/workbench/`); the program is
`src/bin/gatequest/`.

```sh
cargo build --release --bin gatequest                  # the interpreter only
cargo build --release --features jit --bin gatequest   # with the JIT (--jit)
```

Output is for people by default. Every command takes `--json`: one JSON
object on standard output and nothing else there (progress and messages
go to standard error). Exit codes: 0 success, 1 a check failed (a test,
a suite config, a scene that errored), 2 the command could not run (bad
arguments, a file that does not parse, a missing workspace; with `--json`
the object is `{"error": "..."}`).

## Workspaces

Wherever a command takes `<workspace>` it accepts:

- a workspace folder holding `manifest.json` (`nes/workspace`), or the
  manifest file itself, or any version 5 or 6 workspace file;
- `demo:<id>`: an editable copy of a built-in demo or gallery item
  (`demo:cpu16`; the ids are the file names in `assets/demos/` and
  `assets/gallery/`);
- `new:<name>`: an empty workspace, for a script to build in;
- a bare name: a workspace of the player's folder (`GATEQUEST_DATA_DIR`
  overrides it, as for the game).

## Commands

### `run`

```sh
gatequest run <workspace> [--circuit c] [--rom file] [--ticks N | --frames N]
              [--set input=value ...] [--off pass,..] [--screen out.png]
              [--audio out.wav] [--jit | --interp]
```

Compile the circuit (the root, or `--circuit`), hold the `--set` inputs,
run, and say how fast. A **known console** (the NES or Game Boy
workspace, found by its cartridge slot) runs in frames and gets a
real-time percentage; `--rom` inserts an iNES or Game Boy cartridge into
its slot as the editor does when a ROM is dropped on the window. Without
`--ticks` or `--frames` a console runs 60 frames, anything else a million
ticks. `--off` compiles without passes (`func_match`, `lift`, `words`).
`--screen` writes the first screen part as it shows at the end, as a PNG.
`--audio` records the circuit's speakers over the run, as the MCP
`record_audio` tool does (the timing then includes the recording).
`--jit` needs a build with `--features jit`.

```
$ gatequest run nes/workspace --rom roms/nestest.nes --frames 120 --screen shot.png
nes (NES) on the interpreter: compiled in 76 ms
Inserted nestest.nes: cart_nrom, 16 KiB PRG, 8 KiB CHR, horizontal mirroring
ran 10,721,040 ticks (120 frames) in 3.95 s: 2.71 Mticks/s, 50.5% of real time
screen screen written to shot.png
```

(Numbers are illustrative.)

### `test`

```sh
gatequest test <workspace> [--circuit c] [--name t]
```

The stored tests, as the MCP `test` tool runs them: the root and every
chip it reaches, or one circuit; `--name` only tests of that name.
Failures in full, then one summary line; exit 1 if any failed.

```
$ gatequest test adders
1 of 1 tests passed in 1 circuit(s) (4 cases)
no tests: main
```

### `script` (or `edit`)

```sh
gatequest script <workspace> <batch.json> [--dry-run] [--out file|folder] [--save]
```

Apply an MCP-style batch: the `edit` tool's argument (`circuit` and `ops`,
or `edits`), read from a file. Prints the batch report the MCP server
gives. Nothing is written unless `--out` (a file, or a folder for its
`manifest.json`) or `--save` (back where the workspace came from: its
folder or manifest, or the player's folder for a bare name; a demo or a
version 6 file must use `--out`).

```sh
gatequest script new:adders adder.json --out build/adders
gatequest test build/adders
```

### `info`

```sh
gatequest info <workspace> [--circuit c]
```

The circuits with their part and wire counts, the console if it is one,
the stored tests, and the stats panel's analysis (`sim::stats`): parts by
kind at the top and flattened, chips, state bits, logic depth with its
path, and the compiled program's size.

### `bench`

```sh
gatequest bench [scene ...] [--rounds N] [--tag t,..] [--tier quick|full] [--catalog dir] [--ab <other gatequest>]
```

Time scenes (below). The arguments are scene files, folders, or scene
names looked up in the catalog (`perf/scenes/`, or `--catalog`); none
means the whole catalog. `--rounds` defaults to 5. `--tag` keeps the
scenes with one of the tags. `--ab B` compares this binary (A) with
another `gatequest` binary B: see "A/B" below.

### `suite`

```sh
gatequest suite nes|gb [--filter P,..] [--workspace w] [--jit] [--jobs N] [--unoptimized]
```

Every suite config under `nes/tests/` or `gb/tests/` (but
`*.example.json`), run with the native suite runner
(`docs/suite-runner.md`) in this process: Harte suites one at a time on
`--jobs` threads, program suites side by side, one per thread. `--filter`
keeps the configs whose path under the tests folder, or whose stem,
matches a pattern (`*`, `?`): `--filter "blargg/*"`, `--filter nestest`.
The workspace defaults to `nes/workspace`, and for the Game Boy to
`gb/build/data/workspaces/gb` (what `gb/gen/build.sh` makes, with the test
benches) or else `gb/workspace`. Run it from the repository root. One line
per config, a total, and exit 1 when anything failed or could not run (a
test ROM that is not fetched: `nes/tests/README.md`, `gb/tests/README.md`).
For the full reports (`report.md`, `repro.json`) run one config with
`examples/nes_suite.rs`.

## Scenes (`bench`)

A **scene** is one timed run of one circuit: what to load, what to hold,
how long to warm up and how long to measure. Scenes are JSON files; by
convention the catalog lives in `perf/scenes/` (one file per scene, or a
catalog file holding several). `bench` takes scene files, folders (every
`*.json` in them, recursively, sorted) or names (looked up as
`perf/scenes/<name>.json`, then as a scene `name` inside the catalog
files there).

### Format, version 1

```json
{
  "format": "gatequest-scene",
  "version": 1,
  "name": "nes-nestest",
  "about": "The NES console running nestest from power-on, interpreted.",
  "workspace": "../../nes/workspace",
  "circuit": "nes",
  "rom": "../../nes/roms/other/nestest.nes",
  "inputs": { "reset": 0 },
  "press": [ { "input": "p1_start", "frame": 30, "frames": 6 } ],
  "warmup": { "frames": 10 },
  "measure": { "frames": 60 },
  "runtime": "interp",
  "off": [],
  "tags": ["nes", "console"],
  "optional": true
}
```

| Field | Meaning |
|---|---|
| `format`, `version` | `"gatequest-scene"`, `1`. Required. A newer version is refused. |
| `name` | Unique id: letters, digits, `-`, `_`, `.`. Required. Results are keyed by it. |
| `about` | One line for people. |
| `workspace` | Required. A path relative to the scene file (a folder with `manifest.json`, or a workspace file), or `demo:<id>` for a built-in demo or gallery item. |
| `circuit` | The circuit to run as the root (default: the workspace's root). |
| `rom` | A cartridge image (iNES, or Game Boy), relative to the scene file, inserted into the console's cartridge slot as the editor does. |
| `inputs` | `{root input: value}` held from tick 0. Inputs not named are 0. |
| `press` | Inputs held at 1 for a while: `{input, frame, frames}` (needs a known console's frame length) or `{input, tick, ticks}`. |
| `warmup` | `{ "ticks": N }` or `{ "frames": N }` run after compiling, not timed. Default none. |
| `measure` | `{ "ticks": N }` or `{ "frames": N }`, timed. Required. |
| `runtime` | `"interp"`, `"jit"` or `"both"` (two results, `<name>@interp` and `<name>@jit`). Default `"interp"`. `"jit"` needs a build with the `jit` feature; without it the scene is skipped with a message, not failed. |
| `off` | Compiler passes turned off (`logi_sim::compile::Options` field names, as the MCP `run` tool's `off`). |
| `tags` | Free words; `bench --tag t` selects by them. |
| `optional` | When `true`, a missing `rom` or `workspace` skips the scene instead of failing (test ROMs are not committed). |

A **catalog file** is `{"format": "gatequest-scene", "version": 1,
"scenes": [ ... ]}`: each entry a scene object without `format` and
`version`, its paths relative to the catalog file.

Unknown keys are an error, except keys starting with `_` (comments).

Frames: a **known console** is recognised by structure (the NES and Game
Boy cartridge slots, as `--rom` finds them). Its frame is 89,342 ticks
(NES, one tick per PPU dot) or 70,224 ticks (Game Boy, one tick per dot).
Real time is the workspace's `tick_rate` (5,369,318 and 4,194,304 ticks/s).
A scene using `frames` on another circuit is an error.

### Extensions of the perf scenes runner

The scene catalog in `perf/scenes/` is run by the perf crate's scenes
runner (`cargo xtask perf scenes run`, `docs/performance.md` "Scenes"),
which extends this format. `bench` reads every catalog file of it:

- it applies `defaults` and `presets` (a scene's `"use": [...]`) as that
  runner does (objects merge key by key, the scene last);
- it runs `load` (a ROM image into a ROM part of a named circuit), a
  `press` with no length (held to the end) or no start (from tick 0),
  `needs` (more files an optional scene needs) and `tier` (`--tier
  quick` leaves out the `"full"` scenes);
- it accepts and ignores `reps`, `rep_ms` (when `measure` is given) and
  `features`;
- a scene using what only that runner does (`kind` other than `ticks`,
  `gen`, `preset`, `sim`, `stim`, `halt`, `watches`, `cache`, `pack`,
  `partitions`, `runtime` `local` or `engine`) is skipped, naming it.

When the two branches have merged, the runner moves next to the
workbench and `bench` becomes a front end to it, so that one runner
measures every scene.

### What `bench` measures and reports

For each scene and each round: load and insert the ROM (not reported),
**compile** (wall time from document to a runnable program; with the JIT,
until native code is installed), run `warmup`, then time `measure`. A round
is one fresh process per scene with `--ab`, and one fresh simulation
otherwise. Rounds default to 5.

Human output, one line per scene:

```
nes-nestest@interp   compile 412 ms (395..430)   2.81 Mticks/s (2.77..2.84)   52.3% real time
```

The median, then the range (min..max) over rounds. With `--ab B`, rounds
alternate A, B, B, A, A, B, ... and each line gives both medians and
`B/A` throughput.

`--json` prints:

```json
{
  "format": "gatequest-bench",
  "version": 1,
  "rounds": 5,
  "results": [
    {
      "scene": "nes-nestest",
      "runtime": "interp",
      "ticks": 5360520,
      "compile_ms": { "median": 412.0, "min": 395.0, "max": 430.0, "samples": [] },
      "ticks_per_sec": { "median": 2810000.0, "min": 2770000.0, "max": 2840000.0, "samples": [] },
      "real_time": 0.523,
      "skipped": null
    }
  ],
  "ab": null
}
```

`real_time` is null for a circuit that is not a known console; `skipped`
is a reason when the scene did not run (a missing optional ROM, a JIT
scene in a build without the JIT). With `--ab`, `ab` is
`{"binary": "...", "results": [...]}` with the same rows for B.

### A/B

`bench --ab B` runs every round of every scene as a fresh process of
each binary, alternating the order (A then B, B then A, ...) so that
drift (heat, other load) falls on both alike. B must be a `gatequest`
that has the worker command:

```sh
gatequest bench-sample <scene file> <scene name> <interp|jit>
```

which loads, compiles, warms up and times the scene once and prints one
JSON object: `{"ticks", "compile_ms", "run_ms", "ticks_per_sec",
"real_time"}`, or `{"skipped": reason}`, or `{"error": message}`.

A typical comparison of a change against the main line:

```sh
git worktree add ../base origin/dev/sim-v2
(cd ../base && cargo build --release --bin gatequest)
cargo build --release --bin gatequest
target/release/gatequest bench perf/scenes --ab ../base/target/release/gatequest --rounds 7
```

The human output gives each binary's line and `B/A`, B's median
throughput over A's.

## Follow-up: the workbench as a crate

Today the workbench is a module of the game crate (`gate_quest::workbench`),
so `gatequest` links Bevy, though it never builds an app. The workbench
itself uses no Bevy path (a test checks it); what ties it to the game
crate is the document layer under it:

- `GateKind`, `ScreenPalette`, `SpeakerMode` derive Bevy's `Reflect`
  (`sim/kind.rs`, `sim/speaker.rs`); `CircuitLibrary` is a `Resource`
  (`sim/document.rs`);
- positions and sizes are `bevy::math::Vec2` (`sim::document::Vec2`,
  used by `layout`, `source`, `chip`);
- `sim/source.rs` reads key bindings through `sim/keybind.rs` (Bevy's
  `KeyCode`), `sim/stats.rs` times with Bevy's `Instant`, `sim/demos.rs`
  logs with `bevy::log`;
- the workspace store (`editor/workspace.rs`, `storage/slots.rs`), the
  cartridges (`editor/cartridge.rs`, `editor/gb_cartridge.rs`) and the
  sound pieces `record_audio` uses (`audio/synth.rs`, `audio/wav.rs`,
  `audio/analysis/`, `editor/record.rs`'s render) are Bevy-free but live
  in modules that are not.

The split: a crate `gq-doc` (the document model: kinds, documents,
source format, layout, chip planning, netlist, demos, the workspace store
and format, cartridges, screen rasterising) with an optional `bevy`
feature that adds the `Reflect` and `Resource` derives and makes `Vec2`
Bevy's (else `glam`'s, already in the tree, or a small type of its own);
the game turns the feature on. Then the workbench moves into `gq-doc`'s
neighbour `gq-core` (or into `gq-doc` itself), the game and `gatequest-mcp`
depend on it, and `gatequest` depends on it alone. It touches most files
under `src/sim/` and `src/editor/`, so it wants a quiet moment on
`dev/sim-v2`, not a branch beside others.
