use std::collections::{BTreeSet, HashMap};

use crate::engine::ValueKey;
use crate::graph::{AggHandle, DynGraph, InertHandle};
use crate::middle_end::string_interner::TunnelSymbol;
use crate::middle_end::wire::range_map::CoordNeighbors;
use crate::middle_end::wire::{Wire, WireRangeMap};
use crate::middle_end::{ComponentKey, Coord};


/// A key to attach onto the wire set graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ConnKey {
    /// A component port.
    Port(ComponentKey, usize),
    /// A tunnel label, which links to the ports of all tunnels with that label.
    Tunnel(TunnelSymbol),
}
/// A key to attach onto the wire set graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MeshKey {
    /// A joint (a wire point)
    Joint(Coord),
    /// A connection with a non-wire (e.g., component ports or tunnels).
    Conn(ConnKey),
}
impl From<Coord> for MeshKey {
    fn from(value: Coord) -> Self {
        Self::Joint(value)
    }
}
impl From<ConnKey> for MeshKey {
    fn from(value: ConnKey) -> Self {
        Self::Conn(value)
    }
}
impl From<(ComponentKey, usize)> for ConnKey {
    fn from(value: (ComponentKey, usize)) -> Self {
        let (component, index) = value;
        Self::Port(component, index)
    }
}
impl From<TunnelSymbol> for ConnKey {
    fn from(value: TunnelSymbol) -> Self {
        Self::Tunnel(value)
    }
}
impl From<(ComponentKey, usize)> for MeshKey {
    fn from(value: (ComponentKey, usize)) -> Self {
        ConnKey::from(value).into()
    }
}
impl From<TunnelSymbol> for MeshKey {
    fn from(value: TunnelSymbol) -> Self {
        ConnKey::from(value).into()
    }
}
impl TryFrom<MeshKey> for (ComponentKey, usize) {
    type Error = ();

    fn try_from(value: MeshKey) -> Result<Self, Self::Error> {
        match value {
            MeshKey::Conn(ConnKey::Port(k, i)) => Ok((k, i)),
            _ => Err(())
        }
    }
}

fn vecset_remove<T: PartialEq>(arr: &mut Vec<T>, target: &T) -> Option<()> {
    let index = arr.iter().position(|t| t == target)?;
    arr.swap_remove(index);
    Some(())
}

type WSRangeMap = WireRangeMap<Vec<ConnKey>>;
type ConnMap = HashMap<ConnKey, Vec<MeshKey>>;
#[derive(Debug, Default)]
struct WireGraph {
    ranges: WSRangeMap,
    conns: ConnMap,
    components: DynGraph<MeshKey, ValueKey>,
    /// Wires which were either added or removed since the changes were last taken.
    changes: BTreeSet<Wire>
}
fn ws_neighbors<'a>(ranges: &'a WSRangeMap, conns: &'a ConnMap, k: MeshKey) -> WSNeighbors<'a> {
    fn get_iter<T>(t: Option<&Vec<T>>) -> std::slice::Iter<'_, T> {
        t.map_or_else(Default::default, |v| v.iter())
    }
    match k {
        MeshKey::Joint(c) => WSNeighbors::Wire(ranges.neighbors(c), get_iter(ranges.get_data(c))),
        MeshKey::Conn(k) => WSNeighbors::Conn(get_iter(conns.get(&k))),
    }
}
impl WireGraph {
    /// Record an added/removed wire.
    ///
    /// This toggles the wire in `changes`. Tracking an addition and removal would cancel out.
    fn track_wire(&mut self, w: Wire) {
        if !self.changes.remove(&w) {
            self.changes.insert(w);
        }
    }
    fn track_split(&mut self, w: Wire, c: Coord) {
        let [p, q] = w.endpoints();
        self.track_wire(w);
        self.track_wire(Wire::from_endpoints(p, c).expect("wire should exist"));
        self.track_wire(Wire::from_endpoints(c, q).expect("wire should exist"));
    }

    fn find_key(&self, k: MeshKey) -> Option<ValueKey> {
        self.components.get_agg(k).copied()
    }

