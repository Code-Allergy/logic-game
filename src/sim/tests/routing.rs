//! Routing every circuit of the demos and the gallery: the router's
//! invariants hold (on the grid, clear of the tiles, connected trees with
//! junctions, no collinear overlaps between nets), no search falls back,
//! and the result is deterministic. A circuit whose tiles overlap (a
//! layout bug, reported by `render_svg`) is only checked for connected
//! trees; a few densely packed ones ([`CONGESTED`]) may cut through a tile
//! or two where the gaps between tiles leave no free track.

use super::*;
use crate::sim::CircuitLibrary;
use crate::sim::layout::overlaps;
use crate::sim::routing::{
    check_invariants, check_invariants_but_boxes, check_trees, close_parallels, document_nets,
    route_all, tile_crossings,
};

/// Circuits packed so tightly that some wires find no clear way between
/// the tiles (facing tiles 20 or 30 units apart, with every track between
/// them taken by pin approaches): there, at most [`MAX_CROSSED`] wires may
/// cut through a tile. Everything else about them is checked in full.
const CONGESTED: [&str; 4] = [
    "register_file/regfile4x8",
    "cpu/cpu",
    "priority_encoder/prio8",
    "alu/alu8",
];
/// Circuits whose router may report one fallback: the 16-bit CPU's top
/// level.
const MAY_FALL_BACK: [&str; 1] = ["cpu16/cpu16"];
const MAX_CROSSED: usize = 4;
/// Circuits where a few wires still run too close beside another net's
/// away from crowded pins (dense tiles packed tightly, mostly the 16-bit
/// CPU's parts), with how many such runs they may keep: the router finds
/// no other way there at a sensible cost. Everything else keeps the gap.
const MAY_RUN_CLOSE: [(&str, usize); 11] = [
    ("alu/alu8", 20),
    ("register/register8", 1),
    ("magnitude/mag4", 2),
    ("cla_adder/cla4", 1),
    ("cpu16/mux2x3", 3),
    ("cpu16/logic16", 1),
    ("cpu16/alu16", 1),
    ("cpu16/regfile8x16", 6),
    ("cpu16/control", 2),
    ("cpu16/cpu16", 9),
    ("cpu16_rtl/rtl_regs", 3),
];

