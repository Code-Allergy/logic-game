//! Sound. The whole design is in `docs/audio.md`; in short:
//!
//! * [`synth`]: the authoring toolkit. A sound is a [`SoundSpec`] of
//!   layered oscillators; `cargo run --example sound_report -- --bake`
//!   renders the specs to `assets/audio/<class>/<name>.wav` (Git LFS).
//! * [`sounds`]: the registry ([`SoundId`], [`SoundDef`]): each sound's
//!   source, bus, class and anti-fatigue limits.
//! * [`player`]: the game loads the files and plays them. Any system
//!   sends [`PlaySound`]; the player filters (browser lock, focus,
//!   "Reduce sound", mutes), applies the anti-fatigue [`policy`], and
//!   starts a voice that follows its bus's gain live ([`mix`]).
//! * [`cues`]: how the game asks: [`Sfx`] where the player did something,
//!   the capped cascade of a delete of many parts, the title's cues.
//! * [`ui_sounds`]: the clicks, hovers and ticks of the egui interface,
//!   from the shared widgets and egui's output events.
//! * [`ambience`]: the bed of the screen, crossfaded.
//! * [`bed`]: the beds' generator: a [`bed::BedRecipe`] played live,
//!   never repeating.
//! * [`clock`]: the clicks and chatter of a simulation running at a low
//!   rate, one live voice made from [`SimActivity`].
//! * [`activity`]: [`SimActivity`], the per-frame summary circuit sounds
//!   will be driven from.
//! * [`analysis`]: the sound report (metrics, images, the audition page),
//!   for reviewing sounds without hearing them.
//!
//! ```ignore
//! fn on_wire_made(mut sfx: Sfx) {
//!     sfx.play(SoundId::WireSnap);
//! }
//! ```

use bevy::audio::AddAudioSource;
use bevy::prelude::*;

pub mod activity;
pub mod ambience;
pub mod analysis;
pub mod bed;
pub mod candidates;
pub mod clock;
pub mod cues;
pub mod mix;
pub mod player;
pub mod policy;
pub mod sounds;
pub mod speaker;
pub mod speaker_voice;
pub mod synth;
pub mod ui_sounds;
pub mod wav;
#[cfg(target_arch = "wasm32")]
pub mod web;

pub use activity::SimActivity;
pub use ambience::Ambience;
pub use cues::Sfx;
pub use mix::AudioSettings;
pub use player::{AudioGate, AudioMixer, AudioStats, PlaySound, SoundBank, SoundPlayer};
pub use sounds::{Bus, SoundClass, SoundDef, SoundId};
pub use speaker_voice::SpeakerVoice;
pub use synth::SoundSpec;

/// The game's sound: the [`PlaySound`] message and everything behind it.
///
/// Add it after the settings (it starts from their volumes) and after
/// Bevy's `AssetPlugin` and `AudioPlugin` (part of `DefaultPlugins`).
/// Without those two it still runs, silently: requests are filtered and
/// counted ([`SoundPlayer::stats`]) but there is nothing to play them, so
/// headless tools and tests need not care.
pub struct GameAudioPlugin;

impl Plugin for GameAudioPlugin {
    fn build(&self, app: &mut App) {
        let settings = app
            .world()
            .get_resource::<crate::settings::Settings>()
            .map(|s| s.audio)
            .unwrap_or_default();
        let mixer = AudioMixer::new(settings);
        #[cfg(target_arch = "wasm32")]
        web::install(mixer.live().clone());
        app.insert_resource(mixer)
            .init_resource::<SoundBank>()
            .init_resource::<SoundPlayer>()
            .init_resource::<AudioGate>()
            .init_resource::<SimActivity>()
            .init_resource::<Ambience>()
            .init_resource::<SpeakerVoice>()
            .init_resource::<clock::Clock>()
            .init_resource::<cues::Cascades>()
            .add_message::<PlaySound>()
            .add_systems(
                PreUpdate,
                activity::sim_activity_system.after(crate::sim::bridge::project_probes_system),
            )
            .add_systems(
                Update,
                (
                    player::unlock_system,
                    player::focus_system,
                    player::sync_mixer_system,
                    speaker_voice::speaker_voice_system,
                ),
            )
            // Before Bevy's audio systems (which run after the transform
            // propagation), so a voice starts in the frame it was asked
            // for.
            .add_systems(
                PostUpdate,
                (
                    (cues::cascade_system, cues::title_cues_system),
                    player::play_sounds_system,
                    ambience::ambience_system,
                    clock::clock_system,
                )
                    .chain()
                    .before(TransformSystems::Propagate),
            )
            // After egui has ended its frame (when the app has egui: the
            // set is empty otherwise), which may be before or after the
            // player runs: an interface sound starts in this frame or the
            // next.
            .add_systems(
                PostUpdate,
                ui_sounds::ui_sounds_system.after(bevy_egui::EguiPostUpdateSet::ProcessOutput),
            );
        if app.is_plugin_added::<AssetPlugin>() && app.is_plugin_added::<bevy::audio::AudioPlugin>()
        {
            app.init_asset::<player::SoundClip>()
                .init_asset_loader::<player::SoundClipLoader>()
                .add_audio_source::<player::Voice>()
                .add_systems(Startup, player::load_sounds_system);
        }
    }
}

#[cfg(test)]
mod tests;
