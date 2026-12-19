# Onboarding

Status: built (#76, on top of the build-it challenges of #95). The design
review, with the first-launch findings it started from, is
[onboarding-plan.md](onboarding-plan.md); this page is how it works now.
Screenshots are in [onboarding/](onboarding/).

A newcomer gets from the title screen to "I built something, and the
game says it works" in a few minutes, then always has a next thing to
do, from one gate to a counter shown on a digit, with the road's demos as
the reference at every step.

## The path

| | |
|---|---|
| ![Title, new player](onboarding/1-title-new-player.png) | **Title.** "Build a computer from logic gates." The first button follows the player ([`track::start_action`](../src/editor/demo_map/track.rs)): **Start** opens the first lesson for a new player (with **Skip the lesson** beside it), **Continue** names and opens the next challenge for a returning one, **Workshop** opens the workshop as before once the track is done. |
| ![Lesson, step 3](onboarding/2-lesson-step-3.png) | **The first lesson, "Light it up"** (`first_light`, stop 1). Seven steps: place two Inputs, an AND and an Output, wire them, then switch the Inputs until the Output lights and goes dark again. The card shows the current step and a dot per step; the parts bar pulses the tab to open and the part to place. Steps are met in any order. |
| ![Lesson passed](onboarding/3-lesson-passed.png) | Once every step is met the circuit is **checked by itself**. A pass finishes the lesson and offers **Next: AND from NAND**. |
| ![Road](onboarding/4-road-next-challenge.png) | **The road.** "You are here" stands on the next challenge's stop, the progress card names it, and its card on the level panel says **Up next**; skipped ones say **Skipped**. |
| ![Passed, Next](onboarding/5-challenge-passed-next.png) | **Every challenge** has hints (one at a time), **See it built** (the matching demo, with a card back), **Skip**, and after a pass **Next: <title>**. Next, Skip and See it built save the player's circuit first. |
| ![seg7](onboarding/6-seg7-beside-the-card.png) | The circuit is **fitted beside the card**, so the card hides no port (it used to cover the inputs at 1280x800). The beginner track ends with **Light up a digit** and **Count on a digit**. |
| ![See it built](onboarding/8-see-it-built.png) | **See it built** opens the demo read-only; a card leads back to the challenge, which opens as the player saved it. |
| ![Title, returning player](onboarding/7-title-returning-player.png) | A **returning player** with an older progress file is not sent into the lesson: Continue opens their next challenge. |

## The track

The challenges in manifest order (`assets/demos/manifest.json`):

| Stop | Challenges | See it built |
|---|---|---|
| 1 | Light it up (the lesson), AND from NAND, XOR from NAND | gates, universal |
| 2 | Half adder, full adder | half_adder, full_adder |
| 3 | 8-bit adder | ripple_adder |
| 4 | 2-to-1 multiplexer, 2-to-4 decoder | mux, decoder |
| 5 | SR latch | sr_latch |
| 6 | D latch | d_latch |
| 7 | 4-bit register, 4-bit counter, Light up a digit, Count on a digit | register, counter, gallery seven_segment, bcd_counter |

Stops 8 to 10 and the gallery go on with demos.

**Order, not locks.** Every challenge can be opened; the track only
suggests an order ("Next", "Up next", the pin). Locking is one switch in
[`track.rs`](../src/editor/demo_map/track.rs): `LOCK_POLICY` is
`LockPolicy::None`; `Soft` locks a challenge until each before it is done
or skipped (its button says "Skip ahead", and opening it skips them), `Hard` until each
before it is done. Both are tested and drawn ("Locked", "Skip ahead").

## Progress

`.demo-progress.json` (localStorage `gatequest.progress` on the web) is
version 3: `skipped` (challenge ids) and `lesson` (`"new"`, `"done"`,
`"skipped"`) beside `opened`, `last` and `completed`. Version 1 and 2
files load, with the lesson counted as skipped when they record any
progress. A challenge's work is the workspace named after it, so it
resumes where the player left it.

## Format additions

In the manifest, per challenge (see [save-format.md](save-format.md#challenges)):
`hints`, `demo`, `guide` (the lesson's steps: `count`, `wired`, `seen`)
and `ports: "by_kind"` (the player places the ports; the check takes the
Inputs and Outputs top to bottom).

## Tests

- Every challenge's reference solution passes and its starter fails,
  including the lesson and the two display challenges; wrong circuits
  fail with the first failing case (`src/sim/tests/challenges.rs`).
- The lesson runs step by step on documents: the step shown at each
  stage, one Input on both AND pins not counting as two, the Output log
  counting only once built, the check finding ports by kind.
- Progress v3 round-trips through a file and a storage key; older files
  load with the right lesson state.
- The track: next, wrap-around, finished, and the Soft and Hard locks.
- The title: a new player's Start opens the lesson, Skip the lesson
  records it, a returning player continues, a finished track opens the
  workshop.
- The road: the pin follows the next challenge.
- Every starter fits beside the card at 1280x800, 1366x768, 1600x1000
  and 1920x1080.

## Not done here

- A finished challenge is not added to the component library as a chip
  (#76's last point); a saved challenge workspace can already be placed
  from the Chips tab, which the counter-on-a-digit hint points at.
- No challenges for stops 8 to 10.
- No "show the solution" button; See it built plays that role without
  handing over the exact answer.
