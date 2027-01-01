//! History for [`MiddleRepr`].
//!
//! Whenever an edit happens, the `changes` field on a [`CircuitArea`] or [`WireGraph`]
//!     is updated. The changes are taken and grouped into `Delta`s.

use std::collections::BTreeSet;

use slotmap::SparseSecondaryMap;

use crate::engine::CircuitKey;
use crate::middle_end::func::{Orientation, PhysicalComponentEnum};
use crate::middle_end::wire::Wire;
use crate::middle_end::{AddComponentArgs, CircuitArea, ComponentKey, ComponentProps, Coord, MiddleCircuit, MiddleRepr};

/// Owned version of [`AddComponentArgs`].
#[derive(Debug)]
struct ComponentState {
    inner: PhysicalComponentEnum,
    label: String,
    label_location: Orientation,
    origin: Coord,
}
impl ComponentState {
    fn new(props: &ComponentProps) -> Self {
        Self {
            inner: props.inner,
            label: props.label.clone(),
            label_location: props.label_location,
            origin: props.origin,
        }
    }
    fn as_args(&self) -> AddComponentArgs<'_> {
        AddComponentArgs {
            inner: self.inner,
            label: &self.label,
            label_location: self.label_location,
            origin: self.origin,
        }
    }
}

/// Batch of changes to a circuit.
#[derive(Debug, Default)]
pub(super) struct CircuitDelta {
    name: Option<String>,
    /// The state of each changed component, or None if it didn't exist.
    components: SparseSecondaryMap<ComponentKey, Option<ComponentState>>,
    /// Wires which were either added or removed.
    ///
    /// NOTE: This is empty before a commit because `take_changes`
    ///     gets the changes from the wire set.
    wires: BTreeSet<Wire>,
}
impl CircuitDelta {
    fn is_empty(&self) -> bool {
        self.name.is_none() && self.components.is_empty() && self.wires.is_empty()
    }

    /// Whether this adds a component which uses the circuit.
    fn uses(&self, key: CircuitKey) -> bool {
        self.components.values()
            .flatten()
            .any(|c| matches!(c.inner, PhysicalComponentEnum::Subcircuit(s) if s.key() == key))
    }
}
impl CircuitArea {
    /// Record the name before it's changed.
    pub(super) fn track_name(&mut self) {
        self.changes.name.get_or_insert_with(|| self.name.clone());
    }

    /// Record a component before it's added, changed, or removed.
    pub(super) fn track_component(&mut self, key: ComponentKey) {
        self.changes.components.entry(key)
            .expect("component keys should not be reused")
            .or_insert_with(|| self.components.get(key).map(ComponentState::new));
    }

    /// Record a component which was just added with a new key.
    pub(super) fn track_new_component(&mut self, key: ComponentKey) {
        self.changes.components.insert(key, None);
    }

    /// Take the recorded changes.
    fn take_changes(&mut self) -> CircuitDelta {
        let mut delta = std::mem::take(&mut self.changes);
        delta.wires = self.wires.take_changes();
        // Remove identical before/after:
        delta.name.take_if(|name| *name == self.name);
        delta.components.retain(|k, before| {
            before.as_ref().map(ComponentState::as_args) != self.components.get(k).map(ComponentProps::as_args)
        });
        delta
    }
}

/// Batch of changes to the order and contents of circuits.
#[derive(Debug)]
struct Delta {
    order: Option<Vec<CircuitKey>>,
    circuits: Vec<(CircuitKey, CircuitDelta)>,
}
impl Delta {
    fn is_empty(&self) -> bool {
        self.order.is_none() && self.circuits.is_empty()
    }
}

#[derive(Default)]
pub(super) struct History {
    undo: Vec<Delta>,
    redo: Vec<Delta>,
    order: Option<Vec<CircuitKey>>,
}

impl MiddleRepr {
    /// Makes the current state the earliest one which can be returned to.
    pub fn clear_history(&mut self) {
        self.take_changes();
        self.history.undo.clear();
        self.history.redo.clear();
    }

    /// Groups every edit since the last commit into a single `Delta` on the undo stack.
    ///
    /// This returns whether there were any changes. If there weren't, this does nothing.
    pub fn commit(&mut self) -> bool {
        let delta = self.take_changes();
        if delta.is_empty() {
            return false;
        }

        self.history.undo.push(delta);
        self.history.redo.clear();
        true
    }

