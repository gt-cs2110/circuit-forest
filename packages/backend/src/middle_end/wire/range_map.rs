use std::collections::BTreeMap;
use std::num::NonZero;

use crate::middle_end::{Axis, Coord};
use crate::middle_end::wire::{Wire, minmax};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum AdjDir {
    XNext, YNext, XPrev, YPrev
}
impl AdjDir {
    const NEXT: [Self; 2] = [Self::XNext, Self::YNext];
    const ALL: [Self; 4] = [Self::XNext, Self::YNext, Self::XPrev, Self::YPrev];

    fn move_coord(self, c: Coord, dist: Axis) -> Option<Coord> {
        let (x, y) = c;
        Some(match self {
            AdjDir::XNext => (x.checked_add(dist)?, y),
            AdjDir::YNext => (x, y.checked_add(dist)?),
            AdjDir::XPrev => (x.checked_sub(dist)?, y),
            AdjDir::YPrev => (x, y.checked_sub(dist)?),
        })
    }
    fn ray_wire(self, c: Coord, len: NonZero<Axis>) -> Option<Wire> {
        Wire::from_endpoints(c, self.move_coord(c, len.get())?)
    }

    fn prev_next(horizontal: bool) -> [Self; 2] {
        match horizontal {
            true  => [Self::XPrev, Self::XNext],
            false => [Self::YPrev, Self::YNext]
        }
    }
}
#[derive(Clone, Copy, Default)]
struct WireAdjacents {
    /// Length of all wires in each direction, in order [+x, +y, -x, -y]
    edges: [Option<NonZero<Axis>>; 4],
}
impl WireAdjacents {
    fn len(self) -> usize {
        self.edges.iter()
            .filter(|w| w.is_some())
            .count()
    }
    fn is_empty(self) -> bool {
        self.edges.iter().all(|l| l.is_none())
    }
    /// Gets wire from the adjacent edge map,
    /// returning `None` if no wire exists in the given direction,
    /// and panicking if the wire is invalid.
    fn get_wire(self, c: Coord, d: AdjDir) -> Option<Wire> {
        Some(d.ray_wire(c, self[d]?).expect("wire should have existed"))
    }
}
impl std::ops::Index<AdjDir> for WireAdjacents {
    type Output = Option<NonZero<Axis>>;

    fn index(&self, index: AdjDir) -> &Self::Output {
        &self.edges[index as usize]
    }
}
impl std::ops::IndexMut<AdjDir> for WireAdjacents {
    fn index_mut(&mut self, index: AdjDir) -> &mut Self::Output {
        &mut self.edges[index as usize]
    }
}

struct WireAdjacentsIter(WireAdjacents);
impl Iterator for WireAdjacentsIter {
    type Item = (AdjDir, NonZero<Axis>);

    fn next(&mut self) -> Option<Self::Item> {
        AdjDir::ALL
            .into_iter()
            .find_map(|d| Some((d, self.0[d].take()?)))
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.0.len();
        (len, Some(len))
    }
}
impl ExactSizeIterator for WireAdjacentsIter {}
impl IntoIterator for WireAdjacents {
    type IntoIter = WireAdjacentsIter;
    type Item = <Self::IntoIter as Iterator>::Item;

    fn into_iter(self) -> Self::IntoIter {
        WireAdjacentsIter(self)
    }
}

/// Map which allows one to efficiently find parallel overlapping wires.
#[derive(Default)]
pub struct WireRangeMap {
    /// Each node in a map[x, map[y, edges]] format
    points: BTreeMap<Axis, BTreeMap<Axis, WireAdjacents>>,
}
impl WireRangeMap {
    /// Gets the adjacents for wire joint `c` (if such a joint exists).
    fn get(&self, c: Coord) -> Option<&WireAdjacents> {
        let (x, y) = c;
        self.points.get(&x)?.get(&y)
    }
    /// Gets a mutable reference to the adjacents for wire joint `c`, creating it if it does not exist.
    fn get_mut(&mut self, c: Coord) -> &mut WireAdjacents {
        let (x, y) = c;
        self.points.entry(x).or_default().entry(y).or_default()
    }

