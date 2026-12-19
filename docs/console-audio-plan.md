# Console audio: a plan

Status: the Speaker part and the beeper are built (`docs/audio.md`, "Speakers") and so is **stage A of the NES APU** (below, with what it costs); the rest is still a plan. It covers a Speaker part for the editor,
how its samples reach the audio device, an APU in the circuit for the NES
and the Game Boy, what the player will hear at today's simulation speeds,
and the order to build it in. Questions for you are at the end.

The audio system this builds on is described in `docs/audio.md`: buses,
`Voice` and `VoiceDecoder` (`src/audio/player.rs`), the live generator
source of the beds (`src/audio/bed.rs`, `VoiceSource::Bed`, on
`claude/audio-ambience`), the web unlock and the focus mute.

## Summary

* **One new primitive, `Speaker`**, that logs *changes* of its input
  (or, in strobe mode, every strobed sample) as `(tick, value)` events
  into a small ring memory inside the simulation, built from the same
  commits as `Screen`. The engine thread copies the new events out after
  every chunk of ticks; the audio thread turns them into sound. Nothing
  runs per tick outside the circuit, and nothing on the main thread.
* **Sound is rendered in simulated time** ("tape"): a tick is
  `1 / clock` seconds, where `clock` is the speaker's declared clock (the
  NES's 5 369 318 Hz, the Game Boy's 4 194 304 Hz) or, for a player's
  circuit, the transport's tick rate. When the simulation keeps up, pitch
  and tempo are exact. When it does not, the tape slows: pitch and tempo
  drop together, smoothly, without clicks. Below a floor (50% by default)
  the speaker goes quiet and offers **Record**: N seconds of simulated
  time recorded, then played (and saved as a WAV) at real speed.
* **The honest numbers:** natively the consoles run at about 60 to 135%
  of real time depending on the scene (SMB3 in World 1-1 is the slow
  end, about 60 to 80%), so live sound works natively with a sag of a
  few semitones in heavy scenes. The web build runs them at roughly 20
  to 35%: live sound there would be one and a half to two and a half
  octaves low, so the web build relies on Record.
* **Start small:** the 1-bit beeper (a `Speaker` of width 1) and a music
  box demo come first; they test the whole path end to end with a
  circuit anyone can read. The NES APU follows in three stages (pulses
  and frame counter; triangle and noise; DMC), then the Game Boy's.

## 1. What exists today

### The simulation thread, the tick counter, probes

* `SimBridge` (`src/sim/bridge.rs`) owns the `Design` and the engine:
  `logi_sim::engine::Engine` on a worker thread natively,
  `LocalEngine` run inside the frame on the web (`run_local`, 8 ms per
  frame: `bridge.rs`, `run_local(Duration::from_millis(8))`).
* The worker (`worker_loop`, `logi-sim/src/engine/mod.rs`) drains
  commands, then `core.run(BATCH)` with `BATCH` = 2 ms, then publishes a
  `ProbeFrame` if anything changed. Inside a batch, `run_for` runs
  `Sim::run(n)` in *chunks*, sized so a chunk takes about 1/8 of the
  budget (0.25 ms natively, 1 ms on the web), doubling or halving `n`.
* `Rate::Hz(hz)` paces ticks against the wall clock in batches of
  `PACE_QUANTUM` (2 ms); debt over a quarter of a second is dropped when
  the circuit cannot keep up. `Rate::Unlimited` runs flat out.
* Probes are read once per published batch (`EngineCore::publish`): one
  value per probed net, plus copies of memories (`MemProbe`, the
  screens) once per drawn frame. `project_probes_system` writes them
  into `GateValues`/`WireState` in `PreUpdate`. A probe sees the state at
  the end of a batch, never the ticks in between, so **probes cannot carry
  audio**: a 440 Hz square wave on a pin is sampled about 500 times a
  second.
* `SimActivity` (`src/audio/activity.rs`) is the frame-rate summary for
  circuit *sound effects* (ticks per frame); it is not a sample source
  either.

### The `Screen` precedent

`NodeKind::Screen` is a write-only memory written at commit
(`lower_screen` in `logi-sim/src/compile/emit.rs`: a `RamWrite` commit,
plus a beam register in `Scan` mode). The host reads the memory back. It
runs under the interpreter, both JIT backends (Cranelift, wasm), tick
fusion, supersteps and specialization, because it is made of ordinary
instructions and commits. A speaker built the same way inherits all of
that.

## 2. The Speaker part

### What it takes

One part, `GateKind::Speaker` in the editor and `NodeKind::Speaker` in
`logi-sim`:

| Parameter | Values | Meaning |
|---|---|---|
| `w` | 1 to 16 | Width of the sample. `w = 1` is the beeper. |
| `signed` | bool | Two's complement (centred on 0) or unsigned (centred on half scale). Ignored for `w = 1`. |
| `mode` | `Level` (default), `Strobe` | `Level`: an event whenever the input differs from the previous tick. `Strobe`: an event on every tick `strobe` is 1 (a DAC written at the circuit's own sample rate). |
| `clock` | `Follow` (default), or a frequency | What one tick is in real time. `Follow`: the transport's tick rate (the speed chip, or the measured rate when unlimited). A frequency: the design's own clock (NES 5 369 318, Game Boy 4 194 304, RISC-V 1 000 000). |
| `volume`, `pan` | 0 to 100%, -1 to 1 | On top of the bus. |

Pins: `value(w)` and, in strobe mode, `strobe(1)`. No outputs. On the
canvas it is an I/O tile (sky) with a speaker symbol; a small level
meter driven from the stream (not from probes) is a nice-to-have.

Why log changes rather than samples: a beeper toggled by a counter
changes a few thousand times a second while the circuit ticks millions
of times; an APU's mixer output changes at most once per CPU cycle and
usually far less. Events cost a memory write only when something
changes, and keep the exact tick of every edge, which the synthesis
needs to avoid aliasing (below).

### How it is lowered (logi-sim)

Like `lower_screen`, from existing ops only:

* state: `prev` (the last value, `w` bits; `Level` mode), `ptr` (a 32-bit
  write counter), `t` (a 40-bit tick counter: `AddSum` and a `Copy`
  commit each tick; 2^40 ticks is 57 hours of NES);
* `we = Level ? (value != prev) : strobe`;
* a `RamWrite` commit of `t << 24 | value` at `ptr mod 2^ring_bits` when
  `we`, and `ptr += we`.

About 8 to 10 instructions a tick per speaker, most of them in a region
guarded by `we`. The ring is 2^14 words (128 KiB) by default. A later
optimisation can replace the counter with an op that reads the tick (the
`Clock` op already does), but that op must then never be folded by
clock-phase variants or specialization, so the counter comes first.

The reference interpreter (`logi-sim/src/reference/`) gets the same
semantics, so the differential tests (`testkit::diff`) cover the new
node under every backend for free.

### Getting events out: least overhead, never on the main thread

```text
 sim-worker thread                           audio thread (rodio's mixer)
 ─────────────────                           ────────────────────────────
 run_for: Sim::run(chunk)                    VoiceDecoder (VoiceSource::Stream)
   └─ drain_streams():  (only if any)          pops events, renders sim-time
      read ptr slot; copy new ring words  ──►  PCM (band-limited steps),
      push (tick, value) + a time mark         resamples to real time at the
      into an SPSC ring (lock-free, drop       playback ratio, DC blocker,
      on full, never block)                    gain x bus x focus, fades
```

* `EngineCore` gets `set_stream_probes(Vec<StreamProbe>)` beside
  `set_mem_probes`. After every `Sim::run(n)` in `run_for` (and after
  explicit steps), if any stream is registered, it reads each speaker's
  `ptr` slot and copies the words written since the last drain out of the
  ring (a slice of `Sim::mem`, no allocation). If more than the ring
  holds were written, it pushes a *gap* marker. It also pushes a *time
  mark* (the tick reached), so the decoder knows time passed with the
  value unchanged. Cost per chunk: a few loads and a short memcpy; zero
  when the design has no speaker.
* Chunks are short (a quarter to half a millisecond natively, about 1 ms
  on the web), so a 2^14 ring holds more than enough: the NES's worst
  case (an ultrasonic triangle changing every CPU cycle) is 1.8 M events
  per second, about 900 per half millisecond.
* The hand-off is a single-producer single-consumer ring of plain
  `(u64, u64)` with two atomics, written in the style of `LiveMix` (no
  new dependency). The worker never waits: when the audio side is not
  reading (no device, muted, unfocused, a headless test) the ring fills
  and the worker drops the **incoming** events and remembers that it
  did; once there is room again it pushes one gap marker first. The
  producer never writes a slot the consumer may be reading: the
  payloads are plain words, so overwriting the oldest entry in place
  would race with a read in progress.
* The bridge registers a stream probe for **every speaker in the
  instance tree**, not only the open view's (a speaker inside the
  console must sound while you look at the CPU). It resolves them when
  it builds the design, as it does for screens.
* On the web there is no second thread: `LocalEngine::run_frame` drains
  in the same place, and the decoder runs on the same thread later; the
  same SPSC ring works unchanged.

### From simulated time to the speaker, without clicks

Two stages in the decoder (a third `VoiceSource` beside `Clip` and
`Bed`):

1. **Events to sim-time PCM.** Each value change is a step placed at its
   exact fractional position in an output stream at 44.1 kHz *of
   simulated time* (`tick / clock`), as a band-limited step (the
   technique NES emulators use, a "BLEP"/Blip buffer: a short windowed
   sinc step table, about 16 taps, added per event). A 1-bit pin toggled
   at an arbitrary rate then sounds like a clean square wave instead of
   an aliased buzz, and a strobed DAC is a zero-order hold without
   aliasing. A one-pole high-pass (about 20 Hz natively for player
   circuits; for the NES the console's own filters, 90 Hz and 440 Hz
   high-pass and 14 kHz low-pass, are applied here, not in the circuit)
   removes DC, so a beeper left high is silence, not a held offset.
2. **Sim time to real time.** A variable-ratio resampler (cubic is
   enough at ratios near 1) reads the sim-time PCM at the playback ratio
   `r`, the simulation's speed as a fraction of the clock. `r` is the
   tick rate measured over the last ~200 ms divided by `clock`, nudged by
   the buffer's fill: the decoder keeps about 80 ms of sim-time PCM
   queued (natively; 150 ms on the web) and adjusts `r` by up to ±0.5%
   to hold that level (the "dynamic rate control" of emulators). `r`
   changes smoothly (a slew limit), so a slowing simulation glides down
   in pitch rather than stepping.

Edge cases, each with a test:

| Situation | What plays |
|---|---|
| Simulation keeps up (paced at the speaker's clock) | `r` = 1 within ±0.5%: exact pitch and tempo. |
| Simulation slower than the clock | Pitch and tempo drop together (`12 log2 r` semitones: -4 at 80%, -9 at 60%). |
| Below the floor (default 50%) | Fades out over 50 ms; the tile shows "too slow for live sound" and a Record button. Fades back in above floor + 5%. |
| A stall (a compile swap, a 10 to 40 ms gap between batches) | Absorbed by the 80 ms buffer; if it runs dry, the last value is held (after the high-pass, it decays to silence) and play resumes without a step. |
| Paused, reset, new revision, gap marker | 5 ms fade out at the discontinuity, then in. A reset restarts the tick base. |
| Window unfocused, page hidden, bus muted | The existing focus and bus gains (`LiveMix`); the decoder keeps consuming and discarding, so nothing piles up. |
| Player's circuit, `clock = Follow` | `clock` is the paced rate, so `r` is 1 by definition: at the 1 kHz speed chip a pin toggling every 2 ticks (a period of 4 ticks) is a 250 Hz tone. Changing the speed chip changes the pitch, which is the lesson. |

**Latency:** natively about 80 ms of queue plus rodio's buffer (around
100 ms from tick to ear), fine for music and for a beeper. A key press
heard through an emulated game will feel late by that amount; lowering
the queue to 40 ms is possible when the simulation runs well ahead of
real time (the RISC-V computer). On the web, frames are the engine's
granularity (16.7 ms, plus hitches), so 150 ms.

**Which bus:** see question 4. "Reduce sound" does not silence a
speaker (it is what the player built); the bus mute does.

### Record (the answer when live is too slow)

* "Record 10 s" on the speaker's inspector (and on the transport when a
  workspace has speakers): records the event stream for N seconds of
  *simulated* time, however long that takes to simulate, with a progress
  bar; then renders it offline at exactly `r = 1` into a `SoundClip`,
  plays it once, and offers it as a WAV (a file natively, a download on
  the web). Same synthesis code as live, so what the user hears is what
  live play would be at full speed.
* The MCP server gets `record_audio {seconds | ticks, out}`, which writes
  the WAV and, optionally, runs the sound report on it. That is the
  automated check for everything below, since the agents cannot listen.

## 3. The APUs in the circuit

### NES (2A03 APU)

**Scope.** Pulse 1 and 2 (duty, envelope, sweep with pulse 1's ones'
complement negate, length counter), triangle (linear counter, 32-step
sequence), noise (15-bit LFSR, both modes, 16 periods), DMC (sample
fetch, output unit, IRQ, loop), the frame counter (4- and 5-step, IRQ
and its inhibit), `$4015` status (read clears the frame IRQ flag, a
side effect qualified with `ce` per design rule 3), the length table,
and the mixer as two ROMs (`pulse_table[31]`, `tnd_table[203]`) summed
into a 16-bit unsigned sample, wired to a `Speaker` (`w = 16`,
`clock = 5 369 318`) at the root next to the `Screen`.

**Form.** Hand-written Verilog imported with `import_rtl`, as the PPU
(`nes/rtl/ppu_ref.v`) and the MMC3 are: `nes/rtl/apu_ref.v`, split into
small chips (`apu_pulse` instanced twice, `apu_triangle`, `apu_noise`,
`apu_dmc`, `apu_frame`, `apu_mix`, `apu_regs`), each under the matcher's
limits (design rule 4), with a Python reference model
`nes/model/apu.py` in the style of `nes/model/cpu.py`.

**Where it connects** (`nes/gen/console.py`): the decode today maps
`$4000-$5FFF` to open bus except `$4014` (OAM DMA) and `$4016/$4017`
(controllers, `IO_EQ`). The APU takes writes to `$4000-$4013`, `$4015`
and `$4017` (a write to `$4017` is the frame counter; a read is still pad
2), and reads of `$4015`. Its IRQ is ORed with the MMC3's into
`cpu.irq_n`. The APU's half-rate ("get/put") cycle is a toggle on the
CPU's `ce`. The DMC's sample fetch steals CPU cycles through `rdy`, which
the OAM DMA unit (`oam_dma_ref`) already drives: the two need an arbiter.
That is the hardest part, which is why the DMC is last.

**Size.** The PPU is about 850 nodes over its eight chips (from the
committed workspace) for 504 lines of Verilog; the console is about
3 350 nodes in its definitions. An APU of 500 to 700 lines would be 600
to 900 nodes: roughly a quarter more design.

**Simulation cost.** SMB3 in World 1-1 executes about 837 operations per
tick (commit `8caa975`). Nearly all APU logic changes only on the CPU's
`ce` (one tick in three) or the APU's half rate (one in six), and lands
in guarded regions and the CPU phase's body, as the CPU's does. Estimate
150 to 250 executed operations per CPU cycle, so 50 to 85 per tick on
average plus the speaker's 8 to 10: **5 to 12% slower**, to be measured
with `nes_bench --attribute` at each stage.

**Stages.**

* **A. Pulses, frame counter, `$4015`, mixer (pulse half), speaker.**
  Enough for most melody lines and for the CPU tests blocked on the APU
  (below). **Built** (2026-12-09), see "Stage A as built".
* **B. Triangle and noise, the full mixer.** SMB3's bass and drums. **Built**
  (2026-12-09), see "Stage B as built".
* **C. DMC, with DMA cycle stealing and the arbiter with OAM DMA.**
  Samples (SMB3 uses DMC drums) and the cycle-exact tests.

