//! The player's settings: the UI scale, the theme, the signal colours,
//! reduced motion, the sound, the window (fullscreen and vsync) and the
//! recent workspaces.
//!
//! On native builds they are a small JSON file next to the demo progress,
//! `.settings.json` in the workspaces folder of the player's data folder
//! ([`settings_dir`]; see the README's Saving section), written atomically
//! (to `.settings.json.tmp`, then renamed) whenever they change:
//!
//! ```json
//! { "format": "gatequest-settings", "version": 1,
//!   "ui_scale": "auto", "theme": "night",
//!   "audio": { "master": 80, "interface": 100, "circuit": 80, "ambient": 60,
//!              "muted": [], "reduce_sound": false, "clock_ticks": true },
//!   "video": { "fullscreen": false, "vsync": true },
//!   "recent": ["Adder", "CPU (copy)"],
//!   "pinned_parts": ["kind:AND", "demo:adder"], "recent_parts": ["kind:NOT"],
//!   "signal_colours": "standard", "reduce_motion": false }
//! ```
//!
//! `ui_scale` is `"auto"` or a percentage (`90`, `100`, `115`, `130`).
//! `theme` is one of `"day"`, `"night"` (Workshop), `"toybox"`,
//! `"critters"`, `"bench"`, `"paper"`, `"clay"` ([`ThemeId::key`]); an
//! unknown one is Workshop day.
//! `audio` holds each bus's volume in percent, the names of the muted
//! buses, the "Reduce sound" switch and the "Clock ticks" switch
//! ([`AudioSettings`]); a file
//! without it (written before the game had sound), or with only some of
//! its values, takes the defaults for what is missing. `recent` lists the
//! workspaces opened or saved most recently, newest first (left out when
//! empty). `pinned_parts` are the parts the player pinned to the parts
//! bar's Pinned shelf, in the order pinned, and `recent_parts` the parts
//! placed most recently, newest first (at most [`MAX_RECENT_PARTS`]), both
//! by their palette key (`crate::editor::palette`; left out when empty).
//! `signal_colours` is `"standard"` or `"colour-blind"`
//! ([`SignalColors`]); `reduce_motion` turns off UI animations and slows
//! the canvas's signal changes to [`REDUCED_MOTION_HZ`].
//! `video` is the window ([`VideoSettings`]: native builds only; the web
//! build keeps and ignores it): missing values take the defaults too.
//! The web build keeps the same JSON in the page's localStorage, under
//! [`SETTINGS_KEY`] (see [`crate::storage::kv`]).
//!
//! The load / save API is pure ([`Settings::from_json`],
//! [`Settings::to_json`], [`Settings::load_in`]); [`SettingsPlugin`]
//! loads them at start-up, applies the theme, and saves after every
//! change.

use std::io;
use std::path::{Path, PathBuf};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::audio::{AudioSettings, Bus};
use crate::storage::kv::{self, Place};
use crate::theme::{SignalColors, Theme, ThemeId};

/// The settings file, inside [`settings_dir`].
pub const SETTINGS_FILE: &str = ".settings.json";
pub const SETTINGS_FORMAT: &str = "gatequest-settings";
pub const SETTINGS_VERSION: u32 = 1;
/// The localStorage key of the settings in the web build.
pub const SETTINGS_KEY: &str = "gatequest.settings";

/// The folder the settings file lives in: next to the demo progress, in
/// the player's workspaces folder
/// ([`WorkspaceStore::player`](crate::editor::workspace::WorkspaceStore::player):
/// `workspaces` in the per-user data folder, or `GATEQUEST_DATA_DIR`),
/// else `./workspaces`.
pub fn settings_dir() -> PathBuf {
    crate::editor::workspace::WorkspaceStore::player()
        .dir()
        .map_or_else(|| PathBuf::from(crate::WORKSPACE_DIR), Path::to_path_buf)
}

/// The UI scale presets, in percent.
pub const UI_SCALE_PRESETS: [u16; 4] = [90, 100, 115, 130];

/// How large the HUD and menus are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UiScale {
    /// Picked from the window's size (see [`auto_ui_scale`]).
    #[default]
    Auto,
    /// A fixed percentage (one of [`UI_SCALE_PRESETS`]).
    Percent(u16),
}

impl UiScale {
    /// Every choice, in the order the settings list them.
    pub fn choices() -> impl Iterator<Item = UiScale> {
        std::iter::once(UiScale::Auto).chain(UI_SCALE_PRESETS.map(UiScale::Percent))
    }

    /// The label of a choice (`Auto`, `115%`).
    pub fn label(self) -> String {
        match self {
            UiScale::Auto => "Auto".into(),
            UiScale::Percent(p) => format!("{p}%"),
        }
    }

    /// The percentage asked for in a window of `window` logical pixels
    /// (before [`effective_ui_scale`] limits it).
    pub fn requested_percent(self, window: Vec2) -> u16 {
        match self {
            UiScale::Auto => auto_ui_percent(window),
            UiScale::Percent(p) => p,
        }
    }

    fn to_value(self) -> serde_json::Value {
        match self {
            UiScale::Auto => "auto".into(),
            UiScale::Percent(p) => p.into(),
        }
    }

