use std::collections::hash_map::{Entry, Keys};
use std::collections::{HashMap, HashSet};
use std::fmt::Debug;
use std::hash::Hash;

use rand::rngs::SmallRng;
use rand::{Rng, RngExt, SeedableRng};
use slotmap::{Key, SlotMap, SparseSecondaryMap, new_key_type};

use crate::engine::debug::DebugMap;

// Children indices:
const L: usize = 0;
const R: usize = 1;

new_key_type! {
    struct ITKey;
}

struct ImplicitTreap<R = SmallRng> {
    arena: SlotMap<ITKey, ITNode>,
    rng: R,
}
#[derive(Debug)]
struct ITNode {
    /// Node's parent. If not present, this node is a root.
    parent: Option<ITKey>,
    /// Node's two children.
    ///
    /// Per max heap property, both children's priorities must be smaller than this node's priority,
    /// and per BST property, the left child's subtree precedes this node sequentially,
    ///     and the right child's subtree follows this node sequentially.
    children: [Option<ITKey>; 2],

    /// Heap priority.
    priority: u32,
    /// Size of this node's subtree.
    size: usize,
}

impl<R: Rng> ImplicitTreap<R> {
    pub fn with_rng(rng: R) -> Self {
        Self {
            arena: Default::default(),
            rng,
        }
    }
}
impl ImplicitTreap {
    /// Constructs a new implicit treap.
    pub fn new() -> Self {
        Self::default()
    }

    fn find_root_and_index(&self, mut k: ITKey) -> (ITKey, usize) {
        // The index is the number of nodes left of this node.
        // Everything on the left subtree is left of this node.
        let mut index = self.size_of(self.arena[k].children[L]);
        loop {
            match self.arena[k].parent {
                Some(p) => {
                    // If our current was the right child,
                    // everything on the left child and the parent is smaller.
                    if self.arena[p].children[R] == Some(k) {
                        index += self.size_of(self.arena[p].children[L]) + 1;
                    }
                    k = p;
                }
                None => return (k, index),
            }
        }
    }
    /// Finds the root of the tree linked to the specified node.
    pub fn find_root(&self, k: ITKey) -> ITKey {
        self.find_root_and_index(k).0
    }
    /// Checks whether the two keys are in the same tree (are connected).
    pub fn connected(&self, k0: ITKey, k1: ITKey) -> bool {
        self.find_root(k0) == self.find_root(k1)
    }
    /// Returns an iterator of all keys on this node's subtree
    /// (is the node or is a descendant of the node).
    fn subtree_iter(&self, root: ITKey) -> impl Iterator<Item = ITKey> {
        let mut frontier = vec![root];
        std::iter::from_fn(move || {
            let curr = frontier.pop()?;
            // Add children:
            let [cl, cr] = self.arena[curr].children;
            frontier.extend(cl);
            frontier.extend(cr);

            Some(curr)
        })
    }
    /// Returns an iterator of all keys connected to this one.
    fn component_iter(&self, target: ITKey) -> impl Iterator<Item = ITKey> {
        self.subtree_iter(self.find_root(target))
    }

    /// Constructs a new tree with a single node and returns the key to the node.
    pub fn make_tree(&mut self) -> ITKey {
        self.arena.insert(ITNode {
            parent: None,
            children: [None; 2],

            priority: self.rng.random(),
            size: 1,
        })
    }
    /// Pushes a new node to the end of the tree which the `target` key belongs to,
    /// and returns the key to the new node.
    pub fn push(&mut self, target: ITKey) -> ITKey {
        let r = self.find_root(target);
        let n = self.make_tree();

        self.merge(r, n)
    }
    fn shift_raw(&mut self, target: ITKey) -> (ITKey, Option<ITKey>) {
        let pair @ (removed, _) = match self.is_singleton(target) {
            true => (target, None),
            false => {
                let (removed, rest) = self.split(target, 1)
                    .expect("Tree has at least two elements, and therefore should've been able to be successfully split");
                (removed, Some(rest))
            }
        };

        self.arena.remove(removed);
        pair
    }
    /// Removes the node at the start of the tree which the `target` key belongs to,
    /// returning the key that was formerly associated with the node.
    ///
    /// Note that the key of the removed node should not be used to index back into this struct,
    ///     as the index is no longer valid and is not associated with any node.
    pub fn shift(&mut self, target: ITKey) -> ITKey {
        self.shift_raw(target).0
    }

