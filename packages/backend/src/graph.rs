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

/// A forest of balanced(ish) binary search trees keyed by index position in the tree.
///
/// In other words, each tree (when traversed in-order) represents a sequence of nodes.
/// The benefit of this struct is that it is cheap to split, merge, and rotate a sequence
/// of nodes (avg. O(log n) for all).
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
    /// For a given node, it finds the root of the tree the node belongs to
    /// and its index in the tree's sequence.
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
    /// (is the node or is a descendant of the node)
    /// in sequence order.
    fn subtree_iter(&self, root: ITKey) -> impl Iterator<Item = ITKey> {
        let mut frontier = vec![(root, false)];
        std::iter::from_fn(move || {
            loop {
                let (curr, post) = frontier.pop()?;
                if post {
                    return Some(curr);
                }

                // Readd nodes in order:
                let [ml, mr] = self.arena[curr].children;
                if let Some(r) = mr {
                    frontier.push((r, false));
                }
                match ml {
                    None => return Some(curr),
                    Some(l) => {
                        frontier.push((curr, true));
                        frontier.push((l, false));
                    }
                }
            }
        })
    }
    /// Returns an iterator of all keys in the same tree as this node
    /// in sequence order.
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

        self.merge(r, n);
        n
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

/// Trait which describes how to handle aggregate values for some [`EulerTourTree`].
///
/// An aggregate value represents the assigned value for a given component.
pub trait AggHandle {
    /// The node type of the [`EulerTourTree`].
    ///
    /// This is only used to inform [`AggHandle::split`].
    type Node;
    /// The aggregate type of the [`EulerTourTree`].
    type Agg;

    /// Create an aggregate value.
    fn create(&mut self) -> Self::Agg;
    /// Merge two aggregate values into one.
    fn merge(&mut self, left: Self::Agg, right: Self::Agg) -> Self::Agg;
    /// Split an aggregate value into two,
    /// using the information that the nodes of `split_off`
    /// will be split out of the component that the aggregate belongs to.
    fn split(
        &mut self,
        a: Self::Agg,
        split_off: impl IntoIterator<Item = Self::Node>,
    ) -> (Self::Agg, Self::Agg);
    /// Deletes the aggregate value.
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
impl<A, B> AggHandle for (A, B)
where
    A: AggHandle<Node: Clone>,
    B: AggHandle<Node = A::Node>,
{
    type Node = A::Node;
    type Agg = (A::Agg, B::Agg);

    fn create(&mut self) -> Self::Agg {
        (self.0.create(), self.1.create())
    }

    fn merge(&mut self, left: Self::Agg, right: Self::Agg) -> Self::Agg {
        let (la, lb) = left;
        let (ra, rb) = right;
        (self.0.merge(la, ra), self.1.merge(lb, rb))
    }

    fn split(
        &mut self,
        agg: Self::Agg,
        split_off: impl IntoIterator<Item = Self::Node>,
    ) -> (Self::Agg, Self::Agg) {
        let (a, b) = agg;
        let split_off = Vec::from_iter(split_off);
        let (la, ra) = self.0.split(a, split_off.clone());
        let (lb, rb) = self.1.split(b, split_off);

        ((la, lb), (ra, rb))
    }

    fn delete(&mut self, agg: Self::Agg) {
        let (a, b) = agg;
        self.0.delete(a);
        self.1.delete(b);
    }
}
/// Struct which panics if any aggregate handle method is used.
///
/// This is helpful to ensure that some method does not trigger
/// any aggregate operation.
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
        _: impl IntoIterator<Item = Self::Node>,
    ) -> (Self::Agg, Self::Agg) {
        panic!("no aggregates should be split")
    }
    fn delete(&mut self, _: Self::Agg) {
        panic!("no aggregates should be deleted")
    }
}

/// A rudimentary two-way map.
struct BiMap<L: Hash + Eq + Copy, R: Key> {
    left: HashMap<L, R>,
    right: SparseSecondaryMap<R, L>,
}
impl<L: Hash + Eq + Copy, R: Key> BiMap<L, R> {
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

