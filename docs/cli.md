# The `gatequest` command line

`gatequest` is a command-line program over the same core as the MCP server
(`docs/mcp-server.md`, "Layers"): open a workspace, edit it with an
MCP-style batch, run it, test it, benchmark it, run the test-ROM suites.
It holds no window and starts no Bevy app. The commands are a thin
adapter over `gate_quest::workbench` (`src/workbench/`); the program is
`src/bin/gatequest/`.

```sh
cargo build --release --bin gatequest                                  # with the JIT (default; --jit)
cargo build --release --no-default-features --bin gatequest            # the interpreter only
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
              [--set input=value ...] [--load part=file ...]
              [--type TICK:TEXT ...] [--off pass,..] [--screen out.png]
              [--text] [--terminal out.png] [--audio out.wav] [--jit | --interp]
```

Compile the circuit (the root, or `--circuit`), hold the `--set` inputs,
run, and say how fast. A **known console** (the NES or Game Boy
workspace, found by its cartridge slot) runs in frames and gets a
real-time percentage; `--rom` inserts an iNES or Game Boy cartridge into
its slot as the editor does when a ROM is dropped on the window. Without
`--ticks` or `--frames` a console runs 60 frames, anything else a million
ticks. `--off` compiles without passes (`func_match`, `lift`, `words`).
`--screen` writes the first screen part as it shows at the end, as a PNG.
`--load` fills a memory part from a file before the run, as a script's
`load` step (raw little-endian words, or hex for a `.hex` or `.txt` file). `--type` types text into
the terminal part when the run reaches the tick; the backslash escapes
`\r`, `\n`, `\t`, `\e` and `\xHH` give control bytes. `--text` prints the
terminal's text at the end, and `--terminal` writes its screen as a PNG
(see [terminal.md](terminal.md)).
`--type` and `--audio` do not go together (a recording runs in one piece).
`--audio` records the circuit's speakers over the run, as the MCP
`record_audio` tool does (the timing then includes the recording).
`--jit` needs a build with the `jit` feature (on by default).

```
$ gatequest run nes/workspace --rom roms/nestest.nes --frames 120 --screen shot.png
nes (NES) on the interpreter: compiled in 76 ms
Inserted nestest.nes: cart_nrom, 16 KiB PRG, 8 KiB CHR, horizontal mirroring
ran 10,721,040 ticks (120 frames) in 3.95 s: 2.71 Mticks/s, 50.5% of real time
screen screen written to shot.png
```

(Numbers are illustrative.)

```
$ gatequest run riscv-os/workspace --load program/rom=riscv-os/sw/build/echo.bin \
      --ticks 120000 --type '30000:hello\r' --text
```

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
gatequest bench [run] [--tier quick|full] [--filter A,B] [--reps N] [--rounds N] [--scale X]
                [--out file] [--label L] [--require-roms] [--json]
gatequest bench list|compare|merge|calibrate|history-line ...
gatequest bench --ab <other gatequest> [--rounds N] [--md] [--floor PCT] [run options]
```

The performance scene catalog (`perf/scenes/*.json`), run by its one
runner, `gate_quest::workbench::scenes` (`src/workbench/scenes/`). The
format, the catalog, the measurements and the result file are described
in `docs/performance.md`, "Scenes". `gatequest bench` and the perf
crate's `scenes` program (what `cargo xtask perf scenes run|ab|compare`
builds and drives) are two front ends of the same code: the same
arguments give the same scenes and the same JSON result. A first argument
that is not one of the runner's commands means `run`.

`list`, `run` and `calibrate` take options only: a stray word
(`gatequest bench nes.idle`, `gatequest bench help`) is an error that
points to `--filter`; `gatequest bench --help` prints the usage.

`--ab B` compares this binary with another `gatequest` binary B that has
the same runner: rounds alternate (A B, B A, ...), each a fresh `bench
run` of each binary, `--rounds` of them (default 3); the rounds of each
side are merged and compared, B as the base and this binary as the head,
with the comparison of `docs/performance.md` "Reading a result" (`--md`
for a markdown table, `--floor` for the noise floor). With `--json` it
prints the two merged result files instead.

- Both sides read the catalog and ROMs of this binary's checkout (its
  `--root`), unless `--root` is given.
- `--out` and `--label` do not go with `--ab` (each round writes its
  own result, in a temporary folder that is removed at the end).
- A side that fails a round (crashes, or writes no result) has that
  round left out and the comparison goes on with the others; a side that
  fails every round is an error.
- A round that writes its result but exits with a failure (a scene
  failed, or a ROM is missing with `--require-roms`) is kept, and the
  comparison then exits 1, naming the rounds.
- Demo scenes measure the circuits built into each binary, not the
  `assets/` of the working directory.
- B must have the shared runner: a `gatequest` from before the runner
  moved into it (or any other program) is recognised before anything
  runs, and refused. To compare with an older revision, use `cargo xtask
  perf scenes ab <rev>`, which builds that revision with the current
  runner.

```sh
gatequest bench --filter nes.nestest
gatequest bench --tier full --out results.json
gatequest bench --ab ../base/target/release/gatequest --filter 'nes.*' --rounds 4
```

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
