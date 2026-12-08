//! Playing sounds: the [`PlaySound`] message, the loaded files
//! ([`SoundClip`], [`SoundBank`]), the voices ([`Voice`]) and the systems
//! that turn requests into voices.
//!
//! A voice is a Bevy audio entity (`AudioPlayer<Voice>`). Its samples
//! come from [`VoiceDecoder`], which reads the shared clip and applies
//! the play's own gain and pan, then the live gain of its bus and the
//! focus ([`LiveMix`]), smoothed per sample: volume changes, mutes and
//! losing the focus reach a voice that is already playing, without a
//! click. A stolen voice fades out over [`STEAL_FADE`] seconds.

use std::num::NonZero;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bevy::asset::{AssetLoader, LoadContext, io::Reader};
use bevy::audio::{AudioPlayer, Decodable, PlaybackSettings, Source};
use bevy::prelude::*;

use super::mix::{AudioSettings, GainSmoother, LiveMix, pan_gains};
use super::policy::{Decision, VoiceId, VoicePolicy, vary};
use super::sounds::{Bus, SoundDef, SoundId};
use super::speaker::{SpeakerFeed, SpeakerMix};
use super::synth::{Noise, SAMPLE_RATE};
use super::wav::{self, WavError};

/// Ask for a sound: `sounds.write(PlaySound::new(SoundId::Confirm))` from
/// any system with a `MessageWriter<PlaySound>`.
///
/// A request is a wish, not a queue: it is dropped when the sound may not
/// play now (see [`Skipped`]), never kept for later.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct PlaySound {
    pub id: SoundId,
    /// The bus to play on; `None` is the sound's own ([`SoundDef::bus`]).
    pub bus: Option<Bus>,
    /// Linear gain of this play, on top of the bus (1 is the file as it
    /// is; above 1 is clamped to 1).
    pub gain: f32,
    /// Playback speed (1 is the file's pitch, 2 an octave up).
    pub pitch: f32,
    /// -1 left, 0 centre, 1 right.
    pub pan: f32,
}

impl PlaySound {
    /// The sound as it is, on its own bus.
    pub const fn new(id: SoundId) -> Self {
        Self {
            id,
            bus: None,
            gain: 1.0,
            pitch: 1.0,
            pan: 0.0,
        }
    }

    pub const fn on(mut self, bus: Bus) -> Self {
        self.bus = Some(bus);
        self
    }

    pub const fn gain(mut self, gain: f32) -> Self {
        self.gain = gain;
        self
    }

    pub const fn pitch(mut self, pitch: f32) -> Self {
        self.pitch = pitch;
        self
    }

    pub const fn pan(mut self, pan: f32) -> Self {
        self.pan = pan;
        self
    }
}

/// A loaded sound file: interleaved samples. Empty when the file could
/// not be used (it then plays as nothing).
#[derive(Asset, TypePath, Debug, Clone)]
pub struct SoundClip {
    pub channels: u16,
    pub sample_rate: u32,
    pub samples: Arc<[f32]>,
}

impl SoundClip {
    pub fn silent() -> Self {
        Self {
            channels: 1,
            sample_rate: SAMPLE_RATE,
            samples: Arc::from([]),
        }
    }

    pub fn from_pcm(pcm: wav::Pcm) -> Self {
        Self {
            channels: pcm.channels,
            sample_rate: pcm.sample_rate,
            samples: pcm.samples.into(),
        }
    }

    /// The clip of a file's bytes.
    pub fn from_wav(bytes: &[u8]) -> Result<Self, WavError> {
        wav::decode(bytes).map(Self::from_pcm)
    }

    pub fn frames(&self) -> usize {
        self.samples.len() / usize::from(self.channels.max(1))
    }

    pub fn seconds(&self) -> f32 {
        self.frames() as f32 / self.sample_rate.max(1) as f32
    }

    pub fn is_usable(&self) -> bool {
        self.frames() > 0
    }
}

/// Loads `.wav` files as [`SoundClip`]s.
///
/// A file that is not a WAV (above all a Git LFS pointer, in a checkout
/// made without LFS) loads as a silent clip: the game runs without that
/// sound. The first such file is logged as a warning, the rest at debug
/// level.
#[derive(Default, TypePath)]
pub struct SoundClipLoader;

static WARNED_UNUSABLE: AtomicBool = AtomicBool::new(false);

impl AssetLoader for SoundClipLoader {
    type Asset = SoundClip;
    type Settings = ();
    type Error = std::io::Error;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &Self::Settings,
        load_context: &mut LoadContext<'_>,
    ) -> Result<SoundClip, Self::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        Ok(SoundClip::from_wav(&bytes).unwrap_or_else(|e| {
            let path = load_context.path();
            if WARNED_UNUSABLE.swap(true, Ordering::Relaxed) {
                debug!("No sound from {path}: it is {e}.");
            } else {
                warn!(
                    "No sound from {path}: it is {e}. The game runs without the sounds \
                     it cannot read (further ones are not reported)."
                );
            }
            SoundClip::silent()
        }))
    }

    fn extensions(&self) -> &[&str] {
        &["wav"]
    }
}

/// The registry: every [`SoundId`]'s definition and, once the game has
/// asked for the files, its clip.
#[derive(Resource)]
pub struct SoundBank {
    defs: Vec<SoundDef>,
    clips: Vec<Handle<SoundClip>>,
}

impl Default for SoundBank {
    fn default() -> Self {
        Self {
            defs: SoundId::ALL.into_iter().map(SoundId::def).collect(),
            clips: Vec::new(),
        }
    }
}

impl SoundBank {
    pub fn def(&self, id: SoundId) -> &SoundDef {
        &self.defs[id.index()]
    }

