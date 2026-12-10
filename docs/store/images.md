# Store images (specification)

No art is made here: this is what each image should be, at the sizes the
stores ask for. Keep every image in the game's own look: the "Studio
Workshop" palette (`src/theme.rs`: navy ink `#263046`, bench `#D9E1EA`,
marigold "on" `#FFB627`; night bench `#1A2030`), chunky tiles with an ink
outline, cased wires with marigold cores. The icon (`src/icon.rs`: a NAND
gate on a navy tile, output lit marigold) is the logo mark.

Sizes were current when written; check each store's upload form, which
states the exact sizes it takes.

## itch.io

| Image | Size | Content |
|---|---|---|
| Cover image | 630 x 500 (shown at 315 x 250) | The title "GateQuest" in the menu font (Nunito ExtraBold) over a close-up of a lit circuit on the day bench: a half adder or the counter demo, marigold wires, a value pill. The NAND mark left of the title. Readable at half size. |
| Screenshots | 3 to 5, 16:9, 1920 x 1080 (or 1280 x 720) | See [the shot list](#screenshots). |
| Banner (optional, page theme) | 960 wide, any height | A wide strip of wires and tiles, no text. |
| Background (optional) | tiled | The bench dot grid (`bench` with `bench_dot` every 20 px). |

## Steam

| Asset | Size | Content |
|---|---|---|
| Header capsule | 920 x 430 | Logo (mark + "GateQuest") left, a lit circuit right. |
| Small capsule | 462 x 174 | Logo only, large; legible at 120 x 45. |
| Main capsule | 1232 x 706 | The key art: a circuit growing from one gate (left) to a CPU (right), the road of levels between them; logo top left. |
| Vertical capsule | 748 x 896 | Key art cropped tall: the road climbing up to the CPU; logo at the top. |
| Page background (optional) | 1438 x 810 | Faint bench grid and wires; no text. |
| Library capsule | 600 x 900 | As the vertical capsule. |
| Library header | 920 x 430 | As the header capsule. |
| Library hero | 3840 x 1240 | A wide, text-free scene of the bench with a large circuit; the centre third kept clear for the logo. |
| Library logo | 1280 wide or 720 tall, transparent PNG | The mark and "GateQuest". |
| Client icon | 32 x 32 (.ico) and 184 x 184 (community icon) | From `src/icon.rs`: `cargo run --example icons -- out/`. |
| Screenshots | at least 5, 1920 x 1080 | The shot list below. |

## Screenshots

Each shows the game doing something a player will do, with the HUD
visible. Take them at 1920 x 1080 with
`GATEQUEST_DATA_DIR=<scratch folder> cargo run --example screenshot -- <id> out.png --size 1920x1080 [options]`
(the example's header lists every option). Suggested shots:

1. **A CPU running**: `cpu16` or `cpu_fibonacci` with the waveform or the
   signals card showing values; `--fit`.
2. **The demo map**: the road with a few levels done:
   `- out.png --map --opened gates,universal,half_adder,full_adder --level 3`.
3. **A challenge**: a challenge checked, with the result card:
   `--challenge challenge_full_adder --check`.
4. **Making a chip**: a selection turning into a chip (`--multi ...
   --make-chip NAME`), or a chip opened with live values (`--definition`).
5. **A screen**: `screen_text` or `screen_plotter`, run for some ticks.
6. **Night theme**: the traffic light or the music box with `--night`.
7. **Wiring**: a wire being dragged pin to pin (`--wire FROM.PIN:TO.PIN
   --hold`).

Store finished screenshots in `docs/store/screenshots/` (PNG, Git LFS).

## Trailer (optional)

30 to 60 seconds, 1920 x 1080, 30 or 60 fps, with the game's own sounds
(record with a screen recorder; no voice needed):

1. (0–5 s) One NAND gate on the bench; click its inputs, the output
   lights.
2. (5–15 s) Fast cuts up the road: half adder, counter counting, register
   file, ALU flags.
3. (15–25 s) Building: drag parts, drag wires (they route), select, Make
   chip, open the chip with live values.
4. (25–35 s) A challenge failing on a case, fixed, then passing.
5. (35–50 s) The big ones: the 16-bit CPU running, a screen drawing, the
   music box playing.
6. (50–60 s) Logo, "Build a computer from logic gates", store links.
