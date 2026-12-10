# Running the web simulation in a Web Worker: a plan

Status: plan only, nothing built. It covers moving the simulator off the
page's main thread on the web build, how the pieces talk across the
boundary, what changes in the build and the deploy, what speedup to expect,
and the order to do it in. Questions for you are at the end.

## Summary

* **Today** the web build runs `logi_sim::engine::LocalEngine` inside the
  Bevy frame: `drive_local_engine_system` calls `bridge.run_local(8 ms)`
  once per `requestAnimationFrame`. The simulator gets at most 8 ms of
  every frame, and none of the time the frame spends on rendering, egui and
  the browser. The NES consoles run at roughly 20 to 35% of real time
  there, against 60 to 135% natively (`docs/console-audio-plan.md`, on
  `claude/console-audio-plan`).
* **Recommendation: a second wasm instance in a dedicated Web Worker, plain
  message passing, no shared memory.** The worker is a small separate wasm
  build of `logi-sim` alone (no Bevy), driven by the existing
  `LocalEngine`/`EngineCore` and a message loop. The main thread keeps the
  ECS, the editor, rendering, storage and audio; it sends the worker design
  revisions, inputs, rate and probe lists, and receives probe frames,
  screen memories, engine events and (later) speaker samples.
* **No `SharedArrayBuffer`, so no COOP/COEP headers.** GitHub Pages cannot
  set response headers. Nothing in the simulator needs shared memory: the
  tick loop is single-threaded and everything that crosses the boundary is
  small or can be a transferred buffer. The service-worker header trick
  (coi-serviceworker) stays a documented fallback, not a dependency.
* **The JIT works unchanged inside the worker.** `logi-sim/src/sim/jit/wasm/`
  instantiates generated modules against *its own module's* memory
  (`wasm_bindgen::memory()`) and function table. In the worker that is the
  worker's wasm instance, so `rt.rs` needs no change to run. Workers may
  also compile large modules synchronously, which removes the main-thread
  4 KB workaround (`PendingJit`) on this path.
* **Expected speedup: about 2x at 60 fps, more when the page runs slower**
  (reasoning in section 7). The NES goes from 20 to 35% to roughly 45 to
  75% of real time. That is a real improvement, not parity with native.
  The UI also stops freezing during compiles.
* **Effort:** about 3 to 4 weeks of focused work for the recommended path,
  in six milestones (section 10). The first milestone is a spike that
  proves the build and the JIT in a worker before anything is committed to.

## 1. What exists today

Read for this plan: `docs/app-simulation-bridge.md`, `docs/sim-v2-design.md`
(section 7), `src/sim/bridge.rs`, `logi-sim/src/engine/mod.rs`,
`logi-sim/src/sim/jit/wasm/` (`mod.rs`, `rt.rs`), `index.html`,
`Trunk.toml`, `build.rs`, `.github/workflows/deploy-page.yaml`,
`src/storage/web.rs`, `src/audio/web.rs`, `examples/web_sim_bench/`.

### The engine split

* `EngineCore` (`logi-sim/src/engine/mod.rs`) is the host-independent
  engine: `load`, `install`, `run(budget, clock)`, `publish(&mut
  ProbeFrame)`, inputs, rate, probes, memory probes, `export_state`
  carry-over, tiered-JIT hooks (`install_jit`, `jit_given_up`) and
  specialization hooks (`spec_jobs`, `install_spec`). The clock is a
  `&dyn Fn() -> Duration` argument, so it has no hidden dependency on
  `std::time::Instant` (which does not work on `wasm32-unknown-unknown`).
* `LocalEngine` wraps an `EngineCore` for the caller's thread:
  `load(&Design, revision)` compiles inline and starts the tiered wasm JIT
  (`compile_jit_async`, a `PendingJit` polled in `run_frame`);
  `run_frame(budget, clock)` runs, requests memories and publishes.
  This is exactly what a worker needs.
* `Engine` (native) is the same core on a `sim-worker` thread plus a
  `sim-compile` thread, with an `Arc<ProbeFrame>` behind a mutex, atomics
  for tick and revision, and channels for commands and events. It is
  `cfg(not(target_arch = "wasm32"))`.

### What the app sees

`SimBridge` (`src/sim/bridge.rs`) holds `Mutex<Runtime>` with two
variants, `Threaded(Engine)` and `Local { LocalEngine, origin }`, and
every engine interaction goes through a handful of methods:

| Direction | Calls |
| --- | --- |
| app to engine | `load(design, revision)` on a flush; `set_input(node, value)`; `set_rate(Rate)`; `step(n)`; `reset()`; `set_probes(Vec<Probe>)`; `set_mem_probes(Vec<MemProbe>)`; `request_mems()` once per drawn frame (`request_screens_system`) |
| engine to app | `frame() -> ProbeFrame` (`revision`, `tick`, `values`, `present`, `mems: Vec<Option<Arc<[u64]>>>`); `try_event()` giving `EngineEvent::{Loaded, CompileFailed}`; `tick_count()`; `revision()` |
| sync points | `sync()`, `wait_until_current()` (native tests and the MCP server; the in-frame engine answers immediately) |

`project_probes_system` skips work unless `(frame.revision, frame.tick,
binding_generation)` changed. `rebuild_probes` calls `engine.sync()` on
the threaded engine so that frames read afterwards use the new probe
layout. Design edits go through `flush()`, which clones the `Design` for
the threaded engine (`Arc::new(design.clone())`).

### Things that are not simulation and stay on the main thread

* **Storage** (`src/storage/web.rs`): IndexedDB for workspaces,
  localStorage for settings. The simulator never touches it.
* **Audio** (`src/audio/`): the page's `AudioContext` through cpal and
  `src/audio/web.rs` (unlock on the first gesture, focus mute). Audio
  needs the main thread (or an `AudioWorklet`), not the simulator thread.
