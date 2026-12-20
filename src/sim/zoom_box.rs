//! Semantic zoom, slice 1 (GATE-312): zoomed out, a subcircuit instance is
//! drawn as a box sized from its definition's bounding box, with the
//! definition's saved layout (parts and wires, dimmed) scaled into it.
//!
//! The box is a child of the instance's tile, above the tiles and the wires
//! and below a dragged gate, with an opaque fill, so it may cover its
//! neighbours. Nothing but the picture changes: pins, wire routing and the
//! simulation are as they were. The box grows continuously from the tile's
//! size as the zoom falls through [`BOX_NONE_ZOOM`] .. [`BOX_FULL_ZOOM`].

use bevy::prelude::*;
use std::sync::Arc;

use super::art::{CanvasArt, MeshKey, Paint};
use super::authoring::GateType;
use super::document::{CircuitDocument, CircuitLibrary};
use super::kind::GateKind;
use super::visuals::CanvasZoom;

/// At this canvas zoom (screen pixels per world unit) and above, an
/// instance is its plain tile.
pub const BOX_NONE_ZOOM: f32 = 0.6;
/// At this zoom and below, the box is fully grown.
pub const BOX_FULL_ZOOM: f32 = 0.25;
/// World units per definition unit in a fully grown box.
pub const BOX_DEFINITION_SCALE: f32 = 0.3;
/// Space around the definition's parts, in definition units.
const BOX_PADDING: f32 = 24.0;
/// Depth above the tiles (0) and the wires (-10), below a dragged gate
/// (`ON_TOP_Z`, 2).
const BOX_Z: f32 = 1.0;
/// Width of a drawn wire, in definition units.
const WIRE_WIDTH: f32 = 6.0;