    /// Whether there is a commit to undo.
    pub fn can_undo(&self) -> bool {
        !self.history.undo.is_empty()
    }
    /// Whether there is a commit to redo.
    pub fn can_redo(&self) -> bool {
        !self.history.redo.is_empty()
    }

    /// Undoes the last commit, if there is one. Commits first.
    ///
    /// Returns the first circuit whose contents or name changed
    /// if applicable. (To jump to in the frontend.)
    pub fn undo(&mut self) -> Option<CircuitKey> {
        self.commit();
        let delta = self.history.undo.pop()?;
        let (opposite, changed) = self.apply(delta);
        self.history.redo.push(opposite);
        changed
    }

    /// Redoes the last undone commit, if there is one.
    ///
    /// Returns the same thing as [`MiddleRepr::undo`].
    pub fn redo(&mut self) -> Option<CircuitKey> {
        self.commit();
        let delta = self.history.redo.pop()?;
        let (opposite, changed) = self.apply(delta);
        self.history.undo.push(opposite);
        changed
    }

    /// Record the order of circuits before it's changed.
    pub(super) fn track_order(&mut self) {
        self.history.order.get_or_insert_with(|| self.order.clone());
    }

    /// Take the changes to every circuit since the last commit.
    fn take_changes(&mut self) -> Delta {
        Delta {
            order: self.history.order.take().filter(|order| *order != self.order),
            circuits: self.physical.iter_mut()
                .map(|(key, area)| (key, area.take_changes()))
                .filter(|(_, delta)| !delta.is_empty())
                .collect(),
        }
    }

    /// Applies a delta. There shouldn't be any uncommitted changes when doing this.
    ///
    /// This returns the opposite delta and the first circuit which changed.
    fn apply(&mut self, delta: Delta) -> (Delta, Option<CircuitKey>) {
        let Delta { order, circuits: mut remaining } = delta;

        let mut changed: BTreeSet<_> = remaining.iter().map(|&(key, _)| key).collect();
        if let Some(order) = order {
            changed.extend(order.iter().filter(|key| !self.order.contains(key)));
            self.track_order();
            self.order = order;
        }
        let first = self.order.iter().copied().find(|key| changed.contains(key));

        // NOTE: This is quadratic but in the number of circuits in the delta which
        // is not gonna be more than like 2 or 3
        while !remaining.is_empty() {
            let index = remaining.iter()
                .position(|(_, delta)| !remaining.iter().any(|&(other, _)| delta.uses(other)))
                .expect("circuits should not contain themselves");
            let (key, delta) = remaining.remove(index);
            // `MiddleRepr::circuit` only allows circuits in `order`,
            // but this one isn't if we're undoing its creation.
            MiddleCircuit { repr: self, key }.apply(delta);
        }

        (self.take_changes(), first)
    }
}

impl MiddleCircuit<'_> {
    fn apply(&mut self, delta: CircuitDelta) {
        if let Some(name) = delta.name {
            let area = &mut self.repr.physical[self.key];
            area.track_name();
            area.name = name;
        }

        // Sort for consistency
        let mut components: Vec<_> = delta.components.into_iter().collect();
        components.sort_unstable_by_key(|&(k, _)| k);

        // Remove components before wire changes, then add components
        // after wires change so that the wire splits stay correct
        for &(k, _) in &components {
            if self.has_component(k) {
                self.remove_component(k).expect("component should exist");
            }
        }

        // Some wires might have already changed from removing components
        let wire_set = self.get_wire_set();
        let (removed, added): (Vec<_>, Vec<_>) = delta.wires
            .symmetric_difference(wire_set.changes())
            .partition(|&&w| wire_set.has_wire(w));
        for w in removed {
            self.remove_wire(w);
        }
        for w in added {
            self.add_wire(w);
        }

        for (k, component) in components {
            let Some(component) = component else { continue };
            let props = self.construct_component(component.as_args())
                .expect("component should have been valid before");
            let area = &mut self.repr.physical[self.key];
            area.track_component(k);
            area.components.reattach(k, props);
            self.add_component_ports(k);
        }
        debug_assert_eq!(*self.get_wire_set().changes(), delta.wires, "wires should be restored exactly");
    }
}

#[cfg(test)]
mod tests {
    use crate::middle_end::ReprEditErr;
    use crate::middle_end::func::{Not, Pin, Subcircuit};

    use super::*;

    fn names(repr: &MiddleRepr) -> Vec<&str> {
        repr.circuits().map(|(_, name)| name).collect()
    }
    fn wire(p: Coord, q: Coord) -> Wire {
        Wire::from_endpoints(p, q).unwrap()
    }