* **ROM loading** (`src/editor/romload.rs`): a file input and a
  `FileReader` on the page; the contents become part of the `Design`
  (memory init) and travel with it.

## 2. Constraints

### Toolchain

* `wasm-bindgen` is 0.2.130 in `Cargo.lock`; Bevy is 0.20.1; the repo
  builds on nightly (`rust-toolchain.toml`). Trunk is pinned to v0.22.2 in
  the deploy workflow and reads the bindgen version from `Cargo.lock`, so
  the main app and the worker get matching glue as long as both build in
  the same workspace.
* The main wasm links with `--growable-table` (`build.rs`) because the JIT
  grows the function table. The worker's wasm needs the same flag, and gets
  it from a `build.rs` in its crate (copy of `logi-sim/build.rs`).
* Each wasm-bindgen output has its own memory. Two separate builds means
  two separate memories, which is what makes the no-shared-memory design
  work and also why the JIT's "module imports my memory" trick needs no
  change.
* A thread-based wasm build (`+atomics,+bulk-memory` with `-Zbuild-std`,
  shared memory) is possible on this nightly toolchain, but it makes the
  whole Bevy app a shared-memory module, needs cross-origin isolation, and
  is far more invasive than this feature needs. Not recommended.

### GitHub Pages

* Pages serves static files and cannot send `Cross-Origin-Opener-Policy` or
  `Cross-Origin-Embedder-Policy`. Without both set to `same-origin` /
  `require-corp` (or `credentialless`), `crossOriginIsolated` is false and
  `SharedArrayBuffer` is unavailable. Dedicated workers, `postMessage`,
  transferables, `WebAssembly.instantiate` and `MessageChannel` all work
  without isolation.
* The deploy publishes `dist/` to the `gh-pages` branch with
  `JamesIves/github-pages-deploy-action`; `public_url = "./"` in
  `Trunk.toml`, so the site works from a project sub-path. Worker URLs must
  be relative to the page for the same reason.