    /// Returns the size of the subtree associated with the key
    /// (i.e., the node and all of its descendants), or 0 if None.
    fn size_of(&self, m_root: Option<ITKey>) -> usize {
        m_root.map_or(0, |k| self.arena[k].size)
    }
    /// Checks whether the node has no parents or children.
    fn is_singleton(&self, p: ITKey) -> bool {
        self.arena[p].parent.is_none() && self.arena[p].size == 1
    }
    /// Repairs the size of the node `p` after its children were updated.
    fn fix_family_size(&mut self, p: ITKey) {
        let [cl, cr] = self.arena[p].children;
        self.arena[p].size = 1 + self.size_of(cl) + self.size_of(cr);
    }

    /// Splits the tree associated with the key at the specified index,
    /// returning the new left and right trees that generates as a result.
    ///
    /// If there was no split (because the index is either the start or end),
    ///     this returns nothing (the tree can be derived as `find_root(target)`).
    ///
    /// This is similar to `slice::split_at`, in that
    /// - the left tree consists of all nodes in `tree[0..index]`, and
    /// - the right tree consists of all nodes in `tree[index..]`.
    pub fn split(&mut self, target: ITKey, index: usize) -> Option<(ITKey, ITKey)> {
        fn split_rec(
            this: &mut ImplicitTreap,
            mk: Option<ITKey>,
            index: usize,
        ) -> (Option<ITKey>, Option<ITKey>) {
            // Shortcuts:
            if index >= this.size_of(mk) {
                return (mk, None);
            } else if index == 0 {
                return (None, mk);
            }
            let Some(k) = mk else { return (None, None) };

            // Here, index in 1..size
            let left_sz = this.size_of(this.arena[k].children[L]);
            let (l, r, old_ch, new_ch) = if left_sz < index {
                // Split right tree.
                // Left part of the split rejoins the left tree.
                let (cl, cr) = split_rec(this, this.arena[k].children[R], index - left_sz - 1);
                let old_ch = std::mem::replace(&mut this.arena[k].children[R], cl);
                (Some(k), cr, old_ch, cl)
            } else {
                // Split left tree.
                // Right part of the split rejoins the right tree.
                let (cl, cr) = split_rec(this, this.arena[k].children[L], index);
                let old_ch = std::mem::replace(&mut this.arena[k].children[L], cr);
                (cl, Some(k), old_ch, cr)
            };

            // Repair tree:
            if let Some(c) = old_ch {
                this.arena[c].parent.take();
            }
            if let Some(c) = new_ch {
                this.arena[c].parent.replace(k);
            }
            this.fix_family_size(k);

            (l, r)
        }

        let (l, r) = split_rec(self, Some(self.find_root(target)), index);
        debug_assert!(
            l.is_some() || r.is_some(),
            "Should not have returned two `None`s from split"
        );

        l.zip(r)
    }
    /// Splits the tree which the target belongs to along the target itself,
    /// splitting the tree into:
    /// - every node left of the target, and
    /// - the target and every node to the right of it.
    ///
    /// This returns the left and right trees.
    /// The right tree must necessarily always exist, since it will contain the target,
    /// but the left tree may be empty and nonexistent.
    fn split_on(&mut self, target: ITKey) -> (Option<ITKey>, ITKey) {
        let (root, i) = self.find_root_and_index(target);
        match self.split(root, i) {
            Some((l, r)) => (Some(l), r),
            None => (None, root),
        }
    }

