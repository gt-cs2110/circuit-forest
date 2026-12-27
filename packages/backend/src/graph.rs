use rand::rngs::SmallRng;
use rand::{Rng, RngExt, SeedableRng};
use slotmap::{SlotMap, new_key_type};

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
    /// Finds the root of the tree linked to the specified node.
    pub fn find_root(&self, mut k: ITKey) -> ITKey {
        loop {
            match self.arena[k].parent {
                Some(p) => k = p,
                None => return k,
            }
        }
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
    /// Pops the node at the end of the tree which the `target` key belongs to,
    /// and returns the key that was formerly associated with the node.
    ///
    /// Note that this mustn't be used to index back into the tree,
    /// as the index is no longer valid.
    pub fn pop(&mut self, target: ITKey) -> ITKey {
        let r = self.find_root(target);
        let index = self.arena[r].size - 1;

        let (_, removed) = self
            .split(r, index)
            .expect("Should have removed one element from target tree");
        removed
    }

    /// Returns the size of the subtree associated with the key
    /// (i.e., the node and all of its descendants), or 0 if None.
    fn size_of(&self, m_root: Option<ITKey>) -> usize {
        m_root.map_or(0, |k| self.arena[k].size)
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
    fn split(&mut self, target: ITKey, index: usize) -> Option<(ITKey, ITKey)> {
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

    /// Merges the two trees associated with the keys,
    /// returning the root key of the new tree that generates as a result.
    ///
    /// This concatenates the two trees sequentially.
    fn merge(&mut self, t0: ITKey, t1: ITKey) -> ITKey {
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
type Node = ();
type Edge = ();
struct EulerTourTree;
impl EulerTourTree {
    fn reroot_first(&mut self, n: Node) {
        todo!()
    }
    fn reroot_last(&mut self, n: Node) {
        todo!()
    }

    fn add_edge(&mut self, p: Node, q: Node) {
        self.reroot_first(p);
        self.reroot_last(q);

        // self.insert(p, e);
        // self.merge(p, q);
        // self.insert(p, er);
    }
    fn remove_edge(&mut self, p: Node, q: Node) {
        todo!()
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