    fn from_value(value: &serde_json::Value) -> Option<Self> {
        match value {
            serde_json::Value::String(s) if s == "auto" => Some(UiScale::Auto),
            serde_json::Value::Number(n) => {
                let p = u16::try_from(n.as_u64()?).ok()?;
                UI_SCALE_PRESETS.contains(&p).then_some(UiScale::Percent(p))
            }
            _ => None,
        }
    }
}

/// The smallest HUD canvas, in points, the layout is made for
/// ([`crate::ui_style::HudLayout`]): a scale never shrinks the window's
/// points below this.
pub const MIN_UI_POINTS: Vec2 = Vec2::new(1280.0, 720.0);
/// The smallest canvas, in points, the phone layout
/// ([`crate::ui_style::HudLayout`] on a phone-sized window) is made for.
pub const MIN_PHONE_POINTS: Vec2 = Vec2::new(400.0, 360.0);
/// The size the full (not compact) HUD layout starts at.
pub const FULL_UI_POINTS: Vec2 = Vec2::new(1600.0, 900.0);

/// The automatic scale, in percent, for a window of `window` logical
/// pixels (the window's physical size divided by its DPI scale factor, so
/// a HiDPI screen is already accounted for): 100%, or on a large window
/// the largest preset that still leaves the full-size HUD layout its room
/// (1600 x 900 points): 115% at 1920 x 1080, 130% at 2560 x 1440.
pub fn auto_ui_percent(window: Vec2) -> u16 {
    let room = (window / FULL_UI_POINTS).min_element();
    UI_SCALE_PRESETS
        .into_iter()
        .filter(|&p| p >= 100 && f32::from(p) <= room * 100.0 + 0.01)
        .max()
        .unwrap_or(100)
}

/// The largest scale, in percent, a `window` (logical pixels) takes
/// without the HUD's canvas in points falling below [`MIN_UI_POINTS`]
/// (at least 90%, the smallest preset).
pub fn max_ui_percent(window: Vec2) -> u16 {
    let min_points = if crate::ui_style::is_phone_sized(window) {
        MIN_PHONE_POINTS
    } else {
        MIN_UI_POINTS
    };
    let room = (window / min_points).min_element();
    ((room * 100.0 + 0.01).floor() as u16).max(90)
}

/// The scale factor actually applied: the requested one, limited so the
/// HUD cards keep their room ([`max_ui_percent`]).
pub fn effective_ui_scale(scale: UiScale, window: Vec2) -> f32 {
    f32::from(scale.requested_percent(window).min(max_ui_percent(window))) / 100.0
}

/// The most times a second the canvas shows signal changes with "Reduce
/// motion" on (WCAG 2.3.1: nothing flashes more than three times a
/// second).
pub const REDUCED_MOTION_HZ: f64 = 3.0;

/// The most recent workspaces remembered.
pub const MAX_RECENT: usize = 8;

/// The most recently placed parts remembered (a shelf of the parts bar:
/// one per number key).
pub const MAX_RECENT_PARTS: usize = 9;

/// The most parts kept pinned.
pub const MAX_PINNED_PARTS: usize = 64;

/// A list of part keys as read from a file: strings only, no blanks, no
/// repeats, at most `max`.
fn clean_parts(value: &serde_json::Value, max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for key in value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
    {
        if !key.trim().is_empty() && !out.iter().any(|k| k == key) {
            out.push(key.to_owned());
        }
    }
    out.truncate(max);
    out
}

fn parts_value(keys: &[String]) -> serde_json::Value {
    if keys.is_empty() {
        serde_json::Value::Null
    } else {
        keys.to_vec().into()
    }
}

/// The recent list as read from a file: names only, no blank names, no
/// repeats, at most [`MAX_RECENT`] (anything else is left out).
fn clean_recent(value: &serde_json::Value) -> Vec<String> {
    let names = value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_string));
    let mut out: Vec<String> = Vec::new();
    for name in names {
        let key = crate::editor::workspace::name_key(&name);
        if !name.trim().is_empty()
            && !out
                .iter()
                .any(|n| crate::editor::workspace::name_key(n) == key)
        {
            out.push(name);
        }
    }
    out.truncate(MAX_RECENT);
    out
}

/// The window: fullscreen (borderless, on the window's monitor) or
/// windowed, and vsync. Native builds only: in a browser the page decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoSettings {
    pub fullscreen: bool,
    pub vsync: bool,
}

impl Default for VideoSettings {
    fn default() -> Self {
        Self {
            fullscreen: false,
            vsync: true,
        }
    }
}

impl VideoSettings {
    /// The window mode these settings ask for.
    pub fn window_mode(self) -> bevy::window::WindowMode {
        use bevy::window::{MonitorSelection, WindowMode};
        if self.fullscreen {
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        } else {
            WindowMode::Windowed
        }
    }

    /// The present mode these settings ask for (falling back to what the
    /// platform supports).
    pub fn present_mode(self) -> bevy::window::PresentMode {
        if self.vsync {
            bevy::window::PresentMode::AutoVsync
        } else {
            bevy::window::PresentMode::AutoNoVsync
        }
    }

