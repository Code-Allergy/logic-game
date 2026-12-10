# Audio

The game's sounds and the plumbing they go through: 40 sounds picked from
the candidates and wired to what the player does (see
[The sounds](#the-sounds)), two background beds generated live (never a
loop), and the volume preview.
Three placeholders from before (`UiClick`, `Confirm`, `Error`) are still
registered and nothing in the game plays them.

Nobody has listened to any of this yet. The picks were made from the
report's pictures and numbers and are meant to be changed by ear:
[swapping a variant](#swapping-a-variant) is one line and a bake. Everything below was checked by
measurement, by tests and in a headless browser; how it sounds is still to
be judged by ear (see [Known limits](#known-limits)).

## At a glance

```text
authoring                                  the game
---------                                  --------
SoundSpec (src/audio/sounds.rs)            assets/audio/<class>/<name>.wav
   | sound_report --bake                      | AssetServer + SoundClipLoader
   v                                          v
assets/audio/<class>/<name>.wav  (Git LFS) SoundClip (samples, shared)
                                              |
any system:  PlaySound { id, bus, gain, pitch, pan }
                                              v
              play_sounds_system: browser lock -> focus -> Reduce sound
                                  -> mute -> anti-fatigue policy
                                              v
              Voice (one Bevy audio entity) --VoiceDecoder--> rodio mixer
                 gain x pan x live bus gain x focus, smoothed per sample
```

| Module | What it holds |
| --- | --- |
| `src/audio/synth.rs` | The synthesis toolkit: oscillators, envelopes, sweep, one-pole filters, mixing, `SoundSpec` and `render`. Authoring only. |
| `src/audio/sounds.rs` | The registry: `SoundId`, `SoundDef` (source, class, bus, `Fatigue`), `Bus`, `SoundClass` and its targets. |
| `src/audio/candidates/` | Every variant of every sound as a named spec (`<sound>.<label>`); a sound of the game is one of them, picked. |
| `src/audio/cues.rs` | How the game asks: `Sfx` (the system parameter), the capped cascade of a delete of many parts, the title's cues. |
| `src/audio/ui_sounds.rs` | The egui interface's clicks, hovers, toggles and slider ticks, from the shared widgets and egui's output events. |
| `src/audio/ambience.rs` | The bed of the screen, crossfaded. |
| `src/audio/bed.rs` | The beds' generator: `BedRecipe` (noise bands and tones, with slow drift), `BedGen` (endless stereo samples), the preview render. |
| `src/audio/wav.rs` | The WAV writer (16-bit PCM) and reader, and Git LFS pointer detection. |
| `src/audio/mix.rs` | `AudioSettings`, the bus gain math, the live gains the voices read (`LiveMix`), gain smoothing, pan. |
| `src/audio/policy.rs` | The anti-fatigue policy (`VoicePolicy`) and the random variation. |
| `src/audio/player.rs` | `PlaySound`, the asset types (`SoundClip`, `Voice`), the decoder, and the systems. |
| `src/audio/activity.rs` | `SimActivity`. |
| `src/audio/speaker.rs`, `speaker_voice.rs` | The voice of the player's Speaker parts: synthesis from the circuit's event stream, the speed follower, the voice and its system (see [Speakers](#speakers-sound-from-the-players-circuits)). |
| `src/audio/web.rs` | The browser: unlocking the `AudioContext`, page visibility (wasm only). |
| `src/audio/analysis/` | The sound report: FFT, metrics, PNG encoder, plots, report and page. |
| `examples/sound_report.rs` | The command-line tool (`--bake`, `--compare`, `--site`, ...). |

`GameAudioPlugin` (`src/audio/mod.rs`) adds all of it. It is added in
`main.rs` after `SettingsPlugin`.

## The engine and what it costs

Bevy's own audio: the `bevy_audio` feature, which is rodio 0.22 on cpal
0.17. No codec feature is enabled (no `wav`, `vorbis`, `mp3`, `flac`): the
game reads its WAV files itself (`src/audio/wav.rs`, about 150 lines), so
rodio's decoders and their crates are not built. There is no new direct
dependency; `web-sys` (already a direct dependency) gained the
`AudioContext`, `AudioContextState`, `BaseAudioContext` and
`AddEventListenerOptions` features, which the audio backend compiles
anyway.

Crates added to the game's dependency tree (`Cargo.lock` gains nothing:
they were already locked for other workspace members):

* everywhere: `bevy_audio`, `rodio`, `cpal`, `dasp_sample`, `num-rational`,
  `num-integer`, `num-bigint`;
* Linux only: `alsa`, `alsa-sys` (needs `libasound2-dev` to build, which
  the workflows already install).

The `wav` feature would add `hound` and rodio's WAV decoder. It was left
out because its decoder panics on a file that is not audio (Bevy calls
`Decoder::build().unwrap()`), which is exactly what a checkout without LFS
has, and because a sound here needs more than Bevy's sink offers (see
[How a voice is played](#how-a-voice-is-played)). Compressed formats
(Ogg) would need a codec feature and a second loader; nothing needs them
yet.

The size of the web build is in the pull request that added this.

## Sounds are files

The game plays `assets/audio/<class>/<name>.wav`
(`SoundId::asset_path`): 16-bit PCM, mono, 44.1 kHz. The files are in Git
LFS (`.gitattributes` tracks `*.wav`). The two beds are the exception:
they are generated while they play (see [Beds](#beds)), and their files
are 20-second stereo previews of the generator, for the report and the
audition page. The game does not load them.

A registered sound is one of three things (`SoundSource`):

* `Spec(SoundSpec)`: its file is **baked** from the spec. The spec is the
  source; the file is a build product that is committed so the game (and
  the web build) need no synthesis at run time.
* `Bed(BedRecipe)`: a bed. It plays from its recipe; its file is baked
  from the recipe too (`bed::render_preview`: the first 20 s, faded in
  and out over 1 s), so the same test keeps it in step.
* `File`: a recorded or hand-made file with no spec. The reader takes 8,
  16, 24 and 32-bit PCM and 32-bit float WAV, mono or stereo, at any
  sample rate.

```sh
cargo run --example sound_report -- --bake    # write the files from the specs
git add assets/audio && git commit            # LFS takes the .wav files
```

The test `every_sound_has_its_file_and_it_matches_its_spec`
(`src/audio/tests.rs`) fails when a registered sound has no file, or when
a spec-backed sound's file is not what its spec renders now: change a
spec, forget to bake, and the test says which sound and what to run. "The
same" allows one step of the 16-bit scale per sample, because `sin` and
`exp` may differ in their last bit between platforms.

In a checkout **without LFS** the files are small pointer files. Then:

* the test cannot compare them: it prints `SKIPPED: ... Git LFS pointers`
  and passes. CI's Linux test job checks out with `lfs: true`, so the
  comparison does run there;
* the game runs silently: the loader makes an empty clip, logs one warning
  (`No sound from audio/...: it is a Git LFS pointer ... run git lfs
  pull`) and reports the rest at debug level. A missing file is reported
  by Bevy's asset server, once per file. Neither is a panic;
* `scripts/check-audio-assets.sh [dir]` fails if any `.wav` under a folder
  is a pointer or not a WAV. The deploy and release workflows run it on
  what they ship, and check out with `lfs: true`. GitHub Pages serves the
  pushed files as they are (the `gh-pages` branch has no `.gitattributes`,
  so the built files are plain git objects there).

## The sounds

Classes are the candidates' (each was levelled to its class's loudness
target). `ui_confirm` and `error` sounds are kept by "Reduce sound".

| Sound | Trigger | Hook | Bus | Class |
| --- | --- | --- | --- | --- |
| `wire_start` | A wire is dragged out of a pin; the wire tool takes its source part | `canvas_pointer_system`; `handle_connection_creation` | Circuit | ui_tick |
| `wire_snap` | A wire was made (drag, or the wire tool's "Create wire") | `apply_create_wire_system` | Circuit | ui_confirm |
| `wire_cancel` | A wire in hand dropped on nothing or back on its pin, or `Esc` | `canvas_pointer_system` | Circuit | ui_tick |
| `wire_refused` | A wire refused: widths differ, two outputs, a part with no such pins | the toast (`FeedbackTone::WireRefused`) | Circuit | ui_confirm |
| `wire_delete` | A wire deleted in the inspector | `apply_delete_system` | Circuit | circuit |
| `sim_run`, `sim_pause` | Run / Pause buttons, `Space` | `simulation_config_ui_system` | Circuit | ui_confirm |
| `sim_step` | Step button | same | Circuit | ui_tick |
| `sim_reset` | Reset button, `R` | same | Circuit | ui_confirm |
| `input_on`, `input_off` | A click on a 1-bit input; the inspector's on/off and bit chips and value box; a key bound to an input | `canvas_pointer_system`; `ui_for_selected_gate`; `key_binding_system` | Circuit | ui_tick |
| `part_place` | A part placed (click with a part armed, or dragged from the parts bar); one sound a frame | `apply_create_gate_system` | Circuit | ui_confirm |
| `part_pickup` | A part starts to move under the pointer; a drag starts from the parts bar | `canvas_pointer_system`; `parts_bar_system` | Circuit | ui_tick |
| `part_drop` | A moved part is let go | `canvas_pointer_system` | Circuit | ui_tick |
| `part_delete` | One part deleted (`Del`, the inspector's Delete) | `apply_delete_system` | Circuit | ui_confirm |
| `part_delete_many` | Several parts deleted at once: a cascade of at most 5 falling hits | `apply_delete_system` -> `Sfx::parts_deleted` | Circuit | ui_tick |
| `select` | Another part selected by a click; `Shift`+click adds or removes one | `canvas_pointer_system`; `multi_select_pointer_system` | Circuit | ui_tick |
| `box_select` | A `Shift`+drag box took parts (one sound, however many) | `multi_select_pointer_system` | Circuit | ui_confirm |
| `undo`, `redo` | Undo / redo took a step (keys or buttons) | `edit_history_system` | Circuit | ui_confirm |
| `undo_empty` | Undo / redo with no step to take | same | Circuit | ui_tick |
| `button_click` | A button that made no sound of its own (see below) | `ui_sounds` | Interface | ui_tick |
| `button_hover` | The pointer comes onto a chunky button, a chip, a parts-bar slot, a demo-map button or card | `ui_sounds` | Interface | ui_tick |
| `toggle_on`, `toggle_off` | A chip chosen or switched (Mute, "Reduce sound", tabs, speeds, bits, the wire tool), a checkbox | `ui_sounds` | Interface | ui_tick |
| `slider_tick` | A slider or number box changed; at most one every 50 ms | `ui_sounds` | Interface | ui_tick |
| `panel_open`, `panel_close` | The Library drawer opens / closes, however | `drawer_sound_system` | Interface | ui_confirm |
| `save_ok` | The workspace was saved (the "Saved" toast) | the toast (`FeedbackTone::Saved`) | Interface | ui_confirm |
| `toast_error` | A toast that says something was refused or failed | `toast_system` | Interface | error |
| `toast_warning` | Any other toast: a notice ("Replaced the wire into ...", "Exported ...") | `toast_system` | Interface | ui_confirm |
| `title_appear` | The title screen appears (once its file is loaded, within 3 s) | `cues::title_cues_system` | Interface | reward |
| `start_transition` | Leaving the title for the game or the demo map | same | Interface | reward |
| `menu_hover` | The pointer comes onto a title-menu button | `title::main_menu_hover_sound` | Interface | ui_tick |
| `menu_click` | The title's Theme button | `title::main_menu_activate` | Interface | ui_tick |
| `menu_back` | The title's Exit; the demo map's Back (and `Esc` there) | `title::main_menu_activate`; `demo_map_system` | Interface | ui_tick |
| `clock_tick`, `clock_tock` | The simulation running at up to 15 ticks a second: one click a tick, tick and tock alternating (see [The clock](#the-clock)) | `clock::clock_system` | Circuit | circuit |
| `relay_chatter` | One grain of the chatter heard from 15 to 100 ticks a second | same | Circuit | circuit |
| `check_pass` | The player pressed **Check** on a challenge and it passed | `challenge::record_check` | Interface | reward |
| `check_fail` | The player pressed **Check** and it did not pass (gentle, not the error toast) | same | Interface | reward |
| `title_ambience` | Bed of the title screen and the demo map | `ambience` | Ambient | ambient |
| `editor_room_tone` | Bed of the editor | `ambience` | Ambient | ambient |
| `preview` | A volume slider is let go (on that slider's bus) | the Sound section | Interface | ui_confirm |
| `copy` | Parts copied, cut or duplicated (`Ctrl+C`, `Ctrl+X`, `Ctrl+D`); one sound, however many parts. A cut's parts make no delete sound | `apply_clipboard_system` | Circuit | ui_confirm |
| `paste` | Parts pasted (`Ctrl+V`); a refused paste is silent (its toast sounds) | same | Circuit | ui_confirm |
| `ui_click`, `confirm`, `error` | **Not triggered**: placeholders, kept for the tests and the report's examples | | Interface | |

The title's Start and Demo map buttons make no click: the start
transition plays as the title goes.

### Sounds are for what the player did

A workspace being loaded, an undo putting parts back, the MCP server
poking an input: none of it sounds, however many parts it touches (the
tests load a 500-part circuit and count no request). The hooks are where
the player's commands are applied or where the gesture is read:

* the authoring commands (`CreateGate`, `CreateWire`, `DeleteGate`,
  `DeleteWire`), which only the editor sends, sound where they are
  applied, so a refused command is silent and several in a frame are one
  sound. A load spawns the document without them;
* `SetInputValue` is also sent by tools, so inputs sound where the click,
  the chip or the key is read, not where the value is applied;
* toasts sound when they come up, by their kind
  (`AuthoringFeedback::take_tone`, `EditorState::fail`). A toast caused
  by a tool (a save asked for over MCP) sounds too: it is on the screen.

### The interface: a click is the fallback

No button's call site asks for its click. The shared widgets
(`ui_style::chunky_button*`, `chip`, `toggle_chip`, the parts bar's
slots, the demo map's buttons and cards) note a click or a hover on
their response (`ui_sounds::button`, `choice`, `toggle`); egui's stock
widgets (`ui.button`, checkboxes, sliders, number boxes, collapsing
headers) are read from the frame's output events
(`EguiOutput::platform_output.events`). Stock widgets have no hover
sound: egui does not report the pointer coming onto them.

A hover fires once as the pointer comes onto a widget (not while it
stays), and at most every 70 ms.

A click or toggle waits one frame and is dropped if the game asked for
a sound of its own in that frame or the next (anything but a click, a
toggle, a hover or a slider tick): Run plays `sim_run`, not a click and
`sim_run`.

### A delete of several parts

`Sfx::parts_deleted(n)`: nothing for 0, `part_delete` for 1, and for more
a cascade of `min(n, 5)` hits of `part_delete_many`, 55 ms apart, each 1.5
semitones lower and a little quieter (`cues::delete_cascade`). 500 parts
make 5 hits. A new cascade replaces one still playing out.

### The clock

`clock.rs`. A simulation running at a low rate ticks like a clock; this is
heard only while it runs (a step while paused has `sim_step`).

| Tick rate | Heard |
| --- | --- |
| up to 15 Hz | one click a tick; tick and tock alternate (the tock duller and lower) |
| 15 to 45 Hz | clicks fade into relay chatter, equal power |
| 45 to 60 Hz | chatter alone, about one grain per tick |
| 60 to 100 Hz | the chatter fades out |
| 100 Hz and up, unlimited | silence |

There is no whir above the range: a steady tone under the room tone is
what the ear tires of first, and at those rates the player watches values,
not ticks.

Nothing runs per tick. Once a frame `clock_system` turns `SimActivity`
(`running`, and the new `tick_rate`, the configured rate) and the settings
into one rate in Hz (`clock_rate`; 0 when paused, unlimited, above range,
"Clock ticks" off, "Reduce sound" on, or the browser still locked) and
stores it in a shared atomic. One live voice (`ClockGen`, a `Voice` like a
bed, made the first time the rate is not 0) makes the clicks on the audio
thread: a `Metronome` starts each one on its own sample,
`sample_rate / rate` frames apart to within a frame, so 10 clicks a second
are evenly spread however the game's frames fall. Each click varies a
little in gain (down to 1.5 dB), pitch (0.4 semitone) and pan; its time
does not vary. The rising and falling halves of a clock are not told apart
by `SimActivity`, hence tick/tock rather than rising/falling. The voice is
on the Circuit bus; its loudness is within 8 dB of the room tone in context
(a test), about 4 dB louder at 10 Hz by the report's A-weighted figure.

The three click timbres are candidates (`clock_tick.relay`, `.clock`,
`.wood`, with matching `clock_tock.*`; chatter grains `relay_chatter.relay`,
`.dry`); `relay` is picked. Swap by [the usual route](#swapping-a-variant).
The toggle is **Clock ticks** in the Sound section
(`"clock_ticks"` in the settings file; absent means on).

### Check results

`check_pass` and `check_fail` (class `reward`, so off under "Reduce
sound") play when the player presses **Check** on a challenge
(`challenge::record_check`, the only place), never on a load or a tool.
Candidates: pass `chime`, `rise`, `fifth`; fail `settle`, `hum`.

### Beds

`ambience_system` keeps one bed playing: the bed of the screen
(`ambience::bed_of`). When the wanted bed changes, the playing one is told
to stop and fades out over 1 s (`BED_FADE`) while the new one fades in: a
crossfade. The voice is the ordinary `Voice` with the bed's generator as
its source (`Voice::bed`, `VoiceSource::Bed`), so it follows the Ambient
bus's volume and mute and the window's focus live, and fades and stops
like any voice. No bed plays under "Reduce sound" (it fades out when that
is switched on) or before the browser has allowed sound (it fades in
after the first click or key). A muted Ambient bus does not stop the bed:
it plays on at gain 0. `PlaySound` refuses a bed (`Skipped::Bed`).

**Why generated.** The beds used to be 6-second files played round and
round. A few seconds of noise on a loop is "frozen noise": the ear learns
its grain in a few turns and hears the loop, and a one-pole low-pass left
enough above 2 kHz (about a fifth of the room tone's energy) to read as
hiss. Now `bed::BedGen` makes the samples as they are played, from a
`BedRecipe`:

* **Noise bands.** White noise through a three-pole low-pass (18 dB per
  octave, a state-variable filter and one more pole) and a two-pole
  high-pass (no rumble, no DC). Each side has its own noise, so a band is
  wide and soft rather than a point in the middle. The noise generator's
  period is longer than a day.
* **Tones.** Plain sines, the same on both sides.
* **Drift.** Each band's level and cutoff, and each tone's level and
  pitch, wander at random (`Drift { depth, seconds }`): a new target every
  `seconds` or so (between half and one and a half times that), reached
  through two smoothing stages, so there is never a step. Depth is in dB
  for a level and a fraction for a cutoff or pitch. Nothing in a bed is
  periodic.

The same recipe (and seed) always gives the same samples. It costs about
1 ms of one core per second of audio in a native release build (a
handful of filters and one complex multiplication per tone each frame;
the slow controls every 64 frames); nothing is allocated while it plays.

The recipes are in `src/audio/candidates/beds.rs`, two or three variants
per bed (`title_ambience.drone`, `.warm`, `.air`;
`editor_room_tone.hvac`, `.distant`, `.hum`), picked like any other
sound in `SoundId::pick`.

**Tweaking a recipe.** Each layer is a line:

```rust
BedRecipe::new(
    0x5051,                                  // seed: another seed, another (equally good) bed
    0.0455,                                  // gain of the whole bed: sets the loudness
    vec![
        NoiseBand::new(60.0, 240.0, 1.0)     // high-pass Hz, low-pass Hz, level
            .level_drift(2.5, 9.0)           // +-2.5 dB, a new target every ~9 s
            .cutoff_drift(0.15, 13.0),       // low-pass +-15%, every ~13 s
    ],
    vec![Tone::new(110.0, 0.06)              // Hz, level (peak)
        .level_drift(3.0, 12.0)
        .pitch_drift(0.0025, 10.0)],         // +-0.25%
)
```

Lower `low_pass` for darker, raise a band's `high_pass` to thin the
bottom, give the tones more level for more drone and less wash. Keep
drift periods at several seconds (shorter reads as a wobble) and pitch
drift to a fraction of a percent. Then run the report
(`--candidates --only title_ambience.drone`, say), set the recipe's `gain`
so the loudness reads the Ambient target (-38 dB; loudness scales with
the gain, so a reading 3 dB high wants the gain times 0.71), check it
raises no warning (below 60 Hz is the usual one: raise the high-pass),
and bake. The tests in `src/audio/bed.rs` hold every bed recipe to: the
same seed gives the same samples; no repetition (the autocorrelation of a
minute of its noise has nothing above 0.05 at any lag from 0.5 to 30 s;
a 2 s loop reads above 0.9); a level that wanders but stays within its
drift and a bound; no clicks; decorrelated sides; less than 0.2% of the
energy above 2 kHz.

`Voice::looped` (a clip played round and round) is still in the decoder
and tested, but no sound of the game uses it now, and no candidate is a
looped clip any more.

### Swapping a variant

Every variant is still in `src/audio/candidates/` and on the audition
page. To use another:

1. in `SoundId::pick` (`src/audio/sounds.rs`), change the label:
   `SoundId::WireSnap => "wire_snap.pair"` to `"wire_snap.click"`;
2. `cargo run --example sound_report -- --bake` and commit the file
   (`assets/audio/<class>/wire_snap.wav`).

The sound takes the candidate's spec and class; its bus and limits
(`SoundId::mix`) stay. If the new variant is of another class, the file
moves to that class's folder: delete the old one.

## Adding a sound

1. **Id.** Add its line to `sound_ids!` in `src/audio/sounds.rs` (the
   variant and its name, which is the file's name).
2. **Definition.** Either add its variants to `src/audio/candidates/`,
   name one in `SoundId::pick` and give it a bus and limits in
   `SoundId::mix`; or write its spec out as an arm of `SoundId::def`:

   ```rust
   SoundId::WirePlaced => SoundDef {
       source: SoundSource::Spec(SoundSpec::new(vec![
           Layer::new(
               Wave::Triangle,
               Sweep::new(700.0, 1100.0),                    // Hz, start to end
               Envelope::ExpDecay { attack: 0.002, tau: 0.03 },
               0.12,                                         // seconds
           ),
       ]).gain(0.3)),
       class: SoundClass::UiConfirm,
       bus: Bus::Circuit,
       fatigue: Fatigue {
           pitch_semitones: 0.4,
           gain_db: 1.5,
           max_voices: 3,
           min_interval: 0.05,
           steal: Steal::Oldest,
       },
   },
   ```

3. **Look at it.** `cargo run --example sound_report -- --only wire_placed`
   and read `sound_report/report.md` and `wire_placed.png` (see
   [Auditioning and reviewing sounds](#auditioning-and-reviewing-sounds)).
   Adjust until it raises no warning.
4. **Bake and commit** the file (above).
5. **Trigger it** from the system where the thing happens:

   ```rust
   fn on_wire_placed(mut sfx: Sfx, /* ... */) {
       sfx.play(SoundId::WirePlaced);
   }
   ```

For a **recorded file**: steps 1 and 2 with `source: SoundSource::File`,
put the file at `assets/audio/<class>/<name>.wav`, run the report (it
measures the file), commit. Trim it, fade its ends and keep its peak below
full scale first; the report warns about each of those.

To **try variants** before registering anything, add them to
`src/audio/candidates/` as `<sound>.<label>` (see
[Candidates and comparing](#candidates-and-comparing)).

## Playing a sound

```rust
sounds.write(PlaySound::new(SoundId::Confirm));
sounds.write(PlaySound::new(SoundId::UiClick).gain(0.6).pitch(1.2).pan(-0.3));
sounds.write(PlaySound::new(SoundId::Preview).on(Bus::Ambient));
```

In the game's systems use `Sfx` instead of a `MessageWriter<PlaySound>`:
`sfx.play(id)` or `sfx.send(request)`. It is the same request, and the
system still runs in an app without the audio plugin (tools, tests).

| Field | Meaning |
| --- | --- |
| `id` | Which sound. |
| `bus` | `None` (the sound's own bus) or a bus to play on instead. |
| `gain` | Linear, 0 to 1, on top of the bus. |
| `pitch` | Playback speed, 0.25 to 4 (2 is an octave up; the sound is that much shorter). |
| `pan` | -1 left, 0 centre, 1 right (equal power). |

A request is a wish, not a queue. It is dropped, never kept for later, when
(in this order; `Skipped` in `player.rs`, counted in `SoundPlayer::stats`):

1. the browser has not allowed sound yet (`Locked`);
2. the window is not focused or the page is hidden (`Unfocused`);
3. "Reduce sound" is on and the sound's class is not essential (`Reduced`);
4. its bus or the master is muted or at zero (`Muted`);
5. its file is not loaded or could not be read (`NoClip`);
6. it is inside the sound's minimum retrigger interval (`TooSoon`).

A request for a bed is refused (`Bed`): beds are played by the ambience.

### How a voice is played

Each play is one entity with `AudioPlayer<Voice>` and
`PlaybackSettings::DESPAWN` at the play's speed. `Voice` is a custom Bevy
`Decodable` asset: a reference to the shared clip plus the play's gain, pan
and bus. Its decoder (`VoiceDecoder`) produces stereo samples and
multiplies each by:

* the play's own gain and pan (fixed when it starts);
* the **live** gain of its bus and the focus gain, read from `LiveMix`
  (atomics shared with the main thread) every 32 frames and smoothed with
  a one-pole filter of 8 ms.

So a slider, a mute or the window losing focus changes sounds that are
already playing, sample by sample and without a click, with no per-frame
system touching sinks. Bevy's `AudioSink` volume is not used (it steps
once per frame and cannot fade when frames stop, as on a hidden browser
tab); only its speed is, for pitch.

A stolen voice is told to stop through a flag the decoder reads: it fades
out over 5 ms and ends. Bevy removes the entity when the sink is empty;
with no output device nothing would, so the player removes any voice
entity still there half a second after it should have ended.

### Buses

`Master`, `Interface`, `Circuit`, `Ambient`, `Music`, `Speakers` (`Bus`).
Interface sounds are the buttons, panels, toasts and menus; Circuit the
parts, wires, the transport and the inputs; Ambient the beds; Speakers the
Speaker parts of the player's circuits (see "Speakers" below). Nothing
plays on `Music` yet: the bus and its slider are there for background
music later. Each has a volume
(0 to 100%) and a mute in `AudioSettings`:

```text
gain(bus)    = slider(master)^2 x slider(bus)^2     (0 if either is muted)
gain(Master) = slider(master)^2                     (a sound played on Master itself)
```

The square gives the slider an even feel (50% is -12 dB). Defaults:
Master 80%, Interface 100%, Circuit 80%, Ambient 60%, Music 60%,
Speakers 60%, nothing muted.

### Classes, "Reduce sound" and the targets

Every sound has a `SoundClass`. One table (`SoundClass::target`) gives
each class its loudness and length targets (which the report checks) and
whether "Reduce sound" keeps it:

| Class | For | Loudness target | Longest | Kept by "Reduce sound" |
| --- | --- | ---: | ---: | --- |
| `ui_tick` | buttons, toggles, hovers | -30 dB | 80 ms | no |
| `ui_confirm` | something took effect | -24 dB | 350 ms | yes |
| `error` | something was refused | -22 dB | 450 ms | yes |
| `reward` | a level solved | -20 dB | 1500 ms | no |
| `circuit` | the circuit at work | -32 dB | 250 ms | no |
| `ambient` | background beds | -38 dB | 30 s (a bed's preview file) | no |

Loudness is the report's A-weighted figure, of the file itself (before any
bus volume), with a tolerance of 3 dB either way. The numbers are a
starting point chosen without listening; change them in that one table.

`Preview` is in `ui_confirm` so that the volume sliders still answer with
"Reduce sound" on.

### Anti-fatigue (`Fatigue`, per sound)

| Field | Effect |
| --- | --- |
| `pitch_semitones` | Each play is shifted by a random amount within this many semitones, up or down. |
| `gain_db` | Each play is made quieter by a random amount up to this many dB (never louder). |
| `max_voices` | How many of this sound may play at once. One more steals a voice. |
| `steal` | Which voice gives way: `Oldest`, or `Quietest` (the oldest of equals). |
| `min_interval` | A request sooner than this many seconds after the last one that played is dropped. |

Over all sounds at most 16 voices play (`policy::MAX_VOICES`); beyond that
the oldest voice of any sound is stolen. `VoicePolicy` takes the time as an
argument, so its tests run on a fake clock. The variation comes from a
seeded generator: a run is repeatable.

## Settings

The sound settings are part of `Settings` (`src/settings.rs`) and are
saved with the rest: a file natively, localStorage on the web.

```json
"audio": { "master": 80, "interface": 100, "circuit": 80, "ambient": 60,
           "music": 60, "speakers": 60, "speaker_floor": 50,
           "muted": ["ambient"], "reduce_sound": false, "clock_ticks": true }
```

Volumes are whole percentages. The format version did not change: a file
written before the game had sound has no `audio` and loads with the
defaults; a partly present or odd `audio` keeps what it can and defaults
the rest (tests in `src/settings.rs`).

The panel is the **Sound** section of the Library drawer in the editor
(next to Display): for each bus a Mute chip and a slider, the **Floor**
slider (the speed below which a speaker goes quiet) and a "Reduce sound"
chip. Dragging a slider changes the live mix at once
(`AudioMixer`); the settings, and so the file, are written when the slider
is let go, which is also when the `Preview` tone plays on that bus. The
mute and "Reduce sound" chips are toggle chips and sound like any other.

## SimActivity: how circuit sounds will be driven

`SimActivity` (`src/audio/activity.rs`) is a resource written once per
frame:

| Field | Meaning |
| --- | --- |
| `running` | The simulation is running (not paused). |
| `ticks` | Ticks advanced since the previous frame (0 on the frame the counter went back). |
| `tick_count` | The engine's tick counter as of this frame. |
| `restarted` | The counter went back this frame: a reset or a new circuit. |
| `tick_rate` | The configured tick rate in Hz while running; `None` when unlimited (the clock follows it). |
| `signals_changed` | **Placeholder, always 0.** Later work fills it. |

The contract:

* It is written in `PreUpdate`, after `project_probes_system`. Read it in
  `Update` or later.
* Circuit sounds are driven from it, so **at most once per frame**,
  whatever the tick rate. At 1 MHz a frame holds about 16 000 ticks; turn
  `ticks` and `signals_changed` into a level or a rate (how busy, how
  fast), never into a sound each.
* It reads only what the bridge already has on the UI thread: the
  run/pause flag and the tick counter (an atomic load on the threaded
  engine). It adds nothing to the engine thread. Filling
  `signals_changed` should keep to that: count from the probe frames the
  bridge already receives, or have the engine publish a counter with them.
* Without a simulation (no `SimBridge`) it is the default: paused, nothing
  advanced.

## Speakers: sound from the player's circuits

A **Speaker** part logs its input as events, and the game turns the events
into sound. The design is in `docs/console-audio-plan.md` (milestones 1 to
4); this is what is built.

```text
 simulation thread                                   audio thread (rodio's mixer)
 -----------------                                   ----------------------------
 Sim::run(chunk)                                     VoiceDecoder (Voice::speakers)
   Speaker node: (tick, value) into a ring memory      SpeakerMix::render, 256 frames at a time
 EngineCore::run_for                                     Channel per speaker:
   StreamState::drain: new events + a time mark  --->      Tape: band-limited steps, high-pass
   into StreamRing (lock-free SPSC, never blocks)          speed meter, resampler, fades
                                                         x Speakers bus x focus (LiveMix)
```

| Where | What |
| --- | --- |
| `logi-sim/src/netlist/kind.rs`, `compile/emit.rs` (`lower_speaker`), `reference/mod.rs` | `NodeKind::Speaker { mode, w, ring_bits }`. Level mode logs every change of its input, Strobe mode every strobed tick, as `tick << 24 \| value` in a ring of `2^ring_bits` words; the word after the ring counts the events written. One state word `prev \| tick << 16`. Built from ordinary instructions and two `RamWrite` commits, so every backend runs it. |
| `logi-sim/src/stream.rs` | `StreamCursor` (reads the new events of one speaker), `StreamState` (what `EngineCore` keeps; nothing runs with no speaker registered), `StreamRing` (the lock-free hand-off), `Recording` (Record). |
| `src/sim/speaker.rs` | `GateKind::Speaker`'s parameters and `find_speakers`, which finds every speaker of the design, in every instance. |
| `src/sim/bridge.rs` | Registers every speaker of the design as a stream probe and gives the engine the ring. |
| `src/audio/speaker.rs` | The synthesis (`Tape`), the speed follower (`Channel`), `SpeakerMix`, and `render_events` (the same synthesis offline). |
| `src/audio/speaker_voice.rs` | The system that starts and stops the voice, and keeps its configs and floor current. |

### The stream

Time on a stream is the simulation's tick count. A message is an
`Event { stream, tick, value }`, a `Mark { tick }` (the simulation has
reached `tick`: every event before it has been sent), a `Gap` (a speaker's
own ring overflowed between two drains), a `Restart { tick }` (a reset or
a new program: time may go back) or a `Lost { tick }` (see below).

The hand-off never waits for the audio side and never writes a slot the
audio side may be reading. When the ring is full the **incoming** batch is
dropped whole, the engine remembers that it did, and the first message sent
once there is room again is one `Lost` (a gap marker). A batch bigger than
the whole ring keeps its newest half and counts as a drop. With no device
(a headless tool, a test) nothing reads the ring, which fills and drops;
nothing waits.

### From events to sound

Two stages per speaker, in `src/audio/speaker.rs`:

1. **Events to sim-time PCM (`Tape`).** The simulated time of an event is
   `tick / clock` seconds. Each change of the input is a step at that exact
   fractional position at 44.1 kHz of simulated time: a windowed-sinc
   impulse (16 taps, Blackman window, cut-off at 92% of Nyquist, 256
   tabulated fractional positions, interpolated) summed into a running
   level. A one-pole high-pass (20 Hz) takes the DC out, so a pin left high
   is silence. A one-bit pin is `-1` or `1`, a wider sample spans -1 to 1
   (two's complement or unsigned centred on half scale), times 0.5.
2. **Sim time to real time (`Channel`).** A cubic resampler reads that PCM
   at the simulation's *speed*, the fraction of the clock it runs at,
   measured from the time marks against the frames played (a window of
   a quarter of a second), nudged by up to 0.5% to hold the queue at 80 ms
   (150 ms on the web) and, when the queue is below half of that, slower
   still so that a simulation that falls behind slows the tape instead of
   running it dry. The speed may change by at most 0.5 per second, so a
   slowing simulation glides. Everything is counted in frames played, never
   in wall time.

The clock of a speaker is a number of Hz (the design's own: 5 369 318 for the
NES), or *Follow*: the transport's rate (the speed chip; the engine
publishes it in the ring). At a paced rate the simulation keeps up and the
speed is 1: the pitch and the tempo are exact. Changing the speed chip
changes the pitch, which is the lesson.

| Situation | What plays |
| --- | --- |
| The simulation keeps up | Speed 1 within the nudge: pitch within 0.5% (a cent or two in practice). |
| The simulation is slower | Pitch and tempo drop together, smoothly: 12 log2(speed) semitones. |
| Below the floor (Sound section, 50% by default) | A 50 ms fade to silence; the speaker's status says "too slow". It comes back, fading in, 5% above the floor. |
| Much faster than the speaker's clock (above 150%; it clears at 120%) | The speed follower only holds the queue to within half a percent, so what is queued is dropped at once (a fade and a restart at the latest mark, never finalised) and the speaker plays the newest part; its status says "too fast for this clock". Real speed (or a slower transport rate) fixes it, Record plays it at real speed. |
| A stall of 40 ms | Absorbed by the queue. |
| Pause, reset, a new program, lost data, a queue that ran dry | A 5 ms fade out, then in once the queue is full again. No step. |
| Window unfocused, bus muted | The existing gains (`LiveMix`); the decoder keeps consuming, so nothing piles up. |

### The part, Real speed and Record

`GateKind::Speaker` (`src/sim/kind.rs`; the parameters are in
`docs/save-format.md`) is in the parts library under "In & out" and
draws as a loudspeaker. Its inspector sets the mode (Level: a step of the
sound at every change of the pin, a beeper; Strobe: a sample at every
tick `strobe` is on, a DAC), the width (1 to 16 bits), signed or unsigned
samples, the clock (what a tick is: the design's own, in Hz, or the speed
chip), volume and pan, and says what the speaker is doing ("Playing, at
97% of real time", "Too slow for live sound"). A speaker inside a chip
sounds while you look at the CPU: the bridge registers every speaker of
the whole instance tree (`sim::speaker::find_speakers`). Changing a
speaker's volume, pan, clock or signedness is not an edit of the circuit
(`GateKind::same_simulated`): nothing is recompiled and the state is kept.

**Real speed**, a checkbox in the transport's more card, shows when a
speaker declares a clock and runs the simulation at it
(`SimulationConfig::pacing`), so a design built for 400 kHz plays at its
pitch if the machine keeps up.

**Record**, in the same card, records N seconds of simulated time of
every speaker with the live sound off and the simulation running as fast
as it goes (`SimBridge::start_recording`, `logi_sim::stream::Recording`),
shows how far it is, then renders it offline at exactly real speed
(`render_recording`, the same synthesis), plays it once on the Speakers
bus and saves it as a WAV: in the data folder under `recordings/` natively
(the game has no file dialogs), as a download in the browser
(`editor::record`). A reset, an edit that removes the speakers or one that replaces the program
during a recording breaks it, and it says so; Cancel (beside the progress bar)
and a ten-second stall (no program, nothing running) end it too, so a
recording never leaves the simulation running flat out. What is rendered is
as long as asked (at most 120 s) for every speaker, whatever its clock;
a speaker that follows the transport is recorded at the rate it plays at
(Real speed's clock when it is on). `record_audio` in the MCP server (`docs/mcp-server.md`) is
the same without the game.

### The NES

The NES console of `nes/` has one Speaker, `speaker` at its root, `w` 16,
Level mode, unsigned, `clock` 5 369 318 (one tick is one PPU dot), fed by
the APU's mixer (`apu/mix`, `nes/rtl/apu_ref.v`, `docs/console-audio-plan.md`,
"NES (2A03 APU)"). The APU has the two pulse channels, the triangle and the
noise channel and the DMC (sample fetches steal CPU cycles through the DMA unit, stage C); the mixer is the hardware's non-linear one as two lookup tables,
scaled so that all five channels together stay under 64 000. The mix is a
register written in the CPU cycle after a pulse changed, so the speaker logs
a step of the sound only when the sound changes (ten thousand events a
second of music with noise, nothing while the APU is silent) and the simulation pays
nothing per tick for it beyond the speaker's own few instructions.

It plays at the right pitch only when the console runs at its own speed, so
the transport's "Real speed" is the thing to turn on (the speaker declares
the clock). With the native JIT the console runs below real time on busy
scenes, so the sound drops in pitch and tempo together as the speed
follower says, and below the floor falls silent; Record plays what the
circuit made at exactly real speed whatever the simulation did.

`nes/model/apu.py` is the cycle-accurate model of that APU and
`nes/model/apu_check.py` checks the circuit's output events against it tick
for tick on the register traffic of a ROM; a pulse at timer `t` plays
`1 789 773 / (16 (t + 1))` Hz, the triangle `1 789 773 / (32 (t + 1))` Hz
(the mix then holds the triangle's last level when it is silent, a constant the
speaker's high-pass removes). `docs/audio/nes-apu-demo.wav` is 8 s from
`apu_rom.py --song`: a pulse melody, a quieter pulse a third above, a triangle
bass line and noise drums.

### Bus, settings

The **Speakers** bus is the sixth, with its own slider and mute (60% by
default); "Reduce sound" does not silence a speaker (it is what the player
built), the bus mute does. `speaker_floor` (percent, 50 by default) is the
floor of the Sound section. Both are saved with the settings; a file
without them loads with the defaults.

## The web

A browser does not let a page make sound before the player has interacted
with it. The audio backend opens its `AudioContext` at start-up (so it
starts `suspended`), calls `resume()` once, too early, and keeps the
context to itself. `src/audio/web.rs` deals with that:

* `capture_audio_contexts()`, first thing in `main`, remembers each
  context the page uses. It cannot wrap the constructor (the generated
  bindings take `AudioContext` once, when their module loads, before any
  Rust runs), so it replaces `AudioContext.prototype.resume` and
  `BaseAudioContext.prototype.createBuffer` by `Proxy`s that note which
  context they were called on and call the original. The backend calls
  both while opening its stream.
* A capturing listener on the window for `pointerdown`, `keydown` and
  `touchend` calls `resume()` on those contexts from inside the event and
  sets the "unlocked" flag.
* Until that flag is set the player drops every request (`Locked`).
  Nothing is queued, so nothing bursts out on the first click.

This was checked in headless Chromium against a `trunk build --release`:
the context is `suspended` after load and `running` after one click, with
no console errors; no sample other than silence reaches WebAudio before
the click, and letting go of a volume slider afterwards sends about 0.2 s
of samples at the level the bus gain predicts. (When checking this with a
browser driver, do not call `page.evaluate` before the click: DevTools
evaluation counts as a user gesture and unlocks the audio by itself.)
Whether sound then comes out of a speaker was not checked, and cannot be
from here.

At start-up Chrome prints "The AudioContext was not allowed to start" a
few times. That is the backend's early `resume()`; it is a browser
warning, not an error, and is what the unlock is for.

The asset server is told not to look for `.meta` files
(`AssetMetaCheck::Never` in `main.rs`): the sound files have none, each
would be a failed request, and a host that answers a missing file with an
HTML page would break the load.

## Stalls on the web

The audio backend on the web (cpal's WebAudio host) is driven from the
main thread: two buffers of 2048 frames (46 ms at 44.1 kHz; rodio picks the
size, Bevy gives no way to change it) are in flight, and a buffer's `ended`
event refills it. At that moment one more buffer (46 ms) is queued, so any
main-thread stall longer than that (a slow frame, a recompile, a GC pause)
runs the queue dry and the sound breaks up. cpal's `audioworklet` host would
not have the problem but needs shared memory (COOP/COEP), which GitHub Pages
cannot serve. Queued audio and added latency are the same quantity here, so
the fix is a trade.

`src/audio/web_early.js` (installed by `web::capture_audio_contexts`, wasm
only; native is untouched) refills `REFILL_EARLY` periods (1.0 = 46 ms)
before a buffer ends, from a timer set when it is scheduled (the real
`ended` stays as a fallback), so up to twice as much is queued when the
refill runs. The backend rewrites one `AudioBuffer` per worker on each
refill, which now happens while it still plays, so each source plays a
snapshot of it (a ring of four, no per-period allocation). `window.__gqEarly`
overrides the constant, for measuring.

The early deadline is kept on the audio clock, not the wall clock: while the
context is not running (suspended until the first user gesture, or by the
browser) its clock stands still and no early refill runs, or each one would
queue silence ahead of it that later sounds wait behind (about 0.8 s after
3 s suspended, growing with the wait). `scripts/web-audio-early-check.js`
checks both: the queue at a refill with and without the early refill, and
the cursor against a suspended clock.

Measured with `scripts/web-audio-underruns.js` (headless Chromium, software
rendering; a late buffer is one scheduled behind the context clock; the
NES scenarios hand the page nestest for the NES's empty cartridge, from
`nes/roms`: `sh nes/tests/fetch_roms.sh other`):

| Case | before | after (`early` 1.0) |
| --- | --- | --- |
| title, 480x270 (60 fps), no stall | 0 late/min | 0 |
| title, 640x360, clicks every 2 s | 3 late/min | 0 |
| title, 800x450 | 12 late/min | 0 |
| synthetic stall once a second, 60 ms | 636 ms lost/min | 0 |
| same, 90 ms | 2806 ms lost/min | 162 |
| same, 130 ms | 9680 ms lost/min | 2897 |
| median lead at scheduling | 37 ms | 74-86 ms |
| click to scheduled playback (median / max) | 57 / 83 ms | 100 / 129 ms |

The room-tone bed, the editor and the NES workspace (worker or `?sim=main`)
at 1280x720 or even 480x270 give 300-700 late buffers a minute before and
after: headless Chromium draws those frames in software at 4-15 fps, and
frames of 65-350 ms are longer than any buffer, so they say nothing about a
machine with a GPU. The tolerance went from about 40 ms to about 90 ms; the
click latency went up by about 43 ms (`REFILL_EARLY` 0.5 adds about 20 ms and
tolerates about 65 ms). A frame longer than about 90 ms still breaks the
sound. Not heard by ear.

## Focus

When the window loses the focus, or the page is hidden, the game falls
silent: `focus_system` sets the focus flag in `LiveMix` and every playing
voice fades to zero in about 25 ms (the same smoothing as volume changes);
on return it fades back. New requests are dropped while unfocused. On the
web a hidden page stops running frames, so the `visibilitychange` handler
sets the flag directly; the voices' own decoders do the fade.

### The RISC-V loudspeaker

The `riscv` computer has one speaker behind two write-only registers,
`TONE` (the half period of a square wave in ticks) and `SAMPLE` (an 8-bit
level while there is no tone), at `0x4000_0014` and `0x4000_0018`. Its
clock is declared at the CPU's 1 MHz, so it plays at the real rate when
the transport is at 1 MHz, and goes quiet and says "too slow" below the
floor; Record plays it at real speed. The C library has `tone(hz, ms)`,
`tone_on`, `silence` and `sample_out`; `riscv/sw/programs/tune.c` plays
eight notes, and a test records it and checks every note's pitch and
timing from the event stream (`src/mcp/tests/riscv.rs`). See
`riscv/README.md`, "The loudspeaker".

### The Game Boy's sound

The Game Boy computer (`gb/`, `docs/gameboy-plan.md`) has the DMG's four
sound channels, in `gb/rtl/apu.v` (imported with the rest of the console):

| Chip | What it is |
|---|---|
| `gb_apu` | the registers `$FF10`-`$FF3F` (NR50, NR51, NR52, the read masks), the frame sequencer's step (clocked by the falling edge of DIV's bit 4, which `gb_timer` reports: by the counting, or by a write to DIV when the M-cycle's tick has left the bit up, as the timer orders an M-cycle, tick then access; `tb_div` tests it against the model's `fs_edge`), power off and on, the mixer |
| `gb_pulse` (twice) | channels 1 (with the sweep) and 2: duty, length counter, envelope, frequency timer |
| `gb_wave` | channel 3: 32 four-bit samples in 16 bytes of wave RAM, volume shift, and the DMG's access rules (wave RAM is reachable while the channel plays only on the step that reads it; a retrigger on that step corrupts it) |
| `gb_noise` | channel 4: the 15-bit LFSR (7-bit mode), divisor and shift |

Everything runs on the CPU's `ce` (one M-cycle, 1.05 MHz) except the wave
channel, which steps every two dots: it has a second clock enable, `mid`
(a `Clock` of the root, two dots before `ce`), so its output keeps its own
dot-rate schedule. The two mixes (`snd_l`, `snd_r`: 10-bit signed, the sum
of the channels' DACs at `2 * level - 15` each, routed by NR51 and scaled
by NR50's volumes) are registers loaded on `ce` and `mid`, so the two
`Speaker` parts of the root (`speaker_left`, `speaker_right`: `Level`,
10 bits signed, clock 4 194 304, panned hard left and hard right) read a
register: a stereo Game Boy through the part's own `pan`. A channel whose
DAC is on but whose length ran out sits at the DAC's lowest level, as on
the hardware; the speaker's high-pass takes the offset away.

`gb/model/apu.py` is the same hardware in Python, line for line. It is the
specification: `gb/gen/apu_tests.py` runs random register traffic through
it (six scenarios of 2 500 M-cycles with the frame sequencer pulsed at
random) and writes them as stored tests of `tb_apu`, the sound chip with
a clock enable of its own, so the build fails if the RTL and the model
disagree (the mix after every step, and the registers read back).

Tested against the real thing: blargg's `dmg_sound`, all twelve singles
(registers, length counter, trigger, sweep, sweep details, overflow on
trigger, length and sweep sync, length during power, wave read, trigger and
write while on, registers after power) and mooneye's `unused_hwio-GS` (the
sound registers' unused bits) pass; `gb/tests/README.md` has how they run.
The programs report in cartridge RAM, not on the serial port, so they use
the suite runner's `blargg` kind.

Choices the tests leave open: the APU is powered on at reset with NR50 and
NR51 as the boot ROM leaves them (`$77`, `$F3`) and the channels off (our
start-up stub does not play the boot sound); the frame sequencer's next
step after power-on is 0; a register read sees the state before its own
M-cycle's clocks, a wave RAM read and every write the state after them.
Not modelled: the "zombie" envelope writes of a channel that is running,
the first frame-sequencer event skipped when the APU is powered on while
DIV's bit is set, the pulses' trigger delay (the low two bits of the
frequency timer are not kept), the CGB's differences, and the cartridge's
VIN input.

**What it costs.** On Libbet's title scene, measured side by side on the
same machine (a shared host: the same binary drifts by 20% over an hour, so
only runs alternated with the old console count): in the suite runner with
the JIT, 2.0 to 2.1 M ticks/s without the sound and 1.30 to 1.40 M with it
(35% slower); in the engine's raw loop (`engine_bench`, speaker parts
left out, its loader predates them) 1.9 to 2.0 M and 1.25 to 1.33 M (34%
slower; of the 4.19 M ticks/s of real time, 47% before and 30% after on
this machine, where the plan's 73% was measured on another), and with
`--spec --interactive` 2.4 to 2.8 M and 1.5 to 1.8 M (also 35%). The
simulator executes 771 operations a tick before and 1 025 after
(+33%), from 2 262 program instructions to 3 670; the two speakers are 26
of those operations. The plan estimated 4 to 8%.

Where it goes (operations a tick on the idle console, the channels off):
the registers, decode, mixer and speakers 38, each pulse channel 55 to 68,
the wave channel 95, the noise channel 43. A guard (the compiler skipping
a region when its enable is 0) halves the APU's cost (1 606 to 1 027
operations unguarded to guarded) but does not remove an idle channel's:
each channel is still executed in full on every M-cycle in which its
enable is looked at. What was tried, with the effect on speed: the mixes
registered and recomputed only when an input changed (a few percent); the
state of each channel in words that share one enable, worked out by one
combinational block in the model's order (a few percent); timers kept as
the M-cycle count a step is due at, so that nothing changes between two
steps (about 5%, and more for a channel that plays); channel 2 without the
sweep unit it does not use (about 3%); separate registers for what the
CPU reads (worse); an event-gated block per channel (no change); a second
read of wave RAM for the channel's own step (no change). Milestone 9 is
where the rest goes.

### Speakers through the web worker

With the simulation in a Web Worker (`docs/web-worker-plan.md`) the
speakers work the same way; protocol 3 carries them:

* the page sends `StreamProbes` (the speakers, in stream order) and
  `StreamSink` (on/off); the worker's `SimHost` gives its engine a ring of
  its own and, after every batch, sends what it holds as a `Stream` batch
  (`StreamMsg`s in order, numbered). The page puts them into the
  bridge's ring (`SimBridge::pump_speaker_stream`), so the audio side is
  unchanged. The page acknowledges each batch (`StreamAck`); a worker
  with 64 unacknowledged batches stops emptying its ring, which then drops
  and says so (`Lost`), as for any slow reader;
* the pacing the audio side follows (`StreamRing::follow_hz`) is set by the
  page when it sets the rate;
* Record runs in the worker (`StreamRecord`): as fast as it goes whatever
  the page does, and its events come back in `Recorded` updates as they
  are made (each update continues the events at an offset), into the same
  shared `Recording` the transport reads its progress from;
* when the worker is given up on, the in-page engine is told the speakers
  and the sink again; a recording that was under way is over, broken.

## Without an audio device

On a machine with no output (CI, a container) Bevy logs `No audio device
found.` once and its playback systems do not run. The game's side then
still accepts requests, filters and counts them, and removes its voice
entities itself. ALSA may print a few lines of its own to stderr when it
finds no card; that is the library, once, at start-up. The test
`the_game_audio_boots_and_plays_without_a_device` runs the real plugin
stack (Bevy's `AssetPlugin` and `AudioPlugin`) headless.

`GameAudioPlugin` also works without Bevy's audio and asset plugins (other
headless tests and tools): requests are then counted as `NoClip`.

## Auditioning and reviewing sounds

`sound_report` renders sounds and describes them in numbers and pictures,
so that someone who cannot listen (an agent, a reviewer on a train) can
still judge them, and someone who can has everything on one page.

```sh
cargo run --example sound_report                         # every registered sound
cargo run --example sound_report -- --candidates         # and the candidates
cargo run --example sound_report -- --only error,confirm
cargo run --example sound_report -- --context            # also at default bus volume
cargo run --example sound_report -- --compare ui_click,ui_click.soft,ui_click.bright
cargo run --example sound_report -- --bake               # write assets/audio from the specs
cargo run --example sound_report -- --check              # fail if a file is missing or stale
cargo run --example sound_report -- --site out/sounds    # the audition page
cargo run --example sound_report -- --out some/dir
```

Output goes to `sound_report/` (gitignored) unless `--out` or `--site`
says otherwise. It is generated, never committed (the repository's `*.png`
LFS rule would catch the pictures). The same input gives the same bytes.
Per sound:

* `<name>.wav`: 16-bit PCM at 44.1 kHz, the buffer the game plays (a
  spec's render through 16 bits; a file-only sound's file). With
  `--context`, `<name>.context.wav` is the same at its bus's default
  volume, for comparing loudness between sounds as the player would first
  hear them.
* `<name>.png`: the waveform (blue; its envelope in orange) above a
  spectrogram. The time axis is scaled to the sound, so a 45 ms click
  fills the width as a 2 s sound does; the report states the milliseconds
  per pixel. The amplitude axis is scaled to the peak (its limit is
  printed at the top left). The spectrogram's frequency axis is
  logarithmic, 50 Hz to 20 kHz, with dotted lines at 100 Hz, 1 kHz and
  10 kHz; colour is level, black at -90 dBFS through violet and orange to
  pale yellow at 0 dBFS (scale at the right).
* an entry in `report.md`, `report.json` and `index.html`.

### The measurements

| Metric | What it is |
| --- | --- |
| Length | Milliseconds, frames, sample rate, channels. |
| Peak, RMS | dBFS (0 dB is full scale). |
| Loudness | **A-weighted RMS** in dBFS over the active part of the sound (first to last sample within 40 dB of the peak). Not LUFS: K-weighting with gating is defined on 400 ms blocks, longer than most of these sounds. A 1 kHz tone reads its plain RMS; low tones read lower, as they sound. |
| Loudness in context | The same with the bus's default volume applied. |
| Crest factor | Peak over RMS: 3 dB for a sine, more for something spiky. |
| Attack | Time from 10% to 90% of the peak level. |
| Decay to -20 / -60 dB | Time from the peak until the level is last within 20 / 60 dB of it; "not reached" if the sound ends first. |
| DC offset | The mean of the samples. |
| First / last sample | Should be about 0, or the sound clicks. |
| Clipped samples | Samples at full scale. |
| Zero crossings | Per second; twice the frequency for a plain tone, high for noise. |
| Dominant frequency | The strongest frequency in the first, middle and last third, with the nearest note. |
| Spectral centroid / rolloff / flatness | For the same thirds: brightness; the frequency below which 85% of the energy lies; 0 for a tone to 1 for noise. |
| Energy above 12 kHz / below 60 Hz | Shares of the total. |

Warnings: clipping; DC offset above 0.01; first sample above 0.02 or last
above 0.005 (click risk); ends within 20 dB of its peak (cut off); more
than 10% of the energy above 12 kHz or below 60 Hz; longer than its class
allows; louder or quieter than its class's target by more than the
tolerance; for a registered sound, a missing or stale file. The test
`the_registered_sounds_raise_no_warnings` keeps the registered specs
clean.

### A checklist for reviewing a sound from its report

1. **Warnings first.** Any warning is a reason to send the sound back, or
   to say why it is fine.
2. **Level.** Is the loudness within 3 dB of its class's target, and the
   peak below about -3 dBFS? Compare "in context" figures between sounds
   that play near each other: one should not stand out by more than a few
   dB.
3. **Length and tail.** Is it as short as its class wants? Does it reach
   -60 dB before the file ends (in the picture: the waveform thins to the
   zero line before the right edge)?
4. **Start and end.** First and last sample at about 0. Attack under 1 ms
   reads as a click or a tick (wanted for `ui_tick`, harsh for a
   confirmation); 3 to 10 ms is soft.
5. **Pitch and direction.** Read the dominant frequency start, middle,
   end: rising reads as positive or finishing, falling as negative or
   cancelling. Does that fit what the sound is for? Are the notes ones
   that go with the other sounds?
6. **Brightness.** Centroid of 1 to 3 kHz is clear without being sharp;
   much above 5 kHz is thin or hissy; below about 300 Hz it will vanish on
   a laptop or a phone.
7. **The picture.** In the spectrogram: one or a few clean horizontal
   bands is a tone; a vertical smear at the start is the click of the
   attack; a haze across all frequencies is noise. Look for things that
   should not be there: energy at the very top, a bright line that does
   not fade, a band that starts or stops abruptly (a hard edge in time is
   a click).
8. **Variants.** With `--compare`, check that they differ in what was
   meant to differ and nothing else (same length and level, different
   colour, say).
9. Say plainly that you have not heard it. The measurements show a sound
   is well-formed and roughly what it is meant to be, not that it is
   pleasant.

### Candidates and comparing

`src/audio/candidates/` holds named candidate specs, `<sound>.<label>`
(`wire_snap.pair`), by area (`wiring.rs`, `parts.rs`, `interface.rs`):
the variants of each sound, one of which the game uses
([Swapping a variant](#swapping-a-variant)). `--candidates` adds them to the report, the page shows the
variants of one sound next to each other with their labels and a "Play
variants in turn" button, and `--compare a,b,c` writes `compare.png` (the
sounds side by side on one time scale and one amplitude scale) and
`compare.md` (the measurements, a column per sound). The variants that
were not picked stay, so a pick can be changed later.

### The audition page

`index.html` in the report folder is a contact sheet: sounds grouped by
class, each with a Play button, a native player, its picture, its
warnings and (folded) its measurements; "Play all in group" plays a class
through. It is one self-contained file with relative links to the `.wav`
and `.png` files beside it: no network, works from disk or from any path,
laid out for a phone (16 px gutter) and for a desktop, light and dark by
the system setting.

```sh
scripts/build-sound-site.sh [out-dir]     # default sound_report/site; prints the folder
```

builds it with the candidates included, checks that every committed file
is in step with its spec, and checks that every `.wav` in the folder is
audio. The Pages deploy (`.github/workflows/deploy-page.yaml`) runs it
into `dist/sounds`, so the published site has the current sounds at
`<site>/sounds/`.

## Tests

`cargo test -p gate_quest --lib audio::` runs them: the synthesis toolkit
(shapes, frequency by zero crossings, RMS, envelopes, filters,
determinism, peak at most 1, ends at 0), the WAV writer and reader, the
bus gain math and smoothing, the anti-fatigue policy on a fake clock, the
request filters and "Reduce sound", the decoder (live gain, focus fade,
stolen-voice fade), the FFT, the metrics on synthetic tones, the PNG
encoder (signature, CRCs, dimensions, and the pixels inflated back), the
report end to end, the plugin headless with no device, the files against
their specs, `SimActivity`, the looping voice (wraps without a gap, fades
in and out, ends when stopped), the bed generator (deterministic, never
repeats, bounded, dark, wide, no clicks) and the bed's voice (fades in,
plays the generator, fades out and ends on its flag), the ambience
(follows the screen, one voice, crossfade, off under "Reduce sound"), the capped cascade, the title's cues,
the click hold, the speakers' voice (`src/audio/speaker_tests.rs` and the
voice's decoder test in `player.rs`), and the hooks: a 500-part load asks for nothing, and
placing, wiring, deleting, undo and redo ask for their sounds
(`src/audio/tests.rs`). The pointer's sounds are tested in
`src/sim/tests/canvas_input.rs`, the shared widgets' in `src/ui_style.rs`,
the toast's in `src/editor/hud.rs`. The settings round trip and the migration
test are in `src/settings.rs`; the panel's layout test is in
`src/editor/ui.rs`.

## Known limits

* **Speakers: nobody has heard them.** The pipeline was checked by
  numbers (pitch within a cent, aliasing, DC, clicks, the speed
  follower on a fake clock, the music box's notes by zero crossings and
  FFT), not by ear, and not through a real output device: the filter
  corners, the 0.5 level, the 80 ms queue and the 60% bus default are
  to be set by ear. The web build was not run: the same code path
  (the ring and the decoder are atomics and plain buffers), but the
  engine runs in the frame there at about a third of the native speed,
  so a console will mostly sit below the floor and Record is how it is
  heard.
* A pause or a stall longer than the queue is a short silence with a
  fade, then the tune goes on from where the simulation is; a recording
  asked for from the middle of a run starts at the speaker's first event
  without a step, but not at its true level (reset first for a clean
  take).
* A speaker that follows the transport while the simulation is unlimited
  has no rate to follow: it plays as if a tick were a millisecond (the
  default speed chip) until the simulation is paced; give the speaker a
  clock, or use Real speed.
* Record saves to a folder natively (`recordings` in the data folder,
  named in the status line), not through a file dialog: the game has no
  file dialogs natively (the ROM loading types a path), and the browser
  downloads the file.
* A speaker's level meter is not drawn; the inspector says what the
  speaker is doing. The wave of an input that changes faster than the
  ring can hold between two drains (16 384 events in a quarter
  millisecond) loses its oldest events and says so (a `Gap`).
* **Nobody has heard it.** The sounds were picked and levelled by
  numbers. Their levels, the class targets, the slider curve, the fade
  times and the variation ranges all want tuning by ear.
* Playback on a real output device was not exercised here (no device);
  the path from `VoiceDecoder` into rodio is covered only by the decoder's
  own tests and by Bevy accepting the source.
* The web unlock was checked in Chromium only. Safari and Firefox follow
  the same rule and the same code path, but were not run.
* `signals_changed` is always 0: only the clock sounds the circuit at work.
  The clock follows the configured rate, not the engine's measured one: an
  engine that cannot keep up still clicks at the configured rate.
* The clock's gain, the click and chatter timbres and the reward sounds
  were picked by numbers, never heard.
* An interface sound asked for while egui draws starts in that frame or
  the next (egui's pass is not ordered against the player), and a
  fallback click one frame after that.
* Stock egui widgets have no hover sound. Keyboard actions with no
  button (number keys arming a part, `W`, `Esc`) are silent, as is
  leaving the wire tool with a source picked.
* The three placeholders are still loaded at start-up.
* The demo map shares the title's bed; that choice is `ambience::bed_of`.
* Pitch is playback speed (a higher pitch is a shorter sound).
* A request at the moment of the unlocking click plays; one made a frame
  before it is dropped. Sounds requested while unfocused are dropped, not
  delayed.
* On the web the mixer keeps running in a hidden tab (muted). It is not
  suspended.
* Sounds are loaded at start-up, all of them but the beds (generated);
  with many long files that will want loading on demand.
* The beds' previews are committed under `assets/` (so the Pages deploy,
  which copies `assets/`, carries them) although the game never fetches
  them.
* A bed with tones is, like any steady hum, similar to itself a moment
  later (autocorrelation up to about 0.35 at 0.5 s, falling to about 0.1
  after 5 s for `title_ambience.drone`); that is the tones being tones,
  not a loop. Its noise never repeats.
* The bed generator uses `tan`, `exp`, `powf` and `sin_cos` for its slow
  controls; another platform's last-bit differences could move a sample
  of the preview file by more than one 16-bit step over 20 s (the check
  runs on Linux in CI, where the files were baked).
* The report's loudness is an estimate for comparing these sounds with
  each other, not a broadcast measure.
