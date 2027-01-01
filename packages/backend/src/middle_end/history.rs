//! History for [`MiddleRepr`].
//!
//! Whenever an edit happens, the `changes` field on a [`CircuitArea`] or [`WireGraph`]
//!     is updated. The changes are taken and grouped into `Delta`s.

use std::collections::BTreeSet;

use slotmap::SparseSecondaryMap;

use crate::engine::CircuitKey;
use crate::middle_end::func::{Orientation, PhysicalComponentEnum};
use crate::middle_end::wire::Wire;
use crate::middle_end::{AddComponentArgs, CircuitArea, ComponentKey, ComponentProps, Coord, MiddleRepr};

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
    order: Option<Vec<CircuitKey>>,
}

impl MiddleRepr {
    /// Groups every edit since the last commit into a single `Delta` on the undo stack.
    ///
    /// This returns whether there were any changes. If there weren't, this does nothing.
    pub fn commit(&mut self) -> bool {
        let delta = self.take_changes();
        if delta.is_empty() {
            return false;
        }

        self.history.undo.push(delta);
        true
    }

    /// Whether there is a commit to undo.
    pub fn can_undo(&self) -> bool {
        !self.history.undo.is_empty()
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_commits_no_history() {
        let mut repr = MiddleRepr::new();
        let ck = repr.add_circuit("A");
        repr.remove_circuit(ck).unwrap();
        assert!(!repr.can_undo());
    }
}