* **coi-serviceworker workaround.** A small service worker registers on the
  first visit, then re-serves every same-origin response with the two
  headers added, and the page reloads once so it is isolated. Trade-offs:
  the first visit reloads (or shows a flash); it needs a secure context and
  a service worker the site controls (works on `*.github.io` over https);
  `COEP: require-corp` blocks any cross-origin subresource that lacks CORP
  or CORS (web fonts, third-party scripts, images from other hosts), so
  everything must be same-origin; `credentialless` avoids that but is not
  supported by every browser (Safari in particular, as of this writing:
  check caniuse before relying on it); a service worker complicates
  updates (stale caches after a deploy) and debugging; it does nothing in
  contexts that disallow service workers (some embeds, private modes).
  Self-hosting on a host that sets headers (Cloudflare Pages, Netlify,
  itch.io's own header support) removes the trick but moves the site.
  **We avoid all of this by not needing shared memory.**

## 3. Architecture options

### A. SharedArrayBuffer + atomics (shared memory)

Run the engine on a thread of the *same* wasm module (shared linear
memory), with lock-free structures for frames and commands; or share only
a few `SharedArrayBuffer`s between two modules.

* Pros: no copies; atomics give cheap input and probe handoff; the same
  `Engine` code (channels, `Arc`) could in principle be reused; the
  audio ring could be read straight from an `AudioWorklet`; it opens the
  door to `SimOptions::threads` (the native worker pool) on the web.
* Cons: needs cross-origin isolation, which on Pages means the
  service-worker trick above (first-visit reload, same-origin-only
  subresources, Safari risk) or moving hosts; shared-memory build of the
  entire Bevy app (nightly `build-std`, `+atomics`, a thread pool, `Mutex`
  and `std::thread` semantics that browsers restrict on the main thread:
  `Atomics.wait` is not allowed there, so blocking `Mutex::lock` on the
  main thread can throw); every dependency must be thread-safe on wasm.
* Throughput: no better than B for one simulation thread. The worker gets
  the same core either way.

### B. postMessage with transferables, second wasm instance (recommended)

A separate wasm build of `logi-sim` runs `LocalEngine` in a dedicated
worker. All traffic is structured messages with transferred
`ArrayBuffer`s. The main wasm has no thread, no atomics, no headers
requirement.

* Pros: works on Pages today; small worker wasm (simulator only, no Bevy,
  no egui; the Cranelift backend is `cfg(not(wasm32))` and absent); the
  JIT, specialization, the interpreter and the compiler are the code that
  already runs under Node and the browser (`examples/wasm_selftest.rs`,
  `examples/web_sim_bench`); the UI no longer freezes during a compile;
  a clean seam that also tests natively (section 5).
* Cons: copies (small, see section 4); the main thread sees engine state
  one message late (about a frame, fine for visuals); synchronous engine
  calls (`sync`, `wait_until_current`) have no meaning on the web page and
  must not be used there; a second wasm to download and instantiate (a
  few hundred KB to low MB, loaded in parallel with the main one).

### C. The same wasm module twice (the game binary in a worker)

Load the existing main wasm in a worker and run only the simulator part.
Rejected: it downloads and instantiates the whole Bevy module (tens of MB
of wasm, large memory) a second time to use a fraction of it.

### D. Hybrid: B now, shared-memory fast paths later

Build B so every transfer goes through one small `Transport`/message
layer. If cross-origin isolation ever becomes available (a host change),
swap the frame mailbox and the audio ring for `SharedArrayBuffer`s behind
a feature test, and consider a threaded pool for the simulator. The
message protocol and the engine host do not change.

**Recommendation: B, designed so that D is additive.**

## 4. Design (option B)

### Crates and shape

```text
logi-sim/                      unchanged engine crate (+ serde derives, section 4.2)
logi-sim-host/ (new, small)    SimHost: the worker's message handler + frame loop,
                               host-independent (no web_sys), runs natively too
sim-worker/ (new crate)        wasm entry: wasm-bindgen glue, JS-facing postMessage and
                               yield plumbing, around SimHost
src/sim/remote.rs (new)        main-thread RemoteEngine: same surface as Engine, over a Worker
```

`SimHost` owns a `LocalEngine`, takes decoded messages (`handle(Msg)`),
runs one time-boxed batch (`run_batch(budget, clock)`), and yields
outgoing messages through a callback. All protocol logic lives there and
is tested natively with an in-process loopback (section 8). The
`sim-worker` crate is a thin shell: `#[wasm_bindgen]` functions
`start()`, `on_message(bytes)`, and the scheduling loop.

`logi-sim-host` could instead be a module in `logi-sim`; a separate crate
keeps the `serde`/`postcard` dependency and the wire types out of the
core engine for native builds. Decision for M1.

### 4.1 The worker's loop (the one non-obvious part)

A worker cannot block: `onmessage` only runs when the worker's event loop
is free, so the tick loop must yield. Microtask yields (`await`,
`Promise`) do not let messages run. The loop is therefore:

1. run a batch (about 4 ms of `core.run`, the engine already runs in
   sub-chunks and reads the clock between them),
2. post the frame/events if there is something to send,
3. schedule the next iteration by posting to a `MessageChannel` port
   owned by the worker (a macrotask without `setTimeout`'s 4 ms nesting
   clamp), after which queued `onmessage` events run first.

Paused or caught-up paced rates call `wait_hint` (the engine already
exposes the time until the next useful tick) and use `setTimeout` for the
sleep; `Rate::Unlimited` never sleeps. Clock: `performance.now()` through
`js_sys::global().performance()` (workers have no `window`), wrapped as
the `Clock` closure. Input latency is bounded by the batch length (about
4 ms), invisible next to a 16.7 ms frame.

### 4.2 Protocol

Binary messages, `postcard` (or `bincode`; neither is in `Cargo.lock`
today, so one small dependency is added; `postcard` is no-std friendly and
compact), posted as a transferred `ArrayBuffer`. One enum each way,
defined once in `logi-sim-host` and used by both ends.

Main to worker:

| Message | Payload | Notes |
| --- | --- | --- |
| `Load` | `revision`, serialized `Design` | A whole snapshot on every edit that changes the design (what `flush()` clones today). See "Design snapshots". |
| `SetInput` | `NodeId`, `u64` | Coalesced per frame: last value per node wins. |
| `SetRate` | `Rate` | Already deduplicated by the bridge (`sent_rate`). |
| `Step`, `Reset` | `n` | |
| `SetProbes`, `SetMemProbes` | lists, plus a `probe_epoch: u32` | The epoch tags every later frame. |
| `RequestMems` | | Once per drawn frame, as today. |
| `AckFrame` | `seq` | Flow control, below. |
| `Shutdown` | | Page hide/close. |

Worker to main:

| Message | Payload |
| --- | --- |
| `Ready` | worker started, JIT capability probe result |
| `Event` | `EngineEvent::{Loaded, CompileFailed}` (as today), plus `jit_state` changes for the stats overlay |
| `Frame` | `seq`, `revision`, `tick`, `probe_epoch`, `values: Vec<u64>`, `present` (bit-packed), changed memories |
| `Stats` | spec/JIT stats, occasionally (`spec_installed`, `SpecStats`) |
| `Samples` | speaker events (later, section 4.6) |

**Serde coverage.** `Probe`, `MemProbe`, `Rate`, `EngineEvent`,
`CompileError` and the `Design` (`netlist::{Design, Definition, Node,
NodeKind, Net, ...}`, `slotmap` with its `serde` feature) need
`Serialize`/`Deserialize`. This is the largest single code change (the
`netlist` module is about 1,800 lines but mostly plain data), gated behind
a `serde` feature of `logi-sim` so native builds without it are
unchanged.

**Design snapshots vs deltas.** The bridge already mutates one persistent
`Design` through an API (add/remove nodes and wires, set kinds, library
definitions), so an *op log* (send each mutation, replay it in the worker)
is possible and would make large designs cheaper to edit. It is also a new
second implementation of every mutation path and a divergence risk. The
recommended first version sends the whole snapshot: an edit already pays a
full recompile (`EngineCore::load` runs `compile_cached` on the design),
which costs far more than serializing it, and ROM and RAM `init` arrays
serialize at memory speed. Measure in M2; move to deltas only if
serialization shows up in the edit-latency number (section 9).

**Frame flow control.** The worker keeps at most one `Frame` in flight:
it posts a frame, then refrains from posting another until it receives
`AckFrame(seq)`; ticks keep running meanwhile and the next frame is
simply built from newer state (latest wins, nothing queues). The main
thread acks when `project_probes_system` has consumed the frame. This
bounds memory and keeps the UI from reading stale-by-seconds data when a
tab is throttled. Screen memories (`Arc<[u64]>`, up to a few hundred KB for
the NES at 8 bytes a cell) are included only when requested and changed,
as now (`ProbeFrame::mems` keeps the same `Arc` for an unchanged memory),
and their buffers are returned for reuse through the ack to avoid
allocation churn at 60 Hz.

**Probe layout changes.** On the threaded engine `rebuild_probes` calls
`engine.sync()` so later frames match the new probe list. A remote engine
cannot block, so frames carry the `probe_epoch` of the probe list they
were built for; `RemoteEngine::frame()` returns the last frame *matching
the bridge's current epoch*, and an older frame is ignored. A missing
frame between layouts leaves `GateValues`/`WireState` for one or two
frames at their previous values, then the next frame with the new epoch
repopulates them.

### 4.3 The JIT inside the worker

`wasm/rt.rs` calls `wasm_bindgen::memory()` and `function_table()`, which
resolve to the module they run in. In `sim-worker` that is the worker's
instance, where `Sim` lives, so the generated module imports the right
memory and the entries it adds to the table are callable through `Sim`'s
function pointers, as on the main thread. Therefore:

* `JitProgram::compile_async` and `PendingJit` keep working (the
  asynchronous path is also fine in a worker), so **M1 changes no JIT
  code**; the tiering logic (`start_jit`, `poll_jit`, `install_jit`) is
  inside `LocalEngine` and is reused as is.
* Optional simplification, later: in a worker `WebAssembly.Module` may be
  compiled synchronously (`Builder::finish`), so a new program could be
  JIT-compiled before its first tick, removing the interpreted-then-swap
  tier for small programs. Gate it on measurements; tiering is also what
  keeps ticks flowing during JIT compilation of big designs.
* The worker build must link `--growable-table` (copy of the `build.rs`
  logic) or the JIT fails and the interpreter runs; M0 includes a check
  that the worker reports `jit: wasm` in its `Ready` message.
* **Later: a compile worker.** Compilation of a program (`compile_cached`)
  and the JIT code *generation* are pure functions of the design. A second
  worker could run them while the sim worker keeps ticking (the native
  `sim-compile` thread does exactly this). The generated bytes (or a
  compiled `WebAssembly.Module`, which is structured-cloneable) are posted
  to the sim worker, which instantiates them against its own memory. This
  is a clean follow-up (milestone M6) because JIT code takes the slot and
  memory pointers as arguments (`SettleFn(slots, mems, tick)`) and does
  not bake addresses in, but it needs verification against the layout
  assumptions in `jit/mod.rs` before committing to it.

### 4.4 Inputs

Editor inputs and keyboard/gamepad drives of console inputs both end in
`SimBridge::set_input(entity, value)`. The remote engine coalesces them
per main-thread frame into one `SetInput` batch (a `Vec<(NodeId, u64)>`)
posted at the end of `PostUpdate` rather than one message per call.
Posting is cheap (sub-millisecond), so a held key costs nothing and
input latency is one frame plus at most one worker batch. Reset, step and
rate changes are single small messages.

Because `set_input` can precede the first `Loaded` event, the worker
applies inputs to the program of the revision it runs and re-applies the
latest driven values after a program swap (the core already carries
driven inputs across `install`; this is a test, not new code).

### 4.5 Probes, screens, `tick_count`

* `values: Vec<u64>` is one word per probed net of the open view; for the
  CPU gallery that is a few thousand words (tens of KB), once per frame.
  Large designs open on the root probe thousands of nets; still well below
  a megabyte, and `postMessage` of a transferred buffer is a pointer move
  plus a deserialize of plain integers. Optional later optimization:
  delta-code or send only changed probes.
* Screens: `RequestMems` once per drawn frame; the worker answers with the
  memory only if it changed since the last copy it sent. The NES screen is
  256 x 240 cells, about 480 KB as `u64` words (the rasterizer already
  takes `Arc<[u64]>`); at 60 Hz that is about 30 MB/s of copying inside the
  browser, which is well within what `postMessage` handles, and it only
  happens when the picture changes. Built (protocol 4): a memory goes as
  `wire::MemWords`, its words as little-endian bytes of the narrowest
  width that holds them all (one byte a cell for the NES and Game Boy
  screens), sent from the worker's `Arc` without a copy and widened on the
  page straight into the `Arc` the rasterizer reads. Against the postcard
  sequence of varints (and the copies on both sides) it took the worker's
  frame path from 0.88 to 0.56 ms a frame and the page's decode from 0.35
  to 0.09 ms in headless Chromium (`perf/profile/README.md`).
* `tick_count()` and `revision()` read the last received frame; the
  header shows the value one frame late. `SimActivity`
  (`src/audio/activity.rs`, ticks per frame) derives from successive tick
  counts and keeps working, with smoothing it already applies.

### 4.6 Audio samples (Speaker events)

*Built (protocol 3), as `Stream` batches rather than `Samples`: see
`docs/audio.md`, "Speakers through the web worker". The text below is the
plan it followed.*

`docs/console-audio-plan.md` (branch `claude/console-audio-plan`) has the
`Speaker` primitive log `(tick, value)` events into a ring inside the
simulation, drained by the engine after each chunk into an SPSC ring that
the audio thread reads (`LiveMix`, `VoiceSource::Stream`). On the web the
plan assumed the in-frame engine writing straight into that ring.

With the worker, the drain happens in the worker (`SimHost` calls the
same `drain_streams` after each `Sim::run` chunk) and the events travel
as `Samples` messages: a transferred `ArrayBuffer` of packed `(tick,
value)` pairs plus the tick reached, posted about every 5 to 10 ms
(batched, not per chunk). The main thread's `RemoteEngine` pushes them
into the same SPSC ring on the main thread, so the decoder
(`VoiceDecoder`, the resampler, the dynamic-rate control with its
150 ms web buffer) is unchanged. Considerations:

* the extra worker-to-main hop adds a few milliseconds to the 150 ms
  queue the plan already budgets; no change to the design;
* messages can be delayed while the main thread is busy with a long frame
  or a hidden tab; the decoder's existing stall behaviour (hold the last
  value, fade) covers it;
