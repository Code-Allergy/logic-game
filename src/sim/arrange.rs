//! Arranging the selected parts from the keyboard ([`ArrangeCommand`],
//! sent by the editor's arrow keys and its rotate and flip keys, see
//! `crate::editor::shortcuts`):
//!
//! - a nudge moves the parts one grid step ([`NUDGE_STEP`]), or a larger
//!   step ([`NUDGE_FAR`]) with `Shift`;
//! - a rotation turns the parts a quarter turn about the middle of their
//!   bounding box, and a flip mirrors them left to right or top to bottom:
//!   the arrangement moves and every part turns with it (its
//!   [`Orient`](super::Orient)), so pins that faced each other still do.
//!   A single part turns or mirrors in place. The wires, which are routed
//!   from pin to pin, follow.
//!
//! A screen, a terminal and a readout never lie on their side
//! ([`GateKind::turns_sideways`](super::GateKind::turns_sideways)): in a
//! rotated group they move but keep their orientation, and a quarter turn
//! of one alone is refused with [`SIDEWAYS_MESSAGE`]. They do flip.
//!
//! The parts stay on the snap grid: a nudge is a whole number of grid
//! steps; a flip mirrors about a line on the grid or halfway between two
//! of its lines, so a part on the grid lands on it; a rotation moves the
//! whole group by one common amount to the grid, so the parts keep their
//! distances.
//!
//! Each command is one edit, one undo step, and plays the sound of a
//! moved part put down. A read-only demo refuses it with the usual toast.

use bevy::prelude::*;

use super::layout::SNAP;
use super::{ActiveCircuit, AuthoringFeedback, GateIdentity, GateType, Orient, WorkspaceRevision};

/// One arrow-key nudge: a grid step.
pub const NUDGE_STEP: f32 = SNAP;

/// A `Shift`+arrow nudge: five grid steps.
pub const NUDGE_FAR: f32 = 5.0 * SNAP;

/// The toast for a quarter turn of a single screen, terminal or readout.
pub const SIDEWAYS_MESSAGE: &str =
    "Screens, terminals and readouts stay upright: flip them instead of turning them.";

/// What to do with the selected parts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Arrange {
    /// Move by this many world units (x right, y up).
    Nudge(Vec2),
    /// A quarter turn clockwise.
    RotateCw,
    /// A quarter turn counter-clockwise.
    RotateCcw,
    /// Mirror left to right.
    FlipHorizontal,
    /// Mirror top to bottom.
    FlipVertical,
}

/// Arrange `parts` (entities of the open circuit).
#[derive(Message, Debug, Clone, PartialEq)]
pub struct ArrangeCommand {
    pub parts: Vec<Entity>,
    pub op: Arrange,
}