    /// Merges the two trees associated with the keys,
    /// returning the root key of the new tree that generates as a result.
    ///
    /// This concatenates the two trees sequentially.
    pub fn merge(&mut self, t0: ITKey, t1: ITKey) -> ITKey {
        fn merge_rec(this: &mut ImplicitTreap, mk0: Option<ITKey>, mk1: Option<ITKey>) -> ITKey {
            match (mk0, mk1) {
                (None, None) => {
                    unreachable!("This function must be called with at least one Some argument")
                }
                // No merge occurred:
                (None, Some(k)) | (Some(k), None) => k,
                (Some(k0), Some(k1)) if k0 == k1 => k0,
                // Merge time:
                (Some(k0), Some(k1)) => {
                    // Max-heap, set parent to whoever has higher priority and find spot for new child
                    let (new_par, child_idx, new_child) =
                        if this.arena[k0].priority >= this.arena[k1].priority {
                            let child = merge_rec(this, this.arena[k0].children[R], Some(k1));
                            (k0, R, child)
                        } else {
                            let child = merge_rec(this, Some(k0), this.arena[k1].children[L]);
                            (k1, L, child)
                        };

                    // Repair tree:
                    this.arena[new_par].children[child_idx].replace(new_child);
                    this.arena[new_child].parent.replace(new_par);
                    this.fix_family_size(new_par);

                    new_par
                }
            }
        }

        merge_rec(self, Some(self.find_root(t0)), Some(self.find_root(t1)))
    }

    /// Removes the first `n` elements from the tree of the associated key and appends them to the end.
    ///
    /// This returns the new root of the tree.
    fn rotate(&mut self, target: ITKey, n: usize) -> ITKey {
        match self.split(target, n) {
            Some((l, r)) => self.merge(r, l),
            _ => self.find_root(target),
        }
    }
    /// Rotates the target to the start of its tree.
    fn rotate_first(&mut self, target: ITKey) -> ITKey {
        let (r, n) = self.find_root_and_index(target);
        self.rotate(r, n)
    }
    /// Rotates the target to the end of its tree.
    fn rotate_last(&mut self, target: ITKey) -> ITKey {
        let (r, n) = self.find_root_and_index(target);
        self.rotate(r, n + 1)
    }
}
impl<R: SeedableRng + Rng> Default for ImplicitTreap<R> {
    fn default() -> Self {
        Self::with_rng(rand::make_rng())
    }
}
impl<R> std::fmt::Debug for ImplicitTreap<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        DebugMap(&self.arena).fmt(f)
    }
}

pub trait AggHandle {
    type Node;
    type Agg;
    fn create(&mut self) -> Self::Agg;
    fn merge(&mut self, left: Self::Agg, right: Self::Agg) -> Self::Agg;
    fn split(
        &mut self,
        a: Self::Agg,
        split_off: impl IntoIterator<Item = Self::Node>,
    ) -> (Self::Agg, Self::Agg);
    fn delete(&mut self, a: Self::Agg);
}
impl<A: AggHandle> AggHandle for &mut A {
    type Node = A::Node;
    type Agg = A::Agg;

    fn create(&mut self) -> Self::Agg {
        (**self).create()
    }

    fn merge(&mut self, left: Self::Agg, right: Self::Agg) -> Self::Agg {
        (**self).merge(left, right)
    }

    fn split(
        &mut self,
        a: Self::Agg,
        split_off: impl IntoIterator<Item = Self::Node>,
    ) -> (Self::Agg, Self::Agg) {
        (**self).split(a, split_off)
    }

    fn delete(&mut self, a: Self::Agg) {
        (**self).delete(a);
    }
}
pub(crate) struct InertHandle<N, A>(std::marker::PhantomData<(N, A)>);
impl<N, A> InertHandle<N, A> {
    pub fn new() -> Self {
        InertHandle(Default::default())
    }
}
impl<N, A> AggHandle for InertHandle<N, A> {
    type Node = N;
    type Agg = A;

