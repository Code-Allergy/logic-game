//! The challenge track: the build-it challenges in manifest order, from
//! the first lesson to the display at the end of the beginner road, and
//! what the player should do next.
//!
//! The track only suggests an order today ([`LOCK_POLICY`] is
//! [`LockPolicy::None`]): every challenge can be opened, "Next" names the
//! first one neither done nor skipped, and the road's pin stands on its
//! stop. Locking is one switch: with [`LockPolicy::Soft`] a challenge is
//! locked until every one before it is done or skipped, and opening a
//! locked one first skips those ("skip ahead"); with [`LockPolicy::Hard`]
//! the ones before must be done, and a locked one does not open.
//!
//! Everything here is a pure function of the ids in track order and the
//! [`DemoProgress`] record, so it is tested without an app.

use crate::sim::DemoCatalog;
use crate::sim::challenges::Challenge;

use super::progress::DemoProgress;

/// The ids of the catalog's challenges in track order (manifest order).
pub fn ids(catalog: &DemoCatalog) -> Vec<&str> {
    catalog.challenges.iter().map(|c| c.id.as_str()).collect()
}

/// The catalog's next challenge for the player ([`next_challenge`]).
pub fn next_in<'a>(catalog: &'a DemoCatalog, progress: &DemoProgress) -> Option<&'a Challenge> {
    next_challenge(&ids(catalog), progress).and_then(|id| catalog.challenge(id))
}

/// The catalog's challenge to go to after `current` ([`next_after`]).
pub fn next_in_after<'a>(
    catalog: &'a DemoCatalog,
    current: &str,
    progress: &DemoProgress,
) -> Option<&'a Challenge> {
    next_after(&ids(catalog), current, progress).and_then(|id| catalog.challenge(id))
}

/// How the track gates the challenges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockPolicy {
    /// Every challenge is open; the order is a suggestion.
    None,
    /// Locked until every earlier challenge is done or skipped; opening a
    /// locked one skips the earlier ones still to do.
    Soft,
    /// Locked until every earlier challenge is done.
    Hard,
}

/// The policy the game uses.
pub const LOCK_POLICY: LockPolicy = LockPolicy::None;

/// Where a challenge stands for the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChallengeState {
    /// Its check passed.
    Done,
    /// The player skipped it (and has not passed it since).
    Skipped,
    /// It can be opened.
    Open,
    /// An earlier challenge comes first (never under [`LockPolicy::None`]).
    Locked,
}

/// The state of the challenge at `index` of `track`.
pub fn state(
    track: &[&str],
    index: usize,
    progress: &DemoProgress,
    policy: LockPolicy,
) -> ChallengeState {
    let id = track[index];
    if progress.is_completed(id) {
        return ChallengeState::Done;
    }
    if progress.is_skipped(id) {
        return ChallengeState::Skipped;
    }
    let before = &track[..index];
    let unlocked = match policy {
        LockPolicy::None => true,
        LockPolicy::Soft => before
            .iter()
            .all(|id| progress.is_completed(id) || progress.is_skipped(id)),
        LockPolicy::Hard => before.iter().all(|id| progress.is_completed(id)),
    };
    if unlocked {
        ChallengeState::Open
    } else {
        ChallengeState::Locked
    }
}

/// The challenge to suggest: the first in track order neither done nor
/// skipped; `None` once the track is finished (each done or skipped).
pub fn next_challenge<'a>(track: &[&'a str], progress: &DemoProgress) -> Option<&'a str> {
    track
        .iter()
        .copied()
        .find(|id| !progress.is_completed(id) && !progress.is_skipped(id))
}

/// The challenge to go to after `current` (the card's "Next"): the first
/// after it neither done nor skipped, else the first such one before it;
/// `None` when no other is left.
pub fn next_after<'a>(
    track: &[&'a str],
    current: &str,
    progress: &DemoProgress,
) -> Option<&'a str> {
    let start = track
        .iter()
        .position(|id| *id == current)
        .map_or(0, |i| i + 1);
    let todo = |id: &&str| *id != current && !progress.is_completed(id) && !progress.is_skipped(id);
    track[start..]
        .iter()
        .chain(&track[..start])
        .copied()
        .find(todo)
}

/// Whether the track is finished: every challenge done or skipped.
pub fn finished(track: &[&str], progress: &DemoProgress) -> bool {
    next_challenge(track, progress).is_none()
}

/// What opening the challenge at `index` does under `policy`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenOutcome {
    /// It opens.
    Open,
    /// It opens once the player agrees to skip these earlier ones.
    SkipAhead(Vec<String>),
    /// It stays shut until these earlier ones are done.
    Refused(Vec<String>),
}

/// What opening the challenge at `index` of `track` does.
pub fn open_outcome(
    track: &[&str],
    index: usize,
    progress: &DemoProgress,
    policy: LockPolicy,
) -> OpenOutcome {
    if state(track, index, progress, policy) != ChallengeState::Locked {
        return OpenOutcome::Open;
    }
    let todo = |skips_count: bool| -> Vec<String> {
        track[..index]
            .iter()
            .filter(|id| !progress.is_completed(id) && !(skips_count && progress.is_skipped(id)))
            .map(|id| id.to_string())
            .collect()
    };
    match policy {
        LockPolicy::None => OpenOutcome::Open,
        LockPolicy::Soft => OpenOutcome::SkipAhead(todo(true)),
        LockPolicy::Hard => OpenOutcome::Refused(todo(false)),
    }
}

