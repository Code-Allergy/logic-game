# The `gatequest` command line

Status: design; the scene format below is fixed first so that the
performance scene catalog (`perf/scenes/`) can be written against it.
Sections are filled in as the commands land.

`gatequest` is a command-line program over the same core as the MCP server
(`docs/mcp-server.md`): open a workspace, edit it with an MCP-style batch,
run it, test it, benchmark it. It holds no window and starts no Bevy app.

```sh
cargo run --release --bin gatequest -- <command> [args]
cargo run --release --features jit --bin gatequest -- run nes/workspace --rom smb.nes --frames 60 --jit
```

Output is for people by default. Every command takes `--json`: one JSON
object on standard output, and nothing else there (messages go to standard
error). Exit codes: 0 success, 1 a check failed (a test, a suite case, a
`bench` regression gate), 2 the command could not run (bad arguments, a
file that does not parse, a missing workspace).

## Workspaces

Wherever a command takes `<workspace>` it accepts:

- a workspace folder holding `manifest.json` (`nes/workspace`), or the
  manifest file itself, or any version 5 or 6 workspace file;
- `demo:<id>`: a built-in demo or gallery item (`demo:cpu16`);
- a bare name: a workspace of the player's store (`GATEQUEST_DATA_DIR`
  overrides its folder, as for the game).

## Commands

| Command | What it does |
|---|---|
| `run <workspace> [--circuit c] [--rom file] [--ticks N \| --frames N] [--screen out.png] [--audio out.wav] [--jit \| --interp] [--set input=value ...]` | Compile and run; print ticks/s and, for a known console, % of real time. `--rom` inserts an iNES or Game Boy cartridge into the console's slot. `--screen` writes the last frame of the circuit's screen memory; `--audio` records its speakers. |
| `test <workspace> [--circuit c]` | Run the stored tests (as the MCP `test` tool); one summary line; exit 1 if any failed. |
| `bench <scene ...> [--ab <other gatequest>] [--rounds N] [--json]` | Time scenes (below). Compile time is reported apart from run time. `--ab` alternates rounds between this binary and another `gatequest` binary and reports both and the ratio. |
| `suite nes\|gb [--filter P] [--workspace w] [--jit]` | The test-ROM suites (`docs/suite-runner.md`): every config under `nes/tests/` or `gb/tests/`, a table, exit 1 on any failure. |
| `script <workspace> <batch.json> [--save [name]] [--out file]` | Apply an MCP-style batch (the `edit` tool's argument, `docs/mcp-server.md`) and print its report; `edit` is the same command. Nothing is written unless `--save` or `--out`. |
| `info <workspace> [--circuit c]` | Circuits, part counts, and the stats panel's analysis (state bits, depth, compiled program size). |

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