/// The middle of the bounding box of `positions` (which is not empty).
pub fn middle(positions: &[Vec2]) -> Vec2 {
    let (lo, hi) = positions.iter().fold(
        (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    );
    (lo + hi) * 0.5
}

/// Round to a multiple of `step` (halves away from zero, as `f32::round`).
fn round_to(v: Vec2, step: f32) -> Vec2 {
    (v / step).round() * step
}

/// Where `positions` (the centres of the selected parts) go under `op`.
pub fn arranged(positions: &[Vec2], op: Arrange) -> Vec<Vec2> {
    if positions.is_empty() {
        return Vec::new();
    }
    match op {
        Arrange::Nudge(by) => positions.iter().map(|p| *p + by).collect(),
        Arrange::FlipHorizontal | Arrange::FlipVertical => {
            // About a grid line or the line halfway between two: twice
            // the axis is on the grid, so 2a - x is when x is.
            let axis = round_to(middle(positions) * 2.0, SNAP) * 0.5;
            positions
                .iter()
                .map(|p| match op {
                    Arrange::FlipHorizontal => Vec2::new(2.0 * axis.x - p.x, p.y),
                    _ => Vec2::new(p.x, 2.0 * axis.y - p.y),
                })
                .collect()
        }
        Arrange::RotateCw | Arrange::RotateCcw => {
            let pivot = middle(positions);
            let turned: Vec<Vec2> = positions
                .iter()
                .map(|p| {
                    let d = *p - pivot;
                    // World y is up: clockwise takes +y to +x.
                    pivot
                        + match op {
                            Arrange::RotateCw => Vec2::new(d.y, -d.x),
                            _ => Vec2::new(-d.y, d.x),
                        }
                })
                .collect();
            // One common shift onto the grid (from the first part): the
            // parts keep their distances.
            let shift = round_to(turned[0], SNAP) - turned[0];
            turned.into_iter().map(|p| p + shift).collect()
        }
    }
}

/// How a part's orientation changes under `op`; `sideways` says whether
/// it may take a quarter turn (else a rotation leaves it as it is).
pub fn turned(orient: Orient, op: Arrange, sideways: bool) -> Orient {
    match op {
        Arrange::Nudge(_) => orient,
        Arrange::RotateCw if sideways => orient.rotated_cw(),
        Arrange::RotateCcw if sideways => orient.rotated_ccw(),
        Arrange::RotateCw | Arrange::RotateCcw => orient,
        Arrange::FlipHorizontal => orient.flipped_horizontal(),
        Arrange::FlipVertical => orient.flipped_vertical(),
    }
}

/// Apply [`ArrangeCommand`]s (see the module docs).
pub fn apply_arrange_system(
    mut events: MessageReader<ArrangeCommand>,
    active: Res<ActiveCircuit>,
    mut feedback: ResMut<AuthoringFeedback>,
    mut revision: ResMut<WorkspaceRevision>,
    mut parts: Query<(&mut Transform, &mut GateType), With<GateIdentity>>,
    mut sfx: crate::audio::Sfx,
) {
    for command in events.read() {
        let mut found: Vec<Entity> = Vec::new();
        let mut positions: Vec<Vec2> = Vec::new();
        let mut orients: Vec<Orient> = Vec::new();
        for &entity in &command.parts {
            if found.contains(&entity) {
                continue;
            }
            if let Ok((t, ty)) = parts.get(entity) {
                found.push(entity);
                positions.push(t.translation.truncate());
                orients.push(turned(ty.orient, command.op, ty.kind.turns_sideways()));
            }
        }
        if found.is_empty() {
            continue;
        }
        if active.refuse_edit(&mut feedback) {
            continue;
        }
        let quarter = matches!(command.op, Arrange::RotateCw | Arrange::RotateCcw);
        if found.len() == 1
            && quarter
            && parts
                .get(found[0])
                .is_ok_and(|(_, ty)| !ty.kind.turns_sideways())
        {
            feedback.message = Some(SIDEWAYS_MESSAGE.into());
            continue;
        }
        let targets = arranged(&positions, command.op);
        let turns = found
            .iter()
            .zip(&orients)
            .any(|(e, o)| parts.get(*e).is_ok_and(|(_, ty)| ty.orient != *o));
        if targets == positions && !turns {
            continue;
        }
        for ((entity, at), orient) in found.iter().zip(targets).zip(orients) {
            if let Ok((mut t, mut ty)) = parts.get_mut(*entity) {
                if t.translation.x != at.x || t.translation.y != at.y {
                    t.translation.x = at.x;
                    t.translation.y = at.y;
                }
                if ty.orient != orient {
                    ty.orient = orient;
                }
            }
        }
        revision.mark_dirty();
        sfx.play(crate::audio::SoundId::PartDrop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on_grid(p: Vec2) -> bool {
        round_to(p, SNAP).distance(p) < 1e-3
    }

    /// An L of three parts on the grid.
    fn ell() -> Vec<Vec2> {
        vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(0.0, 60.0),
            Vec2::new(100.0, 0.0),
        ]
    }

    #[test]
    fn a_nudge_moves_every_part_by_the_step() {
        let moved = arranged(&ell(), Arrange::Nudge(Vec2::new(NUDGE_STEP, 0.0)));
        assert_eq!(
            moved,
            [
                Vec2::new(10.0, 0.0),
                Vec2::new(10.0, 60.0),
                Vec2::new(110.0, 0.0)
            ]
        );
        assert_eq!(NUDGE_FAR, 5.0 * NUDGE_STEP);
    }

    #[test]
    fn a_flip_mirrors_in_place_and_twice_is_nothing() {
        let parts = ell();
        let h = arranged(&parts, Arrange::FlipHorizontal);
        assert_eq!(
            h,
            [
                Vec2::new(100.0, 0.0),
                Vec2::new(100.0, 60.0),
                Vec2::new(0.0, 0.0)
            ],
            "mirrored within the same box"
        );
        assert_eq!(arranged(&h, Arrange::FlipHorizontal), parts);
        let v = arranged(&parts, Arrange::FlipVertical);
        assert_eq!(
            v,
            [
                Vec2::new(0.0, 60.0),
                Vec2::new(0.0, 0.0),
                Vec2::new(100.0, 60.0)
            ]
        );
        assert_eq!(arranged(&v, Arrange::FlipVertical), parts);
        // A box whose middle is between two grid lines stays on the grid.
        let odd = [Vec2::new(0.0, 0.0), Vec2::new(30.0, 10.0)];
        for p in arranged(&odd, Arrange::FlipHorizontal) {
            assert!(on_grid(p), "{p}");
        }
    }

    #[test]
    fn a_rotation_turns_the_arrangement_and_keeps_it_on_the_grid() {
        let parts = ell();
        let cw = arranged(&parts, Arrange::RotateCw);
        // The offsets between parts turn a quarter clockwise: (0, 60)
        // above becomes 60 to the right; (100, 0) right becomes 100 below.
        assert_eq!(cw[1] - cw[0], Vec2::new(60.0, 0.0));
        assert_eq!(cw[2] - cw[0], Vec2::new(0.0, -100.0));
        for p in &cw {
            assert!(on_grid(*p), "{p}");
        }
        // About the middle: the box's middle moves less than a grid step.
        assert!(middle(&cw).distance(middle(&parts)) <= SNAP);
        let ccw = arranged(&parts, Arrange::RotateCcw);
        assert_eq!(ccw[1] - ccw[0], Vec2::new(-60.0, 0.0));
        assert_eq!(ccw[2] - ccw[0], Vec2::new(0.0, 100.0));
        // Back and forth is where it started, up to that grid step.
        let back = arranged(&cw, Arrange::RotateCcw);
        let shift = back[0] - parts[0];
        assert!(shift.x.abs() <= SNAP && shift.y.abs() <= SNAP);
        for (b, p) in back.iter().zip(&parts) {
            assert_eq!(*b - shift, *p);
        }
    }

    #[test]
    fn nothing_to_arrange() {
        assert!(arranged(&[], Arrange::RotateCw).is_empty());
    }
}