    fn create(&mut self) -> Self::Agg {
        panic!("no new aggregate should be created")
    }
    fn merge(&mut self, _: Self::Agg, _: Self::Agg) -> Self::Agg {
        panic!("no aggregates should be merged")
    }
    fn split(
        &mut self,
        _: Self::Agg,
        _: impl IntoIterator <Item = Self::Node>,
    ) -> (Self::Agg, Self::Agg) {
        panic!("no aggregates should be split")
    }
    fn delete(&mut self, _: Self::Agg) {
        panic!("no aggregates should be deleted")
    }
}
struct BiMap<L: Hash + Eq + Copy, R: Key> {
    left: HashMap<L, R>,
    right: SparseSecondaryMap<R, L>,
}
impl<L: Hash + Eq + Copy, R: Key> BiMap<L, R> {
    fn new() -> Self {
        Self::default()
    }
    fn get_left(&self, k: L) -> Option<R> {
        self.left.get(&k).copied()
    }
    fn get_right(&self, k: R) -> Option<L> {
        self.right.get(k).copied()
    }

    fn insert(&mut self, k: L, v: R) {
        self.remove_left(k);
        self.remove_right(v);
        self.left.insert(k, v);
        self.right.insert(v, k);
    }
    fn remove_left(&mut self, k: L) -> Option<R> {
        let r = self.left.remove(&k)?;
        let ml = self.right.remove(r);
        assert!(ml == Some(k));
        Some(r)
    }
    fn remove_right(&mut self, v: R) -> Option<L> {
        let l = self.right.remove(v)?;
        let mr = self.left.remove(&l);
        assert!(mr == Some(v));
        Some(l)
    }

    fn entry_left(&mut self, k: L) -> Entry<'_, L, R> {
        self.left.entry(k)
    }
    fn contains_left(&self, k: L) -> bool {
        self.left.contains_key(&k)
    }
    fn keys_left(&self) -> Keys<'_, L, R> {
        self.left.keys()
    }
}
impl<L: Hash + Eq + Copy, R: Key> Default for BiMap<L, R> {
    fn default() -> Self {
        Self {
            left: Default::default(),
            right: Default::default(),
        }
    }
}
impl<L: Hash + Eq + Copy, R: Key> std::ops::Index<L> for BiMap<L, R> {
    type Output = R;

    fn index(&self, index: L) -> &Self::Output {
        &self.left[&index]
    }
}
impl<L: Hash + Eq + Copy + std::fmt::Debug, R: Key + std::fmt::Debug> std::fmt::Debug
    for BiMap<L, R>
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.left.fmt(f)
    }
}

#[derive(Debug)]
struct EulerTourTree<N: Hash + Eq + Copy, A> {
    treap: ImplicitTreap,
    link: BiMap<(N, N), ITKey>,
    agg: SparseSecondaryMap<ITKey /* root */, A>,
}
impl<N: Hash + Eq + Copy, A> EulerTourTree<N, A> {
    fn new() -> Self {
        Self::default()
    }

    fn connected(&mut self, p: N, q: N) -> bool {
        self.link
            .get_left((p, p))
            .zip(self.link.get_left((q, q)))
            .is_some_and(|(pk, qk)| self.treap.connected(pk, qk))
    }
    fn upsert_node_raw(&mut self, n: N) -> ITKey {
        match self.link.entry_left((n, n)) {
            Entry::Occupied(e) => *e.get(),
            Entry::Vacant(e) => *e.insert(self.treap.make_tree()),
        }
    }