    /// Finds all of the points in the map, starting at (and including) coord `c` and moving in direction `dir`.
    fn ray(&self, c: Coord, dir: AdjDir) -> impl Iterator<Item=(Coord, &WireAdjacents)> {
        enum It4<A, B, C, D> { A(A), B(B), C(Option<C>), D(Option<D>) }
        impl<A: Iterator, B: Iterator<Item = A::Item>, C: Iterator<Item = A::Item>, D: Iterator<Item = A::Item>> Iterator for It4<A, B, C, D> {
            type Item = A::Item;
        
            fn next(&mut self) -> Option<Self::Item> {
                match self {
                    It4::A(it) => it.next(),
                    It4::B(it) => it.next(),
                    It4::C(it) => it.as_mut()?.next(),
                    It4::D(it) => it.as_mut()?.next(),
                }
            }
        }

        let (x, y) = c;
        let xsearch = move |(&nx, m)| Some(((nx, y), BTreeMap::get(m, &y)?));
        let ywrap = move |(&ny, e)| ((x, ny), e);
        match dir {
            AdjDir::XNext => It4::A(self.points.range(x..).filter_map(xsearch)),
            AdjDir::XPrev => It4::B(self.points.range(..=x).rev().filter_map(xsearch)),
            AdjDir::YNext => It4::C(self.points.get(&x).map(|m| m.range(y..).map(ywrap))),
            AdjDir::YPrev => It4::D(self.points.get(&x).map(|m| m.range(..=y).rev().map(ywrap))),
        }
    }

    /// Returns the wire in the specified direction which contains this coordinate
    /// (but of which this coordinate is not the endpoint of).
    /// 
    /// This returns `Some(_)` if such a wire exists,
    /// and `None` if no such wire exists or if the wire is an endpoint.
    fn parallel_containing_wire(&self, c: Coord, horizontal: bool) -> Option<Wire> {
        let [dprev, dnext] = AdjDir::prev_next(horizontal);

        let mut ray_it = self.ray(c, dprev);
        let (s, adj) = match ray_it.next() {
            Some((s, adj)) if s == c => match adj[dprev].is_some() || adj[dnext].is_some() {
                // Skip if the point is an endpoint of a parallel wire at `c`.
                true => None,
                // The parallel containing wire is not this endpoint, so we have to move back
                false => ray_it.next()
            },
            p => p
        }?;
        let w = adj.get_wire(s, dnext)?;
        w.contains(c).then_some(w)
    }
    /// Gets all of the wires at the coord
    /// (including those that the coord is not an endpoint of).
    pub fn wires_at_coord(&self, c: Coord) -> impl Iterator<Item=Wire> {
        let direct = self.get(c).copied().unwrap_or_default();
        let (x_ind, y_ind) = match direct.is_empty() {
            true  => (self.parallel_containing_wire(c, true), self.parallel_containing_wire(c, false)),
            false => (None, None)
        };
        
        direct.into_iter()
            .map(move |(d, l)| d.ray_wire(c, l).expect("wire should have existed"))
            .chain(x_ind)
            .chain(y_ind)
    }

    fn range<XR, YR>(&self, xrange: XR, yrange: YR) -> impl Iterator<Item = (Coord, &WireAdjacents)>
        where XR: std::ops::RangeBounds<Axis>, YR: std::ops::RangeBounds<Axis> + Clone
    {
        self.points.range(xrange)
            .flat_map(move |(&x, m)| m.range(yrange.clone()).map(move |(&y, e)| ((x, y), e)))
    }
    /// Gets all of the wires fully enveloped in the rectangle formed by points p and q.
    fn wires_in_bound(&self, p: Coord, q: Coord) -> impl Iterator<Item = Wire> {
        let (px, py) = p;
        let (qx, qy) = q;
        let [min_x, max_x] = minmax(px, qx);
        let [min_y, max_y] = minmax(py, qy);
        
        fn in_bounds(c: Coord, min_x: Axis, max_x: Axis, min_y: Axis, max_y: Axis) -> bool {
            let (x, y) = c;
            min_x <= x && x <= max_x && min_y <= y && y <= max_y
        }

        self.range(min_x..=max_x, min_y..=max_y).flat_map(move |(c0, &a)| {
            let mut adjs = a;
            std::iter::from_fn(move || {
                for d in AdjDir::NEXT {
                    if let Some(len) = adjs[d].take()
                        && let c1 = d.move_coord(c0, len.get()).expect("next endpoint should have existed")
                        && in_bounds(c1, min_x, max_x, min_y, max_y)
                    {
                        return Some(Wire::from_endpoints(c0, c1).expect("wire should have existed"));
                    }
                }

                None
            })
        })
    }

    /// Gets all the wires which overlap with the specified wire, on the same axis.
    pub fn parallel_overlapping_wires(&self, w: Wire) -> impl Iterator<Item = Wire> {
        let [p, q] = w.endpoints();
        
        let horizontal = w.horizontal();
        let p = self.parallel_containing_wire(p, horizontal)
            .map_or(p, |w| w.endpoints()[0]);
        let q = self.parallel_containing_wire(q, horizontal)
            .map_or(q, |w| w.endpoints()[1]);

        self.wires_in_bound(p, q)
    }
    