    fn neighbors(&self, k: MeshKey) -> WSNeighbors<'_> {
        ws_neighbors(&self.ranges, &self.conns, k)
    }
    fn all_edges(&self) -> impl Iterator<Item=(Vec<[MeshKey; 2]>, ValueKey)> {
        self.components.all_edges()
            .map(|(edges, &agg)| (edges, agg))
    }
    #[cfg(test)]
    fn all_nodes(&self) -> impl Iterator<Item = MeshKey> {
        self.ranges.points().map(Into::into)
            .chain(self.conns.keys().copied().map(Into::into))
    }
    fn contains_node(&self, n: MeshKey) -> bool {
        match n {
            MeshKey::Joint(c) => self.ranges.contains(c),
            MeshKey::Conn(k) => self.conns.get(&k).is_some_and(|n| !n.is_empty()),
        }
    }
    fn contains_edge(&self, p: MeshKey, q: MeshKey) -> bool {
        self.components.contains_edge(p, q)
    }
    fn add_edge(&mut self, pk: MeshKey, qk: MeshKey, vf: &mut impl ValueFinalizer) -> bool {
        if pk == qk || self.components.contains_edge(pk, qk) {
            return false;
        }

        let succ = match (pk, qk) {
            (MeshKey::Conn(c1), MeshKey::Conn(c2)) => {
                self.conns.entry(c1).or_default().push(c2.into());
                self.conns.entry(c2).or_default().push(c1.into());
                true
            },
            (MeshKey::Joint(p), MeshKey::Joint(q)) => {
                Wire::from_endpoints(p, q).is_some_and(|w| self.ranges.add_wire(w) && {
                    self.track_wire(w);
                    true
                })
            },
            (MeshKey::Conn(c), MeshKey::Joint(p)) | (MeshKey::Joint(p), MeshKey::Conn(c)) => {
                self.ranges.get_data_mut(p).is_none_or(|m| !m.contains(&c)) && {
                    self.ranges.update_node_data(p, |n| n.push(c));
                    self.conns.entry(c).or_default().push(p.into());
                    true
                }
            },
        };

        if succ {
            assert!(self.components.insert_edge(pk, qk, VFAggHandler(vf)));
        }
        succ
    }
    fn remove_edge(&mut self, pk: MeshKey, qk: MeshKey, vf: &mut impl ValueFinalizer) -> bool {
        let succ = self.components.remove_edge(pk, qk, VFAggHandler(vf));
        if succ {
            // If removal was successful, perform removal in auxilliary data structures:
            match (pk, qk) {
                (MeshKey::Joint(p), MeshKey::Joint(q)) => {
                    let w = Wire::from_endpoints(p, q).expect("wire should exist");
                    assert!(self.ranges.remove_wire(w), "wire should exist");
                    self.track_wire(w);
                },
                (MeshKey::Joint(p), MeshKey::Conn(c)) | (MeshKey::Conn(c), MeshKey::Joint(p)) => {
                    self.ranges.update_node_data(p, |n| vecset_remove(n, &c))
                        .expect("connection should exist");
    
                    let conns = self.conns.get_mut(&c).expect("connection should exist");
                    vecset_remove(conns, &p.into());
                },
                (MeshKey::Conn(c1), MeshKey::Conn(c2)) => {
                    let [Some(v1), Some(v2)] = self.conns.get_disjoint_mut([&c1, &c2]) else {
                        panic!("connection should exist");
                    };
    
                    vecset_remove(v1, &c2.into());
                    vecset_remove(v2, &c1.into());
                },
            };
        }
        succ
    }
    /// Tries to split the wire facing the specified horizontality
    /// at the point of where `c` is.
    /// 
    /// This function will successfully split if there is a wire at `c`
    /// which can be broken up into two parts on both sides of `c`.
    fn split_at(&mut self, horizontal: bool, c: Coord, vf: &mut impl ValueFinalizer) {
        if let Some(w) = self.ranges.split_wire(horizontal, c) {
            let [p, q] = w.endpoints();
            self.track_split(w, c);

            // Note: A split may result in a merge in the case where `c` already exists as a node.
            // This can be triggered if a port is added to two crossed, but disconnected wires.
            assert!(self.components.insert_edge(p.into(), c.into(), VFAggHandler(&mut *vf)));
            assert!(self.components.insert_edge(c.into(), q.into(), VFAggHandler(&mut *vf)));
            assert!(self.components.remove_edge(p.into(), q.into(), VFAggHandler(vf)));
        }
    }
    /// Performs a join at the given coord,
    /// allowing two wires at the given point to be joined
    /// if it would make sense for the geometry of the graph.
    fn join_at(&mut self, c: Coord) {
        if let Some(w) = self.ranges.join_wire(c) {
            let [p, q] = w.endpoints();
            self.track_split(w, c);

            assert!(self.components.insert_edge(p.into(), q.into(), InertHandle::new()));
            assert!(self.components.remove_edge(p.into(), c.into(), InertHandle::new()));
            assert!(self.components.remove_edge(c.into(), q.into(), InertHandle::new()));
        }
    }
}
enum WSNeighbors<'a> {
    Wire(CoordNeighbors, std::slice::Iter<'a, ConnKey>),
    Conn(std::slice::Iter<'a, MeshKey>),
}
impl Iterator for WSNeighbors<'_> {
    type Item = MeshKey;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            WSNeighbors::Wire(it0, it1) => 
                it0.next().map(From::from)
                    .or_else(|| it1.next().map(|&k| k.into())),
            WSNeighbors::Conn(iter) => iter.next().copied(),
        }
    }
}
impl DoubleEndedIterator for WSNeighbors<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        match self {
            WSNeighbors::Wire(it0, it1) => 
                it1.next_back().map(|&k| k.into())
                    .or_else(|| it0.next().map(From::from)),
            WSNeighbors::Conn(iter) => iter.next_back().copied(),
        }
    }
}

/// Handles various operations with [`Valuekey`]s
/// that need to be handled outside of the wire set.
pub trait ValueFinalizer {
    /// Create a new value key.
    fn gen_key(&mut self) -> ValueKey;
    /// Delete the current value key.
    fn delete_key(&mut self, k: ValueKey);
    /// Recomputes and updates the value for the given value key.
    fn update_key(&mut self, k: ValueKey);
    /// Joins the objects linked to the specified keys into the [`into`] key.
    fn join(&mut self, into: ValueKey, keys: &[ValueKey]);
    /// Connects the specified ports into the value key.
    fn connect(&mut self, key: ValueKey, ports: impl IntoIterator<Item = MeshKey>);
}
impl<F: ValueFinalizer> ValueFinalizer for &mut F {
    fn gen_key(&mut self) -> ValueKey {
        (**self).gen_key()
    }
    fn delete_key(&mut self, k: ValueKey) {
        (**self).delete_key(k);
    }
    fn update_key(&mut self, k: ValueKey) {
        (**self).update_key(k);
    }
    fn join(&mut self, into: ValueKey, keys: &[ValueKey]) {
        (**self).join(into, keys);
    }
    fn connect(&mut self, key: ValueKey, ports: impl IntoIterator<Item = MeshKey>) {
        (**self).connect(key, ports);
    }
}
struct VFAggHandler<F>(F);
impl<F: ValueFinalizer> AggHandle for VFAggHandler<F> {
    type Node = MeshKey;
    type Agg = ValueKey;

    fn create(&mut self) -> Self::Agg {
        self.0.gen_key()
    }
    fn merge(&mut self, left: Self::Agg, right: Self::Agg) -> Self::Agg {
        self.0.join(left, &[right]);
        left
    }

    fn split(
        &mut self,
        a: Self::Agg,
        split_off: impl IntoIterator<Item = Self::Node>,
    ) -> (Self::Agg, Self::Agg) {
        let b = self.0.gen_key();
        self.0.connect(b, split_off);
        (a, b)
    }

