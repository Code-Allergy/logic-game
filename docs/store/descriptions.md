# Store text (draft)

Drafted from what the game does today (dev/sim-v2). Everything here is a
claim a player can check in the build; keep it that way when editing.

## Name

**GateQuest**

## Short description

For the itch.io "short description or tagline" (up to about 100
characters) and the Steam short description (up to 300 characters).

> Build a computer from logic gates, one tile at a time, and watch it run.

Longer (Steam):

> A logic-circuit sandbox. Start with a single NAND gate, climb a road of
> ten levels to a working CPU, and build anything in between: adders,
> counters, screens, music boxes. Every wire shows its value live, and the
> simulator is fast enough to run whole computers.

## Long description

> **GateQuest** is a sandbox for building digital circuits, from one gate
> up to a computer that runs programs.
>
> **Climb the road from a gate to a CPU.** Ten levels take you from AND,
> OR and NOT through adders, multiplexers, latches, registers and an ALU
> to a small CPU, every step built from the ones before it. Open any demo
> to see how it works, then take on the build-it challenges: the game
> checks your circuit against a truth table, a formula or a timed
> sequence and shows the first case that fails.
>
> **A workbench that keeps up with you.** Drag parts onto the bench and
> wires from pin to pin; they route themselves around your parts. Select,
> copy, paste and undo anything. Turn a selection into a chip and use it
> like any other part, then open it to see its insides with live values.
> Watch signals on the waveform view, and see your design's size, state
> and logic depth in the stats panel.
>
> **Parts for real projects.** Gates, multiplexers, decoders, adders,
> comparators, registers, counters, RAM and ROM (load a file into it),
> clocks, buttons bound to keys, 7-segment and value readouts, a speaker,
> and a pixel screen with text, framebuffer and scanline modes. Wires
> carry single bits or whole buses of up to 64 bits.
>
> **A gallery of 35 working circuits** to open, run and take apart: a
> traffic light, a stopwatch, a UART transmitter, a music box, a
> carry-lookahead adder, an array multiplier, a 16-bit CPU built of gates
> and its twin built of words, and programs drawing on a screen.
>
> **Fast enough for whole computers.** The simulator compiles your circuit
> and runs it at up to millions of ticks a second, so big designs stay
> interactive.
>
> **Made to be comfortable.** Day and night workshop themes, a UI size
> setting from 90% to 130%, a sound design that follows what your circuit
> does (with per-channel volumes and a "Reduce sound" switch), and your
> work saved automatically when you quit.

Optional paragraph, only if the console workspaces ship in the desktop
build (today they are built into the web version only; see
[publishing.md](publishing.md#before-the-first-release)):

> **Open a whole console.** The workshop comes with an 8-bit home console,
> a handheld and a 32-bit RISC-V computer, all built in the editor: open
> any chip, down to the CPU's registers, while a game runs.

Wording note: name third-party systems only as compatibility ("runs
programs written for ..."), never in the title, capsule art or tags,
and check the trademark guidance of the store before using such names.

## Features list (bullet form, for the itch.io page side bar or Steam "About")

- A road of 10 levels from one gate to a working CPU, with 16 demos
- 11 build-it challenges, checked automatically
- 35 gallery circuits to open and take apart
- Chips: turn any selection into a reusable part; open it to see inside
- Auto-routed wires, copy/paste, undo/redo, box select
- Waveform viewer and design stats
- Screens, speakers, RAM/ROM, clocks and keyboard-bound inputs
- Day and night themes, adjustable UI size, fullscreen
- Works offline; saves on your computer (or in your browser, on the web)

## Genre and tags

- itch.io: Genre "Simulation" (alternative "Educational"). Tags:
  `logic`, `circuits`, `sandbox`, `educational`, `programming`,
  `puzzle`, `computer-science`, `2d`, `relaxing`, `singleplayer`.
- Steam: Simulation, Education, Sandbox, Puzzle, Programming, Building,
  Logic, 2D, Singleplayer, Relaxing.

## Platforms and requirements (for the store forms)

- Windows 10 or later, 64-bit; macOS 11 or later (Apple silicon and
  Intel); Linux x86_64 (X11 or Wayland); a browser with WebGL 2.
- Graphics: anything with Vulkan, Metal, DirectX 12 or OpenGL ES 3 /
  WebGL 2 support.
- Memory: 4 GB (the large built-in computers use more).
- Storage: under 100 MB.
- Input: keyboard and mouse (no gamepad support).
- Language: English.

## Privacy and data

- No network access, accounts, analytics or telemetry. (The developer-only
  MCP server is not in release builds.)
- Saves and settings stay on the player's computer, in the folders listed
  in the README's "Saving" section, or in the browser's storage for the
  web version.

## Third-party content

To confirm before publishing (store forms ask for it):

- Fonts: Nunito and JetBrains Mono, SIL Open Font License 1.1 (licence
  texts ship in the packages' `licenses/` folder).
- Any test programs or ROM images shipped inside built-in workspaces
  (for example the cartridges of the console workspaces, if they ship):
  check each one's licence allows redistribution in a commercial or
  free product.
- Sounds: synthesized in the game's own code (`src/audio/`).