    /// Adds a wire to the range map.
    /// 
    /// This returns whether adding the wire was successful
    /// (this wire cannot overlap any other parallel wire).
    /// 
    /// Note that this will not automatically split the wire
    /// in response to existing perpendicular wires.
    pub fn add_wire(&mut self, w: Wire) -> bool {
        let no_overlapping = self.parallel_overlapping_wires(w).next().is_none();
        if no_overlapping {
            let [p, q] = w.endpoints();
            let [dprev, dnext] = AdjDir::prev_next(w.horizontal());

            let add_result0 = self.get_mut(p)[dnext].replace(w.length);
            debug_assert!(add_result0.is_none(), "Expected forwards wire addition to succeed without conflict");
            let add_result1 = self.get_mut(q)[dprev].replace(w.length);
            debug_assert!(add_result1.is_none(), "Expected backwards wire addition to succeed without conflict");
        }
        no_overlapping
    }

    /// Removes a wire from the range map.
    /// 
    /// This returns whether removing the wire was successful
    /// (this wire must exist exactly as specified in the map).
    pub fn remove_wire(&mut self, w: Wire) -> bool {
        use std::collections::btree_map::Entry;

        let [(px, py), (qx, qy)] = w.endpoints();
        let len = w.length;

        let [dprev, dnext] = AdjDir::prev_next(w.horizontal());

        // Check if the forward connection is correct and remove if so:
        if let Entry::Occupied(mut xmap) = self.points.entry(px)
            && let Entry::Occupied(mut e) = xmap.get_mut().entry(py)
            && e.get_mut()[dnext].take_if(|ml| ml == &len).is_some()
        {
            if e.get().is_empty() {
                e.remove();
                if xmap.get().is_empty() {
                    xmap.remove();
                }
            }

            // Also remove the reverse connection:
            let Entry::Occupied(mut xmap) = self.points.entry(qx) else {
                unreachable!("Map for end endpoint should've existed");
            };
            let Entry::Occupied(mut e) = xmap.get_mut().entry(qy) else {
                unreachable!("Entry for end endpoint should've existed");
            };
            e.get_mut()[dprev].take_if(|ml| ml == &len)
                .expect("Endpoint wire value should've matched expected length");

            if e.get().is_empty() {
                e.remove();
                if xmap.get().is_empty() {
                    xmap.remove();
                }
            }

            true
        } else {
            false
        }
    }

    /// Splits wire of the specified orientation at a given coordinate.
    /// 
    /// This returns the wire that was split.
    pub fn split_wire(&mut self, horizontal: bool, c: Coord) -> Option<Wire> {
        let w = self.parallel_containing_wire(c, horizontal)?;
        let [w0, w1] = w.endpoints();
        let [dprev, dnext] = AdjDir::prev_next(w.horizontal());

        let left_len = Wire::from_endpoints(w0, c)?.length;
        let right_len = Wire::from_endpoints(c, w1)?.length;

        // Update the map entries for the endpoints:
        self.get_mut(w0)[dnext].replace(left_len);
        self.get_mut(w1)[dprev].replace(right_len);

        // Add the new wire.
        let cadj = self.get_mut(c);
        let add_result0 = cadj[dprev].replace(left_len);
        debug_assert!(add_result0.is_none(), "Expected backwards wire addition to succeed without conflict");
        let add_result1 = cadj[dnext].replace(right_len);
        debug_assert!(add_result1.is_none(), "Expected forwards wire addition to succeed without conflict");
        
        Some(w)
    }

    /// Gets all of the wires defined in the map.
    pub fn wires(&self) -> impl DoubleEndedIterator<Item=Wire> {
        self.points.iter().flat_map(|(&x, m)| {
            m.iter().flat_map(move |(&y, adjs)| std::iter::chain(
                adjs.get_wire((x, y), AdjDir::XNext),
                adjs.get_wire((x, y), AdjDir::YNext),
            ))
        })
    }
}
impl std::fmt::Debug for WireRangeMap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set()
            .entries(self.wires())
            .finish()
    }
}

/// Asserts the range map matches an expected edge set.
#[cfg(test)]
pub(super) fn assert_range_map(actual: &WireRangeMap, edges: impl IntoIterator<Item=(Coord, Coord)>) {
    let mut actual_wires: Vec<_> = actual.wires().collect();
    actual_wires.sort();

    let mut expected_wires: Vec<_> = edges.into_iter()
        .map(|(p, q)| Wire::from_endpoints(p, q).expect("all expected edges should be valid"))
        .collect();
    expected_wires.sort();

    assert_eq!(actual_wires, expected_wires, "expected wires to match");
}