    fn delete(&mut self, a: Self::Agg) {
        self.0.delete_key(a);
    }
}
/// The connection of wires in a circuit.
#[derive(Debug, Default)]
pub struct WireSet {
    graph: WireGraph,
}

impl WireSet {
    /// Find the [`ValueKey`] corresponding to a coordinate.
    /// 
    /// This is `None` if the coordinate is not connected to a wire.
    pub fn find_key<K: Into<MeshKey>>(&self, key: K) -> Option<ValueKey> {
        self.graph.find_key(key.into())
    }
    /// Finds the [`ValueKey`] corresponding to a given wire.
    /// 
    /// This is `None` if the wire is not present on the graph.
    /// The two endpoints must be joints (i.e., the specified wire cannot be a subwire).
    pub fn find_key_of_wire(&self, w: Wire) -> Option<ValueKey> {
        self.graph.find_key(w.endpoints()[0].into())
    }

    /// Splits all wires at a given coord.
    fn split_all_at(&mut self, c: Coord, vf: &mut impl ValueFinalizer) {
        self.graph.split_at(true, c, vf);
        self.graph.split_at(false, c, vf);
    }

    /// Add a wire to the graph.
    /// 
    /// This function may create or join value keys,
    /// requiring a [`ValueFinalizer`] to handle those cases.
    /// 
    /// This function may add additional wires (e.g., if a connection would result in an intersection)
    /// or subsume wires which already exist (e.g., to extend a wire).
    /// 
    /// This returns `true` if the wire was added,
    ///     or `false` if it was already covered by existing wires.
    pub fn add_wire(&mut self, w: Wire, vf: &mut impl ValueFinalizer) -> bool {
        let [p, q] = w.endpoints();

        let p = self.graph.ranges.parallel_wires_at(p, w.horizontal())
            .map(|w| w.endpoints()[1])
            .max()
            .unwrap_or(p);
        let q = self.graph.ranges.parallel_wires_at(q, w.horizontal())
            .map(|w| w.endpoints()[0])
            .min()
            .unwrap_or(q);

        if p >= q {
            return false;
        }

        self.graph.split_at(!w.horizontal, p, vf);
        self.graph.split_at(!w.horizontal, q, vf);

        // p, q now only encompasses the empty space
        let w = Wire::from_endpoints(p, q).expect("wire should exist");
        
        // Get all the intersections.
        let ix_points: Vec<_> = [p].into_iter()
            .chain(self.graph.ranges.coords_intersecting_wire(w).filter(|&c| c != p && c != q))
            .chain([q])
            .collect();
        
        for &[l, r] in ix_points.array_windows() {
            self.graph.add_edge(l.into(), r.into(), vf);
            self.graph.join_at(l);
        }
        self.graph.join_at(q);
        true
    }
    
    /// Adds a port to the graph, connecting some coordinate to the port.
    /// 
    /// This function may create keys, requiring a [`ValueFinalizer`] to handle those cases.
    ///
    /// This returns `true` if the port was added,
    ///     or `false` if it was already connected to this coordinate.
    pub fn add_port(&mut self, c: Coord, key: ComponentKey, index: usize, vf: &mut impl ValueFinalizer) -> bool {
        let port = (key, index).into();
        let succ = !self.graph.contains_edge(c.into(), port);
        if succ {
            // If point is in middle of wire, split it
            self.split_all_at(c, vf);
            assert!(self.graph.add_edge(c.into(), port, vf));
            vf.connect(self.find_key(c).unwrap(), [port]);
        }
        succ
    }

    /// Adds a tunnel to the graph, connecting its port at some coordinate to the tunnel label.
    /// 
    /// This function may create or join value keys,
    /// requiring a [`ValueFinalizer`] to handle those cases.
    /// 
    /// This returns `true` if the tunnel was added,
    ///     or `false` if addition was not possible (e.g., if edge already exists).
    pub fn add_tunnel(&mut self, c: Coord, key: ComponentKey, tunnel: TunnelSymbol, vf: &mut impl ValueFinalizer) -> bool {
        self.add_port(c, key, 0, vf) && self.graph.add_edge((key, 0).into(), tunnel.into(), vf)
    }

    /// Removes the wire from the graph.
    /// 
    /// Note that this function only removes wires that are directly connected by joints
    /// in the circuit.
    /// 
    /// This returns `true` if the wire was removed,
    ///     or `false` if there was no wire to remove.
    #[must_use]
    pub fn remove_wire(&mut self, w: Wire, vf: &mut impl ValueFinalizer) -> bool {
        let [p, q] = w.endpoints();
        
        self.graph.split_at(w.horizontal, p, vf);
        self.graph.split_at(w.horizontal, q, vf);

        let removed: Vec<_> = self.graph.ranges
            .parallel_overlapping_wires(w)
            .collect();
        
        // Nothing to remove, so no need to continue:
        if removed.is_empty() {
            return false;
        }
        for w in removed {
            let [l, r] = w.endpoints();

            assert!(self.graph.remove_edge(l.into(), r.into(), vf), "could not remove wire {l:?}-{r:?}");
            self.graph.join_at(l);
            self.graph.join_at(r);
        }

        true
    }

    /// Removes a port from the graph.
    /// 
    /// This returns `true` if the port was removed,
    ///     or `false` if it doesn't exist on the graph.
    #[must_use]
    pub fn remove_port(&mut self, key: ComponentKey, index: usize, vf: &mut impl ValueFinalizer) -> bool {
        let port = (key, index).into();
        let mut it = self.graph.neighbors(port);
        
        let Some(MeshKey::Joint(c)) = it.next() else {
            return false;
        };
        debug_assert!(it.next().is_none(), "Function port should only have 1 neighbor");

        if !self.graph.remove_edge(port, c.into(), vf) {
            return false;
        }
        debug_assert!(!self.graph.contains_node(port), "Function port should no longer exist");

        if let Some(k) = self.find_key(c) {
            // Port was disconnected from some mesh,
            // so we will need to update that mesh.
            vf.update_key(k);
        }

        self.graph.join_at(c);
        true
    }

