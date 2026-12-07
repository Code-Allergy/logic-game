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
//! * [`activity`]: [`SimActivity`], the per-frame summary circuit sounds
//!   will be driven from.
//! * [`analysis`]: the sound report (metrics, images, the audition page),
//!   for reviewing sounds without hearing them.
//!
//! ```ignore
//! fn on_saved(mut sounds: MessageWriter<PlaySound>) {
//!     sounds.write(PlaySound::new(SoundId::Confirm));
//! }
//! ```

use bevy::audio::AddAudioSource;
use bevy::prelude::*;

pub mod activity;
pub mod analysis;
pub mod candidates;
pub mod mix;
pub mod player;
pub mod policy;
pub mod sounds;
pub mod synth;
pub mod wav;
#[cfg(target_arch = "wasm32")]
pub mod web;

pub use activity::SimActivity;
pub use mix::AudioSettings;
pub use player::{AudioGate, AudioMixer, AudioStats, PlaySound, SoundBank, SoundPlayer};
pub use sounds::{Bus, SoundClass, SoundDef, SoundId};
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
                ),
            )
            // Before Bevy's audio systems (which run after the transform
            // propagation), so a voice starts in the frame it was asked
            // for.
            .add_systems(
                PostUpdate,
                player::play_sounds_system.before(TransformSystems::Propagate),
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