#[test]
fn every_demo_and_gallery_circuit_routes_cleanly() {
    let mut failures = Vec::new();
    let (mut circuits, mut sinks, mut took) = (0, 0, Duration::ZERO);
    let mut overlapping = Vec::new();
    for demo in demos().all() {
        let mut library = CircuitLibrary {
            definitions: demo.workspace.definitions.clone(),
        };
        for (_, doc) in &demo.circuits {
            library.definitions.insert(doc.id, Arc::clone(doc));
        }
        for (name, doc) in &demo.circuits {
            let nets = document_nets(doc, &library);
            let start = Instant::now();
            let routing = route_all(&nets.problem);
            took += start.elapsed();
            circuits += 1;
            sinks += nets
                .problem
                .nets
                .iter()
                .map(|n| n.sinks.len())
                .sum::<usize>();
            let id = format!("{}/{name}", demo.id);
            assert_eq!(route_all(&nets.problem), routing, "{id}: deterministic");
            let boxes: Vec<(Vec2, Vec2)> = doc
                .nodes
                .iter()
                .map(|n| (Vec2::new(n.x, n.y), n.size()))
                .collect();
            if overlaps(&boxes).is_some() {
                overlapping.push(id.clone());
                if let Err(e) = check_trees(&nets.problem, &routing) {
                    failures.push(format!("{id}: {e}"));
                }
                continue;
            }
            let checked = if CONGESTED.contains(&id.as_str()) {
                let mut crossed: Vec<(usize, usize)> = tile_crossings(&nets.problem, &routing)
                    .into_iter()
                    .map(|(net, sink, _)| (net, sink))
                    .collect();
                crossed.dedup();
                eprintln!("{id}: {} wire(s) cross a tile", crossed.len());
                if crossed.len() > MAX_CROSSED {
                    failures.push(format!("{id}: wires cross tiles {crossed:?}"));
                }
                check_invariants_but_boxes(&nets.problem, &routing)
            } else {
                check_invariants(&nets.problem, &routing)
            };
            if let Err(e) = checked {
                failures.push(format!("{id}: {e}"));
            }
            if routing.stats.fallbacks > usize::from(MAY_FALL_BACK.contains(&id.as_str())) {
                failures.push(format!("{id}: {} fallback(s)", routing.stats.fallbacks));
            }
            // Every branch of a net leaves its tree at a junction.
            for net in &routing.nets {
                let branches = net.sinks.iter().filter(|s| s.parent.is_some()).count();
                assert_eq!(net.junctions().count(), branches, "{id}");
                assert!(net.sinks.len() <= 1 || net.sinks.iter().any(|s| s.parent.is_none()));
            }
        }
    }
    eprintln!(
        "{circuits} circuits, {sinks} sinks routed in {took:?}; overlapping tiles: {overlapping:?}"
    );
    assert!(overlapping.len() <= 3, "{overlapping:?}");
    assert!(circuits > 50, "the demos and the gallery are all there");
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Wires of different nets never run side by side so close that their
/// casings touch (a grid track a few units from another net's off-grid
/// pin row): the router keeps [`crate::sim::routing::WIRE_GAP`] between
/// them, for 1-bit wires and the wider buses. Next to a crowded side of a
/// tile (neighbouring pins of the two nets closer than that) the wires
/// leading into the pins cannot keep it; those runs are only counted
/// (printed with `--nocapture`). A few tightly packed circuits
/// ([`MAY_RUN_CLOSE`]) may keep a few runs elsewhere too. Circuits whose
/// tiles overlap are skipped as above.
#[test]
fn wires_of_different_nets_keep_a_gap_between_them() {
    let mut failures = Vec::new();
    let (mut circuits, mut tight, mut crowded) = (0, Vec::new(), 0);
    for demo in demos().all() {
        let mut library = CircuitLibrary {
            definitions: demo.workspace.definitions.clone(),
        };
        for (_, doc) in &demo.circuits {
            library.definitions.insert(doc.id, Arc::clone(doc));
        }
        for (name, doc) in &demo.circuits {
            let boxes: Vec<(Vec2, Vec2)> = doc
                .nodes
                .iter()
                .map(|n| (Vec2::new(n.x, n.y), n.size()))
                .collect();
            if overlaps(&boxes).is_some() {
                continue;
            }
            let nets = document_nets(doc, &library);
            let routing = route_all(&nets.problem);
            let (at_pins, close): (Vec<_>, Vec<_>) = close_parallels(&nets.problem, &routing)
                .into_iter()
                .partition(|c| c.crowded);
            crowded += at_pins.len();
            circuits += 1;
            let id = format!("{}/{name}", demo.id);
            let allowed = MAY_RUN_CLOSE
                .iter()
                .find(|(c, _)| *c == id)
                .map_or(0, |&(_, n)| n);
            if !close.is_empty() {
                tight.push(format!("{id}: {}", close.len()));
            }
            if close.len() > allowed {
                failures.push(format!("{id}: {} close runs {close:?}", close.len()));
            }
        }
    }
    eprintln!("{circuits} circuits; close runs: {tight:?}; next to crowded pins: {crowded}");
    assert!(circuits > 50);
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The rubber band of a wire drag ([`band_route`]) is routed like a wire
/// with only the tiles near its ends: it joins the two pins (or a pin and
/// the pointer on the grid) with horizontal and vertical runs, in the
/// biggest circuit too. (Timing is printed with `--nocapture`: it is
/// routed once per target pin or grid cell the pointer enters.)
#[test]
fn the_rubber_band_routes_between_the_pins_of_any_net() {
    use crate::sim::wiring::band_route;
    let demo = demos().get("cpu16").expect("the 16-bit CPU");
    let mut library = CircuitLibrary {
        definitions: demo.workspace.definitions.clone(),
    };
    for (_, doc) in &demo.circuits {
        library.definitions.insert(doc.id, Arc::clone(doc));
    }
    let (_, doc) = demo
        .circuits
        .iter()
        .find(|(name, _)| name == "cpu16")
        .expect("the top level");
    let nets = document_nets(doc, &library);
    let (mut bands, mut worst, mut total) = (0, Duration::ZERO, Duration::ZERO);
    let pointer = |p: Vec2| ((p + Vec2::new(130.0, -70.0)) / 20.0).round() * 20.0;
    for net in &nets.problem.nets {
        for sink in net.sinks.iter().copied().chain([pointer(net.driver)]) {
            let start = Instant::now();
            let path = band_route(
                &nets.problem.boxes,
                (net.driver, Vec2::ZERO),
                (sink, Vec2::ZERO),
            );
            let took = start.elapsed();
            worst = worst.max(took);
            total += took;
            bands += 1;
            assert_eq!(path.first(), Some(&net.driver));
            assert_eq!(path.last(), Some(&sink));
            for w in path.windows(2) {
                assert!(w[0].x == w[1].x || w[0].y == w[1].y, "{path:?}");
            }
        }
    }
    assert!(bands > 50);
    eprintln!(
        "{bands} bands over {} tiles: worst {worst:?}, mean {:?}",
        nets.problem.boxes.len(),
        total / bands
    );
}

/// Whether two pins of different nets face each other closer than two
/// grid steps (`(pin, side, net)`): their stubs cannot help overlapping.
fn pins_face_to_face(pins: &[(Vec2, Vec2, usize)]) -> bool {
    pins.iter().enumerate().any(|(i, &(a, sa, na))| {
        pins[i + 1..].iter().any(|&(b, sb, nb)| {
            let d = b - a;
            na != nb
                && sa.dot(sb) < -0.5
                && d.dot(sa) > 0.0
                && d.length() < 2.0 * crate::sim::routing::GRID
                && d.perp_dot(sa).abs() < 1e-3
        })
    })
}

/// Every demo and gallery circuit with each of its parts turned (a quarter
/// turn, a half turn and a mirror in turn, where the part may take it):
/// pins then face up and down, and the wires still leave and enter them
/// head on, on the grid, as connected trees, without collinear overlaps.
/// The layouts were made for unturned parts, so wires may cut through a
/// tile and a few searches may fall back, and where two tiles end up with
/// pins of different nets face to face closer than two grid steps (tiles
/// stacked 10 units apart) only the trees are checked.
#[test]
fn turned_parts_route_as_connected_trees_on_the_grid() {
    use crate::sim::Orient;
    let turns = [
        Orient::new(1, false),
        Orient::new(2, false),
        Orient::new(3, true),
        Orient::new(0, true),
    ];
    let mut failures = Vec::new();
    let (mut sinks, mut fallbacks, mut cramped, mut circuits) = (0, 0, 0, 0);
    for demo in demos().all() {
        let mut library = CircuitLibrary {
            definitions: demo.workspace.definitions.clone(),
        };
        for (_, doc) in &demo.circuits {
            library.definitions.insert(doc.id, Arc::clone(doc));
        }
        for (name, doc) in &demo.circuits {
            circuits += 1;
            let mut doc = (**doc).clone();
            for (i, node) in doc.nodes.iter_mut().enumerate() {
                let o = turns[i % turns.len()];
                node.orient = if o.sideways() && !node.kind.turns_sideways() {
                    Orient::new(2, o.flipped())
                } else {
                    o
                };
            }
            let nets = document_nets(&doc, &library);
            let routing = route_all(&nets.problem);
            let id = format!("{}/{name}", demo.id);
            let pins: Vec<(Vec2, Vec2, usize)> = nets
                .problem
                .nets
                .iter()
                .enumerate()
                .flat_map(|(k, n)| {
                    let driver = if n.driver_side == Vec2::ZERO {
                        Vec2::X
                    } else {
                        n.driver_side
                    };
                    std::iter::once((n.driver, driver, k)).chain(
                        n.sinks
                            .iter()
                            .zip(&n.sink_sides)
                            .map(move |(&p, &side)| (p, side, k)),
                    )
                })
                .collect();
            let checked = if pins_face_to_face(&pins) {
                cramped += 1;
                check_trees(&nets.problem, &routing)
            } else {
                check_invariants_but_boxes(&nets.problem, &routing)
            };
            if let Err(e) = checked {
                failures.push(format!("{id}: {e}"));
            }
            sinks += nets
                .problem
                .nets
                .iter()
                .map(|n| n.sinks.len())
                .sum::<usize>();
            fallbacks += routing.stats.fallbacks;
            // Each routed wire leaves its driver the way the pin faces and
            // comes into its sink from outside the tile.
            for (spec, net) in nets.problem.nets.iter().zip(&routing.nets) {
                for (s, path) in net.sinks.iter().enumerate() {
                    if !path.routed {
                        continue;
                    }
                    let p = &path.points;
                    if path.parent.is_none() {
                        let out = (p[1] - p[0]).normalize_or_zero();
                        let side = if spec.driver_side == Vec2::ZERO {
                            Vec2::X
                        } else {
                            spec.driver_side
                        };
                        if out.distance(side) > 1e-3 {
                            failures.push(format!("{id}: leaves its driver {out}, not {side}"));
                        }
                    }
                    let n = p.len();
                    let into = (p[n - 1] - p[n - 2]).normalize_or_zero();
                    let side = spec.sink_sides.get(s).copied().unwrap_or(Vec2::NEG_X);
                    if into.distance(-side) > 1e-3 {
                        failures.push(format!("{id}: enters a sink going {into}, not {}", -side));
                    }
                }
            }
        }
    }
    eprintln!(
        "turned: {circuits} circuits ({cramped} with pins face to face), {sinks} sinks, \
         {fallbacks} fallback(s)"
    );
    assert!(cramped * 4 < circuits, "most circuits are checked in full");
    assert!(
        fallbacks * 50 <= sinks,
        "at most one in fifty falls back: {fallbacks} of {sinks}"
    );
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Cost of routing the biggest circuit from scratch, and the states the
/// searches expand. Run with `cargo test --release --lib route_cost --
/// --ignored --nocapture`.
#[test]
#[ignore = "a measurement, not a check"]
fn route_cost_on_cpu16() {
    let demo = demos().get("cpu16").expect("the 16-bit CPU");
    let mut library = CircuitLibrary {
        definitions: demo.workspace.definitions.clone(),
    };
    for (_, doc) in &demo.circuits {
        library.definitions.insert(doc.id, Arc::clone(doc));
    }
    let (_, doc) = demo
        .circuits
        .iter()
        .find(|(name, _)| name == "cpu16")
        .expect("the top level");
    let nets = document_nets(doc, &library);
    let reps = 20u32;
    let mut routing = route_all(&nets.problem);
    let start = Instant::now();
    for _ in 0..reps {
        routing = route_all(&nets.problem);
    }
    eprintln!(
        "route_all on cpu16: {:?} per run, {:?}",
        start.elapsed() / reps,
        routing.stats
    );
}
