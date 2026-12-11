//! The sound report: every registered sound (and the candidates) as a
//! WAV, a picture, and a page of measurements and warnings, plus the
//! tools around it: `--bake` (write the game's files from the specs),
//! `--compare` (variants side by side) and `--site` (the audition page).
//!
//! `cargo run --example sound_report -- --help` lists the options; the
//! example is a thin wrapper around [`cli`].

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde_json::json;

use super::metrics::{Metrics, analysis_samples, analyze, note_name, warnings};
use super::plot::{COMPARE_PLOT_WIDTH, SINGLE_PLOT_WIDTH, SheetInfo, Trace, sheet};
use crate::audio::candidates::candidates;
use crate::audio::mix::AudioSettings;
use crate::audio::sounds::{Bus, SoundClass, SoundDef, SoundId, SoundSource};
use crate::audio::synth::SAMPLE_RATE;
use crate::audio::wav::{self, Pcm, WavError};

/// The folder the report goes to unless `--out` names another
/// (gitignored).
pub const DEFAULT_OUT: &str = "sound_report";

/// The game's assets folder in this checkout.
pub fn assets_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets")
}

/// How a registered sound's file stands against its spec.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetState {
    /// The file is a fresh render of the spec.
    InSync,
    /// The file is not what the spec renders now: bake again.
    Differs(String),
    /// There is no file.
    Missing,
    /// The file is a Git LFS pointer: this checkout has no LFS files.
    LfsPointer,
    /// A file-only sound, and the file reads as audio.
    FileOnly,
    /// The file cannot be read as audio.
    Unreadable(String),
    /// A candidate: it has no file.
    Candidate,
}

impl AssetState {
    pub fn describe(&self) -> String {
        match self {
            AssetState::InSync => "file in sync with the spec".into(),
            AssetState::Differs(why) => format!("FILE DIFFERS FROM THE SPEC ({why}): bake again"),
            AssetState::Missing => "FILE MISSING: bake".into(),
            AssetState::LfsPointer => "file is a Git LFS pointer here (not checked)".into(),
            AssetState::FileOnly => "file only (no spec)".into(),
            AssetState::Unreadable(why) => format!("FILE UNREADABLE: {why}"),
            AssetState::Candidate => "candidate (no file)".into(),
        }
    }

    /// Something to fix before committing.
    pub fn is_fault(&self) -> bool {
        matches!(
            self,
            AssetState::Differs(_) | AssetState::Missing | AssetState::Unreadable(_)
        )
    }
}

/// The bytes of the file a sound bakes to: 16-bit PCM of the render
/// (mono for a spec, stereo for a bed's preview).
pub fn baked_bytes(rendered: &Pcm) -> Vec<u8> {
    wav::encode_pcm16(&rendered.samples, rendered.channels, rendered.sample_rate)
}

/// Compare a file's bytes with a fresh render. The same within one step
/// of the 16-bit scale counts as the same: `sin` and `exp` may differ in
/// their last bit between platforms, which can move a sample that sits on
/// a rounding edge.
pub fn compare_with_render(file: &[u8], rendered: &Pcm) -> AssetState {
    let pcm = match wav::decode(file) {
        Ok(pcm) => pcm,
        Err(WavError::LfsPointer) => return AssetState::LfsPointer,
        Err(e) => return AssetState::Unreadable(e.to_string()),
    };
    if pcm.channels != rendered.channels || pcm.sample_rate != rendered.sample_rate {
        return AssetState::Differs(format!(
            "{} channel(s) at {} Hz, the spec renders {} at {} Hz",
            pcm.channels, pcm.sample_rate, rendered.channels, rendered.sample_rate
        ));
    }
    if pcm.samples.len() != rendered.samples.len() {
        return AssetState::Differs(format!(
            "{} frames, the spec renders {}",
            pcm.frames(),
            rendered.frames()
        ));
    }
    let off = pcm
        .samples
        .iter()
        .zip(&rendered.samples)
        .filter(|(a, b)| (i32::from(wav::to_i16(**a)) - i32::from(wav::to_i16(**b))).abs() > 1)
        .count();
    if off > 0 {
        return AssetState::Differs(format!("{off} samples differ"));
    }
    AssetState::InSync
}

/// How the file of a registered sound stands, in `assets`.
pub fn asset_state(id: SoundId, def: &SoundDef, assets: &Path) -> AssetState {
    let path = assets.join(id.asset_path());
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return AssetState::Missing,
        Err(e) => return AssetState::Unreadable(e.to_string()),
    };
    match def.render() {
        Some(rendered) => compare_with_render(&bytes, &rendered),
        None => match wav::decode(&bytes) {
            Ok(_) => AssetState::FileOnly,
            Err(WavError::LfsPointer) => AssetState::LfsPointer,
            Err(e) => AssetState::Unreadable(e.to_string()),
        },
    }
}