    /// Replace a sound's definition (its bus, class or limits; the file
    /// stays).
    pub fn set_def(&mut self, id: SoundId, def: SoundDef) {
        self.defs[id.index()] = def;
    }

    /// The handle of the sound's file, once [`load_sounds_system`] has
    /// run.
    pub fn clip(&self, id: SoundId) -> Option<&Handle<SoundClip>> {
        self.clips.get(id.index())
    }

    /// The sound's samples, once its file is loaded and if it is audio.
    pub fn usable_clip<'a>(
        &self,
        id: SoundId,
        clips: Option<&'a Assets<SoundClip>>,
    ) -> Option<&'a SoundClip> {
        clips?.get(self.clip(id)?).filter(|clip| clip.is_usable())
    }
}

/// Ask the asset server for every sound's file (at start-up; each file
/// is read once and its samples shared by every play).
pub fn load_sounds_system(mut bank: ResMut<SoundBank>, assets: Res<AssetServer>) {
    bank.clips = SoundId::ALL
        .into_iter()
        .map(|id| assets.load(id.asset_path()))
        .collect();
}

/// The live mix: the settings in effect (edited by the settings panel,
/// saved with [`crate::settings::Settings`]) and the gains the voices
/// read.
#[derive(Resource, Debug, Clone, Default)]
pub struct AudioMixer {
    pub settings: AudioSettings,
    live: Arc<LiveMix>,
}

impl AudioMixer {
    pub fn new(settings: AudioSettings) -> Self {
        let mixer = Self {
            settings,
            live: LiveMix::shared(),
        };
        mixer.publish();
        mixer
    }

    /// The gains the voices read.
    pub fn live(&self) -> &Arc<LiveMix> {
        &self.live
    }

    /// Make the settings the live gains.
    pub fn publish(&self) {
        self.live.apply(&self.settings);
    }
}

/// Whether sound may start: false in a browser until the first pointer
/// or key event (`web`), always true elsewhere.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioGate {
    pub unlocked: bool,
}

impl Default for AudioGate {
    fn default() -> Self {
        Self {
            unlocked: !cfg!(target_arch = "wasm32"),
        }
    }
}

/// Why a request was not played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skipped {
    /// The browser has not allowed sound yet (no gesture so far).
    Locked,
    /// The window is not focused, or the page is hidden.
    Unfocused,
    /// "Reduce sound" is on and the sound's class is not essential.
    Reduced,
    /// The bus (or the master) is muted or at zero.
    Muted,
    /// The file is not loaded (yet), or could not be read.
    NoClip,
    /// Inside the sound's minimum retrigger interval.
    TooSoon,
    /// The sound is a bed: the ambience plays those, not `PlaySound`.
    Bed,
}

/// A voice to start.
#[derive(Debug, Clone, PartialEq)]
pub struct Start {
    pub voice: VoiceId,
    /// Voices to stop first.
    pub stolen: Vec<VoiceId>,
    pub bus: Bus,
    /// The play's own gain (the request's times the variation), at most 1.
    pub gain: f32,
    /// The playback speed.
    pub pitch: f32,
    pub pan: f32,
    /// How long it plays at that speed, in seconds.
    pub seconds: f32,
}

/// What happened to the requests so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AudioStats {
    pub played: u64,
    pub stolen: u64,
    pub locked: u64,
    pub unfocused: u64,
    pub reduced: u64,
    pub muted: u64,
    pub no_clip: u64,
    pub too_soon: u64,
    /// Requests for a bed (a mistake in the caller).
    pub bed: u64,
}

impl AudioStats {
    /// Requests that did not play.
    pub fn skipped(&self) -> u64 {
        self.locked
            + self.unfocused
            + self.reduced
            + self.muted
            + self.no_clip
            + self.too_soon
            + self.bed
    }
}

struct Playing {
    voice: VoiceId,
    entity: Option<Entity>,
    stop: Arc<AtomicBool>,
    /// When the entity is despawned if it is still there.
    despawn_at: f64,
}

/// How long after a voice should have ended its entity is removed if the
/// audio output has not done so (it does when there is an output; with
/// no device nothing else would).
pub const DESPAWN_GRACE: f64 = 0.5;

/// The player: the voices playing and the anti-fatigue state.
#[derive(Resource)]
pub struct SoundPlayer {
    policy: VoicePolicy,
    rng: Noise,
    playing: Vec<Playing>,
    pub stats: AudioStats,
}

impl Default for SoundPlayer {
    fn default() -> Self {
        Self {
            policy: VoicePolicy::default(),
            rng: Noise::new(0x5EED),
            playing: Vec::new(),
            stats: AudioStats::default(),
        }
    }
}

impl SoundPlayer {
    /// Decide a request at `now` (seconds on the player's clock).
    /// `seconds` is the length of the sound's clip, `None` when there is
    /// no usable clip. The filters apply in the order of [`Skipped`].
    pub fn decide(
        &mut self,
        now: f64,
        request: &PlaySound,
        def: &SoundDef,
        mixer: &AudioMixer,
        gate: AudioGate,
        seconds: Option<f32>,
    ) -> Result<Start, Skipped> {
        let bus = request.bus.unwrap_or(def.bus);
        let result = self.decide_inner(now, request, def, mixer, gate, seconds, bus);
        match &result {
            Ok(start) => {
                self.stats.played += 1;
                self.stats.stolen += start.stolen.len() as u64;
            }
            Err(Skipped::Locked) => self.stats.locked += 1,
            Err(Skipped::Unfocused) => self.stats.unfocused += 1,
            Err(Skipped::Reduced) => self.stats.reduced += 1,
            Err(Skipped::Muted) => self.stats.muted += 1,
            Err(Skipped::NoClip) => self.stats.no_clip += 1,
            Err(Skipped::TooSoon) => self.stats.too_soon += 1,
            Err(Skipped::Bed) => self.stats.bed += 1,
        }
        result
    }