    fn from_value(value: &serde_json::Value) -> Self {
        let mut video = Self::default();
        if let Some(on) = value.get("fullscreen").and_then(serde_json::Value::as_bool) {
            video.fullscreen = on;
        }
        if let Some(on) = value.get("vsync").and_then(serde_json::Value::as_bool) {
            video.vsync = on;
        }
        video
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct SettingsFile {
    format: String,
    version: u32,
    #[serde(default)]
    ui_scale: serde_json::Value,
    #[serde(default)]
    theme: Option<String>,
    #[serde(default)]
    audio: serde_json::Value,
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    recent: serde_json::Value,
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pinned_parts: serde_json::Value,
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    recent_parts: serde_json::Value,
    #[serde(default)]
    signal_colours: Option<String>,
    #[serde(default)]
    reduce_motion: serde_json::Value,
    #[serde(default)]
    video: serde_json::Value,
}

/// A bus volume as the file keeps it: a whole percentage.
fn volume_percent(volume: f32) -> u8 {
    (volume.clamp(0.0, 1.0) * 100.0).round() as u8
}

fn audio_to_value(audio: &AudioSettings) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    for bus in Bus::ALL {
        map.insert(bus.name().into(), volume_percent(audio.volume(bus)).into());
    }
    let muted: Vec<serde_json::Value> = Bus::ALL
        .into_iter()
        .filter(|bus| audio.is_muted(*bus))
        .map(|bus| bus.name().into())
        .collect();
    map.insert("muted".into(), muted.into());
    map.insert(
        "speaker_floor".into(),
        volume_percent(audio.speaker_floor).into(),
    );
    map.insert("reduce_sound".into(), audio.reduce.into());
    map.insert("clock_ticks".into(), audio.clock_ticks.into());
    map.into()
}

/// The sound settings of a file's `audio` value. Whatever is missing or
/// not understood (the whole value, in a file from before the game had
/// sound) keeps its default.
fn audio_from_value(value: &serde_json::Value) -> AudioSettings {
    let mut audio = AudioSettings::default();
    for bus in Bus::ALL {
        if let Some(percent) = value.get(bus.name()).and_then(serde_json::Value::as_f64) {
            audio.volume[bus.index()] = f32::from(volume_percent(percent as f32 / 100.0)) / 100.0;
        }
    }
    if let Some(muted) = value.get("muted").and_then(serde_json::Value::as_array) {
        for bus in Bus::ALL {
            audio.muted[bus.index()] = muted.iter().any(|m| m.as_str() == Some(bus.name()));
        }
    }
    if let Some(percent) = value
        .get("speaker_floor")
        .and_then(serde_json::Value::as_f64)
    {
        audio.speaker_floor = f32::from(volume_percent(percent as f32 / 100.0)) / 100.0;
    }
    audio = audio.sanitized();
    if let Some(reduce) = value
        .get("reduce_sound")
        .and_then(serde_json::Value::as_bool)
    {
        audio.reduce = reduce;
    }
    if let Some(ticks) = value
        .get("clock_ticks")
        .and_then(serde_json::Value::as_bool)
    {
        audio.clock_ticks = ticks;
    }
    audio
}

/// The settings and where they are kept.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct Settings {
    pub ui_scale: UiScale,
    pub theme: ThemeId,
    /// The bus volumes, mutes and "Reduce sound" (volumes are kept to the
    /// whole percent).
    pub audio: AudioSettings,
    /// The player's workspaces opened or saved most recently, newest
    /// first (at most [`MAX_RECENT`]).
    pub recent: Vec<String>,
    /// The parts pinned to the parts bar, by palette key, in the order
    /// pinned.
    pub pinned_parts: Vec<String>,
    /// The parts placed most recently, by palette key, newest first.
    pub recent_parts: Vec<String>,
    /// The colours of signal values ([`SignalColors`]).
    pub signals: SignalColors,
    /// "Reduce motion": no UI animations, and the canvas shows signal
    /// changes at most [`REDUCED_MOTION_HZ`] times a second while the
    /// simulation runs (no fast flashing).
    pub reduce_motion: bool,
    /// Fullscreen and vsync (native builds).
    pub video: VideoSettings,
    /// Where the settings are saved after every change (a file, or a
    /// localStorage key on the web); `None` keeps them in memory (tests,
    /// tools).
    place: Option<Place>,
}

impl Settings {
    /// Default settings kept in memory.
    pub fn in_memory() -> Self {
        Self::default()
    }

    /// The player's settings: on native from [`SETTINGS_FILE`] in
    /// [`settings_dir`], on the web from localStorage ([`SETTINGS_KEY`]).
    pub fn for_player() -> Self {
        if cfg!(target_arch = "wasm32") {
            Self::load_key(SETTINGS_KEY)
        } else {
            Self::load_in(&settings_dir())
        }
    }

    /// The settings kept under `key` (see [`crate::storage::kv`]), saved
    /// back there on change. Missing, unreadable or blocked storage gives
    /// the defaults (logged).
    pub fn load_key(key: &str) -> Self {
        let mut settings = match kv::get(key) {
            Ok(Some(text)) => Self::from_json(&text).unwrap_or_else(|e| {
                warn!("Ignoring the saved settings: {e}");
                Self::default()
            }),
            Ok(None) => Self::default(),
            Err(e) => {
                warn!("Cannot read the saved settings: {e}");
                Self::default()
            }
        };
        settings.place = Some(Place::Key(key.to_string()));
        settings
    }