**Stage A as built.** `nes/rtl/apu_ref.v` (hand-written, imported like the
PPU; its model is `nes/model/apu.py`, validated by `apu_test` 1 to 6 before
any gate existed) has `apu_pulse` (twice: timer on the APU cycle, duty
sequencer, envelope, sweep with its two negate rules, mute), `apu_lens`
(the four length counters, the triangle's and noise channel's included:
`apu_test` 1 and 2 test all four through `$4015`), `apu_frame` (4- and
5-step sequencer, the frame IRQ and its inhibit, the `$4017` write delay of
3 or 4 cycles, reset), `apu_mix` (`pulse_table` and `tnd_table` as ROMs and
the 16-bit sum, registered) and the `$4015` read. At the root
(`nes/gen/console.py`): the APU sits on the system bus (the OAM DMA unit's
while it copies), takes `$4000-$401F` itself, its IRQ is ANDed with the
cartridge's into `cpu.irq_n`, a read of `$4015` is source 5 of the read
mux, bit 5 is the open bus and the read does not update the open-bus latch,
and `speaker` (`w` 16, Level, unsigned, `clock` 5 369 318) is fed by
`apu.mix`. The mixer is a register written the CPU cycle after a pulse
changed, so one speaker event is logged per change and the circuit's mix is
one cycle (3 ticks) behind the channels; the model has the same latency.
The hooks for stages B and C: `apu_mix` takes the `tnd` index (tied to 0),
`apu_lens` already counts the triangle's and noise channel's lengths and
their halt flags, and `rd` has the room for the other status bits.

| Test | Result |
|---|---|
| `apu_test` 1 len_ctr, 2 len_table, 3 irq_flag, 4 jitter, 5 len_timing, 6 irq_flag_timing | pass, on the model and the console |
| `apu_test` 7 dmc_basics, 8 dmc_rates | failed until stage C (now pass): 7 first checks the DMC channel's length, its `$4015` bit, IRQ and sample reads; 8 the 16 DMC periods |
| `instr_misc` 01 to 04, `instr_timing` 1 and 2, `cpu_interrupts_v2` 1 and 5, `cpu_exec_space_apu`, `instr_test-v5` 01 to 16 | pass |
| `cpu_interrupts_v2` 2, 3 | fail (NMI timing against the CPU; 2 fails identically without the APU) |
| `cpu_interrupts_v2` 4 | fail (the OAM DMA alignment cycle is not modelled) |
| Pulse output events against the model, tick for tick (`nes/model/apu_check.py`) | 5 seeded register scripts, 4 300 to 7 200 changes each (up to 1.5 million CPU cycles), all equal. SMB3's own traffic could not be recorded: the session that built this had no copy of the game, so the scripts (a music engine's writes and corner cases) stand in for it; the checker takes any NROM ROM (not yet MMC3 ones such as SMB3: `nes/tests/README.md`) |
| `record_audio` of the console playing a steady pulse note (timer 253, `apu_rom.py --tone 253`, 0.5 s) | strongest line 440.3 Hz (A4), where `1 789 773 / (16 (t + 1))` is 440.4 |
| Stored tests (`test {}`) | 95 of 95 |
| `nes_bench --against` (screen, RAMs, OAM, palette) on nestest, old workspace against new | identical at every frame (135 frames) |

**What stage A costs, measured.** `nes_bench` on the committed workspace
and on the one before the APU, JIT, variants and fusion, 8 million ticks, on
the same shared 4-core machine (read as lower bounds on a quiet desktop; the last
row of figures were taken while a build ran beside them, and the nestest and
script scenes differ by more than their cost should, so take the spread
-20 to -28% as the honest answer, not one number):

| Scene | Before | After | Change |
|---|---|---|---|
| nestest (NROM, APU idle) | 5 430 to 5 580 k ticks/s (101 to 104% of real time) | 4 070 to 4 350 k (76 to 81%) | -20 to -27% |
| the register-script ROM, NROM, both pulses playing | 5 490 to 5 560 k (102 to 104%) | 3 990 to 4 230 k (74 to 79%) | -23 to -28% |
| the same on an MMC3 board (the cartridge's IRQ line is live, as in SMB3's; the closest stand-in for SMB3 World 1-1 available) | 4 080 to 4 190 k (76 to 78%) | 3 000 to 3 160 k (56 to 59%) | -24 to -26% |
| the interpreter, NROM | 929 k (17%) | 700 k (13%) | -25% |

The cost does not depend on what the APU plays (idle and playing are the
same): everything is evaluated on every CPU cycle. In the fused body,
operations per tick go from `[418, 418, 1157]` (the three phases, the last
the CPU's `ce`) to `[428, 428, 1704]`: +547 on the one tick in three (+47%
there), nothing on the others. By block, on that tick (in brackets those in
guarded regions the compiler can skip): pulse 1 139 (62), pulse 2 146 (64),
length counters 75 (69), frame counter 71 (9), the address decode 35 (5),
mixer 4 (3). Taking blocks out of a copy and measuring: the two pulses are
about 30% of the speed, the frame counter 10 to 20% (its removal also
removes the clocks and IRQ the rest uses, so the parts are not additive),
the length counters 7%, the rest 5%.