    /// Removes a tunnel from the graph and disconnects its port from the tunnel label.
    /// 
    /// This returns whether the tunnel existed and was deleted.
    #[must_use]
    pub fn remove_tunnel(&mut self, key: ComponentKey, tunnel: TunnelSymbol, vf: &mut impl ValueFinalizer) -> bool {
        let port = (key, 0).into();
        if !self.graph.remove_edge(port, tunnel.into(), vf) {
            return false;
        }

        self.remove_port(key, 0, vf)
    }

    /// Gets all wire segments coinciding at the specified coords.
    /// 
    /// This returns all wire segments, including segments that this coord
    /// is in the middle of.
    pub fn wires_at_coord(&self, c: Coord) -> impl Iterator<Item = Wire> {
        self.graph.ranges.wires_at_coord(c)
    }

    /// Checks whether this graph has this exact wire.
    pub(crate) fn has_wire(&self, w: Wire) -> bool {
        let [p, q] = w.endpoints();
        self.graph.contains_edge(p.into(), q.into())
    }
    /// Gets the wires which were either added or removed since the changes were last taken.
    pub(crate) fn changes(&self) -> &BTreeSet<Wire> {
        &self.graph.changes
    }
    /// Takes the wires which were either added or removed since this was last called.
    pub(crate) fn take_changes(&mut self) -> BTreeSet<Wire> {
        std::mem::take(&mut self.graph.changes)
    }

    /// Gets all of the wires defined in the set.
    pub fn wires(&self) -> impl Iterator<Item=Wire> {
        self.graph.ranges.wires()
    }

    /// Gets all of the wires in the set and their associated value keys.
    pub fn wire_values_iter(&self) -> impl Iterator<Item=(Wire, ValueKey)> {
        self.graph.all_edges()
            .flat_map(|(edges, vk)| {
                edges.into_iter()
                    .filter_map(|[m1, m2]| match (m1, m2) {
                        (MeshKey::Joint(p), MeshKey::Joint(q)) => Some(Wire::from_endpoints(p, q).unwrap()),
                        _ => None
                    })
                    .map(move |w| (w, vk))
            })
    }

    /// Checks whether the two points are connected in the wire set.
    #[allow(unused)]
    pub fn is_connected(&self, p: MeshKey, q: MeshKey) -> bool {
        self.graph.find_key(p)
            .zip(self.graph.find_key(q))
            .is_some_and(|(p, q)| p == q)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashSet};

    use slotmap::SlotMap;

    use crate::middle_end::string_interner::StringInterner;

    use super::*;
    
    struct Keygen<K: slotmap::Key>(SlotMap<K, ()>);
    impl<K: slotmap::Key> Keygen<K> {
        fn new() -> Self {
            Self(Default::default())
        }
        fn gen_key(&mut self) -> K {
            self.0.insert(())
        }
        fn len(&self) -> usize {
            self.0.len()
        }
        fn is_empty(&self) -> bool {
            self.0.is_empty()
        }
    }
    impl ValueFinalizer for Keygen<ValueKey> {
        fn gen_key(&mut self) -> ValueKey {
            self.gen_key()
        }
        fn delete_key(&mut self, k: ValueKey) {
            self.0.remove(k);
        }
        fn update_key(&mut self, _: ValueKey) {}
        fn join(&mut self, _: ValueKey, keys: &[ValueKey]) {
            for &k in keys {
                self.0.remove(k);
            }
        }

        fn connect(&mut self, _: ValueKey, _: impl IntoIterator<Item = MeshKey>) {}
    }

    /// Asserts nodes of the graph are exactly the specified node list.
    fn assert_graph_nodes<const N: usize>(set: &WireSet, nodes: [Coord; N]) {
        let actual: BTreeSet<_> = set.graph.all_nodes().collect();
        let expected: BTreeSet<_> = nodes.into_iter().map(Into::into).collect();
        assert_eq!(actual, expected, "nodes in graph should match");
    }
    fn assert_graph_edges<const N: usize, K>(set: &WireSet, all_edges: [Vec<(K, K)>; N])
    where
        K: Into<MeshKey> + Copy,
    {
        use crate::middle_end::wire::minmax;

        let expected_edgemap: HashSet<_> = all_edges
            .into_iter()
            .map(|edgeset| {
                let mut set: Vec<_> = edgeset
                    .into_iter()
                    .map(|(l, r)| minmax(l.into(), r.into()))
                    .collect();
                set.sort();

                set
            })
            .collect();

        let actual_edgemap: HashSet<_> = set
            .graph
            .all_edges()
            .map(|(edges, _)| {
                let mut set: Vec<_> = edges.into_iter().map(|[l, r]| minmax(l, r)).collect();
                set.sort();

                set
            })
            .collect();

        assert_eq!(actual_edgemap, expected_edgemap, "edges did not match");
    }
    fn assert_connected(set: &WireSet, p: impl Into<MeshKey>, q: impl Into<MeshKey>) {
        let p = p.into();
        let q = q.into();

        let pk = set
            .find_key(p)
            .expect("{p:?} to be in set with an assigned value key");
        let qk = set
            .find_key(q)
            .expect("{q:?} to be in set with an assigned value key");

        assert!(pk == qk, "expected nodes {p:?}, {q:?} to be connected")
    }
    fn assert_not_connected(set: &WireSet, p: impl Into<MeshKey>, q: impl Into<MeshKey>) {
        let p = p.into();
        let q = q.into();

        let pk = set
            .find_key(p)
            .expect("{p:?} to be in set with an assigned value key");
        let qk = set
            .find_key(q)
            .expect("{q:?} to be in set with an assigned value key");

        assert!(pk != qk, "expected nodes {p:?}, {q:?} to be not connected")
    }
    fn w(p: Coord, q: Coord) -> Wire {
        Wire::from_endpoints(p, q)
            .expect("points should be 1D")
    }