    /// The settings in `dir`, saved back there on change. A missing file
    /// gives the defaults; an unreadable one is logged and gives the
    /// defaults (it is replaced on the next change).
    pub fn load_in(dir: &Path) -> Self {
        let path = dir.join(SETTINGS_FILE);
        let mut settings = match std::fs::read_to_string(&path) {
            Ok(text) => Self::from_json(&text).unwrap_or_else(|e| {
                warn!("Ignoring {}: {e}", path.display());
                Self::default()
            }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(e) => {
                warn!("Cannot read {}: {e}", path.display());
                Self::default()
            }
        };
        settings.place = Some(Place::File(path));
        settings
    }

    /// Parse the file's text. Unknown or missing values fall back to the
    /// defaults.
    pub fn from_json(text: &str) -> Result<Self, String> {
        let file: SettingsFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if file.format != SETTINGS_FORMAT || file.version != SETTINGS_VERSION {
            return Err(format!(
                "expected format \"{SETTINGS_FORMAT}\" version {SETTINGS_VERSION}"
            ));
        }
        Ok(Self {
            ui_scale: UiScale::from_value(&file.ui_scale).unwrap_or_default(),
            theme: file
                .theme
                .as_deref()
                .and_then(ThemeId::from_key)
                .unwrap_or_default(),
            audio: audio_from_value(&file.audio),
            recent: clean_recent(&file.recent),
            pinned_parts: clean_parts(&file.pinned_parts, MAX_PINNED_PARTS),
            recent_parts: clean_parts(&file.recent_parts, MAX_RECENT_PARTS),
            signals: match file.signal_colours.as_deref() {
                Some("colour-blind") => SignalColors::ColourBlindSafe,
                _ => SignalColors::Standard,
            },
            reduce_motion: file.reduce_motion.as_bool().unwrap_or(false),
            video: VideoSettings::from_value(&file.video),
            place: None,
        })
    }

    /// The file's text.
    pub fn to_json(&self) -> String {
        let theme = self.theme.key();
        let file = SettingsFile {
            format: SETTINGS_FORMAT.into(),
            version: SETTINGS_VERSION,
            ui_scale: self.ui_scale.to_value(),
            theme: Some(theme.into()),
            audio: audio_to_value(&self.audio),
            recent: if self.recent.is_empty() {
                serde_json::Value::Null
            } else {
                self.recent.clone().into()
            },
            pinned_parts: parts_value(&self.pinned_parts),
            recent_parts: parts_value(&self.recent_parts),
            signal_colours: Some(
                match self.signals {
                    SignalColors::Standard => "standard",
                    SignalColors::ColourBlindSafe => "colour-blind",
                }
                .into(),
            ),
            reduce_motion: self.reduce_motion.into(),
            video: serde_json::to_value(self.video).unwrap_or_default(),
        };
        serde_json::to_string_pretty(&file).unwrap_or_default()
    }

    /// Put `name` first in the recent workspaces (once, by
    /// [`name_key`](crate::editor::workspace::name_key)). Changes nothing
    /// when it is first already.
    pub fn note_recent(&mut self, name: &str) {
        use crate::editor::workspace::name_key;
        let key = name_key(name);
        if self.recent.first().is_some_and(|n| name_key(n) == key) {
            return;
        }
        self.recent.retain(|n| name_key(n) != key);
        self.recent.insert(0, name.to_string());
        self.recent.truncate(MAX_RECENT);
    }

    /// Pin the part `key` to the parts bar, or unpin it; returns whether
    /// it is pinned now.
    pub fn toggle_pinned_part(&mut self, key: &str) -> bool {
        if let Some(i) = self.pinned_parts.iter().position(|k| k == key) {
            self.pinned_parts.remove(i);
            return false;
        }
        if self.pinned_parts.len() >= MAX_PINNED_PARTS {
            return false;
        }
        self.pinned_parts.push(key.to_owned());
        true
    }

    /// The part `key` was placed: first in the recent parts (once).
    /// Changes nothing when it is first already.
    pub fn note_part_used(&mut self, key: &str) {
        if self.recent_parts.first().is_some_and(|k| k == key) {
            return;
        }
        self.recent_parts.retain(|k| k != key);
        self.recent_parts.insert(0, key.to_owned());
        self.recent_parts.truncate(MAX_RECENT_PARTS);
    }

    /// Take `name` out of the recent workspaces (it was deleted).
    pub fn forget_recent(&mut self, name: &str) {
        use crate::editor::workspace::name_key;
        let key = name_key(name);
        if self.recent.iter().any(|n| name_key(n) == key) {
            self.recent.retain(|n| name_key(n) != key);
        }
    }

    /// `from` was renamed `to`: it keeps its place in the list.
    pub fn rename_recent(&mut self, from: &str, to: &str) {
        use crate::editor::workspace::name_key;
        let key = name_key(from);
        if let Some(i) = self.recent.iter().position(|n| name_key(n) == key) {
            self.recent[i] = to.to_string();
            let to_key = name_key(to);
            let mut seen = false;
            self.recent.retain(|n| {
                let same = name_key(n) == to_key;
                let keep = !same || !seen;
                seen |= same;
                keep
            });
        }
    }

    /// The file the settings are saved to, if any.
    pub fn file(&self) -> Option<&Path> {
        match &self.place {
            Some(Place::File(path)) => Some(path),
            _ => None,
        }
    }

    /// Where the settings are saved, if anywhere.
    pub fn place(&self) -> Option<&Place> {
        self.place.as_ref()
    }

    /// Write the settings to their file (atomically) or key; nothing for
    /// in-memory settings.
    pub fn save(&self) -> io::Result<()> {
        let path = match &self.place {
            None => return Ok(()),
            Some(Place::Key(key)) => {
                return kv::set(key, &self.to_json()).map_err(io::Error::other);
            }
            Some(Place::File(path)) => path,
        };
        if let Some(dir) = path.parent() {
            crate::editor::workspace::create_private_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, self.to_json())?;
        std::fs::rename(tmp, path)
    }
}

/// Keep the theme and the settings together (`T` and the day/night
/// buttons switch the theme, the Display section the settings), and save
/// the settings when they change.
pub fn persist_settings_system(mut theme: ResMut<Theme>, mut settings: ResMut<Settings>) {
    if theme.is_changed() && settings.theme != theme.id {
        settings.theme = theme.id;
    }
    if settings.is_changed() && (theme.signals, theme.id) != (settings.signals, settings.theme) {
        *theme = Theme::themed(settings.theme, settings.signals);
    }
    if settings.is_changed()
        && !settings.is_added()
        && let Err(e) = settings.save()
    {
        warn!("Cannot save the settings: {e}");
    }
}

/// Put the window in the mode and present mode the video settings ask
/// for, at start-up and whenever they change (native builds; in a browser
/// the canvas follows the page).
pub fn apply_video_settings_system(
    settings: Res<Settings>,
    mut windows: Query<&mut Window, With<bevy::window::PrimaryWindow>>,
) {
    if cfg!(target_arch = "wasm32") || !settings.is_changed() {
        return;
    }
    let video = settings.video;
    for mut window in &mut windows {
        let mode = video.window_mode();
        if window.mode != mode {
            window.mode = mode;
        }
        let present = video.present_mode();
        if window.present_mode != present {
            window.present_mode = present;
        }
    }
}

/// `F11` (and `Alt+Enter`) switch fullscreen, kept in the settings
/// (native builds).
pub fn fullscreen_key_system(keys: Res<ButtonInput<KeyCode>>, mut settings: ResMut<Settings>) {
    if cfg!(target_arch = "wasm32") {
        return;
    }
    if fullscreen_shortcut(&keys) {
        settings.video.fullscreen = !settings.video.fullscreen;
    }
}

/// Whether `F11` or `Alt+Enter` was pressed this frame.
pub fn fullscreen_shortcut(keys: &ButtonInput<KeyCode>) -> bool {
    let alt = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    keys.just_pressed(KeyCode::F11) || (alt && keys.just_pressed(KeyCode::Enter))
}

/// Loads the player's settings (unless a [`Settings`] resource is already
/// there, e.g. in-memory settings for a tool), applies the saved theme,
/// and saves the settings on change.
pub struct SettingsPlugin;

impl Plugin for SettingsPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<Settings>() {
            app.insert_resource(Settings::for_player());
        }
        let settings = app.world().resource::<Settings>();
        app.insert_resource(Theme::themed(settings.theme, settings.signals))
            .add_systems(
                Update,
                (
                    fullscreen_key_system.run_if(resource_exists::<ButtonInput<KeyCode>>),
                    apply_video_settings_system,
                    persist_settings_system,
                )
                    .chain(),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_through_json() {
        for ui_scale in UiScale::choices() {
            for theme in ThemeId::ALL {
                let s = Settings {
                    ui_scale,
                    theme,
                    audio: AudioSettings::default(),
                    recent: vec!["Adder".into(), "CPU (copy)".into()],
                    pinned_parts: vec!["kind:AND".into()],
                    recent_parts: vec!["kind:NOT".into(), "demo:adder".into()],
                    signals: SignalColors::ColourBlindSafe,
                    reduce_motion: true,
                    video: VideoSettings::default(),
                    place: None,
                };
                assert_eq!(Settings::from_json(&s.to_json()).unwrap(), s);
            }
        }
        let text = Settings::default().to_json();
        assert!(text.contains("\"ui_scale\": \"auto\""), "{text}");
    }

    #[test]
    fn sound_settings_round_trip_through_json() {
        let mut s = Settings::in_memory();
        s.audio = AudioSettings {
            volume: [0.35, 1.0, 0.0, 0.07, 0.42, 0.9],
            muted: [false, true, false, true, true, true],
            reduce: true,
            clock_ticks: false,
            speaker_floor: 0.35,
        };
        let text = s.to_json();
        assert!(text.contains("\"clock_ticks\": false"), "{text}");
        assert!(text.contains("\"master\": 35"), "{text}");
        assert!(text.contains("\"reduce_sound\": true"), "{text}");
        assert_eq!(Settings::from_json(&text).unwrap(), s);
        // Every whole percent survives exactly.
        for percent in 0..=100u8 {
            s.audio.volume = [f32::from(percent) / 100.0; Bus::COUNT];
            assert_eq!(Settings::from_json(&s.to_json()).unwrap().audio, s.audio);
        }
        // Every mute on its own.
        for bus in Bus::ALL {
            s.audio.muted = [false; Bus::COUNT];
            s.audio.muted[bus.index()] = true;
            assert_eq!(Settings::from_json(&s.to_json()).unwrap().audio, s.audio);
        }
    }

    /// A settings file written before the game had sound (no `audio`)
    /// still loads, with its scale and theme, and the default sound.
    #[test]
    fn a_settings_file_from_before_sound_still_loads() {
        let old = r#"{
  "format": "gatequest-settings",
  "version": 1,
  "ui_scale": 115,
  "theme": "night"
}"#;
        let s = Settings::from_json(old).unwrap();
        assert_eq!(s.ui_scale, UiScale::Percent(115));
        assert_eq!(s.theme, ThemeId::Night);
        assert_eq!(s.audio, AudioSettings::default());
        assert_eq!(s.audio.volume, [0.8, 1.0, 0.8, 0.6, 0.6, 0.6]);
        assert!(!s.audio.reduce && s.audio.muted == [false; Bus::COUNT]);
        assert!(s.audio.clock_ticks, "clock ticks default on");
        // Saved again, it gains the audio section and reads back the same.
        let text = s.to_json();
        assert!(text.contains("\"audio\""), "{text}");
        assert_eq!(Settings::from_json(&text).unwrap(), s);
        // From a folder, as the game loads it.
        let dir = std::env::temp_dir().join(format!("gq-settings-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(SETTINGS_FILE), old).unwrap();
        let loaded = Settings::load_in(&dir);
        assert_eq!(loaded.ui_scale, UiScale::Percent(115));
        assert_eq!(loaded.audio, AudioSettings::default());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn partial_or_odd_sound_settings_keep_the_rest() {
        let text = r#"{"format":"gatequest-settings","version":1,"theme":"night",
            "audio":{"master":250,"circuit":"loud","ambient":-3,"muted":["circuit","tuba"],
                     "reduce_sound":"yes"}}"#;
        let s = Settings::from_json(text).unwrap();
        assert_eq!(s.theme, ThemeId::Night, "the rest of the file is kept");
        let default = AudioSettings::default();
        assert_eq!(s.audio.volume(Bus::Master), 1.0, "clamped");
        assert_eq!(
            s.audio.volume(Bus::Interface),
            default.volume(Bus::Interface)
        );
        assert_eq!(s.audio.volume(Bus::Circuit), default.volume(Bus::Circuit));
        assert_eq!(s.audio.volume(Bus::Ambient), 0.0, "clamped");
        assert_eq!(s.audio.muted, [false, false, true, false, false, false]);
        assert!(!s.audio.reduce);
        assert!(
            s.audio.clock_ticks,
            "an odd or missing value keeps the default"
        );
        // Not an object at all.
        let text = r#"{"format":"gatequest-settings","version":1,"audio":[1,2]}"#;
        assert_eq!(Settings::from_json(text).unwrap().audio, default);
    }

    #[test]
    fn accessibility_settings_persist_and_default_off() {
        let s = Settings::default();
        assert_eq!(s.signals, SignalColors::Standard);
        assert!(!s.reduce_motion);
        let text = s.to_json();
        assert!(text.contains("\"signal_colours\": \"standard\""), "{text}");
        assert!(text.contains("\"reduce_motion\": false"), "{text}");
        let dir = std::env::temp_dir().join(format!("gq-settings-{}", uuid::Uuid::new_v4()));
        let mut s = Settings::load_in(&dir);
        s.signals = SignalColors::ColourBlindSafe;
        s.reduce_motion = true;
        s.save().unwrap();
        let back = Settings::load_in(&dir);
        assert_eq!(back.signals, SignalColors::ColourBlindSafe);
        assert!(back.reduce_motion);
        std::fs::remove_dir_all(&dir).unwrap();
        // Unknown values: the defaults, the rest kept.
        let text = r#"{"format":"gatequest-settings","version":1,"theme":"night",
            "signal_colours":"sepia","reduce_motion":"yes"}"#;
        let s = Settings::from_json(text).unwrap();
        assert_eq!(
            (s.signals, s.reduce_motion),
            (SignalColors::Standard, false)
        );
        assert_eq!(s.theme, ThemeId::Night);
    }

    /// The plugin starts the theme with the saved signal colours, a
    /// change of them in the settings reaches the theme, and the theme's
    /// day or night reaches the settings.
    #[test]
    fn the_theme_follows_the_settings() {
        let mut settings = Settings::in_memory();
        settings.theme = ThemeId::Night;
        settings.signals = SignalColors::ColourBlindSafe;
        let mut app = App::new();
        app.insert_resource(settings).add_plugins(SettingsPlugin);
        app.update();
        let theme = *app.world().resource::<Theme>();
        assert_eq!(
            theme,
            Theme::themed(ThemeId::Night, SignalColors::ColourBlindSafe)
        );
        app.world_mut().resource_mut::<Settings>().signals = SignalColors::Standard;
        app.update();
        assert_eq!(*app.world().resource::<Theme>(), Theme::night());
        app.world_mut().resource_mut::<Theme>().toggle();
        app.update();
        assert_eq!(app.world().resource::<Settings>().theme, ThemeId::Day);
        assert_eq!(
            app.world().resource::<Theme>().signals,
            SignalColors::Standard
        );
    }

    #[test]
    fn pinned_and_recent_parts_round_trip() {
        let mut s = Settings::in_memory();
        assert!(s.toggle_pinned_part("kind:AND"));
        assert!(s.toggle_pinned_part("demo:adder"));
        assert!(s.toggle_pinned_part("kind:NOT"));
        assert!(!s.toggle_pinned_part("demo:adder"), "unpinned");
        assert_eq!(s.pinned_parts, ["kind:AND", "kind:NOT"]);
        for key in ["kind:OR", "kind:AND", "kind:OR"] {
            s.note_part_used(key);
        }
        assert_eq!(
            s.recent_parts,
            ["kind:OR", "kind:AND"],
            "once, newest first"
        );
        for i in 0..20 {
            s.note_part_used(&format!("kind:K{i}"));
        }
        assert_eq!(s.recent_parts.len(), MAX_RECENT_PARTS);
        assert_eq!(s.recent_parts[0], "kind:K19");

        let dir = std::env::temp_dir().join(format!("gq-settings-{}", uuid::Uuid::new_v4()));
        let mut saved = Settings::load_in(&dir);
        saved.pinned_parts = s.pinned_parts.clone();
        saved.recent_parts = s.recent_parts.clone();
        saved.save().unwrap();
        let back = Settings::load_in(&dir);
        assert_eq!(back.pinned_parts, s.pinned_parts);
        assert_eq!(back.recent_parts, s.recent_parts);
        std::fs::remove_dir_all(&dir).unwrap();

        // Odd lists are cleaned up; none are left out of the file.
        let text = r#"{"format":"gatequest-settings","version":1,
            "pinned_parts":["kind:AND","kind:AND"," ",3,"kind:OR"],"recent_parts":"x"}"#;
        let s = Settings::from_json(text).unwrap();
        assert_eq!(s.pinned_parts, ["kind:AND", "kind:OR"]);
        assert!(s.recent_parts.is_empty());
        let json = Settings::default().to_json();
        assert!(!json.contains("pinned_parts") && !json.contains("recent_parts"));
    }