    fn not(origin: Coord) -> AddComponentArgs<'static> {
        AddComponentArgs::unlabeled(Not::new(1, Orientation::East), origin)
    }

    #[test]
    fn keeps_component_keys() {
        let mut repr = MiddleRepr::new();
        let ck = repr.add_circuit("A");
        repr.clear_history();

        let a = repr.circuit(ck).add_component(not((10, 10))).unwrap();
        repr.commit();
        repr.circuit(ck).batch_move(&[a], &[], (0, 5)).unwrap();
        repr.commit();
        repr.circuit(ck).remove_component(a).unwrap();
        repr.commit();
        let b = repr.circuit(ck).add_component(not((10, 10))).unwrap();
        repr.commit();
        assert_ne!(a, b, "keys shouldn't be reused");

        assert_eq!(repr.undo(), Some(ck));
        assert!(!repr.circuit(ck).has_component(b));
        assert_eq!(repr.undo(), Some(ck));
        assert_eq!(repr.circuit(ck).get_component(a).unwrap().origin, (10, 15));
        assert_eq!(repr.undo(), Some(ck));
        assert_eq!(repr.circuit(ck).get_component(a).unwrap().origin, (10, 10));
        assert_eq!(repr.undo(), Some(ck));
        assert!(!repr.circuit(ck).has_component(a));
        assert!(!repr.can_undo());
        assert_eq!(repr.undo(), None);

        while repr.can_redo() {
            assert_eq!(repr.redo(), Some(ck));
        }
        assert!(!repr.circuit(ck).has_component(a));
        assert_eq!(repr.circuit(ck).get_component(b).unwrap().origin, (10, 10));
    }

    #[test]
    fn finds_changed_circuit_after_restoring_another() {
        let mut repr = MiddleRepr::new();
        let a = repr.add_circuit("A");
        let b = repr.add_circuit("B");
        let k = repr.circuit(a).add_component(not((10, 10))).unwrap();
        repr.clear_history();

        repr.circuit(b).add_wire(wire((0, 0), (5, 0)));
        repr.commit();
        repr.circuit(a).remove_component(k).unwrap();
        repr.commit();

        assert_eq!(repr.undo(), Some(a));
        assert_eq!(repr.undo(), Some(b));
        assert_eq!(repr.redo(), Some(b));
        assert_eq!(repr.redo(), Some(a));
    }

    #[test]
    fn groups_edits() {
        let mut repr = MiddleRepr::new();
        repr.add_circuit("A");
        repr.clear_history();

        // Like duplicating a circuit:
        let b = repr.add_circuit("B");
        repr.rename_circuit(b, "A Copy").unwrap();
        repr.move_circuit(b, 0).unwrap();
        repr.circuit(b).add_wire(wire((0, 0), (5, 0)));
        assert!(repr.commit());
        assert!(!repr.commit(), "nothing changed since the last commit");

        assert_eq!(repr.undo(), None, "the changed circuit no longer exists");
        assert_eq!(names(&repr), ["A"]);
        assert!(!repr.can_undo());
        assert_eq!(repr.redo(), Some(b));
        assert_eq!(names(&repr), ["A Copy", "A"]);
        assert_eq!(repr.circuit(b).get_wire_set().wires().count(), 1);
    }

    #[test]
    fn commits_before_undoing() {
        let mut repr = MiddleRepr::new();
        let ck = repr.add_circuit("A");
        repr.clear_history();

        repr.rename_circuit(ck, "B").unwrap();
        repr.undo();
        assert_eq!(names(&repr), ["A"]);
        repr.rename_circuit(ck, "C").unwrap();
        assert_eq!(repr.redo(), None, "the new edit replaces what could be redone");
        assert_eq!(names(&repr), ["C"]);
        repr.undo();
        assert_eq!(names(&repr), ["A"]);
    }

    #[test]
    fn ignores_edits_without_changes() {
        let mut repr = MiddleRepr::new();
        let ck = repr.add_circuit("A");
        repr.clear_history();
        repr.circuit(ck).add_wire(wire((0, 0), (5, 0)));
        repr.undo();

        // These shouldn't clear what can be redone:
        repr.rename_circuit(ck, "A").unwrap();
        assert!(repr.rename_circuit(ck, "").is_err());
        assert!(!repr.commit());
        assert!(!repr.can_undo());
        assert!(repr.can_redo());

        repr.rename_circuit(ck, "B").unwrap();
        assert!(repr.commit());
        assert!(!repr.can_redo());
    }

    #[test]
    fn restores_circuits_with_the_same_key() {
        let mut repr = MiddleRepr::new();
        repr.add_circuit("A");
        repr.clear_history();
        let b = repr.add_circuit("B");
        repr.circuit(b).add_wire(wire((0, 0), (5, 0)));
        repr.commit();
        repr.move_circuit(b, 0).unwrap();
        repr.commit();
        repr.remove_circuit(b).unwrap();
        repr.commit();

        assert_eq!(names(&repr), ["A"]);
        assert!(repr.try_circuit(b).is_none());
        assert!(matches!(repr.rename_circuit(b, "C"), Err(ReprEditErr::CircuitDoesNotExist)));
        assert!(matches!(repr.remove_circuit(b), Err(ReprEditErr::CircuitDoesNotExist)));

        assert_eq!(repr.undo(), Some(b));
        assert_eq!(names(&repr), ["B", "A"]);
        assert_eq!(repr.circuit(b).get_wire_set().wires().count(), 1);
        assert_eq!(repr.undo(), None, "moving a circuit doesn't change its contents");
        assert_eq!(names(&repr), ["A", "B"]);
        repr.undo();
        assert_eq!(names(&repr), ["A"]);
    }

    #[test]
    fn no_commits_no_history() {
        let mut repr = MiddleRepr::new();
        let ck = repr.add_circuit("A");
        repr.remove_circuit(ck).unwrap();
        assert!(!repr.can_undo());
    }

    #[test]
    fn restores_subcircuits() {
        let mut repr = MiddleRepr::new();
        // The outer circuit comes first, so these can't be restored in order.
        let outer = repr.add_circuit("Outer");
        let inner = repr.add_circuit("Inner");
        repr.clear_history();

        for (is_input, y) in [(true, 10), (false, 20)] {
            let pin = Pin::new(1, is_input, Orientation::East);
            repr.circuit(inner).add_component(AddComponentArgs::unlabeled(pin, (10, y))).unwrap();
        }
        let k = repr.circuit(outer)
            .add_component(AddComponentArgs::unlabeled(Subcircuit::new(inner), (30, 30)))
            .unwrap();
        repr.commit();
        let ports = repr.circuit(outer).get_component(k).unwrap().ports.clone();
        assert_eq!(ports.len(), 2);
        assert!(matches!(repr.remove_circuit(inner), Err(ReprEditErr::CircuitInUse(name)) if name == "Outer"));

        assert_eq!(repr.undo(), Some(outer));
        assert_eq!(repr.circuit(inner).get_components().count(), 0);
        assert_eq!(repr.redo(), Some(outer));
        assert_eq!(repr.circuit(outer).get_component(k).unwrap().ports, ports);

        // A removed circuit shouldn't prevent others from being removed.
        repr.remove_circuit(outer).unwrap();
        repr.commit();
        repr.remove_circuit(inner).unwrap();
        repr.commit();
        repr.undo();
        repr.undo();
        assert_eq!(names(&repr), ["Outer", "Inner"]);
        assert_eq!(repr.circuit(outer).get_component(k).unwrap().ports, ports);
    }

    #[test]
    fn only_stores_changes() {
        let mut repr = MiddleRepr::new();
        let ck = repr.add_circuit("A");
        repr.add_circuit("B");
        for i in 0..50 {
            repr.circuit(ck).add_component(not((10, 10 * (i + 1)))).unwrap();
            repr.circuit(ck).add_wire(wire((20, 10 * (i + 1)), (30, 10 * (i + 1))));
        }
        repr.clear_history();

        // The wire is split by the port, so it's replaced with two others.
        let pin = AddComponentArgs::unlabeled(Pin::new(1, true, Orientation::East), (25, 10));
        let k = repr.circuit(ck).add_component(pin).unwrap();
        assert!(repr.commit());

        let split = BTreeSet::from([((20, 10), (30, 10)), ((20, 10), (25, 10)), ((25, 10), (30, 10))].map(|(p, q)| wire(p, q)));
        let check = |delta: &Delta| {
            assert!(delta.order.is_none());
            let [(key, circuit)] = delta.circuits.as_slice() else { panic!("only one circuit should be stored") };
            assert_eq!(*key, ck);
            assert!(circuit.name.is_none());
            assert!(circuit.components.keys().eq([k]));
            assert_eq!(circuit.wires, split);
        };
        check(&repr.history.undo[0]);
        repr.undo();
        check(&repr.history.redo[0]);
    }
}
