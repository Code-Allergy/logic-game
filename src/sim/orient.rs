//! The orientation of a part on the canvas ([`Orient`]): one of the eight
//! ways to turn a tile in quarter turns and mirror it.
//!
//! A part with no orientation (every part saved before it existed) has
//! its inputs on the left and its outputs on the right, pin 0 at the top.
//! An orientation first mirrors that tile left to right (`flip`), then
//! turns it clockwise by a number of quarter turns. It moves the pins,
//! their wires and the tile's box; it changes nothing the simulator sees.
//!
//! In the save format it is the optional node field `orient`, a string:
//! `"r90"`, `"r180"` or `"r270"` for a turn, `"fx"` for a mirror, `"fx
//! r90"` and so on for both (see `docs/save-format.md`, "Node").

use bevy::math::{Quat, Vec2, Vec3};
use bevy::reflect::Reflect;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// How a part is turned: mirrored left to right when `flip`, then turned
/// `turns` quarter turns clockwise. The default is as drawn: inputs on
/// the left, outputs on the right.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Reflect)]
pub struct Orient {
    turns: u8,
    flip: bool,
}

impl Orient {
    /// As drawn.
    pub const IDENTITY: Orient = Orient {
        turns: 0,
        flip: false,
    };

    /// Mirrored when `flip`, then `turns` quarter turns clockwise (taken
    /// modulo 4).
    pub fn new(turns: u8, flip: bool) -> Orient {
        Orient {
            turns: turns % 4,
            flip,
        }
    }

    /// Quarter turns clockwise, 0 to 3.
    pub fn turns(self) -> u8 {
        self.turns
    }

    /// Whether the tile is mirrored (before it is turned).
    pub fn flipped(self) -> bool {
        self.flip
    }

    pub fn is_identity(&self) -> bool {
        *self == Orient::IDENTITY
    }

    /// Whether the tile lies on its side (an odd number of quarter
    /// turns): its width and height swap.
    pub fn sideways(self) -> bool {
        self.turns % 2 == 1
    }

    /// Where an offset from the centre of the unturned tile goes.
    pub fn apply(self, v: Vec2) -> Vec2 {
        let v = if self.flip { Vec2::new(-v.x, v.y) } else { v };
        // World y is up: a clockwise quarter turn takes +y to +x.
        match self.turns {
            0 => v,
            1 => Vec2::new(v.y, -v.x),
            2 => -v,
            _ => Vec2::new(-v.y, v.x),
        }
    }

    /// The size of the turned tile, from the size of the unturned one.
    pub fn size(self, size: Vec2) -> Vec2 {
        if self.sideways() {
            Vec2::new(size.y, size.x)
        } else {
            size
        }
    }

    /// A further quarter turn clockwise.
    pub fn rotated_cw(self) -> Orient {
        Orient::new(self.turns + 1, self.flip)
    }

    /// A further quarter turn counter-clockwise.
    pub fn rotated_ccw(self) -> Orient {
        Orient::new(self.turns + 3, self.flip)
    }

    /// Mirrored left to right as it stands. (A mirror after a turn is the
    /// opposite turn after a mirror.)
    pub fn flipped_horizontal(self) -> Orient {
        Orient::new(4 - self.turns, !self.flip)
    }

    /// Mirrored top to bottom as it stands: a mirror left to right and a
    /// half turn.
    pub fn flipped_vertical(self) -> Orient {
        Orient::new(6 - self.turns, !self.flip)
    }

    /// The rotation and scale of a [`bevy::prelude::Transform`] that draws
    /// a piece of the unturned tile turned: scale mirrors, the rotation
    /// turns (Bevy turns counter-clockwise for a positive angle).
    pub fn rotation_and_scale(self) -> (Quat, Vec3) {
        let angle = -f32::from(self.turns) * std::f32::consts::FRAC_PI_2;
        let scale = if self.flip {
            Vec3::new(-1.0, 1.0, 1.0)
        } else {
            Vec3::ONE
        };
        (Quat::from_rotation_z(angle), scale)
    }

    /// The text form of the save format (`""` for the identity).
    pub fn code(self) -> String {
        let turn = match self.turns {
            0 => None,
            t => Some(format!("r{}", u32::from(t) * 90)),
        };
        match (self.flip, turn) {
            (false, None) => String::new(),
            (false, Some(t)) => t,
            (true, None) => "fx".into(),
            (true, Some(t)) => format!("fx {t}"),
        }
    }