* if an `AudioWorklet` ever hosts the decoder, the worklet could receive
  the events through a `MessagePort` directly from the worker (a
  `MessageChannel` handed over once), skipping the main thread; with
  shared memory (option D) it could read a ring directly. Neither is
  needed for a first version.
* Speed matters for audio too: at 45 to 75% of real time the NES still
  sounds roughly 6 to 15 semitones low live, so the plan's Record path is
  still needed on the web for the heavy consoles. The worker makes live
  sound possible for slighter designs (a player's CPU, the Game Boy at
  light scenes) and shortens Record's wait.

### 4.7 Storage and IndexedDB

No change. The worker has no storage role. If save states of the
*running simulation* are ever wanted, they are `export_state` snapshots
sent worker to main as one message and persisted by `src/storage` as
today. Workspace saves are produced from the ECS on the main thread and
never involve the simulator.

### 4.8 Lifecycle, errors, fallback

* The bridge creates the worker at start-up (`SimRuntime::Worker`, the new
  web default). If `new Worker` fails, the worker script or wasm fails to
  load, instantiation throws, or the worker does not send `Ready` within
  a timeout, the bridge falls back to today's `Runtime::Local` in-frame
  engine for the session and logs why (visible in the diagnostics
  overlay). That path stays supported for tests and as a URL switch
  (`?sim=main`).