/// Skip every challenge before `index` still to do (the player agreed to
/// skip ahead). Returns whether anything changed.
pub fn skip_ahead(track: &[&str], index: usize, progress: &mut DemoProgress) -> bool {
    let mut changed = false;
    for id in &track[..index] {
        changed |= progress.mark_skipped(id);
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRACK: [&str; 4] = ["lesson", "nand", "adder", "latch"];

    fn record(done: &[&str], skipped: &[&str]) -> DemoProgress {
        let mut p = DemoProgress::in_memory();
        for id in done {
            p.mark_completed(id);
        }
        for id in skipped {
            p.mark_skipped(id);
        }
        p
    }

    fn states(p: &DemoProgress, policy: LockPolicy) -> Vec<ChallengeState> {
        (0..TRACK.len())
            .map(|i| state(&TRACK, i, p, policy))
            .collect()
    }

    use ChallengeState::{Done, Locked, Open, Skipped};

    #[test]
    fn without_locks_everything_is_open_and_next_follows_the_order() {
        assert_eq!(LOCK_POLICY, LockPolicy::None, "the game does not lock yet");
        let p = record(&[], &[]);
        assert_eq!(states(&p, LockPolicy::None), [Open, Open, Open, Open]);
        assert_eq!(next_challenge(&TRACK, &p), Some("lesson"));
        assert!(!finished(&TRACK, &p));
        for i in 0..TRACK.len() {
            assert_eq!(
                open_outcome(&TRACK, i, &p, LockPolicy::None),
                OpenOutcome::Open
            );
        }

        // Done out of order: next is still the first one left.
        let p = record(&["adder"], &["lesson"]);
        assert_eq!(states(&p, LockPolicy::None), [Skipped, Open, Done, Open]);
        assert_eq!(next_challenge(&TRACK, &p), Some("nand"));
        // After the adder, Next goes on down the track, then wraps.
        assert_eq!(next_after(&TRACK, "adder", &p), Some("latch"));
        assert_eq!(next_after(&TRACK, "latch", &p), Some("nand"));
        assert_eq!(next_after(&TRACK, "nand", &p), Some("latch"));

        // Everything done or skipped: the track is finished.
        let p = record(&["lesson", "nand", "latch"], &["adder"]);
        assert_eq!(next_challenge(&TRACK, &p), None);
        assert!(finished(&TRACK, &p));
        assert_eq!(next_after(&TRACK, "latch", &p), None);
        // A challenge not on the track: Next starts from the top.
        assert_eq!(
            next_after(&TRACK, "elsewhere", &record(&[], &[])),
            Some("lesson")
        );
    }

    #[test]
    fn soft_locks_open_after_done_or_skipped_and_skip_ahead() {
        let p = record(&[], &[]);
        assert_eq!(states(&p, LockPolicy::Soft), [Open, Locked, Locked, Locked]);
        let p = record(&["lesson"], &["nand"]);
        assert_eq!(states(&p, LockPolicy::Soft), [Done, Skipped, Open, Locked]);
        assert_eq!(
            open_outcome(&TRACK, 3, &p, LockPolicy::Soft),
            OpenOutcome::SkipAhead(vec!["adder".into()])
        );
        let mut p = p;
        assert!(skip_ahead(&TRACK, 3, &mut p));
        assert!(!skip_ahead(&TRACK, 3, &mut p), "nothing new");
        assert_eq!(states(&p, LockPolicy::Soft), [Done, Skipped, Skipped, Open]);
        assert!(p.is_completed("lesson"), "a done one is not skipped");
        assert_eq!(
            open_outcome(&TRACK, 3, &p, LockPolicy::Soft),
            OpenOutcome::Open
        );
    }

    /// The game's track walks the road: never back to an earlier stop.
    #[test]
    fn the_track_follows_the_road() {
        let catalog = crate::sim::demos::catalog().unwrap();
        let track = ids(catalog);
        assert!(!track.is_empty());
        let levels: Vec<u32> = track
            .iter()
            .map(|id| catalog.challenge(id).unwrap().level)
            .collect();
        assert!(levels.is_sorted(), "{track:?} at stops {levels:?}");
    }

    #[test]
    fn hard_locks_need_every_earlier_challenge_done() {
        let p = record(&["lesson"], &["nand"]);
        assert_eq!(
            states(&p, LockPolicy::Hard),
            [Done, Skipped, Locked, Locked]
        );
        assert_eq!(
            open_outcome(&TRACK, 3, &p, LockPolicy::Hard),
            OpenOutcome::Refused(vec!["nand".into(), "adder".into()])
        );
        let p = record(&["lesson", "nand", "adder"], &[]);
        assert_eq!(states(&p, LockPolicy::Hard), [Done, Done, Done, Open]);
        // Done and skipped ones always open, whatever the policy.
        let p = record(&[], &["latch"]);
        assert_eq!(state(&TRACK, 3, &p, LockPolicy::Hard), Skipped);
        assert_eq!(
            open_outcome(&TRACK, 3, &p, LockPolicy::Hard),
            OpenOutcome::Open
        );
    }
}
