//! [`SimActivity`]: what the simulation did this frame, for the systems
//! that will make the circuit's sounds.
//!
//! # The contract
//!
//! * One summary per frame. [`sim_activity_system`] writes it in
//!   `PreUpdate`, after the bridge has projected the frame's probes
//!   (`project_probes_system`); read it in `Update` or later.
//! * A circuit sound is driven from this summary, so at most once per
//!   frame however many ticks ran: at 1 MHz a frame holds about 16 000
//!   ticks, and a sound per tick would be noise (and 16 000 messages).
//!   Turn `ticks` and `signals_changed` into a rate or a level (how busy,
//!   how fast), not into one sound each.
//! * It reads only what the bridge already keeps on the UI side: the
//!   run/pause state and the tick counter (an atomic load on the threaded
//!   engine). It adds no work to the engine thread.
//! * `tick_rate` is the rate the simulation was asked to run at (`None`:
//!   unlimited). The clock's ticks ([`super::clock`]) follow it, not the
//!   frame's tick count: a frame holds 0 or 1 ticks at 10 Hz, and a rate
//!   read from that would stutter.
//! * `signals_changed` is a placeholder, always 0 today. The work that
//!   adds circuit sounds fills it (from the probe frames the bridge
//!   already receives, or a counter the engine publishes with them); the
//!   field is here so the readers' signature does not change then.
//! * Without a simulation (no `SimBridge`: the title menu of a tool, a
//!   test) the summary is the default: paused, nothing advanced.

use bevy::prelude::*;

use crate::sim::SimBridge;

/// The simulation's activity during the last frame.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Default)]
pub struct SimActivity {
    /// The simulation is running (not paused). Ticks can still advance
    /// while paused: a single step.
    pub running: bool,
    /// Ticks advanced since the previous frame's summary. 0 on the frame
    /// the counter went back (a reset, a new circuit).
    pub ticks: u64,
    /// The engine's tick counter as of this frame.
    pub tick_count: u64,
    /// The counter went back this frame: the simulation was reset or
    /// replaced.
    pub restarted: bool,
    /// The tick rate the simulation is asked to run at, in Hz; `None`
    /// when it runs unlimited (or there is no simulation).
    pub tick_rate: Option<f64>,
    /// Signals that changed during the frame. A placeholder: always 0
    /// until the circuit sounds are added (see the module's contract).
    pub signals_changed: u32,
}

impl SimActivity {
    /// The summary that follows `self` when the tick counter reads
    /// `tick_count`.
    pub fn advance(self, running: bool, tick_count: u64, tick_rate: Option<f64>) -> Self {
        Self {
            running,
            ticks: tick_count.saturating_sub(self.tick_count),
            tick_count,
            restarted: tick_count < self.tick_count,
            tick_rate,
            signals_changed: 0,
        }
    }

    /// Something happened this frame.
    pub fn is_active(&self) -> bool {
        self.ticks > 0 || self.signals_changed > 0
    }
}

/// Write the frame's [`SimActivity`].
pub fn sim_activity_system(bridge: Option<Res<SimBridge>>, mut activity: ResMut<SimActivity>) {
    let next = match bridge {
        Some(bridge) => {
            activity.advance(bridge.is_running(), bridge.tick_count(), bridge.tick_rate())
        }
        None => SimActivity::default(),
    };
    activity.set_if_neq(next);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_summary_counts_the_ticks_since_the_last_one() {
        let a = SimActivity::default();
        assert!(!a.is_active());
        let b = a.advance(true, 1600, Some(1e6));
        assert_eq!((b.running, b.ticks, b.tick_count), (true, 1600, 1600));
        assert!(b.is_active() && !b.restarted);
        let c = b.advance(true, 1600, Some(1e6));
        assert_eq!(c.ticks, 0);
        assert!(!c.is_active());
        // A step while paused.
        let d = c.advance(false, 1601, Some(10.0));
        assert_eq!((d.running, d.ticks), (false, 1));
        // A reset: the counter goes back; no ticks, and it says so.
        let e = d.advance(false, 0, None);
        assert_eq!((e.ticks, e.tick_count, e.restarted), (0, 0, true));
        assert_eq!(e.signals_changed, 0);
        assert_eq!(
            (b.tick_rate, d.tick_rate, e.tick_rate),
            (Some(1e6), Some(10.0), None)
        );
    }
}
