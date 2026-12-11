//! The committed `riscv` workspace (`riscv/workspace`, built by
//! `riscv/gen/build.py`; `docs/riscv-plan.md`): it loads, and every test
//! stored in it passes. Those are the tests of each chip of the CPU and
//! of the computer, and whole programs run on the root circuit and
//! compared with the reference model (`riscv/model/rv32.py`).

use crate::editor::workspace::parse_workspace_text;
use crate::mcp::testing;

#[test]
fn the_committed_riscv_workspace_passes_its_stored_tests() {
    let text = include_str!("../../../riscv/workspace/manifest.json");
    let ws = parse_workspace_text("riscv", text).expect("the workspace loads");
    let report = testing::run_suite(&ws, None, None).expect("the suite runs");
    assert_eq!(report.failed(), 0, "{}", report.text());
    assert!(
        report.untested.is_empty(),
        "circuits without tests: {:?}",
        report.untested
    );
    // Every chip and the root: none was lost on the way into the file.
    let circuits: std::collections::HashSet<&str> =
        report.results.iter().map(|r| r.circuit.as_str()).collect();
    assert_eq!(circuits.len(), 33, "{circuits:?}");
    assert!(report.results.len() >= 63, "{}", report.text());
}

/// The loudspeaker: the C program `riscv/sw/programs/tune.c` plays eight
/// notes (`tone(hz, ms)`), and a recording of the computer running it has
/// them: each note's pitch from the spacing of the square wave's edges,
/// their timing, and the dominant frequency of the sound the game renders
/// from the same recording (what Record saves).
mod loudspeaker {
    use serde_json::Value;

    use crate::audio::analysis::metrics;
    use crate::audio::synth::SAMPLE_RATE;
    use crate::audio::wav::Pcm;
    use crate::editor::record;
    use crate::editor::workspace::parse_workspace_text;
    use crate::mcp::rig::Rig;

    /// (frequency in Hz, tone in ms, rest in ms) of `tune.c`.
    const NOTES: [u32; 8] = [659, 659, 698, 784, 784, 698, 659, 587];
    const NOTE_MS: f64 = 110.0;
    const REST_MS: f64 = 20.0;
    const TICKS_PER_MS: f64 = 1000.0;

    /// The committed workspace with `tune` in its ROM: the program's words
    /// are in the root's stored test "runs tune" (the workspace needs no
    /// other file), and go into the `rom` of `rom_port`.
    fn computer_playing_the_tune() -> Rig {
        let text = include_str!("../../../riscv/workspace/manifest.json");
        let mut doc: Value = serde_json::from_str(text).unwrap();
        let root = doc["root"].as_str().unwrap().to_string();
        let words = doc["tests"][&root]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == "runs tune")
            .expect("the root has a stored test that runs the tune")["script"]["steps"][0]["load"]
            ["data"]
            .clone();
        let rom = doc["circuits"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|c| c["name"] == "rom_port")
            .unwrap()["nodes"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|n| n["label"] == "rom")
            .unwrap();
        rom["kind"]["contents"] = words;
        let ws = parse_workspace_text("riscv", &doc.to_string()).expect("the workspace loads");
        let mut rig = Rig::of(ws).expect("the computer compiles");
        // Out of reset the way the game starts it.
        rig.set("reset", 0).unwrap();
        rig
    }

    #[test]
    fn a_c_program_plays_its_tune_at_the_real_rate() {
        let mut rig = computer_playing_the_tune();
        let sites = rig.speakers();
        assert_eq!(sites.len(), 1, "one loudspeaker");
        assert_eq!(sites[0].params.clock_hz, 1_000_000, "declared at 1 MHz");
        let ticks = 1_100_000;
        let rec = rig.record_speakers(&sites, ticks);
        assert_eq!(rec.lost, 0);

        // The square wave's rising edges, in notes (a gap longer than 10 ms
        // ends one).
        let mut notes: Vec<Vec<u64>> = Vec::new();
        let mut last = None;
        for &(_, tick, value) in &rec.events {
            if value == 0 {
                continue;
            }
            match last {
                Some(l) if tick - l < 10_000 => notes.last_mut().unwrap().push(tick),
                _ => notes.push(vec![tick]),
            }
            last = Some(tick);
        }
        assert_eq!(
            notes.len(),
            NOTES.len(),
            "eight notes: {:?}",
            notes.iter().map(Vec::len).collect::<Vec<_>>()
        );

        let first_start = notes[0][0] as f64 - 1e6 / (2.0 * f64::from(NOTES[0])) * 2.0;
        for (k, (edges, &hz)) in notes.iter().zip(&NOTES).enumerate() {
            // Pitch: the spacing of the edges is one period. The half
            // period is a whole number of ticks, within 0.2% here.
            let period = (edges[edges.len() - 1] - edges[0]) as f64 / (edges.len() - 1) as f64;
            let got = 1e6 / period;
            assert!(
                (got / f64::from(hz) - 1.0).abs() < 0.002,
                "note {k}: {got:.2} Hz for {hz} Hz"
            );
            // How long it lasts: 110 ms, to a period.
            let lasts = (edges[edges.len() - 1] - edges[0]) as f64 + period;
            assert!(
                (lasts / TICKS_PER_MS - NOTE_MS).abs() < 2.0 + period / TICKS_PER_MS,
                "note {k} lasts {} ms",
                lasts / TICKS_PER_MS
            );
            // When it starts: 130 ms after the one before, plus what the
            // program spends between them (a few hundred microseconds).
            let start = edges[0] as f64;
            let want = first_start + k as f64 * (NOTE_MS + REST_MS) * TICKS_PER_MS;
            assert!(
                start - want >= -1_000.0 && start - want < 4.0 * TICKS_PER_MS * (k as f64 + 1.0),
                "note {k} starts at {} ms, expected about {} ms",
                start / TICKS_PER_MS,
                want / TICKS_PER_MS
            );
        }

        // Rendered as Record does (a tick is a microsecond, as declared):
        // the loudest line of each note is its pitch, to a few cents.
        let clocks: Vec<f64> = sites.iter().map(|s| record::clock_of(s, 1000.0)).collect();
        let frames = record::render(&sites, &clocks, &rec, ticks);
        let rate = f64::from(SAMPLE_RATE);
        for (k, (edges, &hz)) in notes.iter().zip(&NOTES).enumerate() {
            let from = ((edges[0] as f64 / 1e6) + 0.02) * rate;
            let to = ((edges[edges.len() - 1] as f64 / 1e6) - 0.01) * rate;
            let samples: Vec<f32> = frames
                .iter()
                .step_by(2)
                .skip(from as usize)
                .take((to - from) as usize)
                .copied()
                .collect();
            let dominant = metrics::analyze(&Pcm::mono(samples, SAMPLE_RATE))
                .spectral
                .iter()
                .map(|s| s.dominant_hz)
                .nth(1)
                .unwrap();
            let cents = 1200.0 * (f64::from(dominant) / f64::from(hz)).log2();
            // The analysis has about 10 Hz bins at this length.
            assert!(
                (f64::from(dominant) - f64::from(hz)).abs() < 12.0,
                "note {k}: the sound's loudest line is {dominant} Hz for {hz} Hz ({cents:.0} cents)"
            );
        }
    }
}