    /// Assert edges of the graph are exactly the specified edge list.
    #[test]
    fn wireset_add_basic() {
        let mut keygen = Keygen::new();
        let mut ws = WireSet::default();

        let nodes @ [n00, n01, n11, n12, n02] = [(0, 0), (0, 4), (4, 4), (4, 10), (0, 10)];

        // Add nodes:
        assert!(ws.add_wire(w(n00, n01), &mut keygen));
        assert!(ws.add_wire(w(n01, n11), &mut keygen));
        assert!(ws.add_wire(w(n11, n12), &mut keygen));
        assert!(ws.add_wire(w(n01, n02), &mut keygen));

        // Check wire set was constructed correctly
        assert_graph_nodes(&ws, nodes);

        let edges = vec![(n00, n01), (n01, n11), (n11, n12), (n01, n02)];
        assert_graph_edges(&ws, [edges]);
    }

    #[test]
    fn wireset_add_duplicate() {
        let mut keygen = Keygen::new();
        let mut ws = WireSet::default();

        assert!(ws.add_wire(w((0, 0), (0, 1)), &mut keygen));
        assert!(!ws.add_wire(w((0, 0), (0, 1)), &mut keygen)); // same wire
    }

    #[test]
    fn wireset_add_join() {
        let mut keygen = Keygen::new();
        let mut ws = WireSet::default();

        let nodes @ [n00, n01, n02, n10, n11, n12] = [
            (2, 2), (2, 3), (1, 3),
            (3, 4), (3, 3), (4, 3),
        ];

        // Add nodes ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
        assert!(ws.add_wire(w(n00, n01), &mut keygen));
        assert!(ws.add_wire(w(n01, n02), &mut keygen));
        assert_connected(&ws, n00, n02);
        
        assert!(ws.add_wire(w(n10, n11), &mut keygen));
        assert!(ws.add_wire(w(n11, n12), &mut keygen));
        assert_connected(&ws, n10, n12);
        assert_not_connected(&ws, n00, n10);
        
        // Check wire set was constructed correctly
        assert_graph_nodes(&ws, nodes);

        assert_graph_edges(&ws, [
            vec![(n00, n01), (n01, n02)],
            vec![(n10, n11), (n11, n12)],
        ]);

        // Join ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
        assert!(ws.add_wire(w(n01, n11), &mut keygen));
        assert_connected(&ws, n00, n10);

        // Check wire set was constructed correctly
        assert_graph_nodes(&ws, nodes);
        assert_graph_edges(&ws, [vec![
            (n00, n01), (n01, n02),
            (n10, n11), (n11, n12),
            (n01, n11)
        ]]);
    }

    #[test]
    fn wireset_add_extend_wire() {
        // Test that if wire of same orientation is attached to the end,
        // it results in a proper extension of the wire (instead of the creation of a new wire)

        let mut keygen = Keygen::new();
        let mut ws = WireSet::default();

        let [n00, n01, n02, n03, n04, n05, n13] = [
            (1, 1), (3, 1), (5, 1), (7, 1), (9, 1), (11, 1),
            (7, 3),
        ];

        // Add nodes (1) ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
        assert!(ws.add_wire(w(n01, n02), &mut keygen));
        assert!(ws.add_wire(w(n02, n03), &mut keygen));
        assert!(ws.add_wire(w(n00, n01), &mut keygen));
        
        // Check wire set was constructed correctly
        assert_graph_nodes(&ws, [n00, n03]);
        assert_graph_edges(&ws, [vec![(n00, n03)]]);

        // Add nodes (2) ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
        assert!(ws.add_wire(w(n13, n03), &mut keygen));
        assert!(ws.add_wire(w(n03, n04), &mut keygen));
        assert!(ws.add_wire(w(n04, n05), &mut keygen));

        // Check wire set was constructed correctly
        assert_graph_nodes(&ws, [n00, n03, n13, n05]);
        
        let edges = vec![(n00, n03), (n03, n13), (n03, n05)];
        assert_graph_edges(&ws, [edges]);
    }

    #[test]
    fn wireset_add_subset() {
        let mut keygen = Keygen::new();
        let mut ws = WireSet::default();

        let [n00, n01, n02, n03] = [
            (1, 1), (3, 1), (5, 1), (7, 1)
        ];

        assert!(ws.add_wire(w(n00, n02), &mut keygen));
        assert!(ws.add_wire(w(n01, n03), &mut keygen));
        // Nothing added:
        assert!(!ws.add_wire(w(n00, n03), &mut keygen));
        assert!(!ws.add_wire(w(n00, n02), &mut keygen));
        
        // Check wire set was constructed correctly
        assert_graph_nodes(&ws, [n00, n03]);
        assert_graph_edges(&ws, [vec![(n00, n03)]]);
    }

    #[test]
    fn wireset_add_split_wire() {
        // Test that adding a wire that connects 
        // to the middle of another wire creates a junction.
        let mut keygen = Keygen::new();
        let mut ws = WireSet::default();

        let [n00, n01, n02, n11] = [
            (1, 1), (3, 1), (5, 1), (3, 3),
        ];

        // Add nodes (1) ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
        assert!(ws.add_wire(w(n00, n02), &mut keygen));
        assert!(ws.add_wire(w(n01, n11), &mut keygen));

        // Check wire set was constructed correctly
        assert_graph_nodes(&ws, [n00, n01, n02, n11]);

        let edges = vec![(n00, n01), (n01, n02), (n01, n11)];
        assert_graph_edges(&ws, [edges]);
    }

    #[test]
    fn wireset_add_draw_along() {
        // Test that if a wire's endpoint is in the middle of
        // a newly created wire,
        // the wire is automatically split with a junction.
        let mut keygen = Keygen::new();
        let mut ws = WireSet::default();

        let [n00, n01, n02, n11] = [
            (1, 1), (3, 1), (5, 1), (3, 3),
        ];

        // Add nodes (1) ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
        assert!(ws.add_wire(w(n01, n11), &mut keygen));
        assert!(ws.add_wire(w(n00, n02), &mut keygen));

        // Check wire set was constructed correctly
        assert_graph_nodes(&ws, [n00, n01, n02, n11]);

        let edges = vec![(n00, n01), (n01, n02), (n01, n11)];
        assert_graph_edges(&ws, [edges]);
    }
    