    #[allow(clippy::too_many_arguments)]
    fn decide_inner(
        &mut self,
        now: f64,
        request: &PlaySound,
        def: &SoundDef,
        mixer: &AudioMixer,
        gate: AudioGate,
        seconds: Option<f32>,
        bus: Bus,
    ) -> Result<Start, Skipped> {
        if !gate.unlocked {
            return Err(Skipped::Locked);
        }
        if request.id.is_bed() {
            // A bed is a loop the ambience plays; as a one-shot it would
            // end in a click.
            return Err(Skipped::Bed);
        }
        if !mixer.live.is_focused() {
            return Err(Skipped::Unfocused);
        }
        if mixer.settings.reduce && !def.class.essential() {
            return Err(Skipped::Reduced);
        }
        let gain = if request.gain.is_finite() {
            request.gain.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if mixer.settings.bus_gain(bus) <= 0.0 || gain <= 0.0 {
            return Err(Skipped::Muted);
        }
        let Some(seconds) = seconds.filter(|s| *s > 0.0) else {
            return Err(Skipped::NoClip);
        };
        let variation = vary(&def.fatigue, &mut self.rng);
        let pitch = if request.pitch.is_finite() {
            request.pitch.clamp(0.25, 4.0)
        } else {
            1.0
        } * variation.pitch;
        let gain = gain * variation.gain;
        let seconds = seconds / pitch;
        match self
            .policy
            .request(now, request.id, &def.fatigue, gain, seconds)
        {
            Decision::Drop(_) => Err(Skipped::TooSoon),
            Decision::Play { voice, stolen } => Ok(Start {
                voice,
                stolen,
                bus,
                gain,
                pitch,
                pan: request.pan,
                seconds,
            }),
        }
    }

    /// The number of voices playing, by the player's clock.
    pub fn voices(&self) -> usize {
        self.policy.playing()
    }
}

/// How long a stolen voice takes to fade out, in seconds.
pub const STEAL_FADE: f32 = 0.005;

/// One play of a clip: what Bevy's audio plays.
#[derive(Asset, TypePath, Clone)]
pub struct Voice {
    pub clip: SoundClip,
    pub bus: Bus,
    /// The play's own gain.
    pub gain: f32,
    pub pan: f32,
    pub live: Arc<LiveMix>,
    /// Set to fade the voice out and end it.
    pub stop: Arc<AtomicBool>,
    /// Play the clip round and round until stopped: its last frame is
    /// followed by its first with nothing between (a bed, whose file is
    /// made to wrap: `SoundSpec::looped`).
    pub looped: bool,
    /// Seconds over which the voice fades in from silence (0: it starts
    /// at once, the sound's own attack is its fade-in).
    pub fade_in: f32,
    /// Seconds a stopped voice takes to fade out ([`STEAL_FADE`] for a
    /// stolen one-shot).
    pub fade_out: f32,
    /// The speakers of the running design: when set, the voice plays
    /// what they log instead of a clip (`speaker`).
    pub speakers: Option<Arc<SpeakerFeed>>,
}

impl Voice {
    /// One play of `clip` from start to end.
    pub fn one_shot(
        clip: SoundClip,
        bus: Bus,
        gain: f32,
        pan: f32,
        live: Arc<LiveMix>,
        stop: Arc<AtomicBool>,
    ) -> Self {
        Self {
            clip,
            bus,
            gain,
            pan,
            live,
            stop,
            looped: false,
            fade_in: 0.0,
            fade_out: STEAL_FADE,
            speakers: None,
        }
    }

    /// The voice of the design's speakers: no clip, no end; it plays
    /// what `feed` is sent, on the Speakers bus, until stopped.
    pub fn speakers(feed: Arc<SpeakerFeed>, live: Arc<LiveMix>, stop: Arc<AtomicBool>) -> Self {
        Self {
            looped: true,
            fade_out: super::speaker::FADE,
            speakers: Some(feed),
            ..Self::one_shot(SoundClip::silent(), Bus::Speakers, 1.0, 0.0, live, stop)
        }
    }

    /// `clip` round and round on `bus`, fading in over `fade` seconds
    /// and out over as long once `stop` is set.
    pub fn bed(
        clip: SoundClip,
        bus: Bus,
        fade: f32,
        live: Arc<LiveMix>,
        stop: Arc<AtomicBool>,
    ) -> Self {
        Self {
            looped: true,
            fade_in: fade,
            fade_out: fade,
            ..Self::one_shot(clip, bus, 1.0, 0.0, live, stop)
        }
    }
}

impl Decodable for Voice {
    type Decoder = VoiceDecoder;

    fn decoder(&self) -> VoiceDecoder {
        VoiceDecoder::new(self)
    }
}

/// The samples of a [`Voice`]: stereo, at the clip's rate.
pub struct VoiceDecoder {
    clip: SoundClip,
    bus: Bus,
    live: Arc<LiveMix>,
    stop: Arc<AtomicBool>,
    left: f32,
    right: f32,
    smoother: GainSmoother,
    /// The live gain's target, read every [`Self::POLL`] frames.
    target: f32,
    frame: usize,
    /// The right sample of the current frame, waiting to go out.
    pending: Option<f32>,
    /// Frames left of the fade-out once stopped.
    fade_left: Option<usize>,
    fade_frames: usize,
    looped: bool,
    /// Frames played so far, counted up to the end of the fade-in.
    played: usize,
    fade_in_frames: usize,
    /// The speakers' mix, for a voice of the speakers: stereo frames
    /// are rendered a block at a time into `block`.
    mix: Option<SpeakerMix>,
    block: Vec<f32>,
    block_at: usize,
    /// The fade-out of a stopped speakers' voice has finished.
    ended: bool,
}

impl VoiceDecoder {
    /// Frames between reads of the live gains (0.7 ms at 44.1 kHz).
    const POLL: usize = 32;