    #[test]
    fn recent_workspaces_are_kept_newest_first_and_persist() {
        let mut s = Settings::in_memory();
        s.note_recent("Adder");
        s.note_recent("CPU");
        s.note_recent("adder");
        assert_eq!(s.recent, ["adder", "CPU"], "once, newest first");
        for i in 0..20 {
            s.note_recent(&format!("w{i}"));
        }
        assert_eq!(s.recent.len(), MAX_RECENT);
        assert_eq!(s.recent[0], "w19");
        s.rename_recent("w18", "Renamed");
        assert_eq!(s.recent[1], "Renamed", "a rename keeps its place");
        s.rename_recent("w17", "renamed");
        assert_eq!(
            s.recent
                .iter()
                .filter(|n| n.eq_ignore_ascii_case("renamed"))
                .count(),
            1
        );
        s.forget_recent("W19");
        assert_eq!(s.recent[0], "Renamed");
        let before = s.recent.clone();
        s.note_recent("Renamed");
        assert_eq!(s.recent, before, "first already: unchanged");

        // Through the file.
        let dir = std::env::temp_dir().join(format!("gq-settings-{}", uuid::Uuid::new_v4()));
        let mut saved = Settings::load_in(&dir);
        saved.recent = s.recent.clone();
        saved.save().unwrap();
        assert_eq!(Settings::load_in(&dir).recent, s.recent);
        std::fs::remove_dir_all(&dir).unwrap();
        // Odd lists from a file are cleaned up.
        let text = r#"{"format":"gatequest-settings","version":1,
            "recent":["a","A"," ","b","c","d","e","f","g","h","i"]}"#;
        assert_eq!(
            Settings::from_json(text).unwrap().recent,
            ["a", "b", "c", "d", "e", "f", "g", "h"]
        );
        // Not a list: none, and the rest of the file is kept.
        let text = r#"{"format":"gatequest-settings","version":1,"theme":"night","recent":7}"#;
        let s = Settings::from_json(text).unwrap();
        assert!(s.recent.is_empty());
        assert_eq!(s.theme, ThemeId::Night);
        let text = r#"{"format":"gatequest-settings","version":1,"recent":["a",3,null,"b"]}"#;
        assert_eq!(Settings::from_json(text).unwrap().recent, ["a", "b"]);
        assert!(!Settings::default().to_json().contains("recent"));
    }

    #[test]
    fn video_settings_round_trip_and_default() {
        let mut s = Settings::in_memory();
        assert_eq!(
            s.video,
            VideoSettings {
                fullscreen: false,
                vsync: true
            }
        );
        s.video = VideoSettings {
            fullscreen: true,
            vsync: false,
        };
        let text = s.to_json();
        assert!(text.contains("\"fullscreen\": true"), "{text}");
        assert_eq!(Settings::from_json(&text).unwrap(), s);
        // Missing or odd values keep their defaults; the rest is kept.
        let text = r#"{"format":"gatequest-settings","version":1,"theme":"night",
            "video":{"fullscreen":true,"vsync":"off"}}"#;
        let s = Settings::from_json(text).unwrap();
        assert_eq!(s.theme, ThemeId::Night);
        assert_eq!(
            s.video,
            VideoSettings {
                fullscreen: true,
                vsync: true
            }
        );
        assert_eq!(
            s.video.window_mode(),
            bevy::window::WindowMode::BorderlessFullscreen(bevy::window::MonitorSelection::Current)
        );
        let text = r#"{"format":"gatequest-settings","version":1,"video":7}"#;
        assert_eq!(
            Settings::from_json(text).unwrap().video,
            VideoSettings::default()
        );
    }

    /// The window follows the settings, and `F11` switches fullscreen.
    #[test]
    fn the_window_follows_the_video_settings() {
        use bevy::window::{PresentMode, PrimaryWindow, WindowMode};
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<ButtonInput<KeyCode>>()
            .insert_resource(Settings::in_memory())
            .add_plugins(SettingsPlugin);
        let window = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();
        app.update();
        let get = |app: &App| {
            let w = app.world().get::<Window>(window).unwrap();
            (w.mode, w.present_mode)
        };
        assert_eq!(get(&app), (WindowMode::Windowed, PresentMode::AutoVsync));
        app.world_mut().resource_mut::<Settings>().video.vsync = false;
        app.update();
        assert_eq!(get(&app).1, PresentMode::AutoNoVsync);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::F11);
        app.update();
        assert!(app.world().resource::<Settings>().video.fullscreen);
        assert_eq!(
            get(&app).0,
            WindowMode::BorderlessFullscreen(bevy::window::MonitorSelection::Current)
        );
    }

    #[test]
    fn unknown_values_fall_back_to_the_defaults() {
        let text = r#"{"format":"gatequest-settings","version":1,"ui_scale":72,"theme":"dusk"}"#;
        assert_eq!(Settings::from_json(text).unwrap(), Settings::default());
        let text = r#"{"format":"gatequest-settings","version":1}"#;
        assert_eq!(Settings::from_json(text).unwrap(), Settings::default());
        assert!(Settings::from_json(r#"{"format":"other","version":1}"#).is_err());
        assert!(Settings::from_json("not json").is_err());
    }

    #[test]
    fn settings_save_and_load_from_a_folder() {
        let dir = std::env::temp_dir().join(format!("gq-settings-{}", uuid::Uuid::new_v4()));
        let mut s = Settings::load_in(&dir);
        assert_eq!((s.ui_scale, s.theme), (UiScale::Auto, ThemeId::Day));
        s.ui_scale = UiScale::Percent(115);
        s.theme = ThemeId::Night;
        s.save().unwrap();
        let back = Settings::load_in(&dir);
        assert_eq!((back.ui_scale, back.theme), (s.ui_scale, s.theme));
        assert_eq!(back.file(), Some(dir.join(SETTINGS_FILE).as_path()));
        std::fs::remove_dir_all(&dir).unwrap();
        // In memory: nothing is written.
        assert!(Settings::in_memory().save().is_ok());
    }

    #[test]
    fn settings_save_and_load_under_a_key() {
        // The web build's localStorage; natively a map in the process.
        let key = format!("gq-settings-test-{}", uuid::Uuid::new_v4());
        let mut s = Settings::load_key(&key);
        assert_eq!((s.ui_scale, s.theme), (UiScale::Auto, ThemeId::Day));
        assert_eq!(s.file(), None);
        s.ui_scale = UiScale::Percent(90);
        s.theme = ThemeId::Night;
        s.save().unwrap();
        let back = Settings::load_key(&key);
        assert_eq!((back.ui_scale, back.theme), (s.ui_scale, s.theme));
        assert_eq!(back.place(), Some(&Place::Key(key.clone())));
        // A damaged value gives the defaults.
        kv::set(&key, "not json").unwrap();
        assert_eq!(Settings::load_key(&key).theme, ThemeId::Day);
    }

    #[test]
    fn auto_scale_follows_the_window_size() {
        assert_eq!(auto_ui_percent(Vec2::new(1280.0, 720.0)), 100);
        assert_eq!(auto_ui_percent(Vec2::new(1600.0, 1000.0)), 100);
        assert_eq!(auto_ui_percent(Vec2::new(1920.0, 1080.0)), 115);
        assert_eq!(auto_ui_percent(Vec2::new(2560.0, 1440.0)), 130);
        // A HiDPI laptop: 2880 x 1800 physical at 2x is 1440 x 900 logical.
        assert_eq!(auto_ui_percent(Vec2::new(1440.0, 900.0)), 100);
    }

    #[test]
    fn the_effective_scale_keeps_the_hud_its_room() {
        let scale = |s, x, y| effective_ui_scale(s, Vec2::new(x, y));
        assert_eq!(scale(UiScale::Percent(130), 1280.0, 720.0), 1.0);
        assert_eq!(scale(UiScale::Percent(90), 1280.0, 720.0), 0.9);
        assert_eq!(scale(UiScale::Percent(130), 1920.0, 1080.0), 1.3);
        assert_eq!(scale(UiScale::Percent(115), 1920.0, 1080.0), 1.15);
        assert_eq!(scale(UiScale::Percent(115), 1366.0, 768.0), 1.06);
        assert_eq!(scale(UiScale::Auto, 2560.0, 1440.0), 1.3);
        for s in UiScale::choices() {
            for (x, y) in [(1280.0, 720.0), (1366.0, 768.0), (2560.0, 1440.0)] {
                let window = Vec2::new(x, y);
                let points = window / effective_ui_scale(s, window);
                assert!(
                    points.x >= MIN_UI_POINTS.x - 0.5 && points.y >= MIN_UI_POINTS.y - 0.5,
                    "{s:?} at {x}x{y}: {points}"
                );
            }
        }
    }
}