    fn insert_edge_raw(&mut self, p: N, pk: ITKey, q: N, qk: ITKey) -> ITKey {
        let pr = self.treap.rotate_first(pk);
        let qr = self.treap.rotate_last(qk);

        self.link.insert((p, q), self.treap.push(pr));
        self.link.insert((q, p), self.treap.push(qr));
        self.treap.merge(pr, qr)
    }
    fn insert_edge<H>(&mut self, p: N, q: N, mut handle: H) -> Result<(), InsertErr>
    where
        N: Debug,
        H: AggHandle<Agg = A>,
    {
        if p == q {
            return Err(InsertErr::SameNodes);
        }
        if self.link.contains_left((p, q)) {
            return Err(InsertErr::EdgeExists);
        }

        let pk = self.upsert_node_raw(p);
        let qk = self.upsert_node_raw(q);
        // These must be originally disconnected, otherwise the edge cannot be added to the ETT
        //     (as the graph would cease to be a forest).
        if self.treap.connected(pk, qk) {
            return Err(InsertErr::AlreadyConnected);
        }
        // Remove current root aggregates for later:
        let pa = self.agg.remove(self.treap.find_root(pk));
        let qa = self.agg.remove(self.treap.find_root(qk));
        //

        let nr = self.insert_edge_raw(p, pk, q, qk);

        // Handle aggregates:
        self.agg.insert(
            nr,
            match (pa, qa) {
                (None, None) => handle.create(),
                (None, Some(a)) | (Some(a), None) => a,
                (Some(l), Some(r)) => handle.merge(l, r),
            },
        );

        Ok(())
    }
    fn remove_edge<H>(&mut self, p: N, q: N, handle: H) -> Option<RemoveHandle<'_, N, A, H>>
    where
        N: Debug,
        H: AggHandle<Node = N, Agg = A>,
    {
        if p == q {
            return None;
        }
        let e0 = self.link.remove_left((p, q))?;
        let e1 = self
            .link
            .remove_left((q, p))
            .expect("both directions should have associated keys");
        let agg = self
            .agg
            .remove(self.treap.find_root(e0))
            .expect("root should have had an aggregate");

        self.treap.rotate_first(e0);
        let popped = self.treap.shift(e0);
        debug_assert_eq!(
            popped,
            e0,
            "Treap node associated with {:?} should have been removed",
            (p, q)
        );

        let (_, r1) = self.treap.split_on(e1);
        let popped = self.treap.shift(r1);
        debug_assert_eq!(
            popped,
            e1,
            "Treap node associated with {:?} should have been removed",
            (q, p)
        );

        Some(RemoveHandle {
            ett: self,
            handle,
            agg: Some(agg),
            edge: [p, q],
        })
    }

    fn get_root(&self, p: N) -> Option<ITKey> {
        let pk = self.link.get_left((p, p))?;
        let root = self.treap.find_root(pk);
        Some(root)
    }
    fn get_agg(&self, p: N) -> Option<&A> {
        self.agg.get(self.get_root(p)?)
    }
    fn get_agg_mut(&mut self, p: N) -> Option<&mut A> {
        self.agg.get_mut(self.get_root(p)?)
    }

    fn component_nodes(&self, p: N) -> impl Iterator<Item = N> {
        let pk = self.link[(p, p)];
        self.treap
            .component_iter(pk)
            .map(|k| self.link.right[k])
            .filter_map(|(l, r)| (l == r).then_some(l))
    }
    fn component_edges(&self, p: N) -> impl Iterator<Item = (N, N)>
        where N: Ord
    {
        let pk = self.link[(p, p)];
        self.treap
            .component_iter(pk)
            .map(|k| self.link.right[k])
            .filter(|(l, r)| l < r)
    }

    fn contains_edge(&self, p: N, q: N) -> bool {
        self.link.contains_left((p, q))
    }
}
impl<N: Hash + Eq + Copy, A> Default for EulerTourTree<N, A> {
    fn default() -> Self {
        Self {
            treap: Default::default(),
            link: Default::default(),
            agg: Default::default(),
        }
    }
}

