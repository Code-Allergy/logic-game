//! Reviewing sounds without hearing them: the measurements
//! ([`metrics`]), the pictures ([`plot`], written as PNG by [`png`], with
//! spectra from [`fft`]) and the report that puts them together
//! ([`report`]; `cargo run --example sound_report`). See "Auditioning and
//! reviewing sounds" in `docs/audio.md`.

pub mod fft;
pub mod metrics;
pub mod plot;
pub mod png;
pub mod report;
