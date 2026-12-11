//! The order a body's items run in, in native and wasm code (see
//! [`depth_first`]).

#[cfg(any(test, feature = "selftest"))]
use super::superstep::MUTATION;
use super::{BodyRef, Item};
use crate::compile::Program;

/// The `items` of `body` (in its order, each with its segment: 0, or
/// `g + 1` inside `body.guards[g]`) reordered so that a value is read
/// soon after it is computed: depth first from the items nothing in the
/// body reads, each item after the items it reads (and before any that
/// rewrites what it reads). A body runs rank by rank, every item of a rank
/// before any of the next, which puts most readers far from their
/// operands: in native code such a value outlives the registers and its
/// chunk function, and is stored and loaded again. In depth-first order
/// most values are read while still in a register.
///
/// A guarded range moves as a whole, its items in their order, after
/// whatever its conditions read. Items in a settle are pure functions of
/// slots (memories are written only by commits), so any order that keeps
/// every slot's reads and writes in their order computes the same values.
pub(super) fn depth_first(
    p: &Program,
    b: &BodyRef<'_>,
    items: Vec<(Item, u32)>,
) -> Vec<(Item, u32)> {
    // Units: a guarded range (a run of one segment), or one item.
    let mut units: Vec<std::ops::Range<usize>> = Vec::new();
    for (k, &(_, seg)) in items.iter().enumerate() {
        match units.last_mut() {
            Some(u) if seg != 0 && items[u.start].1 == seg => u.end = k + 1,
            _ => units.push(k..k + 1),
        }
    }
    let mut seen = foldhash::HashSet::default();
    for u in &units {
        let seg = items[u.start].1;
        if seg != 0 && !seen.insert(seg) {
            // A range in two pieces: keep the order (never seen so far).
            return items;
        }
    }
    let n = units.len();
    // Per unit, the units it must follow.
    let mut deps: Vec<Vec<u32>> = vec![Vec::new(); n];
    let mut writer: foldhash::HashMap<u32, u32> = Default::default();
    let mut readers: foldhash::HashMap<u32, Vec<u32>> = Default::default();
    let (mut rs, mut ws) = (Vec::new(), Vec::new());
    for (u, range) in units.iter().enumerate() {
        let u = u as u32;
        rs.clear();
        ws.clear();
        let seg = items[range.start].1;
        #[cfg(any(test, feature = "selftest"))]
        let seg = if MUTATION.get() == 7 { 0 } else { seg };
        if seg != 0 {
            rs.extend(b.guards[seg as usize - 1].slots());
        }
        for &(item, _) in &items[range.clone()] {
            item.reads(p, b, |s| rs.push(s));
            item.writes(p, b, |s| ws.push(s));
        }
        let d = &mut deps[u as usize];
        for &s in &rs {
            if let Some(&w) = writer.get(&s)
                && w != u
            {
                d.push(w);
            }
            readers.entry(s).or_default().push(u);
        }
        for &s in &ws {
            if let Some(&w) = writer.get(&s)
                && w != u
            {
                d.push(w);
            }
            if let Some(r) = readers.get_mut(&s) {
                d.extend(r.iter().copied().filter(|&x| x != u));
                r.clear();
            }
            writer.insert(s, u);
        }
        d.sort_unstable();
        d.dedup();
        #[cfg(any(test, feature = "selftest"))]
        if MUTATION.get() == 7 {
            d.reverse();
        }
    }
    let mut read = vec![false; n];
    for d in &deps {
        for &x in d {
            read[x as usize] = true;
        }
    }
    // Post-order from the units nothing reads, in their order.
    let mut done = vec![false; n];
    let mut order: Vec<u32> = Vec::with_capacity(n);
    let mut stack: Vec<(u32, usize)> = Vec::new();
    for root in (0..n as u32).filter(|&u| !read[u as usize]) {
        if done[root as usize] {
            continue;
        }
        done[root as usize] = true;
        stack.push((root, 0));
        while let Some(&mut (u, ref mut i)) = stack.last_mut() {
            if let Some(&d) = deps[u as usize].get(*i) {
                *i += 1;
                if !done[d as usize] {
                    done[d as usize] = true;
                    stack.push((d, 0));
                }
            } else {
                order.push(u);
                stack.pop();
            }
        }
    }
    debug_assert_eq!(order.len(), n);
    order
        .into_iter()
        .flat_map(|u| items[units[u as usize].clone()].iter().copied())
        .collect()
}