* A worker `error` event or a panic in the worker (wasm-bindgen reports it
  as an `error` event; set a panic hook that posts the message first)
  surfaces as a `SimDiagnostics` error and offers a restart that reloads
  the current `Design` into a fresh worker.
* `visibilitychange` hidden: browsers throttle timers in hidden tabs;
  the worker keeps pacing by wall-clock debt (capped at 0.25 s, as now),
  so a hidden tab does not pile up. The existing `src/storage/web.rs`
  page-hide save is independent.
* Memory: the worker wasm has its own linear memory; large designs are
  held twice (the bridge's `Design` on main, the deserialized copy in the
  worker, plus the compiled `Program`), as the native engine already does
  with `Arc<Design>` clones.

## 5. Build changes (trunk)

Trunk can build several Rust targets from one `index.html`: one
`rel="rust"` link of `data-type="main"` and any number of
`data-type="worker"` links (the trunk asset documentation describes
`data-bin`, `data-type`, `data-cargo-features`, `data-bindgen-target`,
`data-loader-shim`, `data-target-path`, `data-wasm-opt`). The plan:

```html
<!-- index.html -->
<link data-trunk rel="rust" data-bin="gate-quest" data-wasm-opt="s"/>
<link data-trunk rel="rust" href="sim-worker/Cargo.toml" data-bin="sim-worker"
      data-type="worker" data-bindgen-target="web" data-loader-shim
      data-wasm-opt="3" data-cargo-profile="release"/>
```