    fn get_left(&self, k: L) -> Option<R> {
        self.left.get(&k).copied()
    }
    fn contains_left(&self, k: L) -> bool {
        self.left.contains_key(&k)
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

/// A graph representation where each tree represents an Euler tour of some tree
/// in a different graph.
///
/// ## Motivation
///
/// The use behind the ETT is to enable dynamic connectivity for forests
/// (which means to detect whether two nodes are connected after new
/// edges are inserted and deleted without having to rerun BFS).
///
/// Suppose we have the following example:
/// ```text
///     3    
///     |    
/// 1 - 2 - 4
/// Tour A: (1,2) - (2,4) - (4,2) - (2,3) - (3,2) - (2,1)
///
///     7    
///     |    
/// 5 - 6 - 8
/// Tour B: (5,6) - (6,8) - (8,6) - (6,7) - (7,6) - (6,5)
/// ```
///
/// We can implement insertion and deletion using splits, merges, rotations, and insertions:
/// ```text
/// insert(2, 8):
///   A (rotated): (2,4) - (4,2) - (2,3) - (3,2) - (2,1) - (1,2)
///   B (rotated): (8,6) - (6,7) - (7,6) - (6,5) - (5,6) - (6,8)
///   A-merge-B: [(2,4) - (4,2) - (2,3) - (3,2) - (2,1) - (1,2)] - [(2,8)] - [(8,6) - (6,7) - (7,6) - (6,5) - (5,6) - (6,8)] - [(8,2)]
///
///                  
///             3    
///             |    
///     7   1 - 2 - 4
///     |     /      
/// 5 - 6 - 8        
/// ```
/// (Note that in the actual implementation,
/// there are also (N,N) self-loops for indexing purposes).
///
/// Checking connectivity takes O(log n) [it does something similar to union-find here].
/// Using a balanced BST, all of the necessary operations can be done in O(log n).
#[derive(Debug)]
struct EulerTourTree<N: Hash + Eq + Copy, A> {
    /// Treap which holds the sequences of Euler tours.
    treap: ImplicitTreap,
    /// Mapping from each edge (or node n, if of the form (n, n)) to treap key.
    link: BiMap<[N; 2], ITKey>,
    /// Data held for each component, tracked using the component's root.
    agg: SparseSecondaryMap<ITKey /* root */, A>,
}
impl<N: Hash + Eq + Copy, A> EulerTourTree<N, A> {
    /// Gets the treap key for the node `n` or creates one if one does not exist.
    fn upsert_node_raw(&mut self, n: N) -> ITKey {
        match self.link.get_left([n, n]) {
            Some(k) => k,
            None => {
                let k = self.treap.make_tree();
                self.link.insert([n, n], k);
                k
            }
        }
    }
    /// Implements the treap logic
    ///
    /// Inserts an edge (p, q) assuming p's key is `pk` and q's key is `qk`
    /// and without touching aggregates.
    ///
    /// You should use [`EulerTourTree::insert_edge`].
    fn insert_edge_raw(&mut self, p: N, pk: ITKey, q: N, qk: ITKey) -> ITKey {
        let pr = self.treap.rotate_first(pk);
        let qr = self.treap.rotate_last(qk);

        self.link.insert([p, q], self.treap.push(pr));
        self.link.insert([q, p], self.treap.push(qr));
        self.treap.merge(pr, qr)
    }

    /// Inserts an edge (p, q), returning an [`InsertErr`] on failure.
    pub fn insert_edge<H>(&mut self, p: N, q: N, mut handle: H) -> Result<(), InsertErr>
    where
        N: Debug,
        H: AggHandle<Node = N, Agg = A>,
    {
        if p == q {
            return Err(InsertErr::SameNodes);
        }
        if self.link.contains_left([p, q]) {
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
    /// Removes an edge (p, q).
    ///
    /// This returns `None` if no edge exists to remove.
    /// Otherwise, this returns a [`RemoveHandle`] that allows you to configure
    /// the behavior on removal.
    pub fn remove_edge<H>(&mut self, p: N, q: N, handle: H) -> Option<RemoveHandle<'_, N, A, H>>
    where
        N: Debug,
        H: AggHandle<Node = N, Agg = A>,
    {
        if p == q {
            return None;
        }
        let e0 = self.link.remove_left([p, q])?;
        let e1 = self
            .link
            .remove_left([q, p])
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

    /// Gets the treap root associated with this node.
    fn get_root(&self, p: N) -> Option<ITKey> {
        let pk = self.link.get_left([p, p])?;
        let root = self.treap.find_root(pk);
        Some(root)
    }
    /// Gets the aggregate value for the component this node is located in.
    pub fn get_agg(&self, p: N) -> Option<&A> {
        self.agg.get(self.get_root(p)?)
    }
    /// Mutably gets the aggregate value for the component this node is located in.
    pub fn get_agg_mut(&mut self, p: N) -> Option<&mut A> {
        self.agg.get_mut(self.get_root(p)?)
    }
    /// Gets all of the nodes in the component this node is located in.
    pub fn component_nodes(&self, p: N) -> impl Iterator<Item = N> {
        let pk = self.link[[p, p]];
        self.treap
            .component_iter(pk)
            .map(|k| self.link.right[k])
            .filter_map(|[l, r]| (l == r).then_some(l))
    }
    /// Gets all of the edges in the component this node is located in.
    pub fn component_edges(&self, p: N) -> impl Iterator<Item = [N; 2]>
    where
        N: Ord,
    {
        let pk = self.link[[p, p]];
        self.treap
            .component_iter(pk)
            .map(|k| self.link.right[k])
            .filter(|[l, r]| l < r)
    }
    /// Checks whether an edge exists in the forest.
    pub fn contains_edge(&self, p: N, q: N) -> bool {
        self.link.contains_left([p, q])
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

/// Errors which can occur when invoking [`EulerTourTree::insert_edge`].
#[derive(Debug, PartialEq, Eq)]
enum InsertErr {
    /// Tried to insert edge (p, p), which would cause a self-loop.
    SameNodes,
    /// Edge is already present in tree.
    EdgeExists,
    /// The two endpoints are already connected.
    AlreadyConnected,
}

/// Struct which allows for configuration of the behavior of [`EulerTourTree::remove_edge`].
///
/// If this handle is not interacted with, then the component will be split on drop.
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
    /// Checks whether this handle can be used any longer.
    ///
    /// If the handle is done, then operations will have no effect.
    #[allow(unused)]
    fn is_done(&self) -> bool {
        self.agg.is_none()
    }
    /// Gets the aggregate of the component being removed.
    ///
    /// If the handle is done, then this will panic.
    pub fn get_agg_mut(&mut self) -> &mut A {
        self.agg.as_mut().expect("Aggregate to not yet be consumed")
    }

    /// Like [`RemoveHandle::split`], but only mutably borrows.
    ///
    /// [`RemoveHandle::split`] should be used over this whenever possible.
    fn ref_split(&mut self) -> bool {
        let Some(agg) = self.agg.take() else {
            return false;
        };

        // Remove excess singleton nodes and determine what the trees are presently:
        let rem_roots = self.edge.map(|n| {
            let k = self.ett.link[[n, n]];
            match self.ett.treap.is_singleton(k) {
                // Remove excess singleton nodes:
                true => {
                    self.ett.link.remove_left([n, n]);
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

    /// Completes the removal by splitting the component which originally contained the edge
    /// into two components.
    ///
    /// This will also split the aggregates into two.
    pub fn split(mut self) -> bool {
        self.ref_split()
    }

    /// Replaces the removed edge with another edge which connects the two components
    /// joined by the removed edge.
    ///
    /// If the new edge would reconnect the two separated components, this returns `true`
    /// and marks the handle as done. Otherwise, this returns `false` and can be invoked
    /// again with a different edge.
    pub fn replace(&mut self, p: N, q: N) -> bool {
        if self.agg.is_none() {
            return false;
        }
        let old_roots = self
            .edge
            .map(|n| self.ett.treap.find_root(self.ett.link[[n, n]]));

        let pk = self.ett.link[[p, p]];
        let qk = self.ett.link[[q, q]];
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

/// Aggregate handle used by [`DynGraph`].
///
/// [`DynGraph`] maintains a `HashSet` for its leftover edges as the first half of its aggregate,
/// so this handle properly manages that while allowing the second half of the aggregate to be
/// offloaded.
struct DGAggHandle<N>(std::marker::PhantomData<N>);
impl<N: Hash + Eq + Clone> DGAggHandle<N> {
    fn new() -> Self {
        Self(Default::default())
    }
}
impl<N: Hash + Eq + Clone> AggHandle for DGAggHandle<N> {
    type Node = N;
    type Agg = HashSet<[Self::Node; 2]>;

    fn create(&mut self) -> Self::Agg {
        HashSet::default()
    }
    fn merge(&mut self, mut left: Self::Agg, right: Self::Agg) -> Self::Agg {
        left.extend(right);
        left
    }

    fn split(
        &mut self,
        mut agg: Self::Agg,
        split_off: impl IntoIterator<Item = Self::Node>,
    ) -> (Self::Agg, Self::Agg) {
        // This should only be invoked assuming no edges exist between l-r.

        // Each edge will either be (L, L), (L, R), or (R, R).
        // The (L, R) case is excluded by the above, so we can extract
        // by finding nodes which were split off.
        let split_off = HashSet::<_>::from_iter(split_off);
        let right = agg.extract_if(|[p, _]| split_off.contains(p)).collect();
        (agg, right)
    }

    fn delete(&mut self, _: Self::Agg) {}
}

fn edge_key<K: Ord>(p: K, q: K) -> [K; 2] {
    if p <= q { [p, q] } else { [q, p] }
}

/// A graph representation which allows one to determine whether two nodes are connected
/// after a number of edge insertions and deletions somewhat efficiently.
///
/// Note that this is similar in purpose to [`EulerTourTree`], but works on generic graphs
/// and not just trees.
///
/// Also note that the implementation isn't the moooost efficient.
/// Deletion is O(n) in the number of non-tree nodes, which can be arbitrarily large,
/// but hypothetically isn't common.
/// If efficiency is needed, consider looking at Holm, de Lichtenberg and Thorup (2001).
#[derive(Debug)]
pub struct DynGraph<N: Hash + Eq + Copy, A> {
    inner: EulerTourTree<N, (HashSet<[N; 2]>, A)>,
}
impl<N: Hash + Eq + Ord + Copy, A> DynGraph<N, A> {
    /// Inserts edge (p, q), returning whether the insertion succeeded.
    pub fn insert_edge<H>(&mut self, p: N, q: N, handle: H) -> bool
    where
        N: Debug,
        H: AggHandle<Node = N, Agg = A>,
    {
        match self.inner.insert_edge(p, q, (DGAggHandle::new(), handle)) {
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
    /// Removes edge (p, q), returning whether the removal succeeded.
    pub fn remove_edge<H>(&mut self, p: N, q: N, handle: H) -> bool
    where
        N: Debug,
        H: AggHandle<Node = N, Agg = A>,
    {
        // Remove non-tree edges
        if let Some((extras, _)) = self.inner.get_agg_mut(p)
            && extras.remove(&edge_key(p, q))
        {
            return true;
        }

        let Some(mut rh) = self.inner.remove_edge(p, q, (DGAggHandle::new(), handle)) else {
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

    /// Gets the aggregate value associated with this component.
    pub fn get_agg(&self, p: N) -> Option<&A> {
        Some(&self.inner.get_agg(p)?.1)
    }
    /// Checks whether (p, q) is an edge in the graph.
    pub fn contains_edge(&self, p: N, q: N) -> bool {
        self.inner.contains_edge(p, q)
            || self
                .inner
                .get_agg(p)
                .is_some_and(|(e, _)| e.contains(&edge_key(p, q)))
    }
    /// Returns each component, consisting of its set of edges and its aggregate.
    pub fn all_edges(&self) -> impl Iterator<Item = (Vec<[N; 2]>, &A)> {
        self.inner.agg.iter().map(|(k, (extra, agg))| {
            let edges = self
                .inner
                .component_edges(self.inner.link.right[k][L])
                .chain(extra.iter().copied())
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
    use std::collections::HashSet;
    use std::fmt::Debug;
    use std::hash::Hash;

    use rand::SeedableRng;
    use rand::rngs::SmallRng;

    use crate::graph::{
        AggHandle, DynGraph, EulerTourTree, ITKey, ImplicitTreap, InertHandle, InsertErr,
    };

    /// Creates a new implicit treap with a fixed random seed.
    fn fixed_treap() -> ImplicitTreap {
        ImplicitTreap::with_rng(SmallRng::seed_from_u64(14))
    }
    /// Creates the sequence of a full tree in a treap forest.
    fn seq(treap: &ImplicitTreap, target: ITKey) -> Vec<ITKey> {
        treap.component_iter(target).collect()
    }
    /// Creates the sequence for all trees in a treap forest.
    fn seq_all(treap: &ImplicitTreap) -> HashSet<Vec<ITKey>> {
        treap
            .arena
            .iter()
            .filter(|(_, n)| n.parent.is_none())
            .map(|(k, _)| seq(treap, k))
            .collect()
    }
    /// Asserts the treap has the specified sequences.
    fn assert_seq_all(treap: &ImplicitTreap, groups: impl IntoIterator<Item = Vec<ITKey>>) {
        assert_eq!(seq_all(treap), HashSet::from_iter(groups))
    }

    fn merge_from_seq(treap: &mut ImplicitTreap, seq: &[ITKey]) {
        for &[l, r] in seq.array_windows() {
            treap.merge(l, r);
        }
    }

    #[test]
    fn test_treap_conn() {
        let mut treap = fixed_treap();
        let ks: [_; 8] = std::array::from_fn(|_| treap.make_tree());

        treap.merge(ks[0], ks[1]);
        treap.merge(ks[2], ks[3]);
        treap.merge(ks[4], ks[5]);
        treap.merge(ks[6], ks[7]);

        treap.merge(ks[0], ks[3]);
        treap.merge(ks[4], ks[6]);

        assert!(treap.connected(ks[0], ks[3]));
        assert!(treap.connected(ks[1], ks[2]));
        assert!(treap.connected(ks[0], ks[1]));
        assert!(treap.connected(ks[4], ks[5]));
        assert!(treap.connected(ks[5], ks[6]));
        assert!(treap.connected(ks[6], ks[7]));

        let (r0, i) = treap.find_root_and_index(ks[0]);
        assert_eq!(i, 0);
        assert_eq!(treap.find_root_and_index(ks[1]), (r0, 1));
        assert_eq!(treap.find_root_and_index(ks[2]), (r0, 2));
        assert_eq!(treap.find_root_and_index(ks[3]), (r0, 3));

        let (r1, i) = treap.find_root_and_index(ks[4]);
        assert_eq!(i, 0);
        assert_eq!(treap.find_root_and_index(ks[5]), (r1, 1));
        assert_eq!(treap.find_root_and_index(ks[6]), (r1, 2));
        assert_eq!(treap.find_root_and_index(ks[7]), (r1, 3));
    }
    #[test]
    fn test_treap_split_merge() {
        let mut treap = fixed_treap();
        let ks: [_; 10] = std::array::from_fn(|_| treap.make_tree());
        assert_seq_all(&treap, ks.map(|n| vec![n]));

        treap.merge(ks[0], ks[9]);
        treap.merge(ks[1], ks[8]);
        treap.merge(ks[2], ks[7]);
        treap.merge(ks[3], ks[6]);
        treap.merge(ks[4], ks[5]);
        assert_seq_all(
            &treap,
            [
                vec![ks[0], ks[9]],
                vec![ks[1], ks[8]],
                vec![ks[2], ks[7]],
                vec![ks[3], ks[6]],
                vec![ks[4], ks[5]],
            ],
        );

        treap.merge(ks[5], ks[0]);
        treap.merge(ks[6], ks[1]);
        assert_seq_all(
            &treap,
            [
                vec![ks[4], ks[5], ks[0], ks[9]],
                vec![ks[3], ks[6], ks[1], ks[8]],
                vec![ks[2], ks[7]],
            ],
        );

        treap.split(ks[3], 3);
        assert_seq_all(
            &treap,
            [
                vec![ks[4], ks[5], ks[0], ks[9]],
                vec![ks[3], ks[6], ks[1]],
                vec![ks[8]],
                vec![ks[2], ks[7]],
            ],
        );

        treap.merge(ks[3], ks[2]);
        treap.merge(ks[8], ks[5]);
        assert_seq_all(
            &treap,
            [
                vec![ks[8], ks[4], ks[5], ks[0], ks[9]],
                vec![ks[3], ks[6], ks[1], ks[2], ks[7]],
            ],
        );

        // Assert all children and parents are correct:
        for k in treap.arena.keys() {
            if let Some(p) = treap.arena[k].parent {
                let [ml, mr] = treap.arena[p].children;
                assert!(
                    ml.zip(mr).is_none_or(|(l, r)| l != r),
                    "children should not be the same"
                );
                assert!(
                    ml == Some(k) || mr == Some(k),
                    "one of the children of parent {p:?} should be {k:?}"
                );
            }
        }
    }

    #[test]
    fn test_treap_split_merge_useless() {
        let mut treap = fixed_treap();
        let ks: [_; 4] = std::array::from_fn(|_| treap.make_tree());

        let init_seq = [ks[2], ks[3], ks[0], ks[1]];
        merge_from_seq(&mut treap, &init_seq);
        assert_seq_all(&treap, [init_seq.to_vec()]);

        let root = treap.find_root(ks[0]);
        for i in 0..3 {
            for j in 0..3 {
                assert_eq!(
                    treap.merge(ks[i], ks[j]),
                    root,
                    "Merge of {:?} and {:?} should have done nothing to tree",
                    ks[i],
                    ks[j]
                );
                assert_seq_all(&treap, [init_seq.to_vec()]);
            }
        }

        assert!(treap.split(ks[0], 0).is_none());
        assert!(treap.split(ks[0], 4).is_none());
    }
    #[test]
    fn test_treap_push_shift() {
        let mut treap = fixed_treap();
        let ks: [_; 5] = std::array::from_fn(|_| treap.make_tree());

        let init_seq = vec![ks[2], ks[3], ks[0], ks[1]];
        merge_from_seq(&mut treap, &init_seq);
        assert_seq_all(&treap, [init_seq, vec![ks[4]]]);

        let ks4 = treap.push(ks[0]);
        let ks5 = treap.push(ks[1]);
        let ks6 = treap.push(ks[2]);
        let ks7 = treap.push(ks[3]);
        assert_eq!(
            seq(&treap, ks[0]),
            vec![ks[2], ks[3], ks[0], ks[1], ks4, ks5, ks6, ks7]
        );

        let (removed, removed_from) = treap.shift_raw(ks[0]);
        assert_eq!(removed, ks[2]);
        assert!(!treap.arena.contains_key(ks[2]));
        assert_eq!(treap.find_root(ks[3]), removed_from.unwrap());

        assert!(treap.is_singleton(ks[4]));
        let (removed, removed_from) = treap.shift_raw(ks[4]);
        assert_eq!(removed, ks[4]);
        assert!(!treap.arena.contains_key(ks[4]));
        assert!(removed_from.is_none());
    }
    #[test]
    fn test_treap_split_on() {
        let mut treap = fixed_treap();
        let ks: [_; 6] = std::array::from_fn(|_| treap.make_tree());

        let init_seq = [ks[2], ks[3], ks[4], ks[0], ks[5], ks[1]];
        merge_from_seq(&mut treap, &init_seq);
        assert_seq_all(&treap, [init_seq.to_vec()]);

        let (ml, r) = treap.split_on(ks[4]);
        assert_eq!(ml.unwrap(), treap.find_root(ks[2]));
        assert_eq!(r, treap.find_root(ks[4]));
        assert_seq_all(&treap, [init_seq[..2].to_vec(), init_seq[2..].to_vec()]);

        let (ml, r1) = treap.split_on(ks[4]);
        assert!(ml.is_none());
        assert_eq!(r1, r);
        assert_seq_all(&treap, [init_seq[..2].to_vec(), init_seq[2..].to_vec()]);
    }

    #[test]
    fn test_treap_rotate() {
        let mut treap = fixed_treap();
        let ks: [_; 6] = std::array::from_fn(|_| treap.make_tree());

        let init_seq = [ks[2], ks[3], ks[4], ks[0], ks[5], ks[1]];
        merge_from_seq(&mut treap, &init_seq);
        assert_seq_all(&treap, [init_seq.to_vec()]);

        // No op rotates:
        let r = treap.rotate_first(ks[2]);
        assert_seq_all(&treap, [init_seq.to_vec()]);
        assert_eq!(r, treap.find_root(ks[2]));
        let r = treap.rotate_last(ks[1]);
        assert_seq_all(&treap, [init_seq.to_vec()]);
        assert_eq!(r, treap.find_root(ks[1]));

        treap.rotate_first(ks[4]);
        assert_seq_all(&treap, [vec![ks[4], ks[0], ks[5], ks[1], ks[2], ks[3]]]);

        treap.rotate_last(ks[0]);
        assert_seq_all(&treap, [vec![ks[5], ks[1], ks[2], ks[3], ks[4], ks[0]]]);

        treap.rotate(ks[0], 1);
        assert_seq_all(&treap, [vec![ks[1], ks[2], ks[3], ks[4], ks[0], ks[5]]]);
        treap.rotate(ks[0], 2);
        assert_seq_all(&treap, [vec![ks[3], ks[4], ks[0], ks[5], ks[1], ks[2]]]);
        treap.rotate(ks[0], 3);
        assert_seq_all(&treap, [vec![ks[5], ks[1], ks[2], ks[3], ks[4], ks[0]]]);
        treap.rotate(ks[0], 4);
        assert_seq_all(&treap, [vec![ks[4], ks[0], ks[5], ks[1], ks[2], ks[3]]]);
        treap.rotate(ks[0], 5);
        assert_seq_all(&treap, [vec![ks[3], ks[4], ks[0], ks[5], ks[1], ks[2]]]);
        treap.rotate(ks[0], 6);
        assert_seq_all(&treap, [vec![ks[3], ks[4], ks[0], ks[5], ks[1], ks[2]]]);
        treap.rotate(ks[0], 0);
        assert_seq_all(&treap, [vec![ks[3], ks[4], ks[0], ks[5], ks[1], ks[2]]]);
    }

    struct NoHandle<N>(std::marker::PhantomData<N>);
    impl<N> AggHandle for NoHandle<N> {
        type Node = N;
        type Agg = ();

        fn create(&mut self) -> Self::Agg {}

        fn merge(&mut self, _: Self::Agg, _: Self::Agg) -> Self::Agg {}

        fn split(
            &mut self,
            _: Self::Agg,
            _: impl IntoIterator<Item = Self::Node>,
        ) -> (Self::Agg, Self::Agg) {
            ((), ())
        }

        fn delete(&mut self, _: Self::Agg) {}
    }
    impl<N> NoHandle<N> {
        fn new() -> Self {
            Self(Default::default())
        }
    }
    fn assert_ett_component<N: Hash + Eq + Copy + Debug + Ord, A>(
        ett: &EulerTourTree<N, A>,
        index: N,
        nodes: impl IntoIterator<Item = N>,
        edges: impl IntoIterator<Item = [N; 2]>,
    ) {
        assert_eq!(
            ett.component_nodes(index).collect::<HashSet<_>>(),
            HashSet::from_iter(nodes)
        );
        assert_eq!(
            ett.component_edges(index).collect::<HashSet<_>>(),
            HashSet::from_iter(edges)
        );
    }
    #[test]
    fn test_ett_insert() {
        let mut ett = EulerTourTree::default();

        assert!(ett.insert_edge(0, 1, NoHandle::new()).is_ok());
        assert!(ett.insert_edge(2, 3, NoHandle::new()).is_ok());
        assert!(ett.insert_edge(3, 4, NoHandle::new()).is_ok());

        assert_ett_component(&ett, 0, [0, 1], [[0, 1]]);
        assert_ett_component(&ett, 2, [2, 3, 4], [[2, 3], [3, 4]]);
        // Invalid ops
        assert_eq!(
            ett.insert_edge(0, 0, InertHandle::new()),
            Err(InsertErr::SameNodes)
        );
        assert_eq!(
            ett.insert_edge(2, 3, InertHandle::new()),
            Err(InsertErr::EdgeExists)
        );
        assert_eq!(
            ett.insert_edge(2, 4, InertHandle::new()),
            Err(InsertErr::AlreadyConnected)
        );

        // Merge the components, cause why not
        assert!(ett.insert_edge(0, 4, NoHandle::new()).is_ok());
        assert_ett_component(&ett, 0, [0, 1, 2, 3, 4], [[0, 1], [2, 3], [3, 4], [0, 4]]);
    }
    #[test]
    fn test_ett_remove() {
        let mut ett = EulerTourTree::default();

        //     4   3
        //     |   |
        // 0 - 1 - 2
        //     |
        //     5
        assert!(ett.insert_edge(0, 1, NoHandle::new()).is_ok());
        assert!(ett.insert_edge(1, 2, NoHandle::new()).is_ok());
        assert!(ett.insert_edge(2, 3, NoHandle::new()).is_ok());
        assert!(ett.insert_edge(1, 4, NoHandle::new()).is_ok());
        assert!(ett.insert_edge(1, 5, NoHandle::new()).is_ok());

        ett.remove_edge(1, 2, NoHandle::new()).unwrap().split();
        assert_ett_component(&ett, 0, [0, 1, 4, 5], [[0, 1], [1, 4], [1, 5]]);
        assert_ett_component(&ett, 2, [2, 3], [[2, 3]]);

        ett.remove_edge(2, 3, NoHandle::new()).unwrap().split();
        assert_eq!(ett.treap.arena.len(), 10);

        assert!(ett.remove_edge(1, 9, NoHandle::new()).is_none());
        {
            let mut rh = ett.remove_edge(0, 1, NoHandle::new()).unwrap();
            assert!(!rh.replace(1, 4));
            assert!(!rh.is_done());

            assert!(rh.replace(0, 4));
            assert!(rh.is_done());
        }
        assert_ett_component(&ett, 0, [0, 1, 4, 5], [[0, 4], [1, 4], [1, 5]]);
    }

    fn assert_extra_edges<N: Hash + Eq + Copy + Debug, A>(
        graph: &DynGraph<N, A>,
        index: N,
        extra: impl IntoIterator<Item = [N; 2]>,
    ) {
        let agg = graph.inner.get_agg(index).expect("aggregate to exist");
        assert_eq!(agg.0, HashSet::from_iter(extra));
    }
    #[test]
    fn test_dyngraph() {
        let mut graph = DynGraph::default();
        //     4 . 3 . 7
        //     |   |   .
        // 0 - 1 - 2 - 6
        //     |
        //     5
        assert!(graph.insert_edge(0, 1, NoHandle::new()));
        assert!(graph.insert_edge(1, 2, NoHandle::new()));
        assert!(graph.insert_edge(2, 3, NoHandle::new()));
        assert!(graph.insert_edge(1, 4, NoHandle::new()));
        assert!(graph.insert_edge(1, 5, NoHandle::new()));
        assert!(graph.insert_edge(2, 6, InertHandle::new()));

        assert!(graph.insert_edge(3, 4, InertHandle::new()));
        assert!(graph.insert_edge(3, 7, InertHandle::new()));
        assert!(graph.insert_edge(6, 7, InertHandle::new()));
        assert_ett_component(
            &graph.inner,
            0,
            [0, 1, 2, 3, 4, 5, 6, 7],
            [[0, 1], [1, 2], [2, 3], [1, 4], [1, 5], [2, 6], [3, 7]],
        );
        assert_extra_edges(&graph, 0, [[3, 4], [6, 7]]);

        assert!(graph.remove_edge(1, 2, InertHandle::new()));
        assert_ett_component(
            &graph.inner,
            0,
            [0, 1, 2, 3, 4, 5, 6, 7],
            [[0, 1], [3, 4], [2, 3], [1, 4], [1, 5], [2, 6], [3, 7]],
        );
        assert_extra_edges(&graph, 0, [[6, 7]]);

        assert!(graph.remove_edge(1, 4, NoHandle::new()));
        assert_ett_component(&graph.inner, 0, [0, 1, 5], [[0, 1], [1, 5]]);
        assert_extra_edges(&graph, 0, []);
        assert_ett_component(
            &graph.inner,
            2,
            [2, 3, 4, 6, 7],
            [[3, 4], [2, 3], [2, 6], [3, 7]],
        );
        assert_extra_edges(&graph, 2, [[6, 7]]);
    }

    #[test]
    fn test_dyngraph_split() {
        let mut graph = DynGraph::default();
        assert!(graph.insert_edge(0, 2, NoHandle::new()));

        // Split:
        assert!(graph.insert_edge(0, 1, InertHandle::new()));
        assert!(graph.insert_edge(1, 2, InertHandle::new()));
        assert!(graph.remove_edge(0, 2, InertHandle::new()));
    }

    #[test]
    fn test_dyngraph_join() {
        let mut graph = DynGraph::default();
        assert!(graph.insert_edge(0, 1, NoHandle::new()));
        assert!(graph.insert_edge(1, 2, NoHandle::new()));

        // Join:
        assert!(graph.insert_edge(0, 2, InertHandle::new()));
        assert!(graph.remove_edge(0, 1, InertHandle::new()));
        assert!(graph.remove_edge(1, 2, InertHandle::new()));
    }

    #[test]
    fn test_dyngraph_contains() {
        let mut graph = DynGraph::default();

        assert!(graph.insert_edge(0, 1, NoHandle::new()));
        assert!(graph.insert_edge(1, 2, NoHandle::new()));
        assert!(graph.insert_edge(2, 3, NoHandle::new()));
        assert!(graph.insert_edge(1, 4, NoHandle::new()));
        assert!(graph.insert_edge(1, 5, NoHandle::new()));

        assert!(graph.contains_edge(0, 1));
        assert!(graph.contains_edge(2, 3));
        assert!(!graph.contains_edge(0, 2));
        assert!(!graph.contains_edge(9, 8));
    }

    #[test]
    fn test_dyngraph_remove_extra() {
        let mut graph = DynGraph::default();
        assert!(graph.insert_edge(0, 1, NoHandle::new()));
        assert!(graph.insert_edge(1, 2, NoHandle::new()));
        assert!(graph.insert_edge(2, 0, InertHandle::new()));
        assert_extra_edges(&graph, 0, [[0, 2]]);

        // Removing the edge which closes the loop should not affect the component:
        assert!(graph.remove_edge(2, 0, InertHandle::new()));
        assert!(!graph.contains_edge(0, 2));
        assert_ett_component(&graph.inner, 0, [0, 1, 2], [[0, 1], [1, 2]]);
        assert_extra_edges(&graph, 0, []);

        assert!(!graph.remove_edge(2, 0, InertHandle::new()));
    }
}