enum InsertErr {
    SameNodes,
    EdgeExists,
    AlreadyConnected,
}
struct RemoveHandle<'h, N, A, Handle>
where
    N: Hash + Eq + Copy + Debug,
    Handle: AggHandle<Node = N, Agg = A>,
{
    ett: &'h mut EulerTourTree<N, A>,
    handle: Handle,
    agg: Option<A>,
    edge: [N; 2],
}
impl<'h, N, A, Handle> RemoveHandle<'h, N, A, Handle>
where
    N: Hash + Eq + Copy + Debug,
    Handle: AggHandle<Node = N, Agg = A>,
{
    fn get_agg(&self) -> &A {
        self.agg.as_ref().expect("Aggregate to not yet be consumed")
    }
    fn get_agg_mut(&mut self) -> &mut A {
        self.agg.as_mut().expect("Aggregate to not yet be consumed")
    }

    fn ref_split(&mut self) -> bool {
        let Some(agg) = self.agg.take() else {
            return false;
        };

        // Remove excess singleton nodes and determine what the trees are presently:
        let rem_roots = self.edge.map(|n| {
            let k = self.ett.link[(n, n)];
            match self.ett.treap.is_singleton(k) {
                // Remove excess singleton nodes:
                true => {
                    self.ett.link.remove_left((n, n));
                    self.ett.treap.shift_raw(k).1
                }
                // Tree still exists:
                false => Some(self.ett.treap.find_root(k)),
            }
        });

        match rem_roots {
            [None, None] => self.handle.delete(agg),
            [None, Some(n)] | [Some(n), None] => {
                self.ett.agg.insert(n, agg);
            }
            [Some(l), Some(r)] => {
                let (la, ra) = self
                    .handle
                    .split(agg, self.ett.component_nodes(self.edge[R]));
                self.ett.agg.insert(l, la);
                self.ett.agg.insert(r, ra);
            }
        }

        true
    }
    pub fn split(mut self) -> bool {
        self.ref_split()
    }

    pub fn replace(&mut self, p: N, q: N) -> bool {
        if self.agg.is_none() {
            return false;
        }
        let old_roots = self
            .edge
            .map(|n| self.ett.treap.find_root(self.ett.link[(n, n)]));

        let pk = self.ett.link[(p, p)];
        let qk = self.ett.link[(q, q)];
        let pr = self.ett.treap.find_root(pk);
        let qr = self.ett.treap.find_root(qk);

        let compatible = old_roots == [pr, qr] || old_roots == [qr, pr];
        if compatible {
            let nr = self.ett.insert_edge_raw(p, pk, q, qk);
            let agg = self.agg.take().expect("aggregate to exist");
            self.ett.agg.insert(nr, agg);
        }
        compatible
    }
}
impl<'h, N, A, Handle> Drop for RemoveHandle<'h, N, A, Handle>
where
    N: Hash + Eq + Copy + Debug,
    Handle: AggHandle<Node = N, Agg = A>,
{
    fn drop(&mut self) {
        // If handle hasn't been used, default to split:
        self.ref_split();
    }
}

struct DGAggHandle<A>(A);
impl<A: AggHandle<Node: Hash + Eq>> AggHandle for DGAggHandle<A> {
    type Node = A::Node;
    type Agg = (HashSet<[Self::Node; 2]>, A::Agg);

    fn create(&mut self) -> Self::Agg {
        (HashSet::default(), self.0.create())
    }
    fn merge(&mut self, left: Self::Agg, right: Self::Agg) -> Self::Agg {
        let (mut lm, la) = left;
        let (rm, ra) = right;

        lm.extend(rm);
        (lm, self.0.merge(la, ra))
    }

    fn split(
        &mut self,
        agg: Self::Agg,
        split_off: impl IntoIterator<Item = Self::Node>,
    ) -> (Self::Agg, Self::Agg) {
        // This should only be invoked assuming no edges exist between l-r.
        let (mut lm, a) = agg;

        let split_off = HashSet::<_>::from_iter(split_off);
        // Each edge will either be (L, L), (L, R), or (R, R).
        // The (L, R) case is excluded by the above, so we can extract
        // by finding nodes which were split off.
        let rm = lm.extract_if(|[p, _]| split_off.contains(p)).collect();
        let (la, ra) = self.0.split(a, split_off);

        ((lm, la), (rm, ra))
    }

    fn delete(&mut self, a: Self::Agg) {
        self.0.delete(a.1)
    }
}