/// Write every spec-backed sound's file under `assets`. Returns each
/// path (relative to `assets`), its size in bytes and whether the file
/// changed.
pub fn bake(assets: &Path) -> Result<Vec<(String, usize, bool)>, String> {
    let mut out = Vec::new();
    for id in SoundId::ALL {
        let def = id.def();
        let Some(rendered) = def.render() else {
            continue;
        };
        let rel = id.asset_path();
        let path = assets.join(&rel);
        let bytes = baked_bytes(&rendered);
        let changed = std::fs::read(&path).ok().as_deref() != Some(&bytes[..]);
        if changed {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            }
            std::fs::write(&path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        out.push((rel, bytes.len(), changed));
    }
    Ok(out)
}

/// A sound to report on.
#[derive(Debug, Clone)]
pub struct Item {
    /// The registered sound's name, or the candidate's (`sound.label`).
    pub name: String,
    /// The sound it is a variant of (its own name when registered).
    pub group: String,
    /// What tells a candidate from its siblings; empty when registered.
    pub label: String,
    pub class: Option<SoundClass>,
    pub bus: Option<Bus>,
    pub registered: bool,
    pub asset: AssetState,
    /// The sound as the game plays it (a spec's render, through 16 bits;
    /// for a bed, its preview).
    pub pcm: Pcm,
}

/// The render through 16 bits, as its file holds it.
fn as_played(rendered: Pcm) -> Pcm {
    Pcm {
        samples: wav::quantize16(&rendered.samples),
        ..rendered
    }
}

/// The registered sounds: a spec-backed one as its spec renders now, a
/// file-only one as its file.
pub fn registered_items(assets: &Path) -> Vec<Item> {
    SoundId::ALL
        .into_iter()
        .map(|id| {
            let def = id.def();
            let asset = asset_state(id, &def, assets);
            let pcm = match &def.source {
                SoundSource::Spec(_) | SoundSource::Bed(_) => {
                    as_played(def.render().expect("a spec or a bed renders"))
                }
                SoundSource::File => std::fs::read(assets.join(id.asset_path()))
                    .ok()
                    .and_then(|bytes| wav::decode(&bytes).ok())
                    .unwrap_or_else(|| Pcm::mono(Vec::new(), SAMPLE_RATE)),
            };
            Item {
                name: id.name().into(),
                group: id.name().into(),
                label: String::new(),
                class: Some(def.class),
                bus: Some(def.bus),
                registered: true,
                asset,
                pcm,
            }
        })
        .collect()
}

/// The candidates ([`crate::audio::candidates`]).
pub fn candidate_items() -> Vec<Item> {
    candidates()
        .into_iter()
        .map(|c| Item {
            name: c.name.into(),
            group: c.group().into(),
            label: c.label().into(),
            class: Some(c.class),
            bus: None,
            registered: false,
            asset: AssetState::Candidate,
            pcm: as_played(c.render()),
        })
        .collect()
}

/// A reported sound: the item, its measurements and its files.
#[derive(Debug, Clone)]
pub struct Entry {
    pub item: Item,
    pub metrics: Metrics,
    pub warnings: Vec<String>,
    pub sheet: SheetInfo,
    /// The gain of the sound's bus at the default settings (1 for a
    /// candidate), and the loudness with it applied.
    pub context_gain: f32,
    pub context_loudness_db: f32,
}

impl Entry {
    pub fn wav_name(&self) -> String {
        format!("{}.wav", self.item.name)
    }

    pub fn png_name(&self) -> String {
        format!("{}.png", self.item.name)
    }

    pub fn context_wav_name(&self) -> String {
        format!("{}.context.wav", self.item.name)
    }
}

/// Measure and draw an item. The picture's bytes come back beside the
/// entry.
pub fn report_item(item: Item) -> (Entry, Vec<u8>) {
    let metrics = analyze(&item.pcm);
    let mut warned = warnings(&metrics, item.class);
    if item.asset.is_fault() {
        warned.push(item.asset.describe());
    }
    let mono = analysis_samples(&item.pcm);
    let (canvas, sheet_info) = sheet(
        &[Trace {
            title: &item.name,
            samples: &mono,
            sample_rate: item.pcm.sample_rate,
        }],
        SINGLE_PLOT_WIDTH,
    );
    let context_gain = item
        .bus
        .map_or(1.0, |bus| AudioSettings::default().bus_gain(bus));
    let context_loudness_db = metrics.loudness_db + 20.0 * context_gain.max(1e-6).log10();
    (
        Entry {
            item,
            metrics,
            warnings: warned,
            sheet: sheet_info,
            context_gain,
            context_loudness_db,
        },
        canvas.to_png(),
    )
}

fn opt_ms(value: Option<f32>) -> String {
    value.map_or_else(|| "not reached".to_string(), |v| format!("{v:.1} ms"))
}

/// The rows of a sound's metrics table: (name, value).
pub fn metric_rows(e: &Entry) -> Vec<(&'static str, String)> {
    let m = &e.metrics;
    let spectral = |f: &dyn Fn(&super::metrics::Spectral) -> String| {
        m.spectral.iter().map(f).collect::<Vec<_>>().join(" / ")
    };
    let mut rows = vec![
        (
            "Length",
            format!(
                "{:.1} ms ({} frames at {} Hz, {})",
                m.seconds * 1000.0,
                m.frames,
                m.sample_rate,
                if m.channels == 1 { "mono" } else { "stereo" }
            ),
        ),
        ("Peak", format!("{:.1} dBFS", m.peak_db)),
        ("RMS", format!("{:.1} dBFS", m.rms_db)),
        (
            "Loudness (A-weighted RMS, active part)",
            format!("{:.1} dBFS", m.loudness_db),
        ),
    ];
    if let Some(class) = e.item.class {
        let t = class.target();
        rows.push((
            "Class target",
            format!(
                "{}: {:.0} dB +-{:.0}, at most {:.0} ms",
                class.name(),
                t.loudness_db,
                t.tolerance_db,
                t.max_seconds * 1000.0
            ),
        ));
    }
    rows.extend([
        (
            "Loudness in context (default bus volume)",
            format!(
                "{:.1} dBFS (bus gain {:.1} dB)",
                e.context_loudness_db,
                20.0 * e.context_gain.max(1e-6).log10()
            ),
        ),
        ("Crest factor", format!("{:.1} dB", m.crest_db)),
        (
            "Attack (10 to 90% of peak)",
            format!("{:.2} ms", m.attack_ms),
        ),
        ("Decay to -20 dB", opt_ms(m.decay_20_ms)),
        ("Decay to -60 dB", opt_ms(m.decay_60_ms)),
        ("DC offset", format!("{:+.4}", m.dc_offset)),
        (
            "First / last sample",
            format!("{:+.4} / {:+.4}", m.first_sample, m.last_sample),
        ),
        ("Clipped samples", m.clipped.to_string()),
        (
            "Zero crossings",
            format!("{:.0} per second", m.zero_crossings_per_s),
        ),
        (
            "Dominant frequency (start / middle / end)",
            spectral(&|s| format!("{:.0} Hz ({})", s.dominant_hz, note_name(s.dominant_hz))),
        ),
        (
            "Spectral centroid (start / middle / end)",
            spectral(&|s| format!("{:.0} Hz", s.centroid_hz)),
        ),
        (
            "Spectral rolloff 85% (start / middle / end)",
            spectral(&|s| format!("{:.0} Hz", s.rolloff_hz)),
        ),
        (
            "Spectral flatness (start / middle / end)",
            spectral(&|s| format!("{:.3}", s.flatness)),
        ),
        (
            "Energy above 12 kHz / below 60 Hz",
            format!(
                "{:.1}% / {:.1}%",
                e.metrics.above_12k * 100.0,
                e.metrics.below_60 * 100.0
            ),
        ),
        (
            "Picture",
            format!(
                "{} x {} px, {:.3} ms per pixel, amplitude scale +-{}",
                e.sheet.width, e.sheet.height, e.sheet.ms_per_px, e.sheet.amplitude_scale
            ),
        ),
        ("File", e.item.asset.describe()),
    ]);
    rows
}

/// `report.md`.
pub fn markdown(entries: &[Entry]) -> String {
    let mut out = String::from("# Sound report\n\n");
    out.push_str(
        "Levels are dBFS. Loudness is the A-weighted RMS over the active part of the \
         sound (not LUFS). Each picture is the waveform (blue, envelope in orange) above a \
         log-frequency spectrogram (50 Hz to 20 kHz, colour from -90 to 0 dBFS).\n\n",
    );
    out.push_str("| Sound | Class | Length | Peak | Loudness | Target | Warnings |\n");
    out.push_str("| --- | --- | ---: | ---: | ---: | ---: | ---: |\n");
    for e in entries {
        let class = e.item.class;
        let _ = writeln!(
            out,
            "| [{}](#{}) | {} | {:.0} ms | {:.1} | {:.1} | {} | {} |",
            e.item.name,
            e.item.name.replace('.', ""),
            class.map_or("-", SoundClass::name),
            e.metrics.seconds * 1000.0,
            e.metrics.peak_db,
            e.metrics.loudness_db,
            class.map_or("-".to_string(), |c| format!(
                "{:.0}",
                c.target().loudness_db
            )),
            e.warnings.len()
        );
    }
    out.push_str("\n## Class targets\n\n");
    out.push_str("| Class | Loudness | Tolerance | Longest | Kept by Reduce sound |\n");
    out.push_str("| --- | ---: | ---: | ---: | --- |\n");
    for class in SoundClass::ALL {
        let t = class.target();
        let _ = writeln!(
            out,
            "| {} | {:.0} dB | +-{:.0} dB | {:.0} ms | {} |",
            class.name(),
            t.loudness_db,
            t.tolerance_db,
            t.max_seconds * 1000.0,
            if t.essential { "yes" } else { "no" }
        );
    }
    for e in entries {
        let _ = write!(out, "\n## {}\n\n", e.item.name);
        let _ = writeln!(
            out,
            "{}{}. [{}]({}) · [{}]({})\n",
            if e.item.registered {
                "Registered sound"
            } else {
                "Candidate"
            },
            e.item
                .bus
                .map_or(String::new(), |b| format!(", {} bus", b.name())),
            e.wav_name(),
            e.wav_name(),
            e.png_name(),
            e.png_name()
        );
        let _ = writeln!(out, "![{}]({})\n", e.item.name, e.png_name());
        out.push_str("| Metric | Value |\n| --- | --- |\n");
        for (name, value) in metric_rows(e) {
            let _ = writeln!(out, "| {name} | {value} |");
        }
        if e.warnings.is_empty() {
            out.push_str("\nNo warnings.\n");
        } else {
            out.push_str("\nWarnings:\n\n");
            for w in &e.warnings {
                let _ = writeln!(out, "- {w}");
            }
        }
    }
    out
}

/// `report.json`.
pub fn json(entries: &[Entry]) -> String {
    let sounds: Vec<serde_json::Value> = entries
        .iter()
        .map(|e| {
            let m = &e.metrics;
            json!({
                "name": e.item.name,
                "group": e.item.group,
                "label": e.item.label,
                "registered": e.item.registered,
                "class": e.item.class.map(SoundClass::name),
                "bus": e.item.bus.map(Bus::name),
                "file_state": e.item.asset.describe(),
                "wav": e.wav_name(),
                "png": e.png_name(),
                "seconds": m.seconds,
                "sample_rate": m.sample_rate,
                "channels": m.channels,
                "frames": m.frames,
                "peak_db": m.peak_db,
                "rms_db": m.rms_db,
                "loudness_db": m.loudness_db,
                "loudness_weighting": "A-weighted RMS over the active part",
                "context_gain": e.context_gain,
                "context_loudness_db": e.context_loudness_db,
                "crest_db": m.crest_db,
                "attack_ms": m.attack_ms,
                "decay_20_ms": m.decay_20_ms,
                "decay_60_ms": m.decay_60_ms,
                "dc_offset": m.dc_offset,
                "first_sample": m.first_sample,
                "last_sample": m.last_sample,
                "clipped": m.clipped,
                "zero_crossings_per_s": m.zero_crossings_per_s,
                "spectral": m.spectral.iter().zip(["start", "middle", "end"]).map(|(s, part)| json!({
                    "part": part,
                    "at_s": s.at_s,
                    "dominant_hz": s.dominant_hz,
                    "note": note_name(s.dominant_hz),
                    "centroid_hz": s.centroid_hz,
                    "rolloff_hz": s.rolloff_hz,
                    "flatness": s.flatness,
                })).collect::<Vec<_>>(),
                "energy_above_12k": m.above_12k,
                "energy_below_60": m.below_60,
                "picture": {
                    "width": e.sheet.width,
                    "height": e.sheet.height,
                    "ms_per_px": e.sheet.ms_per_px,
                    "amplitude_scale": e.sheet.amplitude_scale,
                },
                "warnings": e.warnings,
            })
        })
        .collect();
    let targets: Vec<serde_json::Value> = SoundClass::ALL
        .into_iter()
        .map(|c| {
            let t = c.target();
            json!({
                "class": c.name(),
                "loudness_db": t.loudness_db,
                "tolerance_db": t.tolerance_db,
                "max_seconds": t.max_seconds,
                "essential": t.essential,
            })
        })
        .collect();
    let mut text =
        serde_json::to_string_pretty(&json!({ "class_targets": targets, "sounds": sounds }))
            .unwrap_or_default();
    text.push('\n');
    text
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

const PAGE_STYLE: &str = r#"
:root { color-scheme: light dark; --bg:#f6f7f9; --card:#ffffff; --ink:#15181d; --dim:#5b6470;
  --line:#d9dde3; --accent:#0b6bcb; --warn:#a15c00; --warnbg:#fff4df; }
@media (prefers-color-scheme: dark) { :root { --bg:#0f1216; --card:#181c22; --ink:#e8ebef;
  --dim:#98a2af; --line:#2a313a; --accent:#6db3ff; --warn:#ffc46b; --warnbg:#33290f; } }
* { box-sizing: border-box; }
body { margin:0; padding:16px; background:var(--bg); color:var(--ink);
  font:16px/1.45 system-ui, -apple-system, "Segoe UI", sans-serif; }
main { max-width:1500px; margin:0 auto; }
h1 { font-size:1.5rem; margin:0 0 4px; } h2 { font-size:1.2rem; margin:28px 0 4px; }
h3 { font-size:1.05rem; margin:0; } p { margin:6px 0; } .dim { color:var(--dim); font-size:.9rem; }
.group { margin:14px 0 0; } .group > .head { display:flex; flex-wrap:wrap; gap:8px 12px;
  align-items:center; margin-bottom:8px; }
.variants { display:grid; gap:12px; grid-template-columns:repeat(auto-fit, minmax(min(100%, 320px), 1fr)); }
.card { background:var(--card); border:1px solid var(--line); border-radius:12px; padding:12px;
  min-width:0; max-width:760px; }
.card .top { display:flex; flex-wrap:wrap; gap:8px; align-items:center; margin-bottom:8px; }
.tag { font-size:.78rem; padding:2px 8px; border-radius:999px; border:1px solid var(--line);
  color:var(--dim); white-space:nowrap; }
.tag.variant { color:var(--accent); border-color:var(--accent); font-weight:600; }
button { font:inherit; min-height:44px; padding:8px 16px; border-radius:10px; cursor:pointer;
  border:1px solid var(--accent); background:var(--accent); color:#fff; }
button.all { background:transparent; color:var(--accent); }
button.playing { outline:3px solid var(--warn); }
audio { width:100%; margin:6px 0; }
img { display:block; width:100%; height:auto; border-radius:8px; background:#10141a; }
table { width:100%; border-collapse:collapse; font-size:.86rem; margin-top:8px; }
td { padding:3px 6px 3px 0; border-top:1px solid var(--line); vertical-align:top;
  overflow-wrap:anywhere; } td:first-child { color:var(--dim); width:44%; }
details summary { cursor:pointer; color:var(--accent); margin-top:8px; }
ul.warn { margin:8px 0 0; padding:8px 8px 8px 26px; background:var(--warnbg); color:var(--warn);
  border-radius:8px; font-size:.9rem; }
.ok { color:var(--dim); font-size:.9rem; margin-top:8px; }
"#;

const PAGE_SCRIPT: &str = r#"
function play(audio, button) {
  document.querySelectorAll('audio').forEach(a => { if (a !== audio) { a.pause(); } });
  audio.currentTime = 0;
  if (button) { button.classList.add('playing');
    audio.addEventListener('ended', () => button.classList.remove('playing'), { once: true });
    audio.addEventListener('pause', () => button.classList.remove('playing'), { once: true }); }
  return audio.play();
}
document.querySelectorAll('button.one').forEach(button => {
  button.addEventListener('click', () => play(document.getElementById(button.dataset.audio), button));
});
document.querySelectorAll('button.all').forEach(button => {
  button.addEventListener('click', () => {
    const cards = Array.from(button.closest('[data-playgroup]').querySelectorAll('.card'));
    let i = 0;
    const next = () => {
      if (i >= cards.length) { return; }
      const card = cards[i++];
      const audio = card.querySelector('audio');
      card.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
      audio.addEventListener('ended', () => setTimeout(next, 350), { once: true });
      play(audio, card.querySelector('button.one')).catch(() => {});
    };
    next();
  });
});
"#;

/// `index.html`: the audition page. Self-contained (inline style and
/// script, relative links to the WAV and PNG files beside it), so it
/// works from any folder or sub-path, and offline.
pub fn html(entries: &[Entry]) -> String {
    let mut out = String::from(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>GateQuest sounds</title>\n<style>",
    );
    out.push_str(PAGE_STYLE);
    out.push_str("</style>\n</head>\n<body>\n<main>\n<h1>GateQuest sounds</h1>\n");
    let registered = entries.iter().filter(|e| e.item.registered).count();
    let _ = writeln!(
        out,
        "<p class=\"dim\">{} registered, {} candidate(s). Levels in dBFS; loudness is the \
         A-weighted RMS of the active part. Pictures: waveform (blue, envelope orange) above a \
         log-frequency spectrogram, 50 Hz to 20 kHz, -90 to 0 dBFS. \
         <a href=\"report.md\">report.md</a> · <a href=\"report.json\">report.json</a></p>",
        registered,
        entries.len() - registered
    );
    let mut audio_id = 0;
    for class in SoundClass::ALL.map(Some).into_iter().chain([None]) {
        let of_class: Vec<&Entry> = entries.iter().filter(|e| e.item.class == class).collect();
        if of_class.is_empty() {
            continue;
        }
        let _ = writeln!(out, "<section data-playgroup>");
        match class {
            Some(class) => {
                let t = class.target();
                let _ = writeln!(
                    out,
                    "<div class=\"group\"><div class=\"head\"><h2>{}</h2>\
                     <button class=\"all\">Play all in group</button></div>\
                     <p class=\"dim\">Target {:.0} dB (+-{:.0}), at most {:.0} ms{}.</p></div>",
                    class.name(),
                    t.loudness_db,
                    t.tolerance_db,
                    t.max_seconds * 1000.0,
                    if t.essential {
                        ", kept by Reduce sound"
                    } else {
                        ""
                    }
                );
            }
            None => out.push_str(
                "<div class=\"group\"><div class=\"head\"><h2>unclassed</h2>\
                 <button class=\"all\">Play all in group</button></div></div>\n",
            ),
        }
        // The variants of one sound, side by side, in the order met.
        let mut groups: Vec<&str> = Vec::new();
        for e in &of_class {
            if !groups.contains(&e.item.group.as_str()) {
                groups.push(&e.item.group);
            }
        }
        for group in groups {
            let members: Vec<&&Entry> = of_class.iter().filter(|e| e.item.group == group).collect();
            let _ = writeln!(out, "<div class=\"group\" data-playgroup>");
            if members.len() > 1 {
                let _ = writeln!(
                    out,
                    "<div class=\"head\"><h3>{} · {} variants</h3>\
                     <button class=\"all\">Play variants in turn</button></div>",
                    escape(group),
                    members.len()
                );
            }
            out.push_str("<div class=\"variants\">\n");
            for e in members {
                audio_id += 1;
                let variant = if e.item.registered {
                    "in the game".to_string()
                } else {
                    format!("candidate: {}", e.item.label)
                };
                let _ = writeln!(
                    out,
                    "<article class=\"card\" id=\"{name}\">\n<div class=\"top\">\
                     <button class=\"one\" data-audio=\"a{audio_id}\" aria-label=\"Play {name}\">&#9654; Play</button>\
                     <h3>{name}</h3><span class=\"tag variant\">{variant}</span>{bus}\
                     <span class=\"tag\">{ms:.0} ms</span><span class=\"tag\">{loud:.1} dB</span></div>\n\
                     <audio id=\"a{audio_id}\" controls preload=\"auto\" src=\"{wav}\"></audio>\n\
                     <a href=\"{png}\"><img src=\"{png}\" width=\"{w}\" height=\"{h}\" loading=\"lazy\" \
                     alt=\"Waveform and spectrogram of {name}\"></a>",
                    name = escape(&e.item.name),
                    variant = escape(&variant),
                    bus = e.item.bus.map_or(String::new(), |b| format!(
                        "<span class=\"tag\">{} bus</span>",
                        b.name()
                    )),
                    ms = e.metrics.seconds * 1000.0,
                    loud = e.metrics.loudness_db,
                    wav = escape(&e.wav_name()),
                    png = escape(&e.png_name()),
                    w = e.sheet.width,
                    h = e.sheet.height,
                );
                if e.warnings.is_empty() {
                    out.push_str("<div class=\"ok\">No warnings.</div>\n");
                } else {
                    out.push_str("<ul class=\"warn\">");
                    for w in &e.warnings {
                        let _ = write!(out, "<li>{}</li>", escape(w));
                    }
                    out.push_str("</ul>\n");
                }
                out.push_str("<details><summary>Measurements</summary><table>");
                for (name, value) in metric_rows(e) {
                    let _ = write!(
                        out,
                        "<tr><td>{}</td><td>{}</td></tr>",
                        escape(name),
                        escape(&value)
                    );
                }
                out.push_str("</table></details>\n</article>\n");
            }
            out.push_str("</div>\n</div>\n");
        }
        out.push_str("</section>\n");
    }
    out.push_str("</main>\n<script>");
    out.push_str(PAGE_SCRIPT);
    out.push_str("</script>\n</body>\n</html>\n");
    out
}

/// The comparison of `entries`: one picture on shared scales, and a
/// table with a column per sound.
pub fn compare(entries: &[Entry]) -> (Vec<u8>, String) {
    let monos: Vec<Vec<f32>> = entries
        .iter()
        .map(|e| analysis_samples(&e.item.pcm))
        .collect();
    let traces: Vec<Trace<'_>> = entries
        .iter()
        .zip(&monos)
        .map(|(e, mono)| Trace {
            title: &e.item.name,
            samples: mono,
            sample_rate: e.item.pcm.sample_rate,
        })
        .collect();
    let (canvas, info) = sheet(&traces, COMPARE_PLOT_WIDTH);
    let mut table = String::from("# Comparison\n\n![comparison](compare.png)\n\n");
    let _ = writeln!(
        table,
        "All on one time scale ({:.3} ms per pixel) and one amplitude scale (+-{}).\n",
        info.ms_per_px, info.amplitude_scale
    );
    table.push_str("| Metric |");
    for e in entries {
        let _ = write!(table, " {} |", e.item.name);
    }
    table.push_str("\n| --- |");
    for _ in entries {
        table.push_str(" --- |");
    }
    table.push('\n');
    let rows: Vec<Vec<(&str, String)>> = entries.iter().map(metric_rows).collect();
    // Rows every sound has (the class target is absent without a class).
    for (name, _) in &rows[0] {
        if *name == "Picture" || !rows.iter().all(|r| r.iter().any(|(n, _)| n == name)) {
            continue;
        }
        let _ = write!(table, "| {name} |");
        for r in &rows {
            let value = r.iter().find(|(n, _)| n == name).map_or("", |(_, v)| v);
            let _ = write!(table, " {value} |");
        }
        table.push('\n');
    }
    table.push_str("| Warnings |");
    for e in entries {
        let _ = write!(
            table,
            " {} |",
            if e.warnings.is_empty() {
                "none".to_string()
            } else {
                e.warnings.join("; ")
            }
        );
    }
    table.push('\n');
    (canvas.to_png(), table)
}

/// What the tool was asked to do.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Options {
    pub out: Option<PathBuf>,
    pub site: Option<PathBuf>,
    pub assets: Option<PathBuf>,
    pub only: Option<Vec<String>>,
    pub compare: Option<Vec<String>>,
    pub candidates: bool,
    pub context: bool,
    pub bake: bool,
    pub check: bool,
    pub help: bool,
}

pub const USAGE: &str = "\
cargo run --example sound_report -- [options]

Renders every registered sound and writes, per sound, <name>.wav (16-bit PCM,
what the game plays), <name>.png (waveform and spectrogram) and an entry in
report.md, report.json and index.html (the audition page).

  --out <dir>          where to write (default: sound_report/, gitignored)
  --only <id,...>      only these sounds (registered or candidate names)
  --candidates         also the candidate specs (src/audio/candidates.rs)
  --context            also <name>.context.wav: the sound at its bus's default volume
  --compare <a,b,...>  also compare.png and compare.md: these sounds side by side
  --site <dir>         the audition page for publishing: the same as
                       --out <dir> --candidates; prints the folder
  --bake               write the game's files (assets/audio/<class>/<name>.wav)
                       from the specs, then report
  --check              fail if a file is missing or differs from its spec
  --assets <dir>       the assets folder (default: this checkout's)
  --help
";

fn list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// Read the command line (without the program's name).
pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut o = Options::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match arg.as_str() {
            "--out" => o.out = Some(value("--out")?.into()),
            "--site" => o.site = Some(value("--site")?.into()),
            "--assets" => o.assets = Some(value("--assets")?.into()),
            "--only" => o.only = Some(list(&value("--only")?)),
            "--compare" => o.compare = Some(list(&value("--compare")?)),
            "--candidates" => o.candidates = true,
            "--context" => o.context = true,
            "--bake" => o.bake = true,
            "--check" => o.check = true,
            "--help" | "-h" => o.help = true,
            other => return Err(format!("unknown option {other}")),
        }
    }
    if o.out.is_some() && o.site.is_some() {
        return Err("--out and --site are two names for the output folder: give one".into());
    }
    Ok(o)
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// What a run did.
#[derive(Debug, Clone, Default)]
pub struct Summary {
    pub out: PathBuf,
    pub entries: Vec<Entry>,
    /// The baked files: path, bytes, changed.
    pub baked: Vec<(String, usize, bool)>,
    pub compared: bool,
}

/// Run the tool.
pub fn run(options: &Options) -> Result<Summary, String> {
    let assets = options.assets.clone().unwrap_or_else(assets_dir);
    let baked = if options.bake {
        bake(&assets)?
    } else {
        Vec::new()
    };
    let registered = registered_items(&assets);
    let candidate = candidate_items();
    let known: Vec<&Item> = registered.iter().chain(&candidate).collect();
    for name in options.only.iter().chain(&options.compare).flatten() {
        if !known.iter().any(|i| &i.name == name) {
            let names: Vec<&str> = known.iter().map(|i| i.name.as_str()).collect();
            return Err(format!(
                "no sound named {name}; there are: {}",
                names.join(", ")
            ));
        }
    }
    let with_candidates = options.candidates || options.site.is_some();
    let wanted = |item: &Item| match &options.only {
        Some(only) => only.contains(&item.name),
        None => item.registered || with_candidates,
    };
    let out = options
        .site
        .clone()
        .or_else(|| options.out.clone())
        .unwrap_or_else(|| PathBuf::from(DEFAULT_OUT));
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut entries = Vec::new();
    for item in known.iter().filter(|i| wanted(i)) {
        let (entry, png) = report_item((*item).clone());
        let pcm = &entry.item.pcm;
        write(
            &out.join(entry.wav_name()),
            &wav::encode_pcm16(&pcm.samples, pcm.channels, pcm.sample_rate),
        )?;
        write(&out.join(entry.png_name()), &png)?;
        if options.context {
            let scaled: Vec<f32> = pcm.samples.iter().map(|s| s * entry.context_gain).collect();
            write(
                &out.join(entry.context_wav_name()),
                &wav::encode_pcm16(&scaled, pcm.channels, pcm.sample_rate),
            )?;
        }
        entries.push(entry);
    }
    write(&out.join("report.md"), markdown(&entries).as_bytes())?;
    write(&out.join("report.json"), json(&entries).as_bytes())?;
    write(&out.join("index.html"), html(&entries).as_bytes())?;
    let mut compared = false;
    if let Some(names) = &options.compare {
        let chosen: Vec<Entry> = names
            .iter()
            .filter_map(|name| known.iter().find(|i| &i.name == name))
            .map(|item| report_item((*item).clone()).0)
            .collect();
        if chosen.len() < 2 {
            return Err("--compare needs at least two sounds".into());
        }
        let (png, table) = compare(&chosen);
        write(&out.join("compare.png"), &png)?;
        write(&out.join("compare.md"), table.as_bytes())?;
        compared = true;
    }
    if options.check {
        let faults: Vec<String> = registered
            .iter()
            .filter(|i| i.asset.is_fault())
            .map(|i| format!("{}: {}", i.name, i.asset.describe()))
            .collect();
        if !faults.is_empty() {
            return Err(faults.join("\n"));
        }
    }
    Ok(Summary {
        out,
        entries,
        baked,
        compared,
    })
}

/// The command line: run, print what was done, and return the exit code.
pub fn cli(args: &[String]) -> i32 {
    let options = match parse_args(args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}\n\n{USAGE}");
            return 2;
        }
    };
    if options.help {
        println!("{USAGE}");
        return 0;
    }
    match run(&options) {
        Ok(summary) => {
            for (path, bytes, changed) in &summary.baked {
                println!(
                    "baked assets/{path} ({bytes} bytes{})",
                    if *changed { "" } else { ", unchanged" }
                );
            }
            for e in &summary.entries {
                println!(
                    "{:<22} {:>6.0} ms  peak {:>6.1} dB  loudness {:>6.1} dB  {} warning(s)  [{}]",
                    e.item.name,
                    e.metrics.seconds * 1000.0,
                    e.metrics.peak_db,
                    e.metrics.loudness_db,
                    e.warnings.len(),
                    e.item.asset.describe()
                );
                for w in &e.warnings {
                    println!("    ! {w}");
                }
            }
            if summary.compared {
                println!("compared: {}", summary.out.join("compare.md").display());
            }
            let shown = std::fs::canonicalize(&summary.out).unwrap_or(summary.out);
            println!("{}", shown.display());
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::analysis::png;

    fn temp_dir(what: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gq-{what}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn args(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn the_command_line_is_read() {
        let o = parse_args(&args(
            "--only ui_click,error --out x --context --candidates",
        ))
        .unwrap();
        assert_eq!(
            o.only,
            Some(vec!["ui_click".to_string(), "error".to_string()])
        );
        assert_eq!(o.out, Some(PathBuf::from("x")));
        assert!(o.context && o.candidates && !o.bake && !o.check);
        let o = parse_args(&args("--compare a,b --site s --bake --check")).unwrap();
        assert_eq!(o.compare.unwrap().len(), 2);
        assert!(o.bake && o.check);
        assert_eq!(parse_args(&[]).unwrap(), Options::default());
        assert!(parse_args(&args("--only")).is_err());
        assert!(parse_args(&args("--frobnicate")).is_err());
        assert!(parse_args(&args("--out a --site b")).is_err());
        assert!(parse_args(&args("--help")).unwrap().help);
    }

    #[test]
    fn baking_writes_the_files_and_checking_notices_drift() {
        let assets = temp_dir("bake");
        let click = SoundId::UiClick;
        assert_eq!(
            asset_state(click, &click.def(), &assets),
            AssetState::Missing
        );
        let baked = bake(&assets).unwrap();
        assert_eq!(baked.len(), SoundId::ALL.len());
        assert!(
            baked
                .iter()
                .all(|(_, bytes, changed)| *changed && *bytes > 44)
        );
        for id in SoundId::ALL {
            assert_eq!(
                asset_state(id, &id.def(), &assets),
                AssetState::InSync,
                "{id:?}"
            );
            let bytes = std::fs::read(assets.join(id.asset_path())).unwrap();
            let pcm = wav::decode(&bytes).unwrap();
            let rendered = id.def().render().unwrap();
            let channels = if id.is_bed() { 2 } else { 1 };
            assert_eq!((pcm.channels, pcm.sample_rate), (channels, SAMPLE_RATE));
            assert_eq!(rendered.channels, channels);
            assert_eq!(pcm.samples, wav::quantize16(&rendered.samples));
        }
        // Baking again changes nothing.
        assert!(
            bake(&assets)
                .unwrap()
                .iter()
                .all(|(_, _, changed)| !changed)
        );
        // A file one step of the 16-bit scale off (another platform's
        // sin) still counts as the same; further off does not.
        let path = assets.join(click.asset_path());
        let mut bytes = std::fs::read(&path).unwrap();
        let at = 44 + 2 * 100;
        let sample = i16::from_le_bytes([bytes[at], bytes[at + 1]]);
        bytes[at..at + 2].copy_from_slice(&(sample + 1).to_le_bytes());
        std::fs::write(&path, &bytes).unwrap();
        assert_eq!(
            asset_state(click, &click.def(), &assets),
            AssetState::InSync
        );
        bytes[at..at + 2].copy_from_slice(&(sample + 9).to_le_bytes());
        std::fs::write(&path, &bytes).unwrap();
        let state = asset_state(click, &click.def(), &assets);
        assert!(
            matches!(&state, AssetState::Differs(why) if why.contains("1 samples")),
            "{state:?}"
        );
        assert!(state.is_fault());
        // Cut short.
        std::fs::write(&path, &bytes[..bytes.len() - 20]).unwrap();
        assert!(matches!(
            asset_state(click, &click.def(), &assets),
            AssetState::Differs(_)
        ));
        // An LFS pointer is not a fault: it cannot be checked here.
        std::fs::write(
            &path,
            "version https://git-lfs.github.com/spec/v1\noid sha256:0\nsize 9\n",
        )
        .unwrap();
        let state = asset_state(click, &click.def(), &assets);
        assert_eq!(state, AssetState::LfsPointer);
        assert!(!state.is_fault());
        std::fs::write(&path, "junk").unwrap();
        assert!(matches!(
            asset_state(click, &click.def(), &assets),
            AssetState::Unreadable(_)
        ));
        // --check fails on the junk and names the sound.
        let out = temp_dir("check");
        let err = run(&Options {
            out: Some(out.clone()),
            assets: Some(assets.clone()),
            check: true,
            ..Options::default()
        })
        .unwrap_err();
        assert!(err.contains("ui_click"), "{err}");
        std::fs::remove_dir_all(&assets).unwrap();
        std::fs::remove_dir_all(&out).unwrap();
    }

    #[test]
    fn a_run_writes_the_report_the_pictures_and_the_page() {
        let assets = temp_dir("assets");
        let out = temp_dir("report");
        let options = Options {
            out: Some(out.clone()),
            assets: Some(assets.clone()),
            candidates: true,
            context: true,
            bake: true,
            check: true,
            compare: Some(vec![
                "ui_click".into(),
                "ui_click.soft".into(),
                "ui_click.bright".into(),
            ]),
            ..Options::default()
        };
        let summary = run(&options).unwrap();
        let expected = SoundId::ALL.len() + candidates().len();
        assert_eq!(summary.entries.len(), expected);
        assert_eq!(summary.baked.len(), SoundId::ALL.len());
        assert!(summary.compared);
        for e in &summary.entries {
            // The WAV is the sound as played, readable back.
            let wav_bytes = std::fs::read(out.join(e.wav_name())).unwrap();
            let pcm = wav::decode(&wav_bytes).unwrap();
            assert_eq!(pcm, e.item.pcm, "{}", e.item.name);
            // The picture is a PNG of the stated size.
            let info = png::inspect(&std::fs::read(out.join(e.png_name())).unwrap()).unwrap();
            assert_eq!(
                (info.width as usize, info.height as usize),
                (e.sheet.width, e.sheet.height)
            );
            assert!(e.sheet.ms_per_px > 0.0);
            // The context render is the sound scaled by its bus.
            let context = wav::decode(&std::fs::read(out.join(e.context_wav_name())).unwrap());
            let context = context.unwrap();
            let peak = |p: &Pcm| p.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!((peak(&context) - peak(&pcm) * e.context_gain).abs() < 1e-3);
            if e.item.registered {
                assert_eq!(e.item.asset, AssetState::InSync);
                assert!(e.context_gain < 1.0, "the default master is below full");
            } else {
                assert_eq!(e.context_gain, 1.0);
            }
        }
        let md = std::fs::read_to_string(out.join("report.md")).unwrap();
        let page = std::fs::read_to_string(out.join("index.html")).unwrap();
        let data: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(out.join("report.json")).unwrap())
                .unwrap();
        assert_eq!(data["sounds"].as_array().unwrap().len(), expected);
        assert_eq!(
            data["class_targets"].as_array().unwrap().len(),
            SoundClass::ALL.len()
        );
        let first = &data["sounds"][0];
        assert_eq!(first["name"], "ui_click");
        assert_eq!(first["sample_rate"], 44_100);
        for key in [
            "peak_db",
            "rms_db",
            "loudness_db",
            "crest_db",
            "attack_ms",
            "dc_offset",
            "first_sample",
            "last_sample",
            "clipped",
            "zero_crossings_per_s",
            "energy_above_12k",
            "energy_below_60",
        ] {
            assert!(first[key].is_number(), "{key}");
        }
        assert_eq!(first["spectral"].as_array().unwrap().len(), 3);
        assert!(first["spectral"][0]["note"].is_string());
        assert!(first["picture"]["ms_per_px"].is_number());
        for e in &summary.entries {
            assert!(md.contains(&format!("## {}", e.item.name)));
            assert!(page.contains(&format!("src=\"{}\"", e.wav_name())));
            assert!(page.contains(&format!("src=\"{}\"", e.png_name())));
        }
        assert!(md.contains("ms per pixel") && md.contains("## Class targets"));
        // The page: nothing fetched from elsewhere, relative links only,
        // a play button per sound, play-all, and the variants together.
        assert!(!page.contains("http://") && !page.contains("https://"));
        assert!(!page.contains("src=\"/") && !page.contains("href=\"/"));
        assert_eq!(page.matches("class=\"one\"").count(), expected);
        assert!(page.contains("Play all in group"));
        assert!(page.contains("ui_click · 3 variants"));
        assert!(page.contains("candidate: soft") && page.contains("in the game"));
        assert!(page.contains("prefers-color-scheme: dark"));
        assert!(page.contains("width=device-width"));
        // The comparison.
        let compare_png = png::inspect(&std::fs::read(out.join("compare.png")).unwrap()).unwrap();
        assert!(compare_png.width > 1400);
        let table = std::fs::read_to_string(out.join("compare.md")).unwrap();
        assert!(table.contains("| Metric | ui_click | ui_click.soft | ui_click.bright |"));
        assert!(table.contains("| Peak |") && table.contains("| Warnings |"));
        // The same run again writes the same bytes.
        let again = temp_dir("report2");
        run(&Options {
            out: Some(again.clone()),
            ..options.clone()
        })
        .unwrap();
        for name in [
            "report.md",
            "report.json",
            "index.html",
            "compare.png",
            "ui_click.png",
            "error.wav",
        ] {
            assert_eq!(
                std::fs::read(out.join(name)).unwrap(),
                std::fs::read(again.join(name)).unwrap(),
                "{name}"
            );
        }
        // --only narrows; an unknown name is an error that lists them.
        let only = run(&Options {
            out: Some(again.clone()),
            assets: Some(assets.clone()),
            only: Some(vec!["error".into(), "ui_click.soft".into()]),
            ..Options::default()
        })
        .unwrap();
        let names: Vec<_> = only.entries.iter().map(|e| e.item.name.as_str()).collect();
        assert_eq!(names, ["error", "ui_click.soft"]);
        let err = run(&Options {
            out: Some(again.clone()),
            only: Some(vec!["tuba".into()]),
            ..Options::default()
        })
        .unwrap_err();
        assert!(
            err.contains("tuba") && err.contains("ui_click.soft"),
            "{err}"
        );
        for dir in [assets, out, again] {
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    /// The placeholder sounds are clean by the report's own rules: no
    /// clipping, no clicks, in their class's length and loudness.
    #[test]
    fn the_registered_sounds_raise_no_warnings() {
        for id in SoundId::ALL {
            let def = id.def();
            let Some(rendered) = def.render() else {
                continue;
            };
            let metrics = analyze(&as_played(rendered));
            let warned = warnings(&metrics, Some(def.class));
            assert!(warned.is_empty(), "{}: {warned:?}", id.name());
        }
    }
}