    pub fn new(voice: &Voice) -> Self {
        let (left, right) = pan_gains(voice.pan);
        let target = voice.live.target(voice.bus);
        let rate = voice.clip.sample_rate.max(1);
        Self {
            clip: voice.clip.clone(),
            bus: voice.bus,
            live: voice.live.clone(),
            stop: voice.stop.clone(),
            left: left * voice.gain,
            right: right * voice.gain,
            smoother: GainSmoother::new(target, rate),
            target,
            frame: 0,
            pending: None,
            fade_left: None,
            fade_frames: ((voice.fade_out.max(0.0) * rate as f32) as usize).max(1),
            looped: voice.looped,
            played: 0,
            fade_in_frames: (voice.fade_in.max(0.0) * rate as f32) as usize,
            mix: voice.speakers.clone().map(SpeakerMix::new),
            block: Vec::new(),
            block_at: 0,
            ended: false,
        }
    }

    /// Frames of the speakers' mix rendered at a time.
    const BLOCK: usize = 256;

    /// The next sample of a voice of the speakers: the mix, at the
    /// Speakers bus's gain and the focus, smoothed per frame like any
    /// voice; ending once stopped and faded out.
    fn next_speakers(&mut self) -> Option<f32> {
        if self.block_at >= self.block.len() {
            if self.ended {
                return None;
            }
            self.block.resize(Self::BLOCK * 2, 0.0);
            if let Some(mix) = &mut self.mix {
                mix.render(&mut self.block);
            }
            let mut frames = Self::BLOCK;
            for (i, frame) in self.block.chunks_mut(2).enumerate() {
                if self.frame.is_multiple_of(Self::POLL) {
                    self.target = self.live.target(self.bus);
                    if self.fade_left.is_none() && self.stop.load(Ordering::Relaxed) {
                        self.fade_left = Some(self.fade_frames);
                    }
                }
                self.frame += 1;
                let mut gain = self.smoother.next(self.target);
                if let Some(left) = &mut self.fade_left {
                    if *left == 0 {
                        frames = i;
                        self.ended = true;
                        break;
                    }
                    *left -= 1;
                    gain *= *left as f32 / self.fade_frames as f32;
                }
                for s in frame {
                    *s *= gain;
                }
            }
            self.block.truncate(frames * 2);
            self.block_at = 0;
            if self.block.is_empty() {
                return None;
            }
        }
        let s = self.block[self.block_at];
        self.block_at += 1;
        Some(s)
    }
}

impl Iterator for VoiceDecoder {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.mix.is_some() {
            return self.next_speakers();
        }
        if let Some(right) = self.pending.take() {
            return Some(right);
        }
        if self.frame >= self.clip.frames() {
            if !self.looped || self.clip.frames() == 0 {
                return None;
            }
            // A loop: the frame after the last is the first.
            self.frame = 0;
        }
        if self.frame.is_multiple_of(Self::POLL) {
            self.target = self.live.target(self.bus);
            if self.fade_left.is_none() && self.stop.load(Ordering::Relaxed) {
                self.fade_left = Some(self.fade_frames);
            }
        }
        let mut gain = self.smoother.next(self.target);
        if let Some(left) = &mut self.fade_left {
            if *left == 0 {
                self.frame = self.clip.frames();
                return None;
            }
            *left -= 1;
            gain *= *left as f32 / self.fade_frames as f32;
        }
        if self.played < self.fade_in_frames {
            gain *= self.played as f32 / self.fade_in_frames as f32;
            self.played += 1;
        }
        let (l, r) = if self.clip.channels >= 2 {
            let at = self.frame * usize::from(self.clip.channels);
            (self.clip.samples[at], self.clip.samples[at + 1])
        } else {
            let s = self.clip.samples[self.frame];
            (s, s)
        };
        self.frame += 1;
        self.pending = Some((r * self.right * gain).clamp(-1.0, 1.0));
        Some((l * self.left * gain).clamp(-1.0, 1.0))
    }
}

impl Source for VoiceDecoder {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> NonZero<u16> {
        NonZero::<u16>::MIN.saturating_add(1)
    }

    fn sample_rate(&self) -> NonZero<u32> {
        NonZero::new(self.clip.sample_rate).unwrap_or(NonZero::<u32>::MIN)
    }

    fn total_duration(&self) -> Option<Duration> {
        (!self.looped).then(|| Duration::from_secs_f32(self.clip.seconds()))
    }
}

/// Bring the mixer in line with the saved audio settings when those
/// change (loaded, or edited elsewhere), and publish the mixer's gains
/// when it changes.
///
/// "Change" is a new value of the audio settings, not the resource's
/// change flag: other code marks the settings changed every frame
/// without touching the audio part, and copying the saved values back
/// then would undo a slider that is being dragged and not yet saved.
pub fn sync_mixer_system(
    settings: Option<Res<crate::settings::Settings>>,
    mut mixer: ResMut<AudioMixer>,
    mut seen: Local<Option<AudioSettings>>,
) {
    if let Some(settings) = settings
        && *seen != Some(settings.audio)
    {
        *seen = Some(settings.audio);
        if mixer.settings != settings.audio {
            mixer.settings = settings.audio;
        }
    }
    if mixer.is_changed() {
        mixer.publish();
    }
}

