use std::collections::BTreeMap;
use std::num::NonZero;

use crate::middle_end::{Axis, Coord};
use crate::middle_end::wire::Wire;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum AdjDir {
    XNext, YNext, XPrev, YPrev
}
impl AdjDir {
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

pub(crate) trait IsEmpty {
    fn is_empty(&self) -> bool;
}
impl<T: IsEmpty> IsEmpty for &'_ T {
    fn is_empty(&self) -> bool {
        (**self).is_empty()
    }
}
impl IsEmpty for () {
    fn is_empty(&self) -> bool {
        true
    }
}
impl<T> IsEmpty for Vec<T> {
    fn is_empty(&self) -> bool {
        self.is_empty()
    }
}
impl<T> IsEmpty for Option<T> {
    fn is_empty(&self) -> bool {
        self.is_none()
    }
}
impl<A: IsEmpty, B: IsEmpty> IsEmpty for (A, B) {
    fn is_empty(&self) -> bool {
        self.0.is_empty() && self.1.is_empty()
    }
}
impl IsEmpty for WireAdjacents {
    fn is_empty(&self) -> bool {
        (*self).is_empty()
    }
}
impl<T> IsEmpty for std::collections::HashSet<T> {
    fn is_empty(&self) -> bool {
        self.is_empty()
    }
}
type NodeEntry<T = ()> = (T, WireAdjacents);
#[derive(Clone, Copy, Default, Debug)]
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

    /// Checks if the edges are joinable, returning the horizontality, the (-) length, and the (+) length.
    fn joinable(&self) -> Option<(bool, NonZero<Axis>, NonZero<Axis>)> {
        match self.edges {
            [Some(px), None, Some(nx), None] => Some((true, nx, px)),
            [None, Some(py), None, Some(ny)] => Some((false, ny, py)),
            _ => None
        }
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

#[derive(Default)]
struct WireAdjacentsIter(WireAdjacents, std::array::IntoIter<AdjDir, 4>);
impl Iterator for WireAdjacentsIter {
    type Item = (AdjDir, NonZero<Axis>);

    fn next(&mut self) -> Option<Self::Item> {
        Some(loop {
            let d = self.1.next()?;
            if let Some(l) = self.0[d].take() {
                break (d, l);
            }
        })
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.0.len();
        (len, Some(len))
    }
}
impl DoubleEndedIterator for WireAdjacentsIter {
    fn next_back(&mut self) -> Option<Self::Item> {
        Some(loop {
            let d = self.1.next_back()?;
            if let Some(l) = self.0[d].take() {
                break (d, l);
            }
        })
    }
}
impl ExactSizeIterator for WireAdjacentsIter {}
impl IntoIterator for WireAdjacents {
    type IntoIter = WireAdjacentsIter;
    type Item = <Self::IntoIter as Iterator>::Item;

    fn into_iter(self) -> Self::IntoIter {
        WireAdjacentsIter(self, AdjDir::ALL.into_iter())
    }
}

#[derive(Default)]
pub struct CoordNeighbors {
    adj: WireAdjacentsIter,
    coord: Coord
}
impl Iterator for CoordNeighbors {
    type Item = Coord;

    fn next(&mut self) -> Option<Self::Item> {
        let (d, l) = self.adj.next()?;
        Some(d.move_coord(self.coord, l.get()).expect("coord to exist"))
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.adj.len();
        (len, Some(len))
    }
}
impl DoubleEndedIterator for CoordNeighbors {
    fn next_back(&mut self) -> Option<Self::Item> {
        let (d, l) = self.adj.next_back()?;
        Some(d.move_coord(self.coord, l.get()).expect("coord to exist"))
    }
}
impl ExactSizeIterator for CoordNeighbors {}

/// Map which allows one to efficiently find parallel overlapping wires.
#[derive(Default)]
pub struct WireRangeMap<T = ()> {
    /// Each node in a map[x, map[y, edges]] format
    points: BTreeMap<Axis, BTreeMap<Axis, NodeEntry<T>>>,
}
impl<T> WireRangeMap<T> {
    /// Gets the entry for wire joint `c`, returning None if it does not exist.
    fn get(&self, c: Coord) -> Option<&NodeEntry<T>> {
        let (x, y) = c;
        self.points.get(&x)?.get(&y)
    }
    /// Gets a mutable reference to the entry for wire joint `c`, returning None if it does not exist.
    fn get_mut(&mut self, c: Coord) -> Option<&mut NodeEntry<T>> {
        let (x, y) = c;
        self.points.get_mut(&x)?.get_mut(&y)
    }
    /// Gets a mutable reference to the entry for wire joint `c`, creating it if it does not exist.
    /// 
    /// Note that if this method is used, a new edge (or non-empty data) must be unconditionally added
    /// to the newly created node to prevent correctness issues.
    fn upsert(&mut self, c: Coord) -> &mut NodeEntry<T>
        where T: Default
    {
        let (x, y) = c;
        self.points.entry(x).or_default().entry(y).or_default()
    }
    fn update_node<R>(&mut self, c: Coord, f: impl FnOnce(&mut NodeEntry<T>) -> R) -> R
        where T: Default + IsEmpty
    {
        use std::collections::btree_map::Entry;
        let (x, y) = c;

        let mut xmap = match self.points.entry(x) {
            Entry::Vacant(e) => e.insert_entry(Default::default()),
            Entry::Occupied(e) => e,
        };
        let mut e = match xmap.get_mut().entry(y) {
            Entry::Vacant(e) => e.insert_entry(Default::default()),
            Entry::Occupied(e) => e,
        };

        let result = f(e.get_mut());

        // Cleanup extraneous entries:
        if e.get().is_empty() {
            e.remove();
            if xmap.get().is_empty() {
                xmap.remove();
            }
        }

        result
    }

    pub fn get_data(&self, c: Coord) -> Option<&T> {
        Some(&self.get(c)?.0)
    }
    pub fn get_data_mut(&mut self, c: Coord) -> Option<&mut T> {
        Some(&mut self.get_mut(c)?.0)
    }
    pub fn update_node_data<R>(&mut self, c: Coord, f: impl FnOnce(&mut T) -> R) -> R
        where T: Default + IsEmpty
    {
        self.update_node(c, |(d, _)| f(d))
    }

    /// Gets the adjacents for wire joint `c`, 
    /// returning an empty adjacents list if `c` does not exist.
    fn get_adjacents(&self, c: Coord) -> WireAdjacents {
        self.get(c).map_or_else(Default::default, |&(_, a)| a)
    }

    /// Gets all points defined by the map in the specified bounds.
    fn points_in_region<XR, YR>(&self, xrange: XR, yrange: YR) -> impl DoubleEndedIterator<Item = (Coord, &NodeEntry<T>)>
        where XR: std::ops::RangeBounds<Axis>, YR: std::ops::RangeBounds<Axis> + Clone
    {
        self.points.range(xrange)
            .flat_map(move |(&x, m)| m.range(yrange.clone()).map(move |(&y, e)| ((x, y), e)))
    }

    /// Finds all of the points in the map, starting at (and including) coord `c` and moving in direction `dir`.
    fn ray(&self, c: Coord, dir: AdjDir) -> impl Iterator<Item=(Coord, &NodeEntry<T>)> {
        enum It2<A, B> { A(A), B(B) }
        impl<A: Iterator, B: Iterator<Item = A::Item>> Iterator for It2<A, B> {
            type Item = A::Item;
        
            fn next(&mut self) -> Option<Self::Item> {
                match self {
                    It2::A(it) => it.next(),
                    It2::B(it) => it.next()
                }
            }
        }
        
        let (x, y) = c;
        match dir {
            AdjDir::XNext => It2::A(self.points_in_region(x..=Axis::MAX, y..=y)),
            AdjDir::YNext => It2::A(self.points_in_region(x..=x, y..=Axis::MAX)),
            AdjDir::XPrev => It2::B(self.points_in_region(Axis::MIN..=x, y..=y).rev()),
            AdjDir::YPrev => It2::B(self.points_in_region(x..=x, Axis::MIN..=y).rev()),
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
        let (s, (_, adj)) = match ray_it.next() {
            Some((s, (_, adj))) if s == c => match adj[dprev].is_some() || adj[dnext].is_some() {
                // Skip if the point is an endpoint of a parallel wire at `c`.
                true => None,
                // The parallel containing wire is not this endpoint, so we have to move back
                false => ray_it.next()
            },
            p => p
        }?;

        adj.get_wire(s, dnext).filter(|w| w.contains(c))
    }

    pub fn contains(&self, c: Coord) -> bool {
        let (x, y) = c;
        self.points.get(&x).is_some_and(|m| m.contains_key(&y))
    }

    pub fn neighbors(&self, coord: Coord) -> CoordNeighbors {
        CoordNeighbors {
            adj: self.get_adjacents(coord).into_iter(),
            coord
        }
    }
    /// Gets all of the wires at the coord in the parallel direction.
    /// 
    /// Note that this is eager, and will produce all of the wires on invocation.
    pub fn parallel_wires_at(&self, c: Coord, horizontal: bool) -> impl DoubleEndedIterator<Item=Wire> {
        let direct = self.get_adjacents(c);
        let [dprev, dnext] = AdjDir::prev_next(horizontal);

        let wprev = direct.get_wire(c, dprev);
        let wnext = direct.get_wire(c, dnext);
        let ind = match wprev.is_none() && wnext.is_none() {
            true => self.parallel_containing_wire(c, horizontal),
            false => None
        };

        std::iter::chain(wprev, wnext).chain(ind)
    }
    /// Gets all of the wires at the coord
    /// (including those that the coord is not an endpoint of).
    pub fn wires_at_coord(&self, c: Coord) -> impl DoubleEndedIterator<Item=Wire> {
        self.parallel_wires_at(c, true)
            .chain(self.parallel_wires_at(c, false))
    }

    pub fn coords_intersecting_wire(&self, w: Wire) -> impl DoubleEndedIterator<Item = Coord> {
        let [(px, py), (qx, qy)] = w.endpoints();
        self.points_in_region(px..=qx, py..=qy)
            .map(|(c, _)| c)
    }

    /// Gets all the wires which overlap with the specified wire, on the same axis.
    pub fn parallel_overlapping_wires(&self, w: Wire) -> impl DoubleEndedIterator<Item = Wire> {
        let [s, q @ (qx, qy)] = w.endpoints();
        
        let horizontal = w.horizontal();
        let (px, py) = self.parallel_containing_wire(s, horizontal)
            .map_or(s, |w| w.endpoints()[0]);
        let [_, dnext] = AdjDir::prev_next(horizontal);

        self.points_in_region(px..=qx, py..=qy)
            .filter(move |&(c, _)| c != q)
            .filter_map(move |(c, (_, a))| a.get_wire(c, dnext))
    }
    
    /// Adds a wire to the range map.
    /// 
    /// This returns whether adding the wire was successful
    /// (this wire cannot overlap any other parallel wire).
    /// 
    /// Note that this will not automatically split the wire
    /// in response to existing perpendicular wires.
    pub fn add_wire(&mut self, w: Wire) -> bool
        where T: Default
    {
        let no_overlapping = self.parallel_overlapping_wires(w).next().is_none();
        if no_overlapping {
            let [p, q] = w.endpoints();
            let [dprev, dnext] = AdjDir::prev_next(w.horizontal());

            let add_result0 = self.upsert(p).1[dnext].replace(w.length);
            debug_assert!(add_result0.is_none(), "Expected forwards wire addition to succeed without conflict");
            let add_result1 = self.upsert(q).1[dprev].replace(w.length);
            debug_assert!(add_result1.is_none(), "Expected backwards wire addition to succeed without conflict");
        }
        no_overlapping
    }

    /// Removes a wire from the range map.
    /// 
    /// This returns whether removing the wire was successful
    /// (this wire must exist exactly as specified in the map).
    pub fn remove_wire(&mut self, w: Wire) -> bool
        where T: Default + IsEmpty
    {
        let [p, q] = w.endpoints();
        let len = w.length;

        let [dprev, dnext] = AdjDir::prev_next(w.horizontal());

        fn take_if_eq<T: PartialEq>(o: &mut Option<T>, len: &T) -> bool {
            o.take_if(|ml| ml == len).is_some()
        }
        let removed = self.update_node(p, |(_, adj)| take_if_eq(&mut adj[dnext], &len));
        if removed {
            assert!(
                self.update_node(q, |(_, adj)| take_if_eq(&mut adj[dprev], &len)),
                "Opposite direction should have been removable"
            );
        }
        removed
    }

    /// Splits wire of the specified orientation at a given coordinate.
    /// 
    /// This returns the wire that was split.
    pub fn split_wire(&mut self, horizontal: bool, c: Coord) -> Option<Wire>
        where T: Default
    {
        let w = self.parallel_containing_wire(c, horizontal)?;
        let [w0, w1] = w.endpoints();
        let [dprev, dnext] = AdjDir::prev_next(w.horizontal());

        let left_len = Wire::from_endpoints(w0, c)?.length;
        let right_len = Wire::from_endpoints(c, w1)?.length;

        // Update the map entries for the endpoints:
        self.upsert(w0).1[dnext].replace(left_len);
        self.upsert(w1).1[dprev].replace(right_len);

        // Add the new wire.
        let (_, cadj) = self.upsert(c);
        let add_result0 = cadj[dprev].replace(left_len);
        debug_assert!(add_result0.is_none(), "Expected backwards wire addition to succeed without conflict");
        let add_result1 = cadj[dnext].replace(right_len);
        debug_assert!(add_result1.is_none(), "Expected forwards wire addition to succeed without conflict");
        
        Some(w)
    }

    pub fn join_wire(&mut self, c: Coord) -> Option<Wire>
        where T: IsEmpty + Default
    {
        use std::collections::btree_map::Entry;

        let (x, y) = c;
        if let Entry::Occupied(mut xmap) = self.points.entry(x)
            && let Entry::Occupied(mut e) = xmap.get_mut().entry(y)
            && e.get().0.is_empty() // data exists = not joinable
        {
            let (_, adj) = e.get_mut();
            let (horizontal, llen, rlen) = adj.joinable()?;
    
            e.remove();
            if xmap.get().is_empty() {
                xmap.remove();
            }

            let [dprev, dnext] = AdjDir::prev_next(horizontal);
            let p = dprev.move_coord(c, llen.get()).expect("Point should exist");
            let q = dnext.move_coord(c, rlen.get()).expect("Point should exist");
            let w = Wire::from_endpoints(p, q).expect("Wire should exist");
            
            self.upsert(p).1[dnext].replace(w.length);
            self.upsert(q).1[dprev].replace(w.length);

            Some(w)
        } else {
            None
        }
    }

    #[cfg(test)]
    pub fn points(&self) -> impl DoubleEndedIterator<Item=Coord> {
        self.points_in_region(.., ..)
            .map(|(c, _)| c)
    }
    /// Gets all of the wires defined in the map.
    pub fn wires(&self) -> impl DoubleEndedIterator<Item=Wire> {
        self.points_in_region(.., ..)
            .flat_map(|(c, (_, adjs))| std::iter::chain(
                adjs.get_wire(c, AdjDir::XNext),
                adjs.get_wire(c, AdjDir::YNext),
            ))
    }
}
impl<T: std::fmt::Debug> std::fmt::Debug for WireRangeMap<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WireRangeMap")
            .field("nodes", &std::fmt::from_fn(|f| {
                f.debug_map()
                    .entries(self.points_in_region(.., ..).map(|(c, (t, _))| (c, t)))
                    .finish()
            }))
            .field("wires", &std::fmt::from_fn(|f| {
                f.debug_set()
                    .entries(self.wires())
                    .finish()
            }))
            .finish()
    }
}

/// Asserts the range map matches an expected edge set.
#[cfg(test)]
#[expect(unused)]
pub(super) fn assert_range_map(actual: &WireRangeMap, edges: impl IntoIterator<Item=(Coord, Coord)>) {
    let mut actual_wires: Vec<_> = actual.wires().collect();
    actual_wires.sort();

    let mut expected_wires: Vec<_> = edges.into_iter()
        .map(|(p, q)| Wire::from_endpoints(p, q).expect("all expected edges should be valid"))
        .collect();
    expected_wires.sort();

    assert_eq!(actual_wires, expected_wires, "expected wires to match");
}