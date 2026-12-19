# GateQuest

A logic-circuit sandbox built with [Bevy](https://bevyengine.org). The
simulator is the `logi-sim` crate in this workspace.

## Building and running

```sh
cargo run -p gate_quest            # default build
cargo dev                          # alias: cargo run -p gate_quest --features dev
cargo test -p gate_quest --lib     # app integration tests (headless)
cargo test -p logi-sim             # simulator tests
trunk serve                        # web build (wasm32-unknown-unknown)
cargo run -p gate_quest --features mcp --bin gatequest-mcp   # MCP server (stdio)
cargo run -p gate_quest --features mcp -- --mcp              # the game, serving MCP over local HTTP
```

The Nix flake (`nix develop`, or direnv with `.envrc`) provides the
toolchain and system libraries.

### Cargo features

The default build is what releases and the web build use. For native
development, enable:

| Feature | Effect |
| --- | --- |
| `dev` | `bevy/dynamic_linking` (much faster incremental links) plus `inspector`. Native only. |
| `inspector` | The egui world inspector window. |
| `mcp` | The MCP server: an AI assistant builds and inspects circuits (`docs/mcp-server.md`). Adds the `gatequest-mcp` program and the game's `--mcp` flag. Native only. |

For example `cargo run -p gate_quest --features dev`, or
`--features inspector` for the inspector without dynamic linking.

## Look and feel

The canvas and panels use the "Studio Workshop" design: chunky tiles with
an ink outline and a solid bottom edge, cased wires (an ink casing around a
coloured core; marigold for on, slate for off, teal for buses with a value
pill), on a dot-grid bench. Wires are routed on the grid in horizontal and
vertical runs with rounded corners, a dot where a net branches and a gap
where one wire passes over another (`src/sim/routing.rs`). Every colour comes from the `Theme` resource
(`src/theme.rs`), with a day and a night palette; press `T` or use the
sun/moon button on the file card to switch.

## The editor

The canvas fills the window; everything else floats over it as cards,
anchored to the window edges (`HudLayout` in `src/ui_style.rs`, compact
below 1600 x 900):

| Where | Card |
|---|---|
| Top left | File card: workspace or demo name, origin and view path, saved/unsaved/read-only. `☰ Library` opens the drawer with save, new, import RTL, copy a demo, the demos, gallery, saved workspaces and the definition table. |
| Top centre | Transport: run, pause, step, reset (back to tick 0, inputs kept), speed chips (1 Hz, 60 Hz, 1 kHz, Max; `…` for an exact rate), tick. |
| Top right | Build status: built and part count, or the number of errors and warnings, or the loop/build error. A click opens the diagnostics list (with nothing to report: the stats). |
| Right, beside the inspector | Diagnostics: build errors (loops, invalid builds, two wires into one pin, width mismatches) and warnings (unconnected inputs, outputs that drive nothing, parts with no effect, constants into gates, unused ports, speakers and screens with nothing driving them, very long combinational paths), grouped and counted. A click on an entry opens the circuit it is in, selects the part and brings the camera to it. |
| Right | Inspector of the selected part: label, width, parameters, live values (Q/D/EN for a register), input drive, readout format, Watch, Open inside, Delete, wires. |
| Bottom left | Minimap (click or drag to move the view) and zoom; the percentage fits the circuit. |
| Bottom centre | Parts bar: Logic, Memory, In & out, Routing, Arithmetic and Chips (saved workspaces, demos and gallery items as cells); Find (or `/`): search every part by name or category (a typo is forgiven; `Enter` takes the first), the parts you pinned (right-click a part to pin or unpin it) and the ones you placed recently, both kept with the settings; the width of new parts; the wire tool. |
| Bottom right | Signals: live values of watched parts, inputs, clocks, registers and outputs. |

Keys (ignored while a text field has focus): `1`–`9` arm a part from the
open tab (then click the canvas, or drag a slot onto it), `Esc` drops it
(or the wire tool, or closes the Library; with nothing to drop it clears
the selection), `Space` run or pause, `W` wire tool, `F` fit, `R` reset to
tick 0, arrow keys pan (with parts selected they nudge them one grid
step, five with `Shift`; held, they repeat, and the whole hold is one
undo step), `E` and `Shift+E` turn the selected parts a quarter turn
(one part in place, several about the middle of the group), `H` and `V`
flip them left to right or top to bottom (screens, terminals and readouts
flip but stay upright; the wires follow),
`Delete` deletes the selected part (or parts),
`Ctrl+G` makes a chip of the selected parts, `Ctrl+C` copies them,
`Ctrl+X` cuts them, `Ctrl+V` pastes (at the pointer, or with the
pointer off the canvas one step down and right of where they were
copied; selected so they can be dragged; again and again at one place
it cascades), `Ctrl+D` duplicates them, `T` day or night, `Ctrl+S`
saves, `F8` jumps to the next diagnostic (`Shift+F8` the previous one), `Ctrl+Z` undoes, `Ctrl+Shift+Z` or `Ctrl+Y` redoes (`Cmd` on
macOS), `?` or `F1` shows all of these on a cheat sheet. Mouse: left-click selects (on empty canvas: deselects) and flips
a 1-bit input (also in a read-only demo; a wider input is set in the
inspector), `Shift`+click adds a part to the selection or takes it out,
`Shift`+drag on empty canvas selects the parts in a box, left- or
right-drag moves a part (a right drag on a selected group moves the
group; on a 10-unit snap grid, half the wire grid, so pins line up; new
parts land on it too), a left drag from a pin to a pin makes a wire
(`Esc` drops it; with `Shift` the press selects instead), middle-drag
pans, the wheel zooms about the
cursor.

`cargo run --example screenshot -- <id> out.png [--night] [--size WxH]
[--select LABEL] [--set LABEL=VALUE] [--tab NAME] [--library] [--editable]
[--fit] [--definition NAME] [--confirm]` saves a screenshot of a demo, a gallery item
(or `empty`, a new workspace, or `loop`, a build error) or a version 6
file (optionally one of its definitions); `--map [--opened ID,ID,...]
[--level N]` shows the demo map instead, with that progress (in memory);
`--completed ID,...` marks challenges done. `--challenge ID` opens a
challenge (the first argument `-` for its starter, or a circuit file in its
place) and `--check` presses Check. `--confirm` shows the unsaved-changes
question. `--drag LABEL:DX,DY` drags a part through the real pointer path.
`--multi LABEL,...` selects several parts (the selection card), `--make-chip
NAME` makes them a chip and `--open-chip` opens it. `--wire FROM.PIN:TO.PIN`
drags a wire (`--hold` keeps the button down for the shot) and `--hover
LABEL.PIN` points at a pin. `--ui-scale auto|90|100|115|130` sets the UI
size. Run it with
`GATEQUEST_DATA_DIR` set to a scratch folder.

## Saving

Workspaces are saved in the player's data folder, not the folder the game
was started from:

| System | Folder |
|---|---|
| Linux and other Unix | `$XDG_DATA_HOME/gatequest/workspaces`, else `~/.local/share/gatequest/workspaces` |
| macOS | `~/Library/Application Support/GateQuest/workspaces` |
| Windows | `%APPDATA%\GateQuest\workspaces` |

`GATEQUEST_DATA_DIR=<folder>` overrides it (workspaces go in
`<folder>/workspaces`; tests and tools use a scratch folder). Without any
of these variables the game falls back to `./workspaces`. Earlier versions
saved to `./workspaces` in the launch folder: when that folder exists, its
workspaces (and demo progress) are still listed and opened, and the next
save of one writes it to the new folder (the old copy is left alone).
On Unix the game makes its data folder, and the folders in it, for their
owner only (mode 0700); a folder that is already there keeps the
permissions it has.

- Each workspace is a folder `<name>/manifest.json`; every save writes a
  temporary file, flushes it to disk and renames it into place, keeping
  the previous save as `manifest.json.bak`.
- Names are made safe for every system: no `/ \ : * ? " < > |`, no
  leading dot (so no `..`), no trailing dot or space, no Windows device
  names (`CON`, `NUL`, `COM1`, ...). Names that differ only in case are
  the same workspace.
- Save in the Library (or `Ctrl+S`) saves the open workspace. Typing
  another name makes it "Save as new": a copy with its own identity
  (chips are keyed by it), which becomes the open workspace; the old one
  stays as it was. A save never replaces a different workspace of the
  same name: pick another name, or load that one.
- "Copy to my workspace" saves the copy at once as `<title> (copy)`, then
  `(copy 2)`, ...; a new empty workspace is `workspace`, `workspace (2)`,
  ...
- Unlabelled Inputs, Outputs and Readouts are named `in0`, `out0`,
  `display0`, ... in the saved file.
- Opening something else (a demo, a challenge, a saved workspace, New,
  Import RTL, a copy) over unsaved changes asks first: Save, Discard or
  Cancel.
- Closing the window or Exit saves unsaved changes to the open
  workspace (under a free name if a different workspace has taken its
  name). Read-only demos and untouched or never-saved empty workspaces are
  not saved.
- Autosave: while the open workspace has unsaved changes, they are
  written every 30 seconds to `.autosave.json` in the workspaces folder
  (in the web build, a hidden record in browser storage). A save removes
  it once the save is stored (in the web build, once IndexedDB has it),
  and so does an exit whose save succeeded; if that save fails, the
  record stays. If the game did not close cleanly, the editor offers
  the work back at the next start: Restore opens it as an unsaved
  workspace (under a free name if a different workspace has its name
  now), Discard puts it aside as `.autosave.discarded.json`.
- My workspaces (on the title menu), "Browse workspaces…" in the
  Library, or `Ctrl+O` open the workspace browser: every saved workspace
  with when it was saved and its size, the recent ones first, and Open,
  Rename, Duplicate (a copy with its own identity), Export (web build)
  and Delete. Deleting on the desktop moves the workspace's folder to
  the hidden `.trash` folder in the workspaces folder; "Show folder"
  opens the workspaces folder. The recent list is kept with the
  settings.
- The window title names the open workspace, with a `•` while it has
  unsaved changes.
- Themes: Workshop day and night, Toybox, Circuit Critters, Bench (a
  dark instrument panel), Paper Craft and Soft Clay. They change colours
  and fonts only; the shapes are the same. `T` steps through them, the
  Library's Display section picks one, and the day/night button goes to
  Workshop day or night. The colour-blind-safe signal colours (below)
  work over any theme.
- The Library's Display section sets the theme, the UI size (Auto, 90% to 130%),
  the signal colours (Standard, or Colour-blind safe: orange on, slate
  off, blue buses, brick-red faults, told apart with protanopia,
  deuteranopia and tritanopia) and Reduce motion (no interface
  animations; a running circuit's wires and readouts change at most three
  times a second, so nothing flashes fast). They and the theme are kept
  in `.settings.json` in the workspaces folder, next to the demo
  progress. HiDPI screens are handled by the window's scale factor: the
  UI size is chosen from the window's size in logical pixels.
- The web build saves in the browser instead (see "Saving in the web
  build" below).
- The desktop game lists the built-in console workspaces (`nes`, the
  NES with an empty cartridge slot, `gb`, the Game Boy, `riscv`,
  the RISC-V computer, and `riscv-os`, the one with interrupts and a
  serial terminal to type into) beside yours, read-only:
  they ship in `assets/workspaces` (staged from `<name>/workspace` by
  `scripts/stage-release.sh`; see `THIRD-PARTY.txt` for what is in
  them). Saving one makes your copy in the workspaces folder, which
  takes its place in the list; remove that folder to get the built-in
  one back. A plain `cargo run` or `cargo build` lists them too:
  `build.rs` copies them into the build's own folder, which the game reads
  when nothing was staged. To try the release layout from a checkout:
  `scripts/stage-release.sh /tmp/gq && BEVY_ASSET_ROOT=/tmp/gq cargo run`.

### Saving in the web build

The web build keeps the same workspace manifests in the browser's
IndexedDB (database `gatequest`, store `workspaces`, one record per
workspace), and the settings and demo progress in localStorage
(`gatequest.settings`, `gatequest.progress`). Save, Save as new, Load,
saved chips, "Copy to my workspace" and the unsaved-changes question work
as on the desktop.

- The storage is read once when the page opens; a save is in the game at
  once and written to IndexedDB behind it. If that write fails (the
  browser's storage is full, say), the Library says so, marks the
  workspace "not saved" in its list, and the workspace opens (or stays)
  unsaved until a later save is stored.
- When the page is hidden or closed, unsaved changes to the open
  workspace are saved, as the desktop game does on exit. If the last
  edits could not be saved (made a split second before closing, or
  storage is unavailable), the browser asks before leaving.
- Built-in workspaces (the NES, the Game Boy and the two RISC-V
  computers, `riscv-os` with NuttX) are listed too. Saving one keeps your copy, which takes its place in the
  list; "Reset" deletes your copy and brings the built-in one back.
  Saved workspaces have "Delete".
- Browser data can be cleared by the browser or the player: "Export to
  file" downloads the open workspace as `<name>.gatequest.json` (a
  version 5 manifest; the desktop game opens it as
  `<workspaces>/<name>/manifest.json`), and "Import from file…" opens one
  as an unsaved workspace (under a free name when a different workspace
  has its name; the same workspace keeps its name, so saving it restores
  it).
- Where storage is not available (blocked, some private modes), the game
  still runs: saving explains why it cannot, edits last until the page
  closes, and Export still works.

## The demo map

A full-screen view of the curriculum as a road from one gate to a CPU,
opened from the map button on the file card, "Open the demo map" in the
Library, or "Demo map" on the title menu; `Esc` or "Back to workshop"
returns to the editor. The app still starts on the title menu.

- The road has one stop per level, laid out from the level count: marigold
  once a demo of the level has been opened, sky with a ring and a "You are
  here" pin at the level of the demo opened last, white before that. Click
  a stop to pick its level. The progress card counts the opened demos and
  names the next stop (the first stop after yours with a demo left).
- The level panel shows the level's description (`levels[].description`
  in the manifest) and its demos with thumbnails drawn from the circuit,
  a visited box (click to tick or clear), "Open" and "Copy to my
  workshop". Below them, its **challenges** (see below).
- The gallery shelf filters by category; click a card to open it.

Opened demos are recorded whenever a demo or gallery item is open, however
it was opened, and so are passed challenges. Native builds keep the record
in `.demo-progress.json` in the workspaces folder (see Saving;
`{"format": "gatequest-progress", "version": 3, "opened": [...], "last":
"...", "completed": [...], "skipped": [...], "lesson": "new"}`, written
atomically with a `.bak` of the previous one; version 1 and 2 files still
load, with the lesson counted as skipped when they record any progress; a file that cannot be read is
kept as `.demo-progress.json.corrupt` before starting over; hidden files
are not listed as workspaces). The web build keeps it in localStorage
(`gatequest.progress`).

### First launch

The title's first button follows the player: **Start** opens the first
lesson, "Light it up", for a new player (place two Inputs, an AND and an
Output, wire them, switch the Inputs; each step ticks itself off, the
parts bar points at the part to place, and the circuit is checked by
itself at the end); **Continue** opens the next challenge for a returning
one; **Workshop** opens the workshop once every challenge is done or
skipped. See [docs/onboarding.md](docs/onboarding.md).

### Challenges

Levels 1 to 7 each have build-it challenges (thirteen in all: AND and
XOR from NAND only, a half and a full adder, an 8-bit adder, a
multiplexer and a 2-to-4 decoder, an SR latch, a D latch, a 4-bit
register and a 4-bit counter, then a 7-segment digit and a counter shown
on it, the end of the beginner track). They are listed in the level panel under
the demos and in the Library; a stop with challenges wears a "done/total"
pill, and the progress card counts them.

"Build it" opens the challenge as your own editable workspace, named
`<title> (challenge)`, with its input and output ports placed and
labelled (or your saved work for it, if you saved or quit before). The
challenge card under the file card shows the brief and the parts rule;
parts outside the rule are greyed out in the parts bar. **Check** tests
the circuit on a separate simulation, so it is instant and leaves the
running one alone, and shows "Passed" or the first failing case: its
inputs, the expected outputs and what the circuit gave (or a part that is
not allowed, a missing port, a loop). A pass ticks the challenge on the
map and offers "Next", the next challenge on the track (manifest order;
every challenge stays open). "Hint" shows the hints one at a time, "See
it built" opens the matching demo with a button back, and "Skip" leaves
a challenge for later. "Start over" (click twice) goes back to the bare
ports. Challenges
are defined in `assets/demos/manifest.json` with a starter file each; see
[docs/save-format.md](docs/save-format.md#challenges).

## Documentation

- `docs/sim-v2-design.md`: simulator design and implementation notes.
- `docs/app-simulation-bridge.md`: how the app maps onto the simulator.
- `docs/audio.md`: sound: how sounds are authored, baked to files, played
  and reviewed.
- `logi-sim/ARCHITECTURE.md`: the simulator crate as built, with benchmarks.
- `logi-sim/PROFILING.md`: benchmarking and profiling the simulator.
- `docs/save-format.md`: workspace file format (version 5, and the
  hand-editable version 6 the demos are written in), and the demo manifest.

## Demos

The editor's Demos list climbs from gates to a CPU, each level built from
instances of the ones below. The demos are files in `assets/demos/`
(`manifest.json` gives the order); they open read-only, and "Copy to my
workspace" makes an editable copy.

| Level | Demos |
|---|---|
| 1 Gates | Logic gates (NOT, AND, OR, XOR, NAND, NOR); NAND and NOR are universal |
| 2 Adding bits | Half adder; full adder |
| 3 Adding words | 8-bit ripple-carry adder (beside `Add`) |
| 4 Choosing | 2-to-4 decoder; 2-to-1 multiplexer (beside `Mux`); mux tree |
| 5 Feedback | SR latch from two NORs and a Delay (beside `SrLatch`) |
| 6 Latches and flip-flops | D latch (beside `DLatch`); rising-edge D flip-flop |
| 7 Registers and counters | 8-bit register (beside `Register`); counter (beside a word-level one) |
| 8 Register file | 4 x 8-bit register file, one write and two read ports |
| 9 ALU | 8-bit ALU: add, subtract, AND, OR, carry and zero flags |
| 10 A small CPU | Program counter, ROM program, microcode, register file and ALU; multiplies 5 by 7 |

A **Gallery** of 29 more circuits sits beside the curriculum in
`assets/gallery/`: combinational (comparators, parity, Gray code, priority
encoder, 7-segment display, barrel shifter, carry-lookahead adder, array
multiplier), sequential (shift register, LFSR, counters, debouncer, PWM,
state machines, traffic light, stopwatch) and small systems (a stack, a
UART transmitter, a reaction-timer game, a CPU printing Fibonacci
numbers, and a 16-bit CPU of about 15 000 gates printing primes beside
its twin of word primitives). See `docs/save-format.md` ("Gallery").

`cargo run --example demo_fmt` rewrites the demo and gallery files in
canonical form (`-- --check` checks them); `cargo run --example
render_svg -- <id>` draws SVG previews of a demo's or gallery item's
circuits (`--ortho` routes the wires as the editor does).

## Credits

Fonts bundled in `assets/fonts/` (embedded in the binary), both under the
SIL Open Font License 1.1:

- [Nunito](https://github.com/googlefonts/nunito), Copyright 2014 The
  Nunito Project Authors (SemiBold and ExtraBold). Licence:
  `assets/fonts/OFL-Nunito.txt`.
- [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono), Copyright
  2020 The JetBrains Mono Project Authors (Bold). Licence:
  `assets/fonts/OFL-JetBrainsMono.txt`.