* The existing implicit main link becomes explicit (`data-bin` of the root
  crate's binary) because trunk needs to know which link is `main` once
  there are two.
* The worker is its own workspace member (`sim-worker`), depending only on
  `logi-sim` (feature `jit`) and the host crate, so building it never
  compiles Bevy; its wasm is small and fast to build. It gets
  `opt-level = 3` for the same reason `[profile.release.package.logi-sim]`
  does (the root profile is `opt-level = "s"` for size).
* `data-loader-shim` makes trunk generate a stable-named loader script, so
  the main wasm can `new Worker("./sim-worker-loader.js")` without knowing
  a content hash. M0 verifies the exact generated names, whether trunk 0.22
  fingerprints worker outputs, and that `public_url = "./"` resolves for a
  worker created from a page under a sub-path; it also decides between a
  classic worker (`no-modules`, `importScripts`) and a module worker
  (`type: "module"`, `--target web`; broad support but not the oldest
  browsers).
* **Pin the bindgen CLI to the lockfile.** Two bindgen outputs from one
  trunk run share one CLI version; Trunk reads the version from
  `Cargo.lock` (0.2.130 today) and downloads the matching tool; the deploy
  workflow should keep trunk pinned (it is: `TRUNK_VERSION: v0.22.2`) and
  the plan adds a CI check that the lockfile's `wasm-bindgen` is
  resolvable by that trunk.
* **wasm-opt in the deploy workflow.** `deploy-page.yaml` post-processes
  `dist/*.wasm` with `wasm-opt -Os` and an explicit feature list. The
  loop already covers every wasm in `dist/`; the worker's wasm must not
  be hurt by `-Os` (it would undo some of the JIT-host speed): split the
  loop so the worker file gets `-O3` (or leave to trunk's `data-wasm-opt`).
* `build.rs` of the worker crate prints `--growable-table` for its
  binary, as `build.rs` does for the game.
* Local dev: `trunk serve` serves both; headless CI of the page uses the
  same `dist/`.
* Pages: no new header or path requirements; `dist/` gets two extra files
  (loader JS, worker wasm). The `sounds/` audition build and the
  audio-asset check are untouched.

## 6. Main-thread changes (`src/sim/`)

* `Runtime` gets a `Remote(RemoteEngine)` variant (wasm only);
  `SimRuntime::platform_default()` returns `Worker` on wasm, with the
  fallback above. The bridge's existing `match rt { ... }` blocks each
  gain an arm.
* `RemoteEngine` mirrors `Engine`'s surface: `load(Arc<Design>,
  revision)`, `set_input`, `set_rate`, `step`, `reset`, `set_probes`,
  `set_mem_probes`, `request_mems`, `frame()`, `tick_count()`,
  `revision()`, `try_event()`. It owns the `Worker` handle, an
  `onmessage` closure that pushes decoded messages into a queue
  (`Rc<RefCell<..>>`, single-threaded), and a `poll()` the bridge calls at
  the start of each frame (where `drive_local_engine_system` runs today)
  to move queued messages into `frame`/`events`.
* `drive_local_engine_system` becomes a poll-and-post step: poll messages,
  post coalesced inputs and acks. It no longer burns 8 ms.
* `sync()` and `wait_until_current()` are native/test only; on `Remote`
  they are unsupported (documented, `debug_assert!`), and the code paths
  that depend on them (the MCP server, tests) are native.
* `ProbeFrame` and the event types stay where they are; the host crate
  converts to and from the wire format.

## 7. Expected speedup

All numbers are from the existing measurements in this repository's docs
(NES 20 to 35% of real time on the web, 60 to 135% natively) and from
reasoning about the schedule; they are estimates to be confirmed by M5.

**What the simulator gets now.** `run_local` runs for at most 8 ms per
animation frame, plus whatever the loop overruns by (chunks take up to a
quarter of the budget more). At 60 fps a frame is 16.7 ms, so the
simulator's duty cycle is about 48%. The rest of the frame goes to Bevy
(ECS, rendering through WebGL2, egui) and the browser. The share is
*lower* when the page runs slower than 60 fps: the budget is per frame, so
at 30 fps the simulator runs about 8 of every 33 ms (24%), and on a 144 Hz
display the frame is shorter than the budget plus the frame's own work,
so the page itself drops frames. Today the simulation speed is therefore
tied to the rendering frame rate, and the frame rate is tied to the
simulation's 8 ms.

**What it gets in the worker.** A dedicated core running a 4 ms batch loop
with a ~0.1 ms yield: a duty cycle near 98%, independent of the page's
frame rate, and unaffected by Bevy's frame time. The tick code itself is
the same generated wasm in both places, so per-tick cost does not change.

**Ratio.** About 2.0 to 2.1x at a steady 60 fps (98% / 48%); about 4x if
the page currently runs at 30 fps. Apply it to the NES: 20 to 35% becomes
roughly 40 to 70% in the steady 60 fps case, and more where the page was
frame-limited. Overheads that take some of it back: protocol and
serialization, a small fraction of a percent per frame; the yield between
batches, about 2 to 3%; worker wasm without Bevy's heap pressure may gain
a few percent. The UI side gains on its own: no 8 ms block per frame
means the frame rate rises, and compiles no longer freeze the page.

**What it does not do.** It does not reach native speed. The NES lands
below 100% of real time on the web even after this; the web's remaining
gap is wasm versus Cranelift code quality and the single thread. Levers
beyond this plan, in order of promise: specialization (`SimOptions::spec`,
adaptive, built off the tick loop; in the worker builds can run between
batches or in a compile worker, M6), shared-memory threads for the
parallel `Sim` pool (only if isolation is ever available, and only helps
large designs: the `sim/threads/<design>/{1t,2t,4t}` bench tells), and
generating better wasm in `jit/wasm/`.

## 8. Verification

### Correctness (native, in CI, no browser)

* `SimHost` is host-independent: tests drive it with in-process messages
  and an artificial clock, mirroring the existing `Engine` tests
  (`engine/tests.rs`, 1,300 lines).
* Equivalence: for the gallery designs and the NES workspace, run `n`
  ticks through `LocalEngine` directly and through `SimHost` with the
  wire encoding (encode, decode, load, run, publish, encode, decode) and
  compare `ProbeFrame`s and the state digest (`examples/web_sim_bench`
  already has `digest()`).
* Protocol tests: encode/decode round trip of every message; stale
  `probe_epoch` frames ignored; `AckFrame` flow control (one in flight);
  `SetInput` coalescing; a compile error keeps the old program and the
  event arrives; `Reset` and driven inputs across a program swap.
* A native `RemoteEngine` stand-in over a thread (the `Engine` already is
  this) is not needed; the loopback covers the bridge-side logic if
  `RemoteEngine`'s message handling is written against a `Transport`
  trait with a `postMessage` implementation and an in-memory one.

### Browser (headless Chromium, Playwright)

The repository already measures wasm throughput in a browser:
`examples/web_sim_bench` with `run.js` times interpreter against JIT on
nestest, but it calls `run(ticks)` in a tight loop, which is *not* what
the game does. The before/after must measure the app's real schedule.

1. **Baseline (do this first, on `dev/sim-v2` before any change):** build
   the app with trunk, serve `dist/`, drive it with Playwright, open the
   built-in NES workspace, start nestest at unlimited rate, and read the
   simulator's tick counter at 1 s intervals for 20 s after a 5 s warm
   up (the tick counter is shown by the app; expose it as a debug hook,
   `window.__gq = { tick() }` through a small `wasm_bindgen` export, so
   the test does not parse the screen). Record ticks per second, the
   median `requestAnimationFrame` interval, and long-task counts
   (`PerformanceObserver` for `longtask`). Three runs; report median and
   spread. Convert to a percentage of real time with the NES clock
   (5,369,318 Hz).
2. **After:** the same script on the worker build (`?sim=main` switch
   gives the in-frame number on the same build, so the comparison is
   between modes of one binary on one machine, not between machines).
3. Also record: first-frame time after load, time from an edit to
   `Loaded` (edit latency, including serialization and the worker's
   compile), and frame time while compiling (the old build stalls here).
4. A second benchmark page in `examples/web_sim_bench/` that loads the
   *worker* build and runs the same tight loop in the worker, to check
   that the worker's raw ticks/s equals the main thread's (it should;
   a mismatch means the worker wasm build is less optimized).

Caveats to state with any number: headless Chromium has no GPU, so Bevy
renders in software (SwiftShader) and the page frame rate is far below a
real machine's; that *inflates* the benefit of the worker (the in-frame
engine's share shrinks with the frame rate, the worker's does not). Report
the frame rate next to every result, and, where a machine with a GPU is
available, a run there as the realistic figure. Run baseline and after
back to back, same machine, same flags.

**Acceptance gates:** the app's nestest ticks/s is at least 1.7x the
in-frame number at the same measured frame rate (the model predicts about
2x), the worker's raw tight-loop rate is within 5% of the main thread's,
the page's median frame interval does not get worse, and the edit-latency
number is not more than 20% above the in-frame one for the gallery CPU.

## 9. Risks

| Risk | Effect | Mitigation |
| --- | --- | --- |
| Trunk's multi-target / worker output is awkward (names, hashing, loader) | Blocks the build | M0 spike before any engine work; fallback is a `build.rs`/xtask step that builds the worker with `wasm-bindgen` CLI and copies it via `data-trunk rel="copy-file"` |
| Serde on the whole netlist is large and touches every type | Weeks of churn, divergence from `NodeKind` additions | Derive, don't hand-write; a CI test that serializes every `NodeKind` variant (a match without a wildcard so new kinds fail the build) |
| Whole-design snapshots are slow for huge designs | Edit latency | Measure in M2; op-log deltas as a follow-up, or send only what the bridge changed since the last send |
| Frame hand-off adds a frame of latency to values and screens | Visuals one frame behind | Acceptable (the native engine is similar); input-to-visible latency measured in M5 |
| Synchronous consumers of the engine (`sync`, `wait_until_current`, `tick_count` read straight after `step`) | Wrong or stale results on web | Audit all callers in M3; these are native/test paths; make remote's use a documented panic in debug |
| A worker panic or load failure | Simulation silently stops | `Ready` handshake with timeout, panic hook, fallback to the in-frame engine, restart button |
| Tab throttling of workers/timers | Slow sim in background tabs | Same wall-clock debt cap as native; pause when `document.hidden` is a product choice (question 4) |
| Two wasm modules double the download and the parse time | Slower first load | Worker wasm is small (no Bevy), loaded in parallel and not needed until the first design; `wasm-opt` and gzip on Pages; measure in M5 |
| `--growable-table` missing in the worker build | JIT silently off, interpreter runs (about 3 to 6x slower) | `Ready` message reports JIT state; a CI/browser test asserts `jit: wasm` |
| `performance.now()` resolution and clock skew between threads | Pacing jitter | Pace in the worker only, against the worker's own clock; the main thread never reads it |
| Memory: design, program, JIT code twice | Higher peak on low-memory phones | Count in M5; the mobile crate (`mobile/`) is out of scope |
| Safari / older browsers (module workers, wasm features) | Fallback needed | Use a classic worker unless M0 shows a reason; the in-frame fallback covers the rest |

## 10. Milestones

Efforts are rough, for one developer who knows the codebase.

| # | Milestone | Content | Effort |
| --- | --- | --- | --- |
| M0 | **Spike** | `sim-worker` crate and the trunk worker link; the worker loads, starts a trivial `LocalEngine` on a hard-coded design (`demos` gallery CPU), reports `Ready` with the JIT state, and the page reads `tick` over a hand-written message. Measures raw worker ticks/s on nestest. Decides classic vs module worker and the loader/hash naming; checks `deploy-page.yaml` (`wasm-opt`, files) | 2 to 3 days |
| M1 | **Protocol and host** | `serde` feature on `logi-sim` (netlist, probes, events, errors); `logi-sim-host` with `Msg` types, `SimHost` and the loopback tests; the worker loop (batch, yield through `MessageChannel`, `wait_hint` sleep, `performance.now()` clock) | 5 to 6 days |
| M2 | **RemoteEngine and bridge** | `src/sim/remote.rs`, the `Runtime::Remote` arms, `probe_epoch`, flow control and buffer return, input coalescing, fallback and `?sim=main`, panic handling; serialization timing of the gallery designs | 5 to 6 days |
| M3 | **Integrate and audit** | All callers of `sync`, `wait_until_current`, `tick_count` audited; the header, stats overlay (JIT/spec state) and diagnostics fed from `Stats`; screens end to end (NES picture, mem probes); ROM load; reset/step/rate/pause; the debug hook `window.__gq`; docs updated (`docs/app-simulation-bridge.md`, `docs/sim-v2-design.md` section 7) | 4 to 5 days |
| M4 | **Deploy** | `index.html` and `Trunk.toml`, workflow changes (wasm-opt split, an artifact smoke test), a preview deploy of a branch to check the worker URL on `github.io` sub-path | 2 to 3 days |
| M5 | **Measure and tune** | The headless Chromium before/after of section 8, edit latency, frame times, first-load cost; tune batch length, frame size, screen packing; fix what the numbers show | 3 to 4 days |
| M6 | *Optional, separate decision* | Compile worker (compile and JIT codegen off the tick loop, `Module` transferred to the sim worker); speaker events path once `claude/console-audio-plan` lands; specialization builds; delta design updates | 1 to 2 weeks |

Total M0 to M5: about 3 to 4 weeks. M0 is the gate: if trunk cannot build
and serve the worker cleanly, the fallback (an explicit build step) adds a
few days but not a redesign.

## 11. Questions

1. **Shared memory or not?** The plan avoids `SharedArrayBuffer`, so the
   deploy stays on GitHub Pages with no headers.
   * *A. No shared memory, message passing only (recommended).* Works on
     Pages today; gets the speedup that matters (the core).
   * *B. Add coi-serviceworker for cross-origin isolation.* Enables
     zero-copy and later wasm threads; costs a first-visit reload,
     same-origin-only subresources, Safari/`credentialless` uncertainty
     and service-worker update headaches.
   * *C. Move hosting to one that sets headers.* Cleanest for isolation;
     changes where the game lives.

   Recommendation: A. Revisit B or C only if we later decide to chase
   multi-threaded simulation, which this plan does not need.

2. **How much scope for the first release?**
   * *A. One worker, compile inline in it (recommended).* Simplest; a
     compile stalls ticking for its duration (unlike the native engine,
     which compiles on a second thread), but no longer stalls the UI.
   * *B. Sim worker plus a compile worker from the start.* Ticks continue
     through compiles and JIT codegen; adds `WebAssembly.Module` transfer
     and more moving parts.

   Recommendation: A, with B as M6 once the numbers say compile stalls
   matter.

3. **Design transport: snapshots or deltas?**
   * *A. Whole `Design` snapshot per edit (recommended).* One serde
     implementation; cost hidden behind the recompile.
   * *B. An op log of the bridge's mutations.* Cheaper edits for very
     large designs; a second code path for every mutation.

   Recommendation: A first; B only if M2/M5 shows serialization in the
   edit-latency profile.

4. **Background tabs and page hide.** When the tab is hidden:
   * *A. Keep simulating at the paced rate, with the existing debt cap
     (recommended).* Matches the native behaviour; a long-running circuit
     keeps going.
   * *B. Pause the simulation when hidden.* Saves battery; changes
     results for long-running circuits left in a tab.

   Recommendation: A, with the worker's pacing unchanged. The browser may
   throttle timers anyway.

5. **Keep the in-frame engine as a fallback?**
   * *A. Yes: automatic fallback if the worker fails, plus `?sim=main`
     (recommended).* Costs keeping `Runtime::Local` on wasm (it already
     exists and the tests use it), makes the before/after in M5 a
     same-binary comparison.
   * *B. No: worker only on the web.* Less code to maintain, no safety
     net on odd browsers or embeds.

   Recommendation: A.

## 12. Decisions (answered 2026-12-08)

1. Message passing only, no `SharedArrayBuffer`; `postcard` and a `serde`
   feature on `logi-sim` are allowed (`postcard` is the one new dependency).
2. One worker, compile inline in it.
3. Whole `Design` snapshot per edit.
4. Keep simulating when the tab is hidden (existing debt cap).
5. Keep the in-frame engine as a fallback, with a `?sim=main` switch.

## 13. What was built, and what was measured

Milestones M0 to M5 are implemented on `claude/web-worker-plan`; this
section records where the build departs from the plan above, and the
measurements.

### Deviations

* **No separate `logi-sim-host` crate.** The protocol, `SimHost` (the
  worker's side), `Client` and `FrameReceiver` (the page's side) are
  `logi_sim::wire`, behind the `wire` feature of `logi-sim` (serde,
  postcard; off by default, so native builds are unchanged).
* **The worker's loop is Rust, as planned**, in `sim-worker/src/worker.rs`;
  the page side is `sim-worker/src/client.rs` (a `lib` the game links on
  wasm32), and `sim-worker-probe` is a page that drives the worker alone
  (`sim-worker/spike`).
* **The page waits for the worker's `Ready` before posting anything.** A
  module worker instantiates its wasm asynchronously, so its `onmessage`
  is not set when the page's first messages arrive, and they are dropped.
  `Client::take_outgoing` returns nothing until `Ready` has been
  received. (Found in the browser, not in the native tests.)
* **Frames are acknowledged when the page takes them** (once per
  frame, in `drive_local_engine_system`), not when `project_probes_system`
  uses them; the effect is the same, one frame in flight.
* **trunk's `wasm-opt` is off for both links** (`data-wasm-opt="0"`): the
  version trunk 0.22.2 downloads rejects what the toolchain emits unless a
  feature list is passed, and the deploy workflow already runs its own
  `wasm-opt` over `dist/`. It now uses `-O3` for the worker and `-Os` for
  the game. Without this change the main link's own trunk `wasm-opt` step
  fails in a local release build.
* **A stale worker cannot be used silently.** Trunk gives the worker
  unhashed names (`sim-worker.js`, `sim-worker_bg.wasm`), so a cache can
  serve the page of one deploy and the worker of another. Two guards:
  the page starts the worker from a module script it makes on the spot
  (a `Blob`) that imports `sim-worker.js?v=<build id>` and instantiates
  `sim-worker_bg.wasm?v=<build id>` (a loader file would pass no query on
  to what it imports, so the `data-loader-shim` is not used); and the
  worker's `Ready` message carries `wire::PROTOCOL_VERSION` (bumped with
  the wire format) and `wire::BUILD_ID` (a hash of `logi-sim/src`, taken
  by its build script, so the page and the worker built from the same tree
  agree). A worker of another version or build, or whose messages do not
  decode (an older format), is never sent anything: the bridge logs a
  warning and runs the simulation in the page. Tested natively
  (`a_worker_of_another_version_or_build_is_refused`) and in the browser
  by patching the id inside a built worker.
* **`sim-worker/spike` (the `sim-worker-probe` page) is not part of the
  shipped build.** The game's `index.html` builds only the `sim-worker`
  binary; the probe has its own `Trunk.toml` and `dist/` (ignored) and is
  built by hand (`cd sim-worker/spike && trunk build`).
* **A `?bench=<workspace>` hook and `window.__gq`** (`src/sim/webbench.rs`,
  wasm only) open a built-in workspace running unlimited and publish the
  tick counter, for `scripts/web-throughput.js`. They do nothing without
  the query parameter.

### Measurements

Headless Chromium (no GPU: the page renders in software), nestest in the
built-in `nes` workspace (the workspace now ships with an empty
cartridge: `scripts/web-throughput.js --bench nes` hands the page
nestest from `nes/roms`, see `scripts/web-bench-common.js`), running unlimited, release build, after the
deploy workflow's `wasm-opt`; `scripts/web-throughput.js`, median of the
per-second samples, 10 to 15 s after a warm-up. "Of real time" is against
the NES clock (5,369,318 Hz). Same binary and machine; `?sim=main` is the
in-frame engine of before this work.

| Viewport | Mode | Page frame rate | Ticks per second | Of real time |
| --- | --- | --- | --- | --- |
| 256 x 160 | in the page (`?sim=main`) | 19.6 and 19.7 fps | 0.40 M and 0.44 M | 7.5% and 8.2% |
| 256 x 160 | worker | 23.8 and 25.0 fps | 2.96 M and 3.04 M | 55% and 57% |
| 1280 x 720 | in the page | 3.4 fps | 0.067 to 0.072 M | 1.2 to 1.3% |
| 1280 x 720 | worker | 3.5 to 3.6 fps | 2.4 to 2.8 M | 45 to 52% |

Reading it: the in-frame engine's rate follows the page's frame rate (8 ms
of every frame: 19.6 fps gives about 16% duty and 8% of real time, which
extrapolates to about 24% at 60 fps, in line with the 20 to 35% measured on
real machines), and the worker's does not (about 55% of real time at any
frame rate here). At a steady 60 fps the model of section 7 predicts about
2.3x (55% against about 24%), and in these software-rendered runs the
ratio is 7x to 40x because the page is slow. Frame rates did not get
worse with the worker (24 to 25 fps against 20 fps: the page no longer
burns 8 ms a frame). A run on a machine with a GPU is still to be done and
is the number to quote.
