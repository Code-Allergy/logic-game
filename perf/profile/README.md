# Profiling a console end to end

Where a second goes while a console plays: the generated code, the
simulator's runtime around it, the game's per-frame systems, audio, and on
the web the worker's message path. (For the tick loop alone, see
`logi-sim/PROFILING.md`; for benchmarks and the regression gate,
`docs/performance.md`.)

## Native

`perf/examples/console_profile.rs` runs a workspace in the headless app of
the `perf` crate (simulation runtime and visuals: probe projection, screen
textures, wires; no window or renderer) with the engine on its worker
thread, paces frames at 60 a second, and pulls the speakers' voice on an
"audio" thread at 44.1 kHz as the output device would.

```sh
cargo build --profile profiling -p perf --features gate_quest/jit --example console_profile
perf record -e cpu-clock -F 1999 -o perf.data -- \
    target/profiling/examples/console_profile nes/workspace 15 unlimited
perf script -i perf.data -F comm,time,event,ip,sym,dso | c++filt \
    | python3 perf/profile/native_summary.py 7.5 1999 30
```

The speed is `unlimited`, `real` (the speakers' declared clock, as "Real
speed") or a tick rate. Skip the first seconds (7.5 above): the load and
the tiered compile (`sim-compile`) end around 6 s on a 4-vCPU VM.
Generated code shows as `[JIT]` symbols (`settleN`, `commitN`).

## Web

Build the game with symbols and profile it in headless Chromium:

```sh
trunk build --release --cargo-profile profiling --dist target/web-prof
VW=200 VH=150 node perf/profile/web_profile.js target/web-prof /tmp/nes bench=nes 20 10
node perf/profile/web_summary.js /tmp/nes-worker.cpuprofile 40
node perf/profile/web_summary.js /tmp/nes-page.cpuprofile 40
```

`?bench=nes` opens the NES workspace running unlimited
(`src/sim/webbench.rs`). Headless Chromium draws with software WebGL, so
the page's frame rate depends on the viewport: 4.5 frames a second at
1280×800, 34 at 200×150. The worker sends a frame only once the page has
acknowledged the last one, so per-frame costs on both sides scale with
the page's frame rate; compare them per frame, not per second.

## The NES, December 2026 (4-vCPU cloud VM)

Native, unlimited, 8.5 s after the compile (7.7 M ticks/s): 111% of one
core in all.

| share | what |
|---|---|
| 78.4% | generated code (settle, commit, key functions) |
| 10.9% | logi-sim runtime: `Sim::run` (the keyed tick loop) 9.6%, `spec::Table::find_other` 1.0%, memmove 0.3% |
| 4.9% | kernel: Bevy's task pool and the main thread waking and parking |
| 1.6% | game systems: `screen::rasterize` 0.9%, probe projection, wires |
| 1.0% | Bevy's executor |
| 0.8% | libc (malloc, memmove) |
| 0.2% | audio thread (`SpeakerMix::render`) |

At real speed (5.37 M ticks/s) the shares are close: 76% generated, 9%
runtime, 2% game systems, 0.3% audio, in 84% of a core.

Web worker (5.1 M ticks/s): 94% generated code, `Sim::run` 3%, and per
frame sent about 0.6 ms in these functions (0.9 ms counting everything
outside generated code and the tick loop): postcard writing the screen memory (61,440
words as varints) 1.2%, `postMessage` 0.3%, `EngineCore::publish` 0.3%,
`SimHost::run_batch` 0.2% at 34 frames a second. The page decodes it in
about 0.4 ms a frame (postcard's `Vec<u64>` visitor, `FrameReceiver::accept`)
and rasterizes the screen in about 0.25 ms.

### What changed from it

Measured interleaved against unchanged `dev/sim-v2` on the same machine
(medians, ranges in brackets):

| change | before | after |
|---|---|---|
| wire: a memory as bytes of its narrowest width (`wire::MemWords`, protocol 4) | worker frame path 0.88 ms [0.80-0.95], page decode 0.35 ms [0.33-0.36] a frame | 0.56 ms [0.47-0.58], 0.09 ms [0.086-0.095] |
| `screen::rasterize` a row at a time from a fixed table | 45.5 µs natively, 0.19 ms [0.17-0.21] on the page | 19 µs, 0.10 ms [0.08-0.14] |

Tried and dropped: in `Sim::keyed_ticks_native`, carrying the settled
body's functions into the next commit and looking up each phase's run
from a table built before the loop. The game path ran at 9.39 M ticks/s
[8.73-9.63] against 9.50 M [9.35-9.64] unchanged (5 rounds of
`console_profile` unlimited, second half). The loop's samples sit on the
returns from generated code and on the spec table's hit bookkeeping, so
moving work out of the loop doesn't save anything. Fewer calls per tick
would need a code generation change (keyed supersteps, measured before
and not built: see `sim/spec.rs`).