/// Mute when the window loses the focus or the page is hidden; restore
/// when it is back. The voices fade to the new gain on their own.
pub fn focus_system(
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mixer: Res<AudioMixer>,
) {
    // No window (headless): nothing to lose the focus of.
    let focused = windows.iter().next().is_none_or(|w| w.focused);
    #[cfg(target_arch = "wasm32")]
    let focused = focused && !super::web::page_hidden();
    if mixer.live.is_focused() != focused {
        mixer.live.set_focused(focused);
    }
}

/// Open the gate once the browser allows sound.
pub fn unlock_system(mut gate: ResMut<AudioGate>) {
    #[cfg(target_arch = "wasm32")]
    if !gate.unlocked && super::web::unlocked() {
        gate.unlocked = true;
    }
    let _ = &mut gate;
}

/// Turn the frame's [`PlaySound`] requests into voices.
#[allow(clippy::too_many_arguments)]
pub fn play_sounds_system(
    mut requests: MessageReader<PlaySound>,
    time: Res<Time<Real>>,
    bank: Res<SoundBank>,
    mixer: Res<AudioMixer>,
    gate: Res<AudioGate>,
    mut player: ResMut<SoundPlayer>,
    clips: Option<Res<Assets<SoundClip>>>,
    mut voices: Option<ResMut<Assets<Voice>>>,
    mut commands: Commands,
) {
    let now = time.elapsed_secs_f64();
    // Voices that have ended: forget them, and remove what the output
    // left behind.
    player.policy.expire(now);
    player.bypass_change_detection().playing.retain(|p| {
        if p.despawn_at > now {
            return true;
        }
        if let Some(entity) = p.entity
            && let Ok(mut entity) = commands.get_entity(entity)
        {
            entity.try_despawn();
        }
        false
    });
    for request in requests.read() {
        let def = bank.def(request.id);
        let clip = bank.usable_clip(request.id, clips.as_deref());
        let seconds = clip.map(SoundClip::seconds);
        let Ok(start) = player.decide(now, request, def, &mixer, *gate, seconds) else {
            continue;
        };
        for stolen in &start.stolen {
            if let Some(p) = player.playing.iter_mut().find(|p| p.voice == *stolen) {
                p.stop.store(true, Ordering::Relaxed);
                p.despawn_at = now + DESPAWN_GRACE;
            }
        }
        let stop = Arc::new(AtomicBool::new(false));
        let entity = match (clip, voices.as_deref_mut()) {
            (Some(clip), Some(voices)) => {
                let voice = voices.add(Voice::one_shot(
                    clip.clone(),
                    start.bus,
                    start.gain,
                    start.pan,
                    mixer.live.clone(),
                    stop.clone(),
                ));
                Some(
                    commands
                        .spawn((
                            AudioPlayer(voice),
                            PlaybackSettings::DESPAWN.with_speed(start.pitch),
                        ))
                        .id(),
                )
            }
            _ => None,
        };
        player.playing.push(Playing {
            voice: start.voice,
            entity,
            stop,
            despawn_at: now + f64::from(start.seconds) + DESPAWN_GRACE,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::sounds::SoundClass;

    fn clip(frames: usize) -> SoundClip {
        SoundClip {
            channels: 1,
            sample_rate: 44_100,
            samples: vec![0.5; frames].into(),
        }
    }

    fn voice(clip: SoundClip, live: &Arc<LiveMix>) -> Voice {
        Voice::one_shot(
            clip,
            Bus::Interface,
            1.0,
            0.0,
            live.clone(),
            Arc::new(AtomicBool::new(false)),
        )
    }

    const OPEN: AudioGate = AudioGate { unlocked: true };

    #[test]
    fn a_voice_is_the_clip_in_stereo_at_the_bus_gain() {
        let live = LiveMix::shared();
        live.apply(&AudioSettings {
            volume: [1.0, 0.5, 1.0, 1.0, 1.0, 1.0],
            ..AudioSettings::default()
        });
        let v = voice(clip(100), &live);
        let decoder = v.decoder();
        assert_eq!(decoder.channels().get(), 2);
        assert_eq!(decoder.sample_rate().get(), 44_100);
        assert_eq!(decoder.current_span_len(), None);
        let out: Vec<f32> = decoder.collect();
        assert_eq!(out.len(), 200);
        // 0.5 (the clip) x 0.25 (the slider at 0.5), both sides.
        assert!(out.iter().all(|s| (s - 0.125).abs() < 1e-6));
        // The play's own gain and pan.
        let hard_left = Voice {
            gain: 0.5,
            pan: -1.0,
            ..voice(clip(10), &LiveMix::shared())
        };
        let out: Vec<f32> = hard_left.decoder().collect();
        assert!((out[0] - 0.5 * 0.5 * std::f32::consts::SQRT_2).abs() < 1e-6);
        assert!(out[1].abs() < 1e-6);
        // A stereo clip keeps its sides.
        let stereo = SoundClip {
            channels: 2,
            sample_rate: 48_000,
            samples: vec![0.25, -0.5, 0.25, -0.5].into(),
        };
        let out: Vec<f32> = voice(stereo, &LiveMix::shared()).decoder().collect();
        for (got, want) in out.iter().zip([0.25, -0.5, 0.25, -0.5]) {
            assert!((got - want).abs() < 1e-6);
        }
        assert_eq!(out.len(), 4);
        // Nothing to play: an empty voice, not a panic.
        assert_eq!(voice(SoundClip::silent(), &live).decoder().count(), 0);
    }

    #[test]
    fn a_playing_voice_follows_the_bus_and_the_focus_without_a_jump() {
        let live = LiveMix::shared();
        let mut decoder = voice(clip(44_100), &live).decoder();
        let mut take = |n: usize| -> Vec<f32> {
            // Left samples only.
            (0..n)
                .map(|_| {
                    let l = decoder.next().unwrap();
                    decoder.next().unwrap();
                    l
                })
                .collect()
        };
        let full = take(1000);
        assert!(full.iter().all(|s| (s - 0.5).abs() < 1e-6));
        // The window loses the focus: silent within 60 ms, no step.
        live.set_focused(false);
        let fading = take(4410);
        let mut last = 0.5;
        for s in &fading {
            assert!(*s <= last + 1e-6 && last - s < 0.002, "{last} -> {s}");
            last = *s;
        }
        assert!(fading[2646] < 0.001, "{}", fading[2646]);
        // Back: restored.
        live.set_focused(true);
        let back = take(4410);
        assert!((back[4409] - 0.5).abs() < 0.001);
        // The slider moves while it plays.
        live.apply(&AudioSettings {
            volume: [0.5, 1.0, 1.0, 1.0, 1.0, 1.0],
            ..AudioSettings::default()
        });
        let quieter = take(4410);
        assert!((quieter[4409] - 0.125).abs() < 0.001);
        // A mute while it plays.
        live.apply(&AudioSettings {
            muted: [false, true, false, false, false, false],
            ..AudioSettings::default()
        });
        assert!(take(4410)[4409] < 0.0005);
    }

    #[test]
    fn a_stolen_voice_fades_out_and_ends_early() {
        let live = LiveMix::shared();
        let v = voice(clip(44_100), &live);
        let mut decoder = v.decoder();
        for _ in 0..2000 {
            decoder.next();
        }
        v.stop.store(true, Ordering::Relaxed);
        let rest: Vec<f32> = decoder.collect();
        let left: Vec<f32> = rest.iter().step_by(2).copied().collect();
        // Within one poll and the fade: about 6 ms, not the second left.
        assert!(left.len() <= VoiceDecoder::POLL + 221, "{}", left.len());
        assert!(left.len() >= 200);
        assert!(left.last().unwrap().abs() < 0.01, "ends near zero");
        for w in left.windows(2) {
            assert!((w[0] - w[1]).abs() < 0.01, "no step");
        }
    }

    /// A clip whose samples say where they are: frame `i` is `i / frames`.
    fn ramp(frames: usize) -> SoundClip {
        SoundClip {
            channels: 1,
            sample_rate: 44_100,
            samples: (0..frames).map(|i| i as f32 / frames as f32).collect(),
        }
    }

    /// The left samples of the next `n` frames; panics if the voice ends.
    fn lefts(decoder: &mut VoiceDecoder, n: usize) -> Vec<f32> {
        (0..n)
            .map(|_| {
                let l = decoder.next().expect("the voice plays on");
                decoder.next().unwrap();
                l
            })
            .collect()
    }

    #[test]
    fn a_looped_voice_wraps_without_a_gap() {
        let live = LiveMix::shared();
        let frames = 1000;
        let bed = Voice {
            looped: true,
            ..voice(ramp(frames), &live)
        };
        let mut decoder = bed.decoder();
        assert_eq!(decoder.total_duration(), None, "it has no end");
        // Three and a half times round: every frame is the clip's frame
        // at that place, the first following the last with nothing
        // between (no silence, no repeated or skipped frame).
        let out = lefts(&mut decoder, frames * 3 + 500);
        for (i, s) in out.iter().enumerate() {
            let want = (i % frames) as f32 / frames as f32;
            assert!((s - want).abs() < 1e-6, "frame {i}: {s} for {want}");
        }
        // It still follows its bus, live.
        live.set_focused(false);
        assert!(lefts(&mut decoder, 4410)[4409].abs() < 0.001);
        // A one-shot of the same clip ends where the clip does.
        let mut once = voice(ramp(frames), &LiveMix::shared()).decoder();
        assert_eq!(lefts(&mut once, frames).len(), frames);
        assert_eq!(once.next(), None);
        // An empty clip does not spin for ever.
        let empty = Voice {
            looped: true,
            ..voice(SoundClip::silent(), &live)
        };
        assert_eq!(empty.decoder().next(), None);
    }

    #[test]
    fn a_bed_fades_in_and_out_and_ends_when_stopped() {
        let live = LiveMix::shared();
        let stop = Arc::new(AtomicBool::new(false));
        // A one-second clip of a constant 0.5, faded over half a second.
        let bed = Voice::bed(clip(44_100), Bus::Ambient, 0.5, live.clone(), stop.clone());
        assert!(bed.looped);
        let mut decoder = bed.decoder();
        let rise = lefts(&mut decoder, 22_050);
        assert_eq!(rise[0], 0.0, "from silence");
        for pair in rise.windows(2) {
            assert!(pair[1] >= pair[0] && pair[1] - pair[0] < 1e-4, "a ramp");
        }
        assert!((rise[11_025] - 0.25).abs() < 0.001, "half way at half");
        // Full from then on, round the loop.
        let full = lefts(&mut decoder, 60_000);
        assert!(full.iter().all(|s| (s - 0.5).abs() < 1e-6));
        // Stopped (the bed changed): down to silence over the same half
        // second, without a step, and then it ends.
        stop.store(true, Ordering::Relaxed);
        let rest: Vec<f32> = decoder.collect();
        let fall: Vec<f32> = rest.iter().step_by(2).copied().collect();
        assert!(
            (22_000..=22_050 + VoiceDecoder::POLL).contains(&fall.len()),
            "{}",
            fall.len()
        );
        for pair in fall.windows(2) {
            assert!(pair[1] <= pair[0] + 1e-6 && pair[0] - pair[1] < 1e-4);
        }
        assert!(fall.last().unwrap().abs() < 1e-4, "to silence");
        // Stopped while still fading in: down from where it was.
        let stop = Arc::new(AtomicBool::new(false));
        let mut decoder =
            Voice::bed(clip(44_100), Bus::Ambient, 0.5, live.clone(), stop.clone()).decoder();
        let rise = lefts(&mut decoder, 4096);
        stop.store(true, Ordering::Relaxed);
        let fall: Vec<f32> = decoder.step_by(2).collect();
        assert!((fall[0] - rise[4095]).abs() < 1e-3, "no jump");
        assert!(fall.last().unwrap().abs() < 1e-4);
        // The Ambient bus's gain reaches a bed like any voice.
        live.apply(&AudioSettings {
            volume: [1.0, 1.0, 1.0, 0.5, 1.0, 1.0],
            ..AudioSettings::default()
        });
        let mut quiet = Voice::bed(
            clip(44_100),
            Bus::Ambient,
            0.0,
            live.clone(),
            Arc::new(AtomicBool::new(false)),
        )
        .decoder();
        assert!((lefts(&mut quiet, 100)[99] - 0.125).abs() < 1e-6);
    }

    /// The voice of the speakers plays what its feed is sent, at the
    /// Speakers bus's gain, follows the focus like any voice, and ends,
    /// faded, when stopped.
    #[test]
    fn the_speakers_voice_plays_the_feed_on_its_bus_and_ends_when_stopped() {
        use crate::audio::speaker::{SpeakerClock, SpeakerFeed, StreamConfig};
        use logi_sim::stream::{StreamMsg, StreamRing};
        let ring = StreamRing::new(1 << 15);
        let feed = SpeakerFeed::new(ring.clone());
        feed.set_configs(vec![StreamConfig {
            width: 8,
            signed: true,
            clock: SpeakerClock::Hz(44_100.0),
            ..StreamConfig::default()
        }]);
        // A square wave of 50 Hz at the 44.1 kHz clock, fed as it plays: a
        // block of ticks and its mark before each block of frames.
        let mut tick = 0u64;
        let mut feed_to = |frames: u64| {
            let mut batch = Vec::new();
            while tick < frames {
                if tick % 441 == 0 {
                    batch.push(StreamMsg::Event {
                        stream: 0,
                        tick,
                        value: if (tick / 441) % 2 == 0 { 100 } else { 156 },
                    });
                }
                tick += 1;
            }
            batch.push(StreamMsg::Mark { tick });
            assert!(ring.push_all(&batch));
        };
        let live = LiveMix::shared();
        let stop = Arc::new(AtomicBool::new(false));
        let voice = Voice::speakers(feed, live.clone(), stop.clone());
        assert_eq!(voice.bus, Bus::Speakers);
        let mut decoder = voice.decoder();
        assert_eq!(decoder.channels().get(), 2);
        assert_eq!(decoder.sample_rate().get(), 44_100);
        assert_eq!(decoder.total_duration(), None);
        let mut played = 0u64;
        let mut take = |n: usize| -> Vec<f32> {
            let mut out = Vec::with_capacity(n);
            while out.len() < n {
                // 100 ms at a time: the simulation is a little ahead.
                feed_to(played + 4410 + 4410);
                for _ in 0..4410.min(n - out.len()) {
                    let l = decoder.next().expect("the voice plays on");
                    decoder.next().unwrap();
                    out.push(l);
                    played += 1;
                }
            }
            out
        };
        let loudest = |v: &[f32]| v.iter().fold(0.0f32, |a, s| a.max(s.abs()));
        // The simulation is ahead, so the queue is full and it plays at
        // once: the square wave (a 50 Hz one, +-0.5 x 0.78), at unity.
        take(3000);
        let full = loudest(&take(22_050));
        assert!(full > 0.2, "{full}");
        // The Speakers slider and mute reach it while it plays.
        live.apply(&AudioSettings {
            volume: [1.0, 1.0, 1.0, 1.0, 1.0, 0.5],
            ..AudioSettings::default()
        });
        take(4410);
        let half = loudest(&take(11_025));
        assert!((half / full - 0.25).abs() < 0.05, "{half} of {full}");
        live.apply(&AudioSettings {
            muted: [false, false, false, false, false, true],
            ..AudioSettings::default()
        });
        take(4410);
        assert!(loudest(&take(4410)) < 0.001);
        live.apply(&AudioSettings::default());
        take(4410);
        // Stopped: it fades out and ends, within a few milliseconds.
        stop.store(true, Ordering::Relaxed);
        let rest: Vec<f32> = decoder.collect();
        assert!(
            rest.len() / 2 <= VoiceDecoder::POLL + 256 + 221,
            "{}",
            rest.len()
        );
        assert!(rest.len() >= 2 * 100, "it fades, it does not cut");
        assert!(rest.last().unwrap().abs() < 0.01, "to silence");
    }

    #[test]
    fn a_bed_is_not_a_request() {
        let mut player = SoundPlayer::default();
        for id in [SoundId::TitleAmbience, SoundId::EditorRoomTone] {
            assert_eq!(
                player.decide(
                    0.0,
                    &PlaySound::new(id),
                    &id.def(),
                    &mixer(),
                    OPEN,
                    Some(6.0)
                ),
                Err(Skipped::Bed)
            );
        }
        assert_eq!(player.stats.bed, 2);
        assert_eq!(player.stats.skipped(), 2);
    }

    fn mixer() -> AudioMixer {
        AudioMixer::new(AudioSettings::default())
    }

    #[test]
    fn requests_are_filtered_in_order() {
        let click = SoundId::UiClick.def();
        let confirm = SoundId::Confirm.def();
        let request = PlaySound::new(SoundId::UiClick);
        let mut player = SoundPlayer::default();
        let mut m = mixer();

        // The browser has not allowed sound: dropped, whatever else.
        let locked = AudioGate { unlocked: false };
        assert_eq!(
            player.decide(0.0, &request, &click, &m, locked, Some(0.1)),
            Err(Skipped::Locked)
        );
        // Not focused.
        m.live().set_focused(false);
        assert_eq!(
            player.decide(0.0, &request, &click, &m, OPEN, Some(0.1)),
            Err(Skipped::Unfocused)
        );
        m.live().set_focused(true);
        // Reduce sound: a tick is dropped, a confirmation plays.
        m.settings.reduce = true;
        assert_eq!(
            player.decide(0.0, &request, &click, &m, OPEN, Some(0.1)),
            Err(Skipped::Reduced)
        );
        assert!(
            player
                .decide(
                    0.0,
                    &PlaySound::new(SoundId::Confirm),
                    &confirm,
                    &m,
                    OPEN,
                    Some(0.1)
                )
                .is_ok()
        );
        m.settings.reduce = false;
        // A muted bus, a muted master, a zero slider, a zero gain.
        m.settings.muted[Bus::Interface.index()] = true;
        assert_eq!(
            player.decide(0.0, &request, &click, &m, OPEN, Some(0.1)),
            Err(Skipped::Muted)
        );
        // On another bus it plays.
        assert!(
            player
                .decide(0.0, &request.on(Bus::Circuit), &click, &m, OPEN, Some(0.1))
                .is_ok()
        );
        m.settings.muted = [false; Bus::COUNT];
        m.settings.volume[Bus::Master.index()] = 0.0;
        assert_eq!(
            player.decide(1.0, &request, &click, &m, OPEN, Some(0.1)),
            Err(Skipped::Muted)
        );
        m.settings.volume[Bus::Master.index()] = 1.0;
        assert_eq!(
            player.decide(1.0, &request.gain(0.0), &click, &m, OPEN, Some(0.1)),
            Err(Skipped::Muted)
        );
        // No file.
        assert_eq!(
            player.decide(1.0, &request, &click, &m, OPEN, None),
            Err(Skipped::NoClip)
        );
        // It plays; again at once is inside its minimum interval.
        assert!(
            player
                .decide(1.0, &request, &click, &m, OPEN, Some(0.1))
                .is_ok()
        );
        assert_eq!(
            player.decide(1.01, &request, &click, &m, OPEN, Some(0.1)),
            Err(Skipped::TooSoon)
        );
        let stats = player.stats;
        assert_eq!(stats.played, 3);
        assert_eq!(
            (
                stats.locked,
                stats.unfocused,
                stats.reduced,
                stats.no_clip,
                stats.too_soon
            ),
            (1, 1, 1, 1, 1)
        );
        assert_eq!(stats.muted, 3);
        assert_eq!(stats.skipped(), 8);
    }

    #[test]
    fn reduce_sound_is_decided_by_the_class() {
        let mut m = mixer();
        m.settings.reduce = true;
        let mut player = SoundPlayer::default();
        for (i, class) in SoundClass::ALL.into_iter().enumerate() {
            let mut def = SoundId::UiClick.def();
            def.class = class;
            let result = player.decide(
                i as f64,
                &PlaySound::new(SoundId::UiClick),
                &def,
                &m,
                OPEN,
                Some(0.1),
            );
            assert_eq!(result.is_ok(), class.essential(), "{class:?}");
        }
    }

    #[test]
    fn a_play_is_varied_within_the_sounds_ranges() {
        let def = SoundId::UiClick.def();
        let m = mixer();
        let mut player = SoundPlayer::default();
        let mut pitches = Vec::new();
        for i in 0..200 {
            let start = player
                .decide(
                    f64::from(i),
                    &PlaySound::new(SoundId::UiClick)
                        .gain(0.8)
                        .pitch(2.0)
                        .pan(0.5),
                    &def,
                    &m,
                    OPEN,
                    Some(0.2),
                )
                .unwrap();
            let semitones = 12.0 * (start.pitch / 2.0).log2();
            assert!(semitones.abs() <= def.fatigue.pitch_semitones + 1e-3);
            let db = 20.0 * (start.gain / 0.8).log10();
            assert!(db <= 1e-4 && db >= -def.fatigue.gain_db - 1e-3, "{db}");
            assert_eq!((start.bus, start.pan), (Bus::Interface, 0.5));
            assert!((start.seconds - 0.2 / start.pitch).abs() < 1e-6);
            pitches.push(start.pitch);
        }
        pitches.dedup();
        assert!(pitches.len() > 100, "no two in a row alike");
        // Out-of-range requests are brought in range.
        let start = player
            .decide(
                999.0,
                &PlaySound::new(SoundId::Preview).gain(9.0).pitch(f32::NAN),
                &SoundId::Preview.def(),
                &m,
                OPEN,
                Some(0.2),
            )
            .unwrap();
        assert_eq!((start.gain, start.pitch), (1.0, 1.0));
    }

    #[test]
    fn a_file_that_is_not_a_wav_is_no_clip() {
        let bytes = wav::encode_pcm16(&[0.0, 0.5, -0.5], 1, 44_100);
        let clip = SoundClip::from_wav(&bytes).unwrap();
        assert_eq!((clip.frames(), clip.channels), (3, 1));
        assert!(clip.is_usable());
        assert!((clip.seconds() - 3.0 / 44_100.0).abs() < 1e-9);
        let pointer = b"version https://git-lfs.github.com/spec/v1\noid sha256:00\nsize 1\n";
        assert_eq!(
            SoundClip::from_wav(pointer).unwrap_err(),
            WavError::LfsPointer
        );
        assert!(!SoundClip::silent().is_usable());
    }
}