    #[test]
    fn wireset_add_on_cross_nothing() {
        let mut keygen = Keygen::new();
        let mut ws = WireSet::default();

        let [n10, n12, n11, n01, n21] = [
            (2, 1), (2, 3), (2, 2), (1, 2), (3, 2)
        ];

        // Add edges ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
        assert!(ws.add_wire(w(n10, n12), &mut keygen));
        assert!(ws.add_wire(w(n01, n21), &mut keygen));
        assert_not_connected(&ws, n10, n01);

        assert!(!ws.add_wire(w(n11, n10), &mut keygen));
        assert!(!ws.add_wire(w(n11, n12), &mut keygen));
        assert!(!ws.add_wire(w(n11, n01), &mut keygen));
        assert!(!ws.add_wire(w(n11, n21), &mut keygen));

        // Check wire set was constructed correctly
        assert_graph_nodes(&ws, [n10, n12, n01, n21]);

        let [e0, e1] = [(n10, n12), (n01, n21)];
        assert_graph_edges(&ws, [vec![e0], vec![e1]]);
    }
    
    #[test]
    fn wireset_add_on_cross_something() {
        let mut keygen = Keygen::new();
        let mut ws = WireSet::default();

        let [n10, n12, n11, n01, n21, n31, n13] = [
            (2, 1), (2, 3), (2, 2), (1, 2), (3, 2), (4, 2), (2, 5)
        ];

        // Add edges ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
        assert!(ws.add_wire(w(n10, n12), &mut keygen));
        assert!(ws.add_wire(w(n01, n21), &mut keygen));
        assert_not_connected(&ws, n10, n01);

        assert!(ws.add_wire(w(n11, n31), &mut keygen));
        assert!(ws.add_wire(w(n11, n13), &mut keygen));

        // Check wire set was constructed correctly
        assert_graph_nodes(&ws, [n10, n13, n01, n31]);

        let [e0, e1] = [(n10, n13), (n01, n31)];
        assert_graph_edges(&ws, [vec![e0], vec![e1]]);
    }

    #[test]
    fn wireset_remove_basic() {
        let mut keygen = Keygen::new();
        let mut ws = WireSet::default();

        let [n00, n01, n11, n12, n02] = [(0, 0), (0, 4), (4, 4), (4, 10), (0, 10)];

        // Add nodes:
        assert!(ws.add_wire(w(n00, n01), &mut keygen));
        assert!(ws.add_wire(w(n01, n11), &mut keygen));
        assert!(ws.add_wire(w(n11, n12), &mut keygen));
        assert!(ws.add_wire(w(n01, n02), &mut keygen));

        // Remove nodes:
        assert!(ws.remove_wire(w(n01, n02), &mut keygen));
        assert!(ws.remove_wire(w(n11, n12), &mut keygen));
        assert!(ws.remove_wire(w(n01, n11), &mut keygen));
        assert!(ws.remove_wire(w(n00, n01), &mut keygen));

        // Check correct construction
        assert_graph_nodes(&ws, []);
        assert_graph_edges::<_, MeshKey>(&ws, []);
        assert!(keygen.is_empty());
    }

    #[test]
    fn wireset_remove_overlong() {
        let mut keygen = Keygen::new();
        let mut ws = WireSet::default();

        let [n0, n1, n2] = [(0, 1), (0, 2), (0, 3)];
        
        assert!(ws.add_wire(w(n0, n1), &mut keygen));
        assert!(ws.remove_wire(w(n0, n2), &mut keygen));
        
        assert_graph_nodes(&ws, []);
        assert_graph_edges::<_, MeshKey>(&ws, []);
        assert!(keygen.is_empty());
    }

    #[test]
    fn wireset_remove_overlong2() {
        let mut keygen = Keygen::new();
        let mut ws = WireSet::default();

        let [n0, n1, n2, n3, n4, n5] = [
            (0, 0), (0, 1), (0, 2), (0, 3), (0, 4), (0, 5)
        ];
        assert!(ws.add_wire(w(n1, n2), &mut keygen));
        assert!(ws.add_wire(w(n3, n4), &mut keygen));
        assert!(ws.remove_wire(w(n0, n5), &mut keygen));
        
        assert_graph_nodes(&ws, []);
        assert_graph_edges::<_, MeshKey>(&ws, []);
        assert!(keygen.is_empty());
    }

    #[test]
    fn wireset_remove_fail() {
        let mut keygen = Keygen::new();
        let mut ws = WireSet::default();

        assert!(!ws.remove_wire(w((0, 0), (0, 1)), &mut keygen)); // Empty

        assert!(ws.add_wire(w((0, 1), (0, 2)), &mut keygen));
        assert!(!ws.remove_wire(w((0, 5), (0, 9)), &mut keygen)); // Does not exist
    }

    #[test]
    fn wireset_remove_split() {
        let mut keygen = Keygen::new();
        let mut ws = WireSet::default();

        let nodes @ [n00, n01, n02, n10, n11, n12] = [
            (2, 2), (2, 3), (1, 3),
            (3, 4), (3, 3), (4, 3),
        ];

        // Add nodes ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
        assert!(ws.add_wire(w(n00, n01), &mut keygen));
        assert!(ws.add_wire(w(n01, n02), &mut keygen));
        assert!(ws.add_wire(w(n01, n11), &mut keygen));
        assert!(ws.add_wire(w(n10, n11), &mut keygen));
        assert!(ws.add_wire(w(n11, n12), &mut keygen));
        
        // Remove nodes
        assert!(ws.remove_wire(w(n01, n11), &mut keygen));

        // Check wire set was constructed correctly
        assert_graph_nodes(&ws, nodes);
        assert_graph_edges(&ws, [
            vec![(n00, n01), (n01, n02)],
            vec![(n10, n11), (n11, n12)],
        ]);
        assert_eq!(keygen.len(), 2);
    }