/// How far the box has grown at `zoom`: 0 for the plain tile, 1 for the
/// full box, smooth in between.
pub fn box_blend(zoom: f32) -> f32 {
    let t = ((BOX_NONE_ZOOM - zoom) / (BOX_NONE_ZOOM - BOX_FULL_ZOOM)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The rectangle the definition's parts take up (its saved layout).
pub fn definition_bounds(def: &CircuitDocument) -> Option<Rect> {
    def.nodes
        .iter()
        .map(|n| Rect::from_center_size(n.position(), n.size()))
        .reduce(|a, b| a.union(b))
}

/// The scale of the box's contents at blend `t`: from the one that fits
/// the definition inside its tile to [`BOX_DEFINITION_SCALE`].
pub fn box_scale(t: f32, tile: Vec2, bounds: Vec2) -> f32 {
    let padded = bounds + Vec2::splat(2.0 * BOX_PADDING);
    let fit = (tile.x / padded.x).min(tile.y / padded.y);
    fit + (BOX_DEFINITION_SCALE.max(fit) - fit) * t
}

/// The box drawn over an instance's tile.
#[derive(Component)]
pub struct InstanceBox {
    /// The definition it shows, by pointer: a changed definition rebuilds.
    definition: usize,
    tile: Vec2,
    bounds: Vec2,
}

/// Build, rebuild and scale the boxes of the subcircuit instances.
pub fn instance_box_system(
    mut commands: Commands,
    library: Res<CircuitLibrary>,
    zoom: Option<Res<CanvasZoom>>,
    mut art: ResMut<CanvasArt>,
    mut meshes: ResMut<Assets<Mesh>>,
    gates: Query<(Entity, &GateType, Option<&Children>)>,
    mut boxes: Query<(&InstanceBox, &mut Transform, &mut Visibility)>,
) {
    let t = box_blend(zoom.map_or(1.0, |z| z.0));
    for (entity, ty, children) in &gates {
        let GateKind::SubCircuit { definition } = ty.kind else {
            continue;
        };
        let Some(def) = library.get(definition) else {
            continue;
        };
        let tile = ty.size();
        let want = Arc::as_ptr(def) as usize;
        let mut existing = None;
        for child in children.into_iter().flat_map(|c| c.iter()) {
            if let Ok((b, ..)) = boxes.get(child) {
                if b.definition == want && b.tile == tile {
                    existing = Some(child);
                } else {
                    commands.entity(child).despawn();
                }
            }
        }
        let root = match existing {
            Some(root) => root,
            None => {
                let Some(bounds) = definition_bounds(def) else {
                    continue;
                };
                spawn_box(
                    &mut commands,
                    &mut art,
                    &mut meshes,
                    entity,
                    def,
                    bounds,
                    tile,
                )
            }
        };
        if let Ok((b, mut transform, mut visibility)) = boxes.get_mut(root) {
            let scale = box_scale(t, b.tile, b.bounds);
            if transform.scale.x != scale {
                transform.scale = Vec3::new(scale, scale, 1.0);
            }
            let want = if t > 0.0 {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            if *visibility != want {
                *visibility = want;
            }
        }
    }
}

fn spawn_box(
    commands: &mut Commands,
    art: &mut CanvasArt,
    meshes: &mut Assets<Mesh>,
    gate: Entity,
    def: &Arc<CircuitDocument>,
    bounds: Rect,
    tile: Vec2,
) -> Entity {
    let centre = bounds.center();
    let padded = bounds.size() + Vec2::splat(2.0 * BOX_PADDING);
    // Hidden and tile-sized until the system scales it.
    let scale = box_scale(0.0, tile, bounds.size());
    let root = commands
        .spawn((
            InstanceBox {
                definition: Arc::as_ptr(def) as usize,
                tile,
                bounds: bounds.size(),
            },
            Transform::from_xyz(0.0, 0.0, BOX_Z).with_scale(Vec3::new(scale, scale, 1.0)),
            Visibility::Hidden,
            ChildOf(gate),
        ))
        .id();
    let mut piece = |commands: &mut Commands, key: MeshKey, paint: Paint, at: Vec3| {
        let p = art.piece(meshes, key, paint, at);
        commands.spawn((p, ChildOf(root)));
    };
    // The box: ink outline, opaque face.
    piece(
        commands,
        MeshKey::tile_ink(padded),
        Paint::Ink,
        Vec3::new(0.0, 0.0, 0.0),
    );
    piece(
        commands,
        MeshKey::tile_fill(padded),
        Paint::Tile,
        Vec3::new(0.0, 0.0, 0.1),
    );
    let local = |p: Vec2| p - centre;
    // The wires, dimmed: from each source part's centre across and then
    // along to the sink's.
    let position = |id| def.nodes.iter().find(|n| n.id == id).map(|n| n.position());
    for w in &def.wires {
        let (Some(a), Some(b)) = (position(w.from.node), position(w.to.node)) else {
            continue;
        };
        let (a, b) = (local(a), local(b));
        let corner = Vec2::new(b.x, a.y);
        for (p, q) in [(a, corner), (corner, b)] {
            let len = (q - p).length();
            if len < 1.0 {
                continue;
            }
            let size = if (p.y - q.y).abs() < 1e-3 {
                Vec2::new(len + WIRE_WIDTH, WIRE_WIDTH)
            } else {
                Vec2::new(WIRE_WIDTH, len + WIRE_WIDTH)
            };
            piece(
                commands,
                MeshKey::rounded_rect(size, WIRE_WIDTH * 0.5),
                Paint::TextFaint,
                ((p + q) * 0.5).extend(0.2),
            );
        }
    }
    // The parts, dimmed.
    for n in &def.nodes {
        piece(
            commands,
            MeshKey::tile_fill(n.size()),
            Paint::Off,
            local(n.position()).extend(0.3),
        );
    }
    root
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::document::DocNode;
    use crate::sim::kind::GateKind;

    #[test]
    fn the_blend_is_continuous_from_tile_to_full_box() {
        assert_eq!(box_blend(1.0), 0.0);
        assert_eq!(box_blend(BOX_NONE_ZOOM), 0.0);
        assert_eq!(box_blend(BOX_FULL_ZOOM), 1.0);
        assert_eq!(box_blend(0.05), 1.0);
        let mut last = 0.0;
        let mut zoom = BOX_NONE_ZOOM;
        while zoom > BOX_FULL_ZOOM {
            zoom -= 0.001;
            let t = box_blend(zoom);
            assert!(t >= last && t - last < 0.02, "no jump at {zoom}");
            last = t;
        }
    }

    #[test]
    fn the_box_scale_grows_from_a_fit_inside_the_tile() {
        let tile = Vec2::new(100.0, 60.0);
        let bounds = Vec2::new(800.0, 400.0);
        let start = box_scale(0.0, tile, bounds);
        let padded = bounds + Vec2::splat(2.0 * BOX_PADDING);
        assert!(padded.x * start <= tile.x + 1e-3 && padded.y * start <= tile.y + 1e-3);
        assert_eq!(box_scale(1.0, tile, bounds), BOX_DEFINITION_SCALE);
        assert!(box_scale(0.5, tile, bounds) > start);
    }

    #[test]
    fn bounds_cover_every_part() {
        let mut def = CircuitDocument::new("t");
        assert!(definition_bounds(&def).is_none());
        for x in [-200.0, 300.0] {
            def.nodes
                .push(DocNode::new(GateKind::Not { w: 1 }, Vec2::new(x, 10.0)));
        }
        let b = definition_bounds(&def).unwrap();
        for n in &def.nodes {
            assert!(b.contains(n.position()));
        }
        assert!(b.size().x >= 500.0);
    }
}