fn edge_key<K: Ord>(p: K, q: K) -> [K; 2] {
    if p <= q { [p, q] } else { [q, p] }
}
#[derive(Debug)]
pub struct DynGraph<N: Hash + Eq + Copy, A> {
    inner: EulerTourTree<N, (HashSet<[N; 2]>, A)>,
}
impl<N: Hash + Eq + Ord + Copy, A> DynGraph<N, A> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn connected(&mut self, p: N, q: N) -> bool {
        self.inner.connected(p, q)
    }
    pub fn insert_edge<H>(&mut self, p: N, q: N, handle: H) -> bool
    where
        N: Debug,
        H: AggHandle<Node = N, Agg = A>,
    {
        match self.inner.insert_edge(p, q, DGAggHandle(handle)) {
            Ok(()) => true,
            Err(InsertErr::SameNodes | InsertErr::EdgeExists) => false,
            Err(InsertErr::AlreadyConnected) => {
                let extra = &mut self
                    .inner
                    .get_agg_mut(p)
                    .expect("expected agg for existing tree")
                    .0;

                extra.insert(edge_key(p, q))
            }
        }
    }
    pub fn remove_edge<H>(&mut self, p: N, q: N, handle: H) -> bool
    where
        N: Debug,
        H: AggHandle<Node = N, Agg = A>,
    {
        let Some(mut rh) = self.inner.remove_edge(p, q, DGAggHandle(handle)) else {
            return false;
        };

        let mut extras = std::mem::take(&mut rh.get_agg_mut().0);
        let merger = extras.iter().find(|&&[p, q]| rh.replace(p, q)).copied();

        if let Some(e @ [p, _]) = merger {
            // Replace succeeded, update and put extras back:
            drop(rh);

            extras.remove(&e);
            self.inner
                .get_agg_mut(p)
                .expect("aggregate for newly created tree to exist")
                .0 = extras;
        } else {
            // Replace did not succeed, so we put the extras back and split:
            rh.get_agg_mut().0 = extras;
            rh.split();
        }

        true
    }

    pub fn component_nodes(&self, p: N) -> impl Iterator<Item = N> {
        self.inner.component_nodes(p)
    }

    pub fn get_agg(&self, p: N) -> Option<&A> {
        Some(&self.inner.get_agg(p)?.1)
    }
    pub fn get_agg_mut(&mut self, p: N) -> Option<&mut A> {
        Some(&mut self.inner.get_agg_mut(p)?.1)
    }

    pub fn contains_edge(&self, p: N, q: N) -> bool {
        self.inner.contains_edge(p, q) || self.inner.get_agg(p).unwrap().0.contains(&edge_key(p, q))
    }

    pub fn all_edges(&self) -> impl Iterator<Item = (Vec<(N, N)>, &A)> {
        self.inner.agg.iter()
            .map(|(k, (extra, agg))| {
                let edges = self.inner.component_edges(self.inner.link.right[k].0)
                    .chain(extra.iter().map(|&p| p.into()))
                    .collect();

                (edges, agg)
            })
    }
}
impl<N: Hash + Eq + Copy, A> Default for DynGraph<N, A> {
    fn default() -> Self {
        Self {
            inner: Default::default(),
        }
    }
}

#[cfg(test)]
mod test {
    use crate::graph::ImplicitTreap;

    #[test]
    fn treap() {
        let mut treap = ImplicitTreap::new();

        let ks: [_; 10] = std::array::from_fn(|_| treap.make_tree());
        println!("{treap:?}\n");

        treap.merge(ks[0], ks[9]);
        treap.merge(ks[1], ks[8]);
        treap.merge(ks[2], ks[7]);
        treap.merge(ks[3], ks[6]);
        treap.merge(ks[4], ks[5]);
        // [0, 9], [1, 8], [2, 7], [3, 6], [4, 5]

        treap.merge(ks[5], ks[0]);
        treap.merge(ks[6], ks[1]);
        // [4, 5, 0, 9], [3, 6, 1, 8], [2, 7]

        treap.split(ks[3], 3);

        treap.merge(ks[3], ks[2]);
        treap.merge(ks[8], ks[5]);
        // [8, 4, 5, 0, 9], [3, 6, 1, 2, 7]
        println!("{treap:?}\n");
    }

    #[test]
    fn treap_log() {
        let mut treap = ImplicitTreap::new();

        let mut last = treap.make_tree();
        for _ in 1..100_000 {
            let curr = treap.make_tree();
            treap.merge(last, curr);
            last = curr;
        }

        let root = treap.find_root(last);
        let mut frontier = vec![(root, 0)];
        let mut i = 0;
        while i < frontier.len() {
            let (n, l) = frontier[i];
            frontier.extend({
                treap.arena[n]
                    .children
                    .into_iter()
                    .flatten()
                    .map(|c| (c, l + 1))
            });

            i += 1;
        }

        println!("done");
        println!("{:?}", frontier.last());
    }
}
