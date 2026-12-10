# Onboarding plan

Status: reviewed and built; how it works now is
[onboarding.md](onboarding.md). Decided in review: no locks (the track
suggests an order; a lock policy is one switch), Start becomes Continue
for a returning player, and the track ends with the two display
challenges. Kept as the record of the first-launch findings.

The goal: a newcomer who launches the game for the first time gets from
the title screen to "I built something, and the game says it works" in a
few minutes, and then has a clear next thing to do, all the way from one
gate to a counter on a small display, with the road's demos as the
reference at every step.

## What a new player meets today

Read from the code and from headless screenshots (`examples/screenshot.rs`,
`--map`, `--challenge`).

1. **Title menu**: GateQuest, then Start, Demo map, Theme, Exit. Nothing
   says what the game is or where to begin.
2. **Start** opens the `counter` demo (`DEFAULT_DEMO` in
   `src/sim/plugin.rs`), read-only and running: a level-7 circuit of a
   register, a ripple adder, muxes and an edge detector. It is the first
   circuit a newcomer sees, and it is the hardest one on the first seven
   stops. The only sign that it cannot be edited is "read-only" in the
   file card's subtitle (the parts bar's "read-only demo" note is hidden
   at 1280x800, where the bar is compact), and the parts bar looks live.
   Nothing tells a newcomer how to get a canvas they can edit.
3. **How to build is hidden.** Placing a part (drag from the parts bar or
   press 1–9) and wiring (drag from a pin to a pin, or `W`) are described
   only in the "Keys and mouse" section of the settings panel, folded.
   Toggling an input is a left click on it; a newcomer has no reason to
   try.
4. **The challenges exist but are off the main path**: Demo map → a stop
   → the Challenges section under the demos → "Build it" (the card's
   tooltip says double-click). The map opens on stop 1 with "0/16 demos ·
   0/11 challenges" and "Next stop: 1 · Gates", which points at demos,
   not at building. The road starts on stop 1, whose first
   challenge is "AND from NAND": a good second puzzle, a hard first one
   for someone who has never placed a gate.
5. **A check that passes leads nowhere.** The card says the challenge is
   ticked on the demo map; the player must go back to the map, find the
   next stop and its card themselves. A check that fails shows the first
   failing case (good), but there is no hint beyond the brief and no way
   to see a solution.
6. **The challenge does not point at its demo.** Every challenge has a
   matching demo on the same stop (half adder → `half_adder`), but the
   card does not link it.
7. **The challenge card hides the starter.** At 1280x800 the card sits
   over the left of the canvas and the starter is fitted at 150%: in
   "AND from NAND" the card covers input A entirely. The fit should leave
   the card's area free.
8. **The path stops at the counter.** There is no challenge that shows a
   number on something that looks like a display, which is the moment a
   circuit feels like a machine (the gallery's `seven_segment`, `stopwatch`
   and `bcd_counter` do it, unlinked).

## The plan in one picture

```
Title ──Start (first launch)──▶ Lesson "Light it up"  (guided, 7 small steps)
  │                                    │ done / skipped
  │                                    ▼
  └─Continue: <next challenge> ─▶ Challenge track, in order, one at a time:
                                  stop 1  and_gate* · and_from_nand · xor_from_nand
                                  stop 2  half_adder · full_adder
                                  stop 3  adder8
                                  stop 4  mux2 · decoder2
                                  stop 5  sr_latch
                                  stop 6  d_latch
                                  stop 7  register4 · counter4 · seg7* · count_display*
                                           (* = new)
                each: brief · Check · hints · "See it built" (the stop's demo)
                pass ─▶ "Next: <title>"     skip ─▶ next unlocks, not ticked
```

## 1. The first lesson: "Light it up"

A guided challenge on stop 1, listed first. It is an ordinary challenge
(starter, ports, a table test, Check) with a **guide**: an ordered list
of steps, each a sentence and a condition on the open circuit. The card
shows the current step, ticks the ones met, and moves on by itself as the
player works; the parts bar slot, pin or button the step is about gets a
pulsing outline.

The starter is empty except for a note on the canvas; the player places
everything:

| # | The card says | Met when |
|---|---|---|
| 1 | Drag an **Input** from the parts bar onto the canvas (or press its number key). | the circuit has 1 Input |
| 2 | Place a second Input below it. | 2 Inputs |
| 3 | Open the **Logic** tab and place an **AND** gate to their right. | 1 And |
| 4 | Place an **Output** to the right of the gate. | 1 Output |
| 5 | Wire it up: drag from each Input's pin to an input pin of the AND. | both And inputs are driven by Inputs |
| 6 | Drag from the AND's output pin to the Output. | the Output is driven by the And |
| 7 | Click the Inputs to switch them on and off. When does the Output light? | the Output has been seen at 1, and then at 0 again |