    #[test]
    fn wireset_remove_joint_erase() {
        let mut keygen = Keygen::new();
        let mut ws = WireSet::default();

        let [n00, n01, n02, n11] = [
            (0, 0), (0, 1), (0, 2), (1, 1),
        ];

        // Add nodes ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
        assert!(ws.add_wire(w(n00, n01), &mut keygen));
        assert!(ws.add_wire(w(n01, n11), &mut keygen));
        assert!(ws.add_wire(w(n01, n02), &mut keygen));
        
        // Remove nodes
        assert!(ws.remove_wire(w(n01, n11), &mut keygen));

        // Check wire set constructed correctly
        assert_graph_nodes(&ws, [n00, n02]);
        assert_graph_edges(&ws, [vec![(n00, n02)]]);
        assert_eq!(keygen.len(), 1);
    }

    #[test]
    fn wireset_remove_subset() {
        let mut keygen = Keygen::new();
        let mut ws = WireSet::default();

        let nodes @ [n00, n01, n02, n03] = [
            (0, 0), (0, 1), (0, 2), (0, 3)
        ];

        // Test ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
        assert!(ws.add_wire(w(n00, n03), &mut keygen));
        assert!(ws.remove_wire(w(n01, n02), &mut keygen));

        // Check wire set constructed correctly
        assert_graph_nodes(&ws, nodes);

        assert_graph_edges(&ws, [
            vec![(n00, n01)], vec![(n02, n03)]
        ]);
        assert_eq!(keygen.len(), 2);
    }

    #[test]
    fn wireset_remove_no_split() {
        let mut keygen = Keygen::new();
        let mut ws = WireSet::default();

        let [n00, n01, n02, n10, n11, n12] = [
            (0, 0), (0, 4), (0, 8),
            (4, 0), (4, 4), (4, 8)
            ];

        // Add nodes:
        assert!(ws.add_wire(w(n00, n01), &mut keygen));
        assert!(ws.add_wire(w(n01, n11), &mut keygen));
        assert!(ws.add_wire(w(n11, n10), &mut keygen));
        assert!(ws.add_wire(w(n10, n00), &mut keygen));
        assert!(ws.add_wire(w(n11, n12), &mut keygen));
        assert!(ws.add_wire(w(n12, n02), &mut keygen));
        assert!(ws.add_wire(w(n02, n01), &mut keygen));

        // Remove nodes:
        assert!(ws.remove_wire(w(n01, n11), &mut keygen));
        assert_graph_edges(&ws, [vec![
            (n00, n02),
            (n10, n12),
            (n10, n00),
            (n12, n02),
        ]]);
        assert_eq!(keygen.len(), 1);
    }

    #[test]
    fn wireset_remove_slice_two() {
        let mut keygen = Keygen::new();
        let mut ws = WireSet::default();

        let [n00, n01, n02, n03, n04, n05] = [
            (0, 0), (0, 1), (0, 2), (0, 3), (0, 4), (0, 5)
        ];

        // Test ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
        assert!(ws.add_wire(w(n00, n02), &mut keygen));
        assert!(ws.add_wire(w(n03, n05), &mut keygen));
        assert_not_connected(&ws, n00, n03);
        
        assert!(ws.remove_wire(w(n01, n04), &mut keygen));

        // Check wire set constructed correctly
        assert_graph_nodes(&ws, [n00, n01, n04, n05]);

        let [e0, e1] = [(n00, n01), (n04, n05)];
        assert_graph_edges(&ws, [vec![e0], vec![e1]]);
        assert_eq!(keygen.len(), 2);
    }

    #[test]
    fn wireset_remove_intersect() {
        let mut keygen = Keygen::new();
        let mut ws = WireSet::default();

        let [n01, n02, n10, n11, n12, n13, n21, n22] = [
                    (0, 1), (0, 2),
            (1, 0), (1, 1), (1, 2), (1, 3),
                    (2, 1), (2, 2),
        ];

        // Add nodes ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
        assert!(ws.add_wire(w(n11, n12), &mut keygen));
        assert!(ws.add_wire(w(n01, n11), &mut keygen));
        assert!(ws.add_wire(w(n11, n21), &mut keygen));
        assert!(ws.add_wire(w(n02, n12), &mut keygen));
        assert!(ws.add_wire(w(n12, n22), &mut keygen));
        assert!(ws.add_wire(w(n10, n11), &mut keygen));
        assert!(ws.add_wire(w(n12, n13), &mut keygen));
        
        // Remove nodes
        assert!(ws.remove_wire(w(n10, n13), &mut keygen));

        // Check wire set was constructed correctly
        assert_graph_nodes(&ws, [n01, n21, n02, n22]);
        assert_graph_edges(&ws, [
            vec![(n01, n21)], vec![(n02, n22)],
        ]);
        assert_eq!(keygen.len(), 2);
    }