    /// Read the text form: `fx` and `r0`, `r90`, `r180`, `r270` separated
    /// by spaces, in any order (an empty string is the identity).
    pub fn parse(text: &str) -> Result<Orient, String> {
        let mut out = Orient::IDENTITY;
        let mut seen_turn = false;
        for word in text.split_whitespace() {
            match word {
                "fx" if !out.flip => out.flip = true,
                "r0" | "r90" | "r180" | "r270" if !seen_turn => {
                    seen_turn = true;
                    let degrees: u16 = word[1..].parse().unwrap_or(0);
                    out.turns = (degrees / 90) as u8;
                }
                _ => {
                    return Err(format!(
                        "orient: expected `fx` and/or one of `r0`, `r90`, `r180`, `r270`, not `{text}`"
                    ));
                }
            }
        }
        Ok(out)
    }
}

impl Serialize for Orient {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.code())
    }
}

impl<'de> Deserialize<'de> for Orient {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Orient, D::Error> {
        let text = String::deserialize(deserializer)?;
        Orient::parse(&text).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<Orient> {
        (0..8).map(|i| Orient::new(i % 4, i >= 4)).collect()
    }

    #[test]
    fn a_quarter_turn_clockwise_takes_the_outputs_down() {
        let r = Orient::IDENTITY.rotated_cw();
        assert_eq!(r.apply(Vec2::new(25.0, 0.0)), Vec2::new(0.0, -25.0));
        assert_eq!(r.apply(Vec2::new(-25.0, 10.0)), Vec2::new(10.0, 25.0));
        assert_eq!(r.size(Vec2::new(70.0, 90.0)), Vec2::new(90.0, 70.0));
        assert_eq!(r.rotated_ccw(), Orient::IDENTITY);
        assert_eq!(r.rotated_cw().rotated_cw().rotated_cw(), Orient::IDENTITY);
    }

    #[test]
    fn flips_mirror_the_tile_as_it_stands() {
        let p = Vec2::new(25.0, 10.0);
        for o in all() {
            let h = o.flipped_horizontal();
            let at = o.apply(p);
            assert_eq!(h.apply(p), Vec2::new(-at.x, at.y), "{o:?}");
            assert_eq!(h.flipped_horizontal(), o);
            let v = o.flipped_vertical();
            assert_eq!(v.apply(p), Vec2::new(at.x, -at.y), "{o:?}");
            assert_eq!(v.flipped_vertical(), o);
            let cw = o.rotated_cw();
            assert_eq!(cw.apply(p), Vec2::new(at.y, -at.x), "{o:?}");
        }
    }

    #[test]
    fn the_transform_draws_what_apply_computes() {
        let p = Vec2::new(25.0, 10.0);
        for o in all() {
            let (rot, scale) = o.rotation_and_scale();
            let drawn = rot * (scale * p.extend(0.0));
            assert!(drawn.truncate().distance(o.apply(p)) < 1e-4, "{o:?}");
        }
    }

    #[test]
    fn text_form_round_trips_and_rejects_nonsense() {
        for o in all() {
            assert_eq!(Orient::parse(&o.code()), Ok(o));
            let json = serde_json::to_string(&o).unwrap();
            assert_eq!(serde_json::from_str::<Orient>(&json).unwrap(), o);
        }
        assert_eq!(Orient::parse("r90 fx"), Ok(Orient::new(1, true)));
        assert_eq!(Orient::IDENTITY.rotated_cw().code(), "r90");
        assert_eq!(Orient::new(3, true).code(), "fx r270");
        assert!(Orient::parse("r45").is_err());
        assert!(Orient::parse("r90 r90").is_err());
        assert!(Orient::parse("fy").is_err());
    }

    /// The node field: left out when unturned (so a file of unturned
    /// parts is written as before), read back when set, and a node from
    /// before it existed loads unturned.
    #[test]
    fn a_node_saves_its_orientation_only_when_turned() {
        use crate::sim::{DocNode, GateKind};
        let mut node = DocNode::new(GateKind::Not { w: 1 }, Vec2::new(10.0, 20.0));
        let plain = serde_json::to_string(&node).unwrap();
        assert!(!plain.contains("orient"), "{plain}");
        node.orient = Orient::new(3, true);
        let turned = serde_json::to_string(&node).unwrap();
        assert!(turned.contains(r#""orient":"fx r270""#), "{turned}");
        assert_eq!(serde_json::from_str::<DocNode>(&turned).unwrap(), node);
        let old: DocNode = serde_json::from_str(&plain).unwrap();
        assert_eq!(old.orient, Orient::IDENTITY);
        assert!(
            serde_json::from_str::<DocNode>(&plain.replace('}', r#","orient":"r33"}"#)).is_err()
        );
        // A turned tile lies on its side: width and height swap.
        node.kind = GateKind::Ram2 {
            addr_bits: 4,
            w: 8,
            reads: 3,
            mask: false,
            init: Vec::new(),
        };
        node.orient = Orient::new(1, false);
        assert_eq!(node.size(), Vec2::new(90.0, 70.0));
    }
}