Then the card says what they built ("an AND gate: the output is 1 only
when both inputs are"), and its Check runs on its own (the lesson's test
is the AND truth table, with the ports found by kind rather than by name,
since the player placed and named them). The pass plays the usual sound,
ticks the lesson, and offers **Next: AND from NAND** and **Back to the
road**.

- **Skip**: "Skip the lesson" on the card (and "I know my way around"
  under Start on the title, first launch only) marks it skipped; the
  first real challenge opens.
- **Again**: the lesson stays on stop 1; opening it again starts it over.
- The step conditions are pure functions of the circuit
  (`WorkspaceDocument`) plus the observed output values, so the whole
  lesson runs in tests without a window.
- Steps never block: a player who does step 5 before step 4 sees both
  ticked. The card shows the first step not yet met.

## 2. The challenge track

The track is the challenges in manifest order. Eleven exist today on
stops 1–7 (#95); this adds four:

| Id | Stop | New? | Brief (short) | Test | Matching demo |
|---|---|---|---|---|---|
| `first_light` | 1 | new | the lesson above | table (AND) | `gates` |
| `and_from_nand` | 1 | | AND from NAND only | table | `universal` |
| `xor_from_nand` | 1 | | XOR from NAND only | table | `universal` |
| `half_adder` | 2 | | Sum and Carry of two bits | table | `half_adder` |
| `full_adder` | 2 | | three bits | formula | `full_adder` |
| `adder8` | 3 | | 8-bit adder, no Add | formula, sampled | `ripple_adder` |
| `mux2` | 4 | | 2-to-1 mux from gates | formula | `mux` |
| `decoder2` | 4 | | 2-to-4 decoder | formula | `decoder` |
| `sr_latch` | 5 | | remember a bit | sequence | `sr_latch` |
| `d_latch` | 6 | | gated latch | sequence | `d_latch` |
| `register4` | 7 | | 4-bit register | sequence | `register` |
| `counter4` | 7 | | 4-bit counter | sequence | `counter` |
| `seg7` | 7 | new | light the segments a–g for a digit 0–9; the seven Outputs are already placed in the shape of a digit | table (10 rows) | gallery `seven_segment` |
| `count_display` | 7 | new | a counter that counts 0–9 and shows it on the digit (wraps to 0 after 9) | sequence | gallery `bcd_counter`, `stopwatch` |

`count_display` is the end of the beginner track: from here the road
continues with demos (stops 8–10) and the gallery, unchanged. `seg7` may
use a Rom (as the gallery does) or gates; the brief says either works.
Its starter places the Outputs a–g like the gallery's digit, so the
circuit looks like a display while it is built.

### Manifest fields (additions, all optional)

```json
{
  "id": "half_adder", "level": 2, "title": "Build a half adder", "brief": "…",
  "hints": [
    "Sum is 1 when exactly one input is 1. Which gate does that?",
    "Carry is 1 only when both are 1.",
    "Sum = A XOR B, Carry = A AND B."
  ],
  "demo": "half_adder",
  "guide": [ {"say": "…", "when": {"count": {"Input": 1}}}, … ],
  "test": { … }
}
```

- `hints`: shown one at a time under the brief ("Hint 1 of 3", then
  "Another hint"). The last hint is close to the answer. Hints taken are
  not recorded against the player; there is no score.
- `demo`: a demo or gallery id. The card gets **See it built**, which
  opens that demo read-only with a status line and a **Back to my
  challenge** button (the challenge workspace is saved first, as when
  opening anything else over it). Validated at load: the id must exist.
- `guide`: the lesson steps. Conditions are a small closed set, enough for
  the lesson: `count` (parts of a type), `driven` (a pin of a part type is
  wired from a part type), `seen` (an Output has shown a value). Unknown
  keys are refused at load, as for the rest of the manifest.
- Port matching by kind (`"ports": "by_kind"`) for the lesson only: the
  check maps the placed Inputs and the Output to the test's columns in
  canvas order (top to bottom), so the player need not name them.

## 3. Unlocking, skipping, next

- **Order**: the track is the manifest order. A challenge is *open* when
  every challenge before it is done or skipped. The road shows later ones
  with a lock and "Finish <title> first"; double-clicking a locked card
  asks "Skip ahead to this one?" and, on yes, marks the ones before it
  skipped. So the lock guides, never traps.
- **Skip**: the card has **Skip** (next to Start over). A skipped
  challenge is not ticked; its card on the road says "Skipped", and it can
  be opened and done any time.
- **Next**: after a pass the result shows **Next: <title>** (the next
  challenge not yet done), which opens it at once. After the last one it
  says the beginner track is done and offers the road and the gallery.
- **Demos and the gallery stay open** whatever the progress: they are the
  reference, and the existing visited marks on the road are unchanged.
- A setting "Unlock every challenge" is not needed: skipping ahead does
  the same in one click.

## 4. Progress that is saved

`DemoProgress` (`.demo-progress.json`, `gatequest.progress` on the web)
goes to **version 3**, adding two fields; versions 1 and 2 still load:

```json
{ "format": "gatequest-progress", "version": 3,
  "opened": ["gates"], "last": "gates",
  "completed": ["first_light", "half_adder"],
  "skipped": ["and_from_nand"],
  "lesson": "done" }
```

- `skipped`: challenge ids skipped (sorted). Completing one removes it.
- `lesson`: `"new"` (default when missing), `"done"` or `"skipped"`. A
  version 1 or 2 file with any opened demo or completed challenge reads
  as `"skipped"`, so a returning player is not sent into the lesson.
- The work itself is already saved: a challenge opens as the workspace
  named after it, the player's save if there is one (#95).
- Tests: v3 round-trip through JSON and through a file and a kv key; v1
  and v2 files load with the right defaults; completing removes a skip;
  `next_challenge` and the lock state from a record.

## 5. Title menu and the road

- **Title**: for a new player (lesson `"new"`) the first button is
  **Start** and opens the lesson. Once the lesson is done or skipped it
  becomes **Continue: <next challenge title>**, which opens that challenge,
  or **Workshop** once the track is finished (today's Start). **Demo map**
  stays. A one-line tagline under the title says what the game is: "Build
  a computer from logic gates."
- **Start with an empty workshop**: the counter demo is no longer what a
  newcomer sees first. A returning player's Start/Workshop still opens
  what it opens today.
- **Road**: the "You are here" pin follows the next challenge's stop when
  there is one (else today's rule: the last opened demo). The progress
  card in the corner adds "Next challenge: <title>" with a button. A stop
  whose challenges are all done gets the existing marigold tick on its
  pill. Locked cards are dimmed with a lock icon.
- **Fit around the card**: while a challenge or lesson card is shown,
  framing the circuit (on open and with `F`) keeps clear of the card, so
  no starter port is hidden under it.
- **Workshop help** stays where it is: the lesson teaches the three
  gestures that matter (drag a part, drag a wire, click an input).

## 6. What is reused and what is new

**Reused as is**

- Challenge format, starters, `Challenge::check` (table, formula,
  sequence) on a separate `logi_sim` simulation, parts rules, the
  first-failing-case report (`src/sim/challenges.rs`, #95).
- The challenge card, Check, Start over, fold, Check sounds
  (`src/editor/challenge.rs`), and opening a challenge as a named,
  saved workspace that resumes.
- The road, level panel, challenge cards, done/total pills
  (`src/editor/demo_map/`), and `DemoProgress` with its atomic save, kv
  storage on the web and corrupt-file backup.
- Reference solutions in `src/sim/tests/challenges.rs` and the tests that
  every solution passes and every starter fails; they cover the new
  challenges by adding their solutions.
- `examples/screenshot.rs` (`--challenge`, `--check`, `--map`,
  `--completed`) for looking at each step.

**New**

- `guide`, `hints`, `demo` and lesson port matching in the manifest and
  `Challenge` (load-time validation and errors in the existing style).
- The guide evaluator: pure step conditions over a `WorkspaceDocument`
  and the observed Output values; the lesson card mode of the challenge
  card, with the highlight of the parts bar slot or pin.
- Track logic: order, open/locked, `next_challenge`, skip; Next, Skip and
  See it built buttons; Back to my challenge.
- `DemoProgress` v3 (`skipped`, `lesson`).
- Title: Start for a new player, Continue, the tagline.
- Road: pin on the next challenge, "Next challenge" in the progress card,
  locks.
- Starters and solutions for `first_light`, `seg7`, `count_display`;
  hints and demo links for all fifteen challenges.
- Docs: `docs/save-format.md` (manifest fields, progress v3).

**Out of scope here** (noted for later): adding a finished challenge to
the player's component library as a chip (#76's last point; the save and
"Copy to my workshop" already let a player reuse it); challenges for
stops 8–10; a "reveal the solution" button (the demo link plays that role
without giving the exact answer to copy).

## 7. Build steps (Phase 2)

Each step is a commit with its tests; the checks in the brief run on
each.

1. **Progress v3**: `skipped`, `lesson`, loading v1/v2, round-trip tests.
2. **Track logic**: order, open/locked, `next_challenge`, skip; pure,
   tested on records.
3. **Manifest: hints and demo links** for all challenges, validated at
   load; card shows hints and See it built / Back to my challenge.
4. **Next and Skip** on the card; locked and skipped states on the road;
   "Next challenge" on the road's progress card and pin.
5. **New challenges** `seg7` and `count_display` with starters, reference
   solutions (pass) and wrong circuits (fail).
6. **The lesson**: `guide` in the manifest, the evaluator (tests run the
   whole lesson on documents built step by step), port matching by kind,
   the lesson card and highlights.
7. **Fit around the card** (the hidden-port fix), with a layout test.
8. **Title and first launch**: Start opens the lesson for a new player,
   Continue for a returning one; app-level test that a fresh record
   routes to the lesson and a v2 record does not.
9. **Docs and screenshots**: save-format, this file updated to "built",
   screenshots of each step for review.