    #[test]
    fn wireset_mid_port() {
        let mut value_keygen = Keygen::new();
        let mut comp_keygen = Keygen::new();
        let mut ws = WireSet::default();

        let [n00, n01, n02] = [
            (0, 0), (0, 1), (0, 2)
        ];
        let port = (comp_keygen.gen_key(), 0);
        // Test ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
        // Add a wire and put a port in the middle of it.
        assert!(ws.add_wire(w(n00, n02), &mut value_keygen));
        assert!(ws.add_port(n01, port.0, port.1, &mut value_keygen));
        assert_connected(&ws, n00, port);

        assert_graph_edges::<_, MeshKey>(&ws, [vec![
            (n00.into(), n01.into()), (n01.into(), n02.into()), (n01.into(), port.into())
        ]]);

        // Remove one of the split wires and readd it.
        assert!(ws.remove_wire(w(n01, n02), &mut value_keygen));
        assert!(ws.add_wire(w(n01, n02), &mut value_keygen));
        assert_connected(&ws, n00, n02);

        // Adding wires should be the same because the port still exists.
        assert_graph_edges::<_, MeshKey>(&ws, [vec![
            (n00.into(), n01.into()), (n01.into(), n02.into()), (n01.into(), port.into())
        ]]);


        // Remove the port.
        assert!(ws.remove_port(port.0, port.1, &mut value_keygen));
        assert_graph_edges(&ws, [vec![(n00, n02)]]);
    }
    #[test]
    fn wireset_mid_port_2() {
        let mut value_keygen = Keygen::new();
        let mut comp_keygen = Keygen::new();
        let mut ws = WireSet::default();

        let [n00, n01, n02] = [
            (0, 0), (0, 1), (0, 2)
        ];
        let port = (comp_keygen.gen_key(), 0);
        // Test ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
        // Add a port and put a wire in the middle of it
        
        assert!(ws.add_port(n01, port.0, port.1, &mut value_keygen));
        assert!(ws.add_wire(w(n00, n02), &mut value_keygen));
        assert_connected(&ws, port, n00);

        assert_graph_edges::<_, MeshKey>(&ws, [vec![
            (n00.into(), n01.into()), (n01.into(), n02.into()), (n01.into(), port.into())
        ]]);

        // Remove one of the split wires and readd it.
        assert!(ws.remove_wire(w(n01, n02), &mut value_keygen));
        assert!(ws.add_wire(w(n01, n02), &mut value_keygen));
        assert_connected(&ws, n00, n02);

        // Adding wires should be the same because the port still exists.
        assert_graph_edges::<_, MeshKey>(&ws, [vec![
            (n00.into(), n01.into()), (n01.into(), n02.into()), (n01.into(), port.into())
        ]]);


        // Remove the port.
        assert!(ws.remove_port(port.0, port.1, &mut value_keygen));
        assert_graph_edges(&ws, [vec![(n00, n02)]]);
    }

    #[test]
    fn wireset_cross_port() {
        let mut value_keygen = Keygen::new();
        let mut comp_keygen = Keygen::new();
        let mut ws = WireSet::default();

        let [_, n01, _, n10, n11, n12, _, n21, _] = [
            (0, 0), (0, 1), (0, 2),
            (1, 0), (1, 1), (1, 2),
            (2, 0), (2, 1), (2, 2),
        ];
        let port = (comp_keygen.gen_key(), 0);
        // Test ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
        // Add a cross of unconnected wires.
        assert!(ws.add_wire(w(n10, n12), &mut value_keygen));
        assert!(ws.add_wire(w(n01, n21), &mut value_keygen));
        
        assert_not_connected(&ws, n10, n01);
        assert_graph_edges(&ws, [vec![(n10, n12)], vec![(n01, n21)]]);

        // Add a port to the middle.
        assert!(ws.add_port(n11, port.0, port.1, &mut value_keygen));
        
        // Adding wires should be the same because the port still exists.
        assert_connected(&ws, n10, n01);
        assert_graph_edges::<_, MeshKey>(&ws, [vec![
            (n10.into(), n11.into()), (n11.into(), n12.into()),
            (n01.into(), n11.into()), (n11.into(), n21.into()),
            (n11.into(), port.into())
        ]]);
    }

    #[test]
    fn wireset_useless_tunnel() {
        let mut value_keygen = Keygen::new();
        let mut comp_keygen = Keygen::new();
        let mut tunnel_gen = StringInterner::default();
        let mut ws = WireSet::default();

        let [n00, n01, n10, n11] = [(1, 1), (1, 2), (3, 2), (3, 3)];
        
        // Setup:
        let tun = tunnel_gen.add_ref("tunnel!!!");
        let [t1, t2] = [comp_keygen.gen_key(), comp_keygen.gen_key()];
        assert!(ws.add_tunnel(n00, t1, tun, &mut value_keygen));
        assert!(ws.add_tunnel(n11, t2, tun, &mut value_keygen));
        assert_connected(&ws, n00, n11);

        assert!(ws.add_wire(Wire::from_endpoints(n00, n01).unwrap(), &mut value_keygen));
        assert!(ws.add_wire(Wire::from_endpoints(n10, n11).unwrap(), &mut value_keygen));
        assert_connected(&ws, n01, tun);
        assert_connected(&ws, n11, tun);

        // Connect meshes:
        assert!(ws.add_wire(Wire::from_endpoints(n01, n10).unwrap(), &mut value_keygen));
        assert_connected(&ws, n00, n10);

        // Delete tunnel:
        assert!(ws.remove_tunnel(t1, tun, &mut value_keygen));
        assert_eq!(value_keygen.len(), 1);
    }

    #[test]
    fn wireset_tunnel_then_dc() {
        let mut value_keygen = Keygen::new();
        let mut comp_keygen = Keygen::new();
        let mut tunnel_gen = StringInterner::default();
        let mut ws = WireSet::default();

        let [n00, n01, n10, n11] = [(1, 1), (1, 2), (3, 2), (3, 3)];
        
        // Setup:
        let tun = tunnel_gen.add_ref("tunnel!!!");
        let [t1, t2] = [comp_keygen.gen_key(), comp_keygen.gen_key()];
        assert!(ws.add_tunnel(n00, t1, tun, &mut value_keygen));
        assert!(ws.add_tunnel(n11, t2, tun, &mut value_keygen));
        assert_connected(&ws, n00, n11);

        assert!(ws.add_wire(Wire::from_endpoints(n00, n01).unwrap(), &mut value_keygen));
        assert!(ws.add_wire(Wire::from_endpoints(n10, n11).unwrap(), &mut value_keygen));
        assert_connected(&ws, n01, tun);
        assert_connected(&ws, n11, tun);

        // Delete tunnel:
        assert!(ws.remove_tunnel(t1, tun, &mut value_keygen));
        assert_not_connected(&ws, n00, n11);
        assert_eq!(value_keygen.len(), 2);
    }
}