**That is two to three times the estimate above (5 to 12%).** The estimate counted
150 to 250 operations per CPU cycle; the APU as written is about 550, and
they cost about 1.4 times the console's average operation (more of them are
not in a guard region, which the compiler needs 12 or more operations to
make). SMB3's World 1-1, 82% of real time with specialization on, would be
about 60%. Where the operations go, and
what was tried: a third of them are the importer's slices and
concatenations of buses (`Shr` and `Concat`: 15 of a pulse's 139 are
`Concat`, 36 are `Shr`) and enable ANDs written as `Concat` plus
`ReduceAnd`; the sweep's barrel shifter and 12-bit adder, the envelope and
the four length counters are written once per channel. Restructuring the
registers of a channel into one word written only on events, a registered
mix written only when a channel changed, a frame counter that counts down
to its next step and loads the next step's flags from a ROM only at a
step, and making every enable an AND of `ce` (so that the compiler sees 0 on
the other ticks) (registers as masked terms sharing one enable, so the compiler guards them as regions: -38% to -20% on the script scene; then one enable for all event-driven registers, and the sequencer step outside it, because a muted channel at period 0 ticks every APU cycle and was pulling the whole region in: nestest -40% to -24%) took the first draft from -53% to the figures above; more
is possible but not by reshaping the same logic: a shared sweep unit
between the channels, the importer folding slices of registers, and a
compiler rule that groups many small mux arms with one enable are what
milestone 9 needs to look at, before stages B and C add a triangle, noise
and the DMC (another 1.5 times the channels' logic).

**Stage B as built.** `apu_tri` (linear counter and its registers on the
shared event enable, a timer counting every CPU cycle, the 5-bit step moving
only while both counters are non-zero) and `apu_noise` (envelope and registers
on the shared enable, the period table read on a `$400E` write, a timer on the
APU cycle, the 15-bit shift register in both modes, kept as its value xor 1 so
that it powers on as 1) are the same pattern as the pulses; `apu_lens` already
held all four length counters. The mixer index is `3 tri + 2 noise` (the DMC's
level joins it in stage C) and the registered mix is recomputed only in the
cycle after a channel could have changed; a silent triangle holds its last
level, as the hardware does, so the mix is not 0 at power-on (the circuit's
mix register is loaded in the first cycle, as the model's is). `nes/model/apu.py`
has `Triangle` and `Noise`, `apu_rom.py` writes their registers in its seeded
scripts, and `apu_check.py` covers them.

| Test | Result |
|---|---|
| `apu_test` 1 to 6, the stage A suites | unchanged: 31 of 36 configs pass, the same 5 fail (`apu_test` 7 and 8: the DMC, stage C; `cpu_interrupts_v2` 2, 3, 4) |
| `apu_test` "complete except the DMC" | 1 to 6 are every `apu_test` single that does not need the DMC; 7 and 8 test it |
| Output events against the model, tick for tick | 5 seeded scripts on all four channels, 76 000 to 158 000 changes each over 1.5 million CPU cycles, all equal |
| `nes_bench --against` the workspace before the APU, nestest | identical at every frame (135 frames) |
| Demo: `docs/audio/nes-apu-demo.wav` (LFS), `apu_rom.py --song`, recorded with `record_audio` | 8 s: pulse 1 melody (50% duty), pulse 2 a third above (25%, decaying), triangle bass C-A-F-G (spectrum lines 65.4, 55.0 and 49.0 Hz, as written), noise kick, snare and hat; 89 000 speaker events |

SMB3 itself could not be recorded (no copy of the game), so the review by the
user the milestone asks for is of that demo, a seeded register script, not of
the game.

### Stage C as built

`apu_dmc` (rate timer, sample address and length, 8-bit shift register, 7-bit
level with the delta clamp, the IRQ, the `$4015` enable/disable delay of 2 or
3 cycles by parity) and `dma_ref.v`, one DMA unit that replaces
`oam_dma_ref.v`: it arbitrates OAM DMA and the DMC's fetches (halt cycle,
dummy cycle, alignment cycle, get-cycle read; a DMC fetch steals an OAM get
cycle), repeats the halted read with its side effects (except `$4016/$4017`
past the first cycle), and merges the read value with the internal-register
reads on `$4000` to `$401F`. The model (`nes/model/apu.py`, `nesrun.py`) was
written and checked against the ROMs first; the circuit is compared with it
tick for tick by `apu_check.py` (five seeded scripts with DMC traffic, 20k to
50k mixer changes each) and `screen_check.py` (the seven screen-printing ROMs,
model against console, and against `nes/tests/screen/*.txt`).

| Test | Result |
|---|---|
| `apu_test` 7 dmc_basics, 8 dmc_rates | pass on the console |
| `sprdma_and_dmc_dma`, `_512` | pass |
| `dmc_dma_during_read4`: `dma_2007_write`, `read_write_2007`, `dma_4016_read` | pass (the ROMs print a verdict) |
| `dma_2007_read`, `double_2007_read` | the ROMs only print a CRC (`5E3DF9C4`, `D84F6815`); model and console agree, not checked against hardware |
| whole NES suite | 33 of 36 configs pass; failing: `cpu_interrupts_v2` 2, 3, 4 |

`cpu_interrupts_v2` 4-irq_and_dma still failed after stage C (the table
ended `8 +525, 9 +526, 9 +527` where `8 +525, 8 +526, 9 +527` is expected).
It was not the CPU's interrupt poll: the frame counter's `$4017` delay had
its two parities the wrong way round. A write on an even cycle (a get cycle
of the DMA unit) takes effect three cycles after the write cycle, one on an
odd cycle (a put cycle) two after; the model and `apu_ref.v` had it the other
way. Only a test with something else that has a parity can tell: here OAM
DMA, whose alignment cycle depends on get and put, so its length (513 or
514 cycles) alternates with the test's delay, and with the parities swapped
the length at `+526` was 513 instead of 514. Every other APU, DMC and DMA
ROM gives the same result either way; swapping the DMA's get and put instead
fixes this test but breaks four of the DMA screen ROMs. Fixed (issue #191):
36 configs, 34 pass; `cpu_interrupts_v2` 2 and 3 still fail (NMI timing).

Not modelled: the sample-duplication glitches of one-byte samples, OAM DMA
reads from page `$40`.

**Stage B cost.** The MMC3 script scene (the stand-in for SMB3), the three
workspaces (before the APU, after stage A, after A and B) measured in five
interleaved rounds on one machine: medians 3 760 / 2 723 / 2 596 k ticks/s,
that is 70% / 51% / 48% of real time (best of five: 74% / 52% / 49%; the
spread from run to run is about 10%). Stage A took 27% of the speed, stage B
about 5% more. Executed operations per tick: triangle 5.5, noise 9. What
runs while a channel is silent: the triangle's and the noise channel's timers
and the noise shift register, because their phase is observable when the
channel resumes; nothing else (the step, the mixer and the registers are
event-driven).

**Tests that come with it.** The NES plan's tier 2 lists ROMs waiting
for the APU: `instr_misc` 04 (APU registers), `instr_timing` (the APU as
a timer), `cpu_interrupts_v2` (frame IRQ), `cpu_exec_space_apu`. Add
blargg's `apu_test` singles (1 to 6 at stage A/B, 7 and 8 at stage C),
`blargg_apu_2005.07.30`, and `dmc_dma_during_read4`,
`sprdma_and_dmc_dma` at stage C. All report through `$6000` like the
suites `nes_suite` already runs. For the sound itself, see section 6.

### Game Boy (DMG APU)

**Scope.** Channel 1 (pulse with sweep), 2 (pulse), 3 (wave, 32 4-bit
samples in `$FF30-$FF3F`), 4 (noise, 15- and 7-bit LFSR); envelopes,
length counters, the frame sequencer at 512 Hz from the falling edge of
DIV bit 4 (`gb_timer`'s counter, which also gives the "extra length
clock" quirks), NR50 volume, NR51 panning, NR52 power (registers cleared
and writes ignored while off), the read masks of `$FF10-$FF26`, and
two outputs, left and right: **stereo** (two speakers panned hard
left and right, or a stereo speaker: see milestone 6).

**Where it connects.** `gb/rtl/gb.v` today keeps the sound registers as
plain high-RAM storage (the `ioq` decode: "sound registers as plain
storage"). A `gb_apu` module replaces that range, on the CPU's `ce`
(M-cycles), except the wave channel's output, which stays on its own
dot-rate schedule (it can step twice per M-cycle; computing both steps
in one `ce` would show the speaker only the second value and lose the
first edge and its time, which is unfiltered downsampling and aliases
high wave frequencies). Speaker `clock` =
4 194 304.

**Size and cost.** 450 to 600 lines, 500 to 800 nodes against about
3 000 in the console. The Game Boy runs 2 240 instructions on the `ce`
tick and 682 on the others; the APU adds about 200 to 300 on `ce`,
**4 to 8% slower**.

**Tests.** blargg `dmg_sound` (12 singles: registers, length counter,
trigger, sweep, wave RAM access while on, regs after power) and the
mooneye `unused_hwio` bits (already listed in `gb/tests/README.md`,
"sound registers included"). The suite runner may need a kind that reads
the result from where `dmg_sound` reports it; to be checked when the
ROMs are fetched.

### RISC-V computer

It runs at its nominal 1 MHz with a factor of twenty to spare
(`riscv/README.md`), so it is the one machine where live sound is exact
today. A small MMIO speaker (a store sets a tone period register, or
writes an 8-bit sample to a strobed DAC) plus a `tone(hz, ms)` helper in
its C library would make it the first computer in the game with
reliable sound. Cheap, and optional (milestone 4b). **Built:** `TONE` takes
a half period (a down counter flips a square wave) and `SAMPLE` a level
for a program that plays its own samples; both feed one 8-bit `Level`
speaker with its clock declared at 1 MHz; see `riscv/README.md`, "The
loudspeaker".

## 4. The real constraint: speed

Real time is 5.37 M ticks/s for the NES (one tick per PPU dot) and
4.19 M for the Game Boy (one tick per dot). Measured, all on a shared
4-core machine (so read them as lower bounds on a quiet desktop):

| Console, scene | Ticks/s | Of real time | Source |
|---|---|---|---|
| NES, SMB3 World 1-1, raw JIT, spec off / on | 3.3 M / 4.4 M | 61% / 82% | commit `8caa975` |
| NES, threaded engine, spec off / steady on (older build) | 2.4 M / 3.0 to 3.5 M | 45% / 56 to 65% | `logi-sim/docs/adaptive-spec.md` |
| NES, nestest, engine, spec off / on | 7.4 M / 10.5 M | 138% / 196% | same, "keyed dispatch" |
| NES, Blade Buster (MMC3), engine, spec off / on | 6.4 M / 7.3 M | 119% / 137% | same |
| Game Boy, Libbet, raw JIT, spec off | 2.7 to 3.1 M | 64 to 73% | `docs/gameboy-plan.md` |
| Game Boy, title, `--spec --interactive`, engine | 4.6 M | 110% | same |
| NES, web build (wasm JIT, headless Chromium), nestest flat out | 3.7 M | 69% | commit `063d582` |
| NES on the web, in the game | about 1.8 M (estimate) | about 33% | the in-frame engine gets 8 ms of each 16.7 ms frame |
| NES with the stage A APU, raw JIT, nestest, spec off | 5.5 M before, 3.3 M after | 102% before, 62% after | `nes_bench`, "What stage A costs" |
| NES with the stage A APU, raw JIT, MMC3 register-script ROM | 4.1 M before, 2.7 M after | 77% before, 51% after | the same |

Add the APU's cost: the estimate was 5 to 12%, stage A measured 20 to 28% (above, "What stage A costs"). So:

* **Natively**, light scenes run faster than real time (sound exact,
  paced at the clock), heavy ones at 55 to 80% (sound 4 to 10 semitones
  low and slow while they last). SMB3's overworld music would be
  recognisable but sag in busy moments.
* **On the web**, 20 to 35%: two octaves low, a quarter tempo. Not
  worth hearing live.

### The options

| Option | What you hear when slow | Cost | Verdict |
|---|---|---|---|
| **Tape** (sim-time audio, rate-following resampler, floor, Record) | Exact when keeping up; pitch and tempo drop together when not, smoothly; silence plus Record below the floor | The design above; one code path for live, recording and tests | **Recommended** |
| Time-stretch (keep pitch, slow tempo: WSOLA or a phase vocoder) | Right pitch, slow tempo, audible warble on square waves and noise, worse the slower it gets | A second DSP stage, tuning by ear; still wrong (tempo) | Not now; could be a later toggle on top of the tape |
| Record N frames then play at real speed | Exactly right, after a wait | Small, shares the tape's synthesis | **Part of the recommendation** (the only good answer on the web) |
| APU modelled outside the circuit from logged register writes | Right pitch at any speed (oscillators run in real time from register values), slow tempo | A second APU in Rust beside the circuit's; the write log uses the same event ring (a `Strobe` logger on the bus) | Not recommended as the main path: the circuit's APU is the point of the showcase, a host model hides the circuit's bugs and does nothing for player circuits. Possible later for the web only (question 5) |

**Recommendation: the tape**, with the console paced at its own clock
when sound is on (a "Real speed" chip on the transport, offered when a
speaker declares a clock: `Rate::Hz(clock)`), the 50% floor, and Record.
It is the only option that is truthful about the circuit (what plays is
exactly what the circuit computed), it degrades gracefully natively
where the numbers are close to real time, it needs no second APU, and
the same mechanism serves the beeper, the consoles and the tests.

## 5. Simple uses first: the beeper

A `Speaker` with `w = 1` and `clock = Follow` is the most fun part for
this game's audience, and it exercises the whole pipeline:

* **A buzzer on a pin.** Wire a `Clock` part's output to it: at the
  1 kHz speed chip a period-4 clock is a 250 Hz tone; at 60 Hz it is a
  15 Hz flutter of clicks; at 1 Hz, one click per edge. Speed and pitch
  are the same thing, heard.
* **A music box** (gallery demo): a counter steps through a `Rom` of
  note periods; a down-counter reloads from it and toggles a flip-flop
  into the speaker. Built from parts the gallery already teaches (the
  counters, the edge detector, the LFSR as a noise drum). Needs a tick
  rate of 100 kHz or more for audible notes, which player circuits of
  that size reach easily.
* **A 4-bit DAC**: four pins into a strobed `w = 4` speaker; a sawtooth
  from a counter.
* **Challenges** later: "make a 440 Hz tone at 10 kHz ticks"
  (checkable from the event stream: period in ticks, no audio needed).

It is the same part the APUs use (the NES's mixer drives a 16-bit
`Level` speaker), so everything about buffering, rate following, the
web and Record is built and tested once, on small circuits, before the
consoles need it.

## 6. Milestones

Effort is in working days for one agent, rough.

| # | Milestone | Effort | Done when |
|---|---|---|---|
| 1 | **`NodeKind::Speaker` in logi-sim**: lowering (`emit.rs`), reference interpreter, validation, `Design` builder; ring overflow semantics | 2 to 3 | The diff tests show identical rings under the interpreter, Cranelift JIT, wasm JIT (selftest), fusion, supersteps and specialization; `cargo xtask perf check` unchanged for designs without speakers |
| 2 | **Stream out of the engine**: `StreamProbe`, `drain_streams` in `run_for` (threaded and local), SPSC ring, gap and time marks; bridge registers every speaker in the tree | 2 | A test drives a beeper at known periods and checks the drained event ticks; a stalled consumer never blocks the worker |
| 3 | **Playback**: `VoiceSource::Stream`, band-limited steps, high-pass, rate follower, floor, fades; the bus | 3 to 4 | Offline tests below pass; a run in the game natively and in headless Chromium delivers samples after the unlock |
| 4 | **The part in the editor**: `GateKind::Speaker`, tile, inspector (width, mode, clock, volume, pan), save format, "Real speed" chip, Record and WAV export, MCP `record_audio`; the music box demo | 3 | Screenshot tool shows the tile; the demo's recording has the expected notes (FFT) |
| 4b | **Built.** RISC-V speaker MMIO (`TONE`, `SAMPLE`) and `tone()` | 1 to 2 | A C program's recording has the expected notes |
| 5 | **NES APU stage A** (pulses, frame counter, `$4015`, IRQ, pulse mixer), `nes/model/apu.py` | 4 to 6 | Tier-2 APU ROMs and `apu_test` 1 to 6 pass; pulse output events match the model tick for tick on recorded SMB3 register traffic; cost measured. **Built**: all of it except the traffic being SMB3's (seeded scripts instead, no copy of the game); the cost is 20 to 28%, not 5 to 12% (section 3) |
| 6 | **NES APU stage B** (triangle, noise, full mixer) | 3 to 4 | `apu_test` complete except DMC; SMB3 recording reviewed by you. **Built**: the demo recording `docs/audio/nes-apu-demo.wav` stands in for SMB3 (not available); cost about 5% more than stage A (48% of real time against 51%, MMC3 script scene) |
| 7 | **NES APU stage C** (DMC, DMA stealing, arbiter with OAM DMA) | 4 to 6 | `apu_test` 7 and 8, `dmc_dma_during_read4`, `sprdma_and_dmc_dma`; every earlier suite still passes. **Built**, see "Stage C as built" |
| 8 | **Game Boy APU** (four channels, stereo): **built**, `dmg_sound` 12 of 12, `unused_hwio-GS` passes; costs 35% of the speed, not the 4 to 8% estimated (docs/audio.md) | 5 to 7 | `dmg_sound` singles; Libbet recording reviewed by you |
| 9 | **Speed pass**: APU chips into guarded regions, specialization keys checked, the ring counter replaced by a tick op if it pays | 2 to 3 | The NES and Game Boy lose no more than the estimates above |

Milestones 1 to 4 are about two weeks and stand alone: the beeper ships
before any console work.

### Verification without ears

The agents cannot listen; you can. So each layer is checked by numbers
and the final judgement is yours, with a short listening list.

* **Event level, bit exact.** Ring contents are compared across
  backends by the existing differential harness. The APUs' output events
  are compared with the Python reference models fed the same register
  writes (logged by a strobe-mode logger on the CPU bus in a test
  bench), tick for tick, as the CPU is compared with `nes/model`.
* **Signal level.** Offline renders of synthetic event streams through
  the decoder, analysed with `src/audio/analysis` (FFT, peak, RMS):
  a square wave's fundamental within 1 cent of expected; aliasing energy
  below a bound for a 1-bit pin at awkward periods; DC below a bound;
  no click: the largest sample-to-sample step at a pause, reset, revision
  swap and gap stays under a threshold.
* **Rate follower.** With a fake clock: at `r = 1` the queue holds 80 ms
  ± 10 ms over minutes with 40 ms stalls injected and never underruns;
  a speed change from 100% to 60% glides with the slew limit; below the
  floor it fades and comes back.
* **Machine level.** `record_audio` of the NES and Game Boy produces
  WAVs whose spectrograms go in the sound report; pitch of known notes
  (a pulse at timer `t` is `1 789 773 / (16 (t + 1))` Hz) checked from
  the FFT. Optionally, compare with a recording from a trusted emulator
  you provide, by spectrogram correlation, as frames are compared.
* **Web.** Headless Chromium as in `docs/audio.md`: after one click,
  samples from the stream voice reach WebAudio at the expected level.
* **For you to listen to** (a short list in the PR of each milestone):
  the beeper at each speed chip; the music box; SMB3 title and World
  1-1 recorded and live; Libbet's music; a paused and resumed tune (no
  click); the Real speed chip on and off.

### Risks

* **Speed is the product.** If the APU costs more than estimated, SMB3
  live goes from "sags" to "too slow". Mitigation: measure at stage A
  before going on; Record works whatever the speed.
* **New node under every backend.** Fusion, supersteps and
  specialization must treat the speaker's ring write like the screen's.
  The tick counter might be picked as a specialization key candidate and
  waste a body; the plan chooser should reject it (check at milestone 1).
* **DMC DMA** changes CPU timing and interacts with OAM DMA; it is the
  part most likely to break passing suites. Last, behind its own tests.
* **Latency** of about 100 ms natively and 150 ms on the web; fine for
  listening, noticeable as input-to-sound delay in a game.
* **Web audio scheduling** runs on the page's only thread; frame hitches
  can underrun it. The larger queue and the fades contain that; it needs
  checking in Firefox and Safari as well as Chromium.
* **Nobody has heard it.** The filters and levels (mixer scaling,
  high-pass corners, the bus default) are set by measurement first and
  by your ear afterwards.

## Decisions (answered 2026-12-08)

1. **Slower than real time:** tape with a floor. Pitch and tempo drop
   together; below 50% of real time the speaker goes quiet and offers
   Record. The floor is adjustable in the Sound section.
2. **NES APU:** not asked separately; the recommendation stands
   (hand-written Verilog imported like the PPU).
3. **Order:** Speaker, beeper and music box; then the RISC-V speaker
   (milestone 4b); then NES stages A, B, C; then the Game Boy.
4. **Bus:** a new "Speakers" bus with its own slider and mute, default 60%.
5. **Web:** move the web simulation into a Web Worker so it gets a whole
   core. This is its own project, planned separately; until it lands the
   web build uses the same tape and Record as native.

The questions as they were asked follow.

## 7. Questions for you

1. **When the simulation is slower than the clock, what should live
   sound do?**
   (a) Tape: pitch and tempo drop together; silent below 50% with a
   Record button. (b) Tape with no floor: always play, however low.
   (c) Keep pitch and slow the tempo (time-stretch), accepting warble.
   (d) Model the APU outside the circuit from register writes (right
   pitch, slow tempo, not the circuit's own sound).
   **Recommended: (a)**, with the floor adjustable in the Sound section.

2. **How should the NES APU be built?**
   (a) Hand-written Verilog imported with `import_rtl`, like the PPU and
   MMC3. (b) Gate-level from the cell library, like the CPU.
   (c) (a) first, then the pulse channel redone in gates as a readable
   showcase chip with an `equivalent` test against its `_ref`.
   **Recommended: (a)**, with (c) as a later nicety.

3. **In what order?**
   (a) Speaker, beeper and music box; then NES stages A, B, C; then the
   Game Boy. (b) The same, but the Game Boy before the NES (it is closer
   to real time with specialization on). (c) Add the RISC-V speaker
   (milestone 4b) right after the beeper, since it is the one machine
   with exact live sound today.
   **Recommended: (a) plus (c)**: the RISC-V speaker is cheap and gives a
   complete "computer with sound" early.

4. **Which bus do speakers play on?**
   (a) Circuit (with the editing sounds). (b) Music (unused today).
   (c) A new "Speakers" bus with its own slider and mute, default 60%.
   **Recommended: (c)**: a running NES is loud and continuous, and the
   player will want to turn it down without losing the editing sounds.

5. **What should the web build do about speed?**
   (a) The same tape; at web speeds it will mostly sit below the floor,
   so Record is the web's way to hear a console. (b) Also add the
   register-level host APU for the web only. (c) Move the web
   simulation into a Web Worker to give it a whole core (a larger
   project of its own, which would roughly double web speed).
   **Recommended: (a)** now, and (c) as a separate project if web
   console speed matters beyond audio.
