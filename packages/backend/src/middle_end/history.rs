//! History for [`MiddleRepr`].
//!
//! Whenever an edit happens, the `changes` field on a [`CircuitArea`] or [`WireGraph`]
//!     is updated. The changes are taken and grouped into `Delta`s.

use slotmap::SparseSecondaryMap;

use crate::engine::CircuitKey;
use crate::middle_end::func::{Orientation, PhysicalComponentEnum};
use crate::middle_end::{CircuitArea, ComponentKey, ComponentProps, Coord, MiddleRepr};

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
}

/// Batch of changes to a circuit.
#[derive(Debug, Default)]
pub(super) struct CircuitDelta {
    name: Option<String>,
    /// The state of each changed component, or None if it didn't exist.
    components: SparseSecondaryMap<ComponentKey, Option<ComponentState>>,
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
}

#[derive(Default)]
pub(super) struct History {
    order: Option<Vec<CircuitKey>>,
}

impl MiddleRepr {
    /// Record the order of circuits before it's changed.
    pub(super) fn track_order(&mut self) {
        self.history.order.get_or_insert_with(|| self.order.clone());
    }
}
