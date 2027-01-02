//! The middle end, which keeps track of component types, properties, and positions.
//! 
//! The main structs are:
//! - [`MiddleRepr`]: The main middle-end circuit representation.
//! - [`MiddleCircuit`]: A mutable view of one of the middle-end circuits.
//! 

use std::collections::HashSet;

use slotmap::{SecondaryMap, SlotMap, SparseSecondaryMap, new_key_type};
use thiserror::Error;

use crate::bitarray::{BitArray, BitState, MismatchedBitsizes};
use crate::engine::debug::DebugMap;
use crate::engine::graph::check_subcircuit_loop;
use crate::engine::{Circuit, CircuitEditErr, CircuitForest, CircuitGraph, CircuitKey, CircuitState, ComponentFn, FunctionKey, FunctionPort, ValueKey};
use crate::middle_end::func::{ComponentBounds, Orientation, PhysicalComponent, PhysicalComponentEnum, PhysicalInitContext, RelativeComponentBounds, coord_add};
use crate::middle_end::string_interner::StringInterner;
use crate::middle_end::wire::{ValueFinalizer, Wire, WireSet};

mod history;
mod string_interner;
#[cfg(feature="serde")]
pub mod serialize;
pub mod wire;
pub mod func;

pub use string_interner::TunnelSymbol;

type Axis = u32;
type Coord = (Axis, Axis);

type AxisDelta = i32;
type CoordDelta = (AxisDelta, AxisDelta);

new_key_type! {
    /// Key for middle-end components.
    pub struct ComponentKey;
}
type ComponentMap = SlotMap<ComponentKey, ComponentProps>;

/// A group of middle circuits.
#[derive(Default)]
#[cfg_attr(feature="serde", derive(serde::Deserialize), serde(try_from = "serialize::CircuitFile"))]
pub struct MiddleRepr {
    engine: CircuitForest,
    /// This also contains circuits that were removed in the session
    ///     which could be restored with the same key with an undo.
    physical: SecondaryMap<CircuitKey, CircuitArea>,
    /// The order circuits are displayed and saved in.
    order: Vec<CircuitKey>,
    history: history::History
}
impl std::fmt::Debug for MiddleRepr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use crate::engine::debug::DebugMap;

        f.debug_struct("MiddleRepr")
            .field("engine", &self.engine)
            .field("physical", &DebugMap(&self.physical))
            .finish()
    }
}
/// A circuit's middle-end components and wires,
///   including their locations and properties.
#[derive(Default)]
struct CircuitArea {
    name: String,
    components: ComponentMap,
    /// The values input pins are set to.
    inputs: SparseSecondaryMap<ComponentKey, BitArray>,
    wires: WireSet,
    tunnel_interner: StringInterner,
    /// Changes since the last commit.
    ///
    /// Changes to wires are tracked by the wire set.
    /// They are added to the `CircuitDelta` when a commit is made.
    changes: history::CircuitDelta
}
impl std::fmt::Debug for CircuitArea {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CircuitArea")
            .field("name", &self.name)
            .field("components", &DebugMap(&self.components))
            .field("wires", &self.wires)
            .field("tunnel_interner", &self.tunnel_interner)
            .finish()
    }
}

/// Information about a middle-end component port.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ComponentPort {
    /// The coordinate the port is at.
    pub coord: Coord,
    /// The name of the port (if one exists).
    pub name: Option<String>
}
/// Properties of a middle-end component.
#[derive(Debug)]
pub struct ComponentProps {
    /// The label for the component.
    pub label: String,
    /// The location of the label for the component.
    pub label_location: Orientation,

    /// The component's origin, which holds its fixed point.
    pub origin: Coord,
    /// The bounds of the component.
    pub bounds: [Coord; 2],
    /// The location and name of all ports for the component.
    pub ports: Vec<ComponentPort>,
    /// The engine function (if one exists).
    pub gate: Option<FunctionKey>,

    /// Component-specific props.
    pub inner: PhysicalComponentEnum
}
impl ComponentProps {
    /// Constructs the args needed to create these props.
    pub fn as_args(&self) -> AddComponentArgs<'_> {
        AddComponentArgs {
            inner: self.inner,
            label: &self.label,
            label_location: self.label_location,
            origin: self.origin,
        }
    }
}
/// Arguments used to invoke [`add_component`] and related additive methods.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct AddComponentArgs<'label> {
    /// The inner component properties.
    pub inner: PhysicalComponentEnum,
    /// The component's label (or "" if no label exists)
    pub label: &'label str,
    /// The location of the component label.
    pub label_location: Orientation,
    /// The component's origin.
    pub origin: Coord
}
impl AddComponentArgs<'static> {
    /// Constructs an argument set assuming the component has no label.
    pub fn unlabeled<C: Into<PhysicalComponentEnum>>(inner: C, origin: Coord) -> Self {
        Self {
            inner: inner.into(),
            label: "",
            label_location: Orientation::North,
            origin
        }
    }
}
#[derive(Debug, Error)]
/// Errors which can occur when editing a middle-end circuit.
pub enum ReprEditErr {
    /// Component is out of bounds (so it cannot be added).
    #[error("component is out of bounds")]
    ComponentOutOfBounds,

    /// Component would have the same bounds as another component (so one would be hidden).
    #[error("there is already a component here")]
    ComponentOverlaps,
    
    /// Component being specified doesn't exist (so it cannot be edited or removed).
    #[error("component does not exist")]
    ComponentDoesNotExist,

    /// Wire is out of bounds (so it cannot be moved).
    #[error("wire is out of bounds")]
    WireOutOfBounds,

    /// Circuit being specified doesn't exist.
    #[error("circuit does not exist")]
    CircuitDoesNotExist,

    /// Circuit is used as a subcircuit in another circuit (so it cannot be removed).
    #[error("circuit is used as a subcircuit in \"{0}\"")]
    CircuitInUse(String),

    /// Circuit cannot have an empty name.
    #[error("circuit name cannot be empty")]
    CircuitNameEmpty,

    /// Circuits are referred to by name when saved, so names have to be unique.
    #[error("a circuit named \"{0}\" already exists")]
    CircuitNameTaken(String),

    /// An error occurred in editing the engine circuit.
    #[error(transparent)]
    CircuitEditErr(#[from] CircuitEditErr),

    /// Component being specified isn't an input pin (so its value cannot be set).
    #[error("component is not an input")]
    NotAnInput,

    /// Value being set doesn't have the same bitsize as the input.
    #[error(transparent)]
    MismatchedBitsizes(#[from] MismatchedBitsizes),
}

/// A mutable view of a middle-end circuit,
/// which includes its engine component ([`crate::engine::Circuit`])
/// and its physical properties.
#[derive(Debug)]
pub struct MiddleCircuit<'a> {
    repr: &'a mut MiddleRepr,
    key: CircuitKey
}
impl MiddleRepr {
    /// Creates a new middle representation.
    pub fn new() -> Self {
        Self::default()
    }
    /// Creates a new subcircuit.
    pub fn add_circuit(&mut self, name: &str) -> CircuitKey {
        let ck = self.engine.add_circuit();

        let area = CircuitArea {
            name: name.to_string(),
            ..Default::default()
        };
        self.physical.insert(ck, area);
        self.track_order();
        self.order.push(ck);

        ck
    }

    /// Iterates over the key and name of every circuit, in the order they are displayed.
    pub fn circuits(&self) -> impl Iterator<Item = (CircuitKey, &str)> {
        self.order.iter().map(|&ck| (ck, self.physical[ck].name.as_str()))
    }

    /// Renames a circuit.
    ///
    /// This fails if the name is empty or used by another circuit.
    pub fn rename_circuit(&mut self, key: CircuitKey, name: &str) -> Result<(), ReprEditErr> {
        if !self.order.contains(&key) {
            return Err(ReprEditErr::CircuitDoesNotExist);
        }
        if name.is_empty() {
            return Err(ReprEditErr::CircuitNameEmpty);
        }
        if self.circuits().any(|(k, n)| k != key && n == name) {
            return Err(ReprEditErr::CircuitNameTaken(name.to_string()));
        }

        let area = &mut self.physical[key];
        area.track_name();
        area.name = name.to_string();
        Ok(())
    }

    /// Moves a circuit to an index in the order of circuits, shifting the ones in between.
    ///
    /// Indexes past the end move the circuit to the end.
    pub fn move_circuit(&mut self, key: CircuitKey, index: usize) -> Result<(), ReprEditErr> {
        let current = self.order.iter()
            .position(|&k| k == key)
            .ok_or(ReprEditErr::CircuitDoesNotExist)?;

        self.track_order();
        self.order.remove(current);
        self.order.insert(index.min(self.order.len()), key);
        Ok(())
    }

    /// Removes a circuit.
    ///
    /// This fails if the circuit is used as a subcircuit in any other circuit.
    pub fn remove_circuit(&mut self, key: CircuitKey) -> Result<(), ReprEditErr> {
        if !self.order.contains(&key) {
            return Err(ReprEditErr::CircuitDoesNotExist);
        }

        if let Some(&user) = self.order.iter().find(|&&k| self.engine.graphs[k].uses_subcircuit(key)) {
            let area_name = self.physical[user].name.clone();
            return Err(ReprEditErr::CircuitInUse(area_name));
        }

        self.track_order();
        self.order.retain(|&k| k != key);
        Ok(())
    }

    /// Creates a mutable view for a given subcircuit,
    /// panicking if the circuit does not exist.
    pub fn circuit(&mut self, key: CircuitKey) -> MiddleCircuit<'_> {
        self.try_circuit(key)
            .unwrap_or_else(|| panic!("circuit of key {key:?} does not exist"))
    } 

    /// Tries to create a mutable view for a given subcircuit,
    /// returning None if the circuit does not exist.
    pub fn try_circuit(&mut self, key: CircuitKey) -> Option<MiddleCircuit<'_>> {
        match self.order.contains(&key) {
            true => Some(MiddleCircuit { repr: self, key }),
            false => None
        }
    }
}

/// Basic macro to pretend Circuit has the "graph" and "state" fields.
/// 
/// This cannot be done with a function
/// because this is returning a place rather than a value.
macro_rules! circ {
    ($self:ident.engine)   => { $self.repr.engine.circuit($self.key) };
    ($self:ident.graph)    => { $self.repr.engine.graphs[$self.key] };
    ($self:ident.state)    => { $self.repr.engine.states[$self.key] };
    ($self:ident.physical) => { $self.repr.physical[$self.key] };
}

/// Handles `ValueKey` finalization in the engine.
struct CircuitFinalizer<'c> {
    engine: Circuit<'c>,
    /// Needed to know the mapping from ComponentKey to FunctionKey.
    components: &'c ComponentMap,
}
impl ValueFinalizer for CircuitFinalizer<'_> {
    fn gen_key(&mut self) -> ValueKey {
        self.engine.add_value_node()
    }

    fn delete_key(&mut self, k: ValueKey) {
        self.engine.remove_value_node(k);
    }

    fn update_key(&mut self, k: ValueKey) {
        self.engine.update_key(k);
    }

    fn join(&mut self, into: ValueKey, keys: &[ValueKey]) {
        self.engine.join(into, keys);
    }

    fn connect(&mut self, key: ValueKey, ports: impl IntoIterator<Item = wire::MeshKey>) {
        let ports = ports.into_iter()
            .filter_map(|mk| mk.try_into().ok())
            .filter_map(|(c, index)| Some(FunctionPort { gate: self.components.get(c)?.gate?, index }));
        self.engine.connect(key, ports);
    }
}
impl MiddleCircuit<'_> {
    /// Computes the bounds a component would have in this circuit, relative to its origin.
    ///
    /// This can be used to preview a component before it is added.
    pub fn component_bounds(&self, inner: PhysicalComponentEnum, label: &str) -> RelativeComponentBounds {
        inner.init_bounds(PhysicalInitContext { circuit: self, label })
    }

    fn construct_component(&self, args: AddComponentArgs<'_>) -> Result<ComponentProps, ReprEditErr> {
        let AddComponentArgs { inner, label, label_location, origin } = args;
        if let PhysicalComponentEnum::Subcircuit(sub) = inner {
            // Reject pointing to deleted circuits
            // Removed circuits can still use other removed circuits, but circuits
            // in `order` should not
            let order = &self.repr.order;
            if order.contains(&self.key) && !order.contains(&sub.key()) {
                return Err(ReprEditErr::CircuitDoesNotExist);
            }
            check_subcircuit_loop(&self.repr.engine.graphs, self.key, sub.key())?;
        }

        let ComponentBounds { bounds, ports } = self.component_bounds(inner, label)
            .into_absolute(origin)
            .ok_or(ReprEditErr::ComponentOutOfBounds)?;

        let mut port_names = inner.port_names();
        let ports = ports.into_iter()
            .enumerate()
            .map(|(i, coord)| ComponentPort { coord, name: port_names.get_mut(i).map(std::mem::take) })
            .collect();
        let props = ComponentProps {
            label: label.to_string(),
            label_location,
            origin,
            bounds,
            ports,
            gate: None, // Added in port initialization
            inner,
        };
        Ok(props)
    }
    /// Checks that none of the new components would have the same bounds as an existing one.
    ///
    /// Updated components need their keys. This ignores any which don't change bounds, and components
    /// can overlap others in the same batch, so that circuits which already have overlaps can still be used.
    fn check_overlaps<'a>(
        &self,
        new_components: impl IntoIterator<Item = (Option<ComponentKey>, &'a ComponentProps)>,
    ) -> Result<(), ReprEditErr> {
        let components = &circ!(self.physical).components;
        let (keys, new_bounds): (HashSet<_>, HashSet<_>) = new_components.into_iter()
            .filter(|&(key, props)| key.is_none_or(|k| components[k].bounds != props.bounds))
            .map(|(key, props)| (key, props.bounds))
            .unzip();

        let overlaps = components.iter()
            .any(|(k, props)| new_bounds.contains(&props.bounds) && !keys.contains(&Some(k)));
        match overlaps {
            true  => Err(ReprEditErr::ComponentOverlaps),
            false => Ok(()),
        }
    }
    fn add_component_ports(&mut self, key: ComponentKey) {
        let CircuitArea { components, wires, tunnel_interner, .. } = &mut circ!(self.physical);

        // Update engine:
        components[key].gate = components[key].inner.init_engine()
            .map(|func| {
                circ!(self.engine).add_function_node(func)
                    .expect("subcircuit loops should be checked when constructing the component")
            });

        // Update the wire set to include all the component's ports.
        //    For tunnels, the port is also linked to its label.
        let mut finalizer = CircuitFinalizer { engine: circ!(self.engine), components };
        let props = &components[key];
        if matches!(props.inner, PhysicalComponentEnum::Tunnel(_)) {
            if !props.label.is_empty() {
            // Add tunnel to wire set:
                let &[ComponentPort { coord, name: _ }] = props.ports.as_slice() else { unreachable!("Tunnel should have 1 port") };
                let sym = tunnel_interner.add_ref(&props.label);
                assert!(
                    wires.add_tunnel(coord, key, sym, &mut finalizer),
                    "Expected tunnel addition to be successful"
                );
            }
        } else {
            // Add port to wire set:
            for (index, &ComponentPort { coord, name: _ }) in props.ports.iter().enumerate() {
                assert!(
                    wires.add_port(coord, key, index, &mut finalizer),
                    "Expected port addition to be successful"
                );
            }
        }

        if let Some(current) = self.get_input(key) {
            let value = circ!(self.physical).inputs.get(key)
                .copied()
                .unwrap_or_default()
                .resize(current.len(), BitState::Low);
            let gate = circ!(self.physical).components[key].gate.expect("input should have a gate");
            circ!(self.engine).set_input(gate, value)
                .expect("value should have the same bitsize as the input");
        }
    }

    fn insert_component(&mut self, props: ComponentProps) -> ComponentKey {
        let area = &mut circ!(self.physical);
        let key = area.components.insert(props);
        area.track_new_component(key);
        self.add_component_ports(key);
        key
    }

    /// Adds a component to the circuit.
    /// 
    /// This takes the component, label, and location for the component.
    /// This returns [`ReprEditErr::ComponentOutOfBounds`] if it fails, which can occur if the component would be out of bounds. Otherwise, return the component key associated with added component.
    pub fn add_component(&mut self, args: AddComponentArgs<'_>) -> Result<ComponentKey, ReprEditErr> {
        let props = self.construct_component(args)?;
        Ok(self.insert_component(props))
    }

    fn remove_component_ports(&mut self, key: ComponentKey) -> Result<(), ReprEditErr> {
        let CircuitArea { components, wires, tunnel_interner, .. } = &mut circ!(self.physical);

        let props = components.get(key)
            .ok_or(ReprEditErr::ComponentDoesNotExist)?;

        // Remove from engine (if applicable):
        if let Some(gate) = props.gate {
            let result = circ!(self.engine).remove_function_node(gate);
            debug_assert!(result, "Engine removal should succeed");
        }
        
        let mut finalizer = CircuitFinalizer {
            engine: circ!(self.engine),
            components
        };
        // Handle tunnels specially:
        if matches!(props.inner, PhysicalComponentEnum::Tunnel(_)) {
            if !props.label.is_empty() {
                let sym = tunnel_interner.del_ref(&props.label)
                    .expect("Tunnel should have an assigned symbol");
    
                let result = wires.remove_tunnel(key, sym, &mut finalizer);
                assert!(result, "Tunnel removal should succeed");
            }
            
        } else {
            // Remove all ports from wire set:
            for index in 0..props.ports.len() {
                let result = wires.remove_port(key, index, &mut finalizer);
                assert!(result, "Port removal should succeed");
            }
        }

        Ok(())
    }

    /// Removes a component from the circuit.
    /// 
    /// This returns [`ReprEditErr::ComponentDoesNotExist`] if the component does not exist.
    pub fn remove_component(&mut self, key: ComponentKey) -> Result<(), ReprEditErr> {
        self.remove_component_ports(key)?;

        let area = &mut circ!(self.physical);
        area.track_component(key);
        area.components.detach(key)
            .expect("key to exist after removing ports");

        Ok(())
    }

    /// Adds a wire to the circuit and updates the circuit to properly accommodate the wire.
    /// 
    /// This function handles multiple cases:
    /// - If the new wire endpoint connects to the middle of a wire, the wire creates a junction on the intersecting wire.
    /// - If the new wire overlaps multiple wires, then only wires for the gaps will be created.
    /// 
    /// This raises an error if no wire is added.
    pub fn add_wire(&mut self, w: Wire) -> bool {
        let CircuitArea { components, wires, .. } = &mut circ!(self.physical);
        let mut finalizer = CircuitFinalizer {
            engine: circ!(self.engine),
            components
        };

        wires.add_wire(w, &mut finalizer)
    }

    /// Removes a wire to the circuit and updates the circuit
    /// to properly accommodate the removed wire.
    /// 
    /// This function removes any wires that overlap the wire range defined by the argument.
    pub fn remove_wire(&mut self, w: Wire) -> bool {
        let CircuitArea { components, wires, .. } = &mut circ!(self.physical);
        let mut finalizer = CircuitFinalizer {
            engine: circ!(self.engine),
            components
        };

        wires.remove_wire(w, &mut finalizer)
    }

    /// Adds all the specified components and wires, canceling if any of the components can't be added.
    ///
    /// This returns the keys of the components in the same order.
    pub fn batch_add<'a>(
        &mut self,
        components: impl IntoIterator<Item = AddComponentArgs<'a>>,
        wires: impl IntoIterator<Item = Wire>,
    ) -> Result<Vec<ComponentKey>, ReprEditErr> {
        let components = components.into_iter()
            .map(|args| self.construct_component(args))
            .collect::<Result<Vec<_>, _>>()?;
        self.check_overlaps(components.iter().map(|props| (None, props)))?;

        for w in wires {
            self.add_wire(w);
        }
        let keys = components.into_iter()
            .map(|props| self.insert_component(props))
            .collect();
        Ok(keys)
    }

    /// Removes all the specified components and wires,
    /// canceling if any of the components do not exist.
    pub fn batch_remove(&mut self, components: &[ComponentKey], wires: &[Wire]) -> Result<(), ReprEditErr> {
        if !components.iter().all(|&k| self.has_component(k)) {
            return Err(ReprEditErr::ComponentDoesNotExist);
        }

        for &k in components {
            self.remove_component(k)?;
        }
        for &w in wires {
            self.remove_wire(w);
        }
        Ok(())
    }

    /// Updates all the component and wires at once.
    /// 
    /// In particular, this updates the keys to the specified [`ComponentProps`]
    ///     and each wire to the new [`Wire`].
    /// 
    /// The creation of the `ComponentProps` and `Wire` asserts no out-of-bounds occurs,
    /// allowing for this to unconditionally update the specified items.
    fn batch_overwrite(
        &mut self,
        batch_components: impl IntoIterator<Item = (ComponentKey, ComponentProps)>,
        batch_wires: impl IntoIterator<Item = (Wire, Wire)>,
    ) {
        let (keys, new_components): (Vec<_>, Vec<_>) = batch_components.into_iter().unzip();
        let (old_wires, new_wires): (Vec<_>, Vec<_>) = batch_wires.into_iter().unzip();

        // Remove everything:
        for w in old_wires {
            self.remove_wire(w);
        }
        for &k in &keys {
            self.remove_component_ports(k)
                .expect("component removal to be validated");
        }

        // Add everything:
        for w in new_wires {
            self.add_wire(w);
        }
        for (&k, props) in std::iter::zip(&keys, new_components) {
            let area = &mut circ!(self.physical);
            area.track_component(k);
            area.components[k] = props;
        }
        for k in keys {
            self.add_component_ports(k);
        }
    }

    /// Updates all the components and wires at once, canceling if any update would fail.
    /// 
    /// This tries to initialize each component specified by [`AddComponentArgs`]
    /// and only overwrites if all are possible.
    pub fn batch_construct_and_overwrite<'a>(
        &mut self,
        batch_components: impl IntoIterator<Item = (ComponentKey, AddComponentArgs<'a>)>,
        batch_wires: impl IntoIterator<Item = (Wire, Wire)>,
    ) -> Result<(), ReprEditErr> {
        // Check components exist and their new bounds are ok:
        let new_components = batch_components.into_iter()
            .map(|(k, args)| {
                self.get_component(k)?;
                Ok((k, self.construct_component(args)?))
            })
            .collect::<Result<Vec<_>, ReprEditErr>>()?;

        self.check_overlaps(new_components.iter().map(|(k, props)| (Some(*k), props)))?;
        self.batch_overwrite(new_components, batch_wires);
        Ok(())
    }

    /// Moves all items by the specified delta, if it wouldn't cause an out of bounds issue.
    pub fn batch_move(&mut self, components: &[ComponentKey], wires: &[Wire], delta: CoordDelta) -> Result<(), ReprEditErr> {
        // No movement:
        if delta == (0, 0) {
            return Ok(());
        }

        // Check wire bounds are ok:
        let new_wires = wires.iter()
            .map(|&w| {
                let [p, q] = w.endpoints();
                let np = coord_add(p, delta)?;
                let nq = coord_add(q, delta)?;

                Some((w, Wire::from_endpoints(np, nq)?))
            })
            .collect::<Option<Vec<_>>>()
            .ok_or(ReprEditErr::WireOutOfBounds)?;

        let new_components = components.iter()
            .map(|&k| {
                let component = self.get_component(k)?;
                let new_origin = coord_add(component.origin, delta)
                    .ok_or(ReprEditErr::ComponentOutOfBounds)?;
                
                let component = self.construct_component(AddComponentArgs {
                    origin: new_origin,
                    ..component.as_args()
                })?;

                Ok((k, component))
            })
            .collect::<Result<Vec<_>, ReprEditErr>>()?;

        self.check_overlaps(new_components.iter().map(|(k, props)| (Some(*k), props)))?;
        self.batch_overwrite(new_components, new_wires);
        Ok(())
    }
    
    /// Gets the value an input pin is set to, or None if the component isn't an input pin.
    pub fn get_input(&self, key: ComponentKey) -> Option<BitArray> {
        let gate = self.get_component(key).ok()?.gate?;
        let func = &self.repr.engine.graph(self.key).functions[gate].func;
        matches!(func, ComponentFn::Input(_))
            .then(|| self.get_circuit_state().get_port_value(FunctionPort { gate, index: 0 }))
    }

    /// Sets the value of an input pin. This is not considered an edit, so it can't be undone.
    pub fn set_input(&mut self, key: ComponentKey, value: BitArray) -> Result<(), ReprEditErr> {
        let gate = self.get_component(key)?.gate;
        match gate {
            Some(gate) if self.get_input(key).is_some() => {
                circ!(self.engine).set_input(gate, value)?;
                circ!(self.physical).inputs.insert(key, value);
                Ok(())
            },
            _ => Err(ReprEditErr::NotAnInput),
        }
    }

    /// Updates the engine.
    pub fn propagate(&mut self) {
        circ!(self.engine).propagate();
    }

    /// Gets the wire set of this circuit.
    pub fn get_wire_set(&self) -> &WireSet {
        &circ!(self.physical).wires
    }
    /// Gets the engine circuit graph of this circuit.
    pub fn get_circuit_graph(&self) -> &CircuitGraph {
        &circ!(self.graph)
    }
    /// Gets the engine circuit state of this circuit.
    pub fn get_circuit_state(&self) -> &CircuitState {
        &circ!(self.state)
    }

    /// Gets the value a port is outputting to the wire it's connected to.
    ///
    /// This is None if the port isn't an output or if it's floating.
    pub fn get_driven_value(&self, port: FunctionPort) -> Option<BitArray> {
        let value = self.get_circuit_state().get_port_value(port);
        let is_output = circ!(self.graph)[port.gate].port_props[port.index].ty.accepts_output();
        (is_output && !value.all(BitState::Imped)).then_some(value)
    }
    
    /// Get the component properties for a given component key, returning an error if the component does not exist.
    pub fn get_component(&self, key: ComponentKey) -> Result<&ComponentProps, ReprEditErr> {
        circ!(self.physical).components.get(key).ok_or(ReprEditErr::ComponentDoesNotExist)
    }
    
    /// Checks to see if circuit has a component with the given key
    pub fn has_component(&self, key: ComponentKey) -> bool {
        circ!(self.physical).components.contains_key(key)
    }

    /// Gets all of the functional components of the circuit and their properties.
    pub fn get_components(&self) -> impl Iterator<Item=(ComponentKey, &ComponentProps)> {
        circ!(self.physical).components.iter()
    }
}

#[cfg(test)]
mod tests {
    use crate::bitarr;
    use crate::middle_end::func::{Constant, Handedness, Subcircuit, TriState};
    use crate::middle_end::func::Pin;
    use crate::middle_end::func::Tunnel;

    use super::*;

    #[test]
    fn middle_repr_connect_wire() {
        let mut repr = MiddleRepr::new();
        let circuit_key = repr.add_circuit("Debug");
        let mut circuit = repr.circuit(circuit_key);

        let [p, q] = [(10, 10), (20, 10)];

        let left = circuit
            .add_component(AddComponentArgs::unlabeled(Pin::new(1, true, Orientation::East), p))
            .unwrap();

        let right = circuit
            .add_component(AddComponentArgs::unlabeled(Pin::new(1, false, Orientation::East), q))
            .unwrap();

        let w = Wire::from_endpoints(p, q).unwrap();
        assert!(circuit.add_wire(w));

        let [lk, rk] = [left, right].map(|key| {
            circuit.get_wire_set()
                .find_key((key, 0))
                .unwrap()
        });

        assert_eq!(lk, rk);
    }
    #[test]
    fn middle_repr_connect_wire_not_endpoint() {
        let mut repr = MiddleRepr::new();
        let circuit_key = repr.add_circuit("Debug");
        let mut circuit = repr.circuit(circuit_key);

        let [p, m1, m2, q] = [(10, 10), (15, 10), (25, 10), (30, 10)];
        let left = circuit
            .add_component(AddComponentArgs::unlabeled(Pin::new(1, true, Orientation::East), p))
            .unwrap();

        let right = circuit
            .add_component(AddComponentArgs::unlabeled(Pin::new(1, false, Orientation::East), q))
            .unwrap();

        
        assert!(circuit.add_wire(Wire::from_endpoints(p, m1).unwrap()));
        assert!(circuit.add_wire(Wire::from_endpoints(m2, q).unwrap()));
        assert!(circuit.add_wire(Wire::from_endpoints(m1, m2).unwrap()));

        let [lk, rk] = [left, right].map(|key| {
            circuit.get_wire_set()
                .find_key((key, 0))
                .unwrap()
        });

        assert_eq!(lk, rk);
    }

    #[test]
    fn middle_repr_move_component() {
        let mut repr = MiddleRepr::new();
        let circuit_key = repr.add_circuit("Debug");
        let mut circuit = repr.circuit(circuit_key);

        // Add setup:
        let [t0, t1, u0, u1] = [(4, 3), (4, 10), (7, 3), (7, 10)];
        let component = circuit
            .add_component(AddComponentArgs::unlabeled(Constant::new(bitarr![1], Orientation::East), t0))
            .unwrap();

        assert!(circuit.add_wire(Wire::from_endpoints(t0, t1).unwrap()));
        assert!(circuit.add_wire(Wire::from_endpoints(u0, u1).unwrap()));
        
        {
            let wire_set = circuit.get_wire_set();
            let kc = wire_set.find_key((component, 0)).unwrap();
            let kt0 = wire_set.find_key(t0).unwrap();
            let kt1 = wire_set.find_key(t1).unwrap();
            assert_eq!(kc, kt0, "port should have the same value as the first wire");
            assert_eq!(kt0, kt1, "first wire should have the same value throughout");
    
            let ku0 = wire_set.find_key(u0).unwrap();
            let ku1 = wire_set.find_key(u1).unwrap();
            assert_eq!(ku0, ku1);

            circuit.propagate();
            assert_eq!(circuit.get_circuit_state().get_node_value(kt0), bitarr![1]);
            assert_eq!(circuit.get_circuit_state().get_node_value(ku0), bitarr![]);
        }


        // Test move:
        circuit.batch_move(&[component], &[], (3, 0)).unwrap();

        {
            let wire_set = circuit.get_wire_set();
            let kt0 = wire_set.find_key(t0).unwrap();
            let kt1 = wire_set.find_key(t1).unwrap();
            assert_eq!(kt0, kt1);

            let kc = wire_set.find_key((component, 0)).unwrap();
            let ku0 = wire_set.find_key(u0).unwrap();
            let ku1 = wire_set.find_key(u1).unwrap();
            assert_eq!(kc, ku0, "port should have the same value as the second wire");
            assert_eq!(ku0, ku1, "second wire should have the same value throughout");

            circuit.propagate();
            assert_eq!(circuit.get_circuit_state().get_node_value(kt0), bitarr![]);
            assert_eq!(circuit.get_circuit_state().get_node_value(ku0), bitarr![1]);
        }
    }

    #[test]
    fn middle_repr_move_component_wire() {
        let mut repr = MiddleRepr::new();
        let circuit_key = repr.add_circuit("Debug");
        let mut circuit = repr.circuit(circuit_key);

        // Add setup:
        let [sa, t0, t1, sb, u0, u1] = [(3, 3), (4, 3), (4, 10), (6, 3), (7, 3), (7, 10)];
        let component = circuit
            .add_component(AddComponentArgs::unlabeled(Constant::new(bitarr![1], Orientation::East), sa))
            .unwrap();

        let wst = Wire::from_endpoints(sa, t0).unwrap();
        assert!(circuit.add_wire(wst));
        assert!(circuit.add_wire(Wire::from_endpoints(t0, t1).unwrap()));
        assert!(circuit.add_wire(Wire::from_endpoints(u0, u1).unwrap()));
        
        {
            let wire_set = circuit.get_wire_set();
            let kc = wire_set.find_key((component, 0)).unwrap();
            let kst0 = wire_set.find_key(sa).unwrap();
            let kst1 = wire_set.find_key(t0).unwrap();
            let kst2 = wire_set.find_key(t1).unwrap();
            assert_eq!(kc, kst0, "port should have the same value as the first wire");
            assert_eq!(kst0, kst1, "first wire should have the same value throughout");
            assert_eq!(kst1, kst2, "first wire should have the same value throughout");
    
            let ku0 = wire_set.find_key(u0).unwrap();
            let ku1 = wire_set.find_key(u1).unwrap();
            assert_eq!(ku0, ku1);

            circuit.propagate();
            assert_eq!(circuit.get_circuit_state().get_node_value(kst0), bitarr![1]);
            assert_eq!(circuit.get_circuit_state().get_node_value(ku0), bitarr![]);
        }


        // Test move:
        circuit.batch_move(&[component], &[wst], (3, 0)).unwrap();

        {
            let wire_set = circuit.get_wire_set();
            let kt0 = wire_set.find_key(t0).unwrap();
            let kt1 = wire_set.find_key(t1).unwrap();
            assert_eq!(kt0, kt1);

            let kc = wire_set.find_key((component, 0)).unwrap();
            let ksu0 = wire_set.find_key(sb).unwrap();
            let ksu1 = wire_set.find_key(u0).unwrap();
            let ksu2 = wire_set.find_key(u1).unwrap();
            assert_eq!(kc, ksu0, "port should have the same value as the second wire");
            assert_eq!(ksu0, ksu1, "second wire should have the same value throughout");
            assert_eq!(ksu1, ksu2, "second wire should have the same value throughout");

            circuit.propagate();
            assert_eq!(circuit.get_circuit_state().get_node_value(kt0), bitarr![]);
            assert_eq!(circuit.get_circuit_state().get_node_value(ksu0), bitarr![1]);
        }
    }

    #[test]
    fn middle_repr_driven_value() {
        let mut repr = MiddleRepr::new();
        let circuit_key = repr.add_circuit("Debug");
        let mut circuit = repr.circuit(circuit_key);

        let inner = TriState::new(1, Orientation::East, Handedness::DownRight);
        let buffer = circuit.add_component(AddComponentArgs::unlabeled(inner, (10, 10))).unwrap();
        let ports = circuit.get_component(buffer).unwrap().ports.clone();
        let constant = |value, index: usize| {
            AddComponentArgs::unlabeled(Constant::new(value, Orientation::East), ports[index].coord)
        };
        let selector = circuit.add_component(constant(bitarr![1], 0)).unwrap();
        circuit.add_component(constant(bitarr![1], 1)).unwrap();

        let driven_values = |circuit: &mut MiddleCircuit<'_>| {
            circuit.propagate();
            let gate = circuit.get_component(buffer).unwrap().gate.unwrap();
            [0, 1, 2].map(|index| circuit.get_driven_value(FunctionPort { gate, index }))
        };
        assert_eq!(driven_values(&mut circuit), [None, None, Some(bitarr![1])]);

        circuit.batch_construct_and_overwrite([(selector, constant(bitarr![0], 0))], []).unwrap();
        assert_eq!(driven_values(&mut circuit), [None; 3], "floating output should not drive a value");
    }

    #[test]
    fn middle_repr_inputs() {
        let pin = |bitsize, is_input| {
            AddComponentArgs::unlabeled(Pin::new(bitsize, is_input, Orientation::East), (10, 10))
        };

        let mut repr = MiddleRepr::new();
        let circuit_key = repr.add_circuit("Debug");
        let mut circuit = repr.circuit(circuit_key);

        let key = circuit.add_component(pin(2, true)).unwrap();
        assert_eq!(circuit.get_input(key), Some(bitarr![0, 0]));
        circuit.set_input(key, bitarr![1, 0]).unwrap();
        assert!(matches!(circuit.set_input(key, bitarr![1]), Err(ReprEditErr::MismatchedBitsizes(_))));

        circuit.propagate();
        let node = circuit.get_wire_set().find_key((10, 10)).unwrap();
        assert_eq!(circuit.get_circuit_state().get_node_value(node), bitarr![1, 0]);

        // Edits should keep the value:
        circuit.batch_move(&[key], &[], (1, 1)).unwrap();
        assert_eq!(circuit.get_input(key), Some(bitarr![1, 0]));
        circuit.batch_construct_and_overwrite([(key, pin(3, true))], []).unwrap();
        assert_eq!(circuit.get_input(key), Some(bitarr![0, 1, 0]));

        circuit.batch_construct_and_overwrite([(key, pin(3, false))], []).unwrap();
        assert_eq!(circuit.get_input(key), None);
        assert!(matches!(circuit.set_input(key, bitarr![0, 0, 0]), Err(ReprEditErr::NotAnInput)));
    }

    fn tunnel(label: &str, origin: Coord) -> AddComponentArgs<'_> {
        AddComponentArgs {
            inner: Tunnel::new(Orientation::East).into(),
            label,
            label_location: Orientation::East,
            origin,
        }
    }

    #[cfg(feature="serde")]
    #[test]
    fn copy_across_middle_reprs() {
        let mut repr = MiddleRepr::new();
        let key = repr.add_circuit("main");
        let wire = Wire::from_endpoints((10, 10), (15, 10)).unwrap();
        let keys = repr.circuit(key)
            .batch_add([tunnel("A", (10, 10)), tunnel("B", (15, 20))], [wire])
            .unwrap();

        let text = repr.copy_items(key, &keys[1..], &[wire]).unwrap().to_sim().unwrap();
        let file = serialize::CircuitFile::from_sim(&text).unwrap();

        let mut other = MiddleRepr::new();
        let key = other.add_circuit("other");
        let (components, wires) = other.read_items(&file).unwrap();
        assert_eq!(wires, [wire]);
        let keys = other.circuit(key).batch_add(components, wires).unwrap();
        let circuit = other.circuit(key);
        let copy = circuit.get_component(keys[0]).unwrap();
        assert_eq!((keys.len(), copy.label.as_str(), copy.origin), (1, "B", (15, 20)));
    }

    #[test]
    fn middle_repr_identical_tunnels() {
        let mut repr = MiddleRepr::new();
        let circuit_key = repr.add_circuit("Debug");
        let mut circuit = repr.circuit(circuit_key);

        let [p, q, r] = [(5, 5), (10, 5), (5, 10)];
        let constant = circuit
            .add_component(AddComponentArgs::unlabeled(Constant::new(bitarr![1], Orientation::East), q))
            .unwrap();
        circuit.add_component(tunnel("A", q)).unwrap();

        let first = circuit.add_component(tunnel("A", p)).unwrap();
        let second = circuit.add_component(tunnel("A", p)).unwrap();
        assert!(circuit.add_wire(Wire::from_endpoints(p, r).unwrap()));

        let c = (constant, 0).into();
        assert!(circuit.get_wire_set().is_connected(r.into(), c));
        
        circuit.remove_component(first).unwrap();
        assert!(circuit.get_wire_set().is_connected(r.into(), c), "wire should stay connected when one of two identical tunnels removed");
        circuit.propagate();
        let kr = circuit.get_wire_set().find_key(r).unwrap();
        assert_eq!(circuit.get_circuit_state().get_node_value(kr), bitarr![1], "wire should stay connected when one of two identical tunnels removed");

        circuit.remove_component(second).unwrap();
        assert!(!circuit.get_wire_set().is_connected(r.into(), c), "wire should disconnect when both identical tunnels removed");
        circuit.propagate();
        let kr = circuit.get_wire_set().find_key(r).unwrap();
        assert_eq!(circuit.get_circuit_state().get_node_value(kr), bitarr![], "wire should disconnect when both identical tunnels removed");
    }

    fn circuit_names(repr: &MiddleRepr) -> Vec<&str> {
        repr.circuits().map(|(_, name)| name).collect()
    }

    #[test]
    fn middle_repr_circuits_keep_creation_order() {
        let mut repr = MiddleRepr::new();
        let a = repr.add_circuit("A");
        repr.add_circuit("B");

        repr.remove_circuit(a).unwrap();
        assert!(repr.try_circuit(a).is_none());
        assert!(matches!(repr.remove_circuit(a), Err(ReprEditErr::CircuitDoesNotExist)));
        #[cfg(feature="serde")]
        assert!(repr.copy_items(a, &[], &[]).is_err());

        // New circuits should always be last:
        repr.add_circuit("C");
        assert_eq!(circuit_names(&repr), ["B", "C"]);
    }

    #[test]
    fn middle_repr_move_circuit() {
        let mut repr = MiddleRepr::new();
        let a = repr.add_circuit("A");
        let b = repr.add_circuit("B");
        let c = repr.add_circuit("C");

        repr.move_circuit(a, 1).unwrap();
        assert_eq!(circuit_names(&repr), ["B", "A", "C"]);
        repr.move_circuit(c, 0).unwrap();
        assert_eq!(circuit_names(&repr), ["C", "B", "A"]);
        repr.move_circuit(b, 1).unwrap();
        assert_eq!(circuit_names(&repr), ["C", "B", "A"]);
        repr.move_circuit(c, 100).unwrap();
        assert_eq!(circuit_names(&repr), ["B", "A", "C"]);

        repr.remove_circuit(a).unwrap();
        assert!(matches!(repr.move_circuit(a, 0), Err(ReprEditErr::CircuitDoesNotExist)));
        assert_eq!(circuit_names(&repr), ["B", "C"]);
    }

    #[test]
    fn middle_repr_rename_circuit() {
        let mut repr = MiddleRepr::new();
        let a = repr.add_circuit("A");
        repr.add_circuit("B");

        assert!(matches!(repr.rename_circuit(a, ""), Err(ReprEditErr::CircuitNameEmpty)));
        assert!(matches!(repr.rename_circuit(a, "B"), Err(ReprEditErr::CircuitNameTaken(_))));
        repr.rename_circuit(a, "A").unwrap();
        repr.rename_circuit(a, "C").unwrap();
        assert_eq!(circuit_names(&repr), ["C", "B"]);
    }

    #[test]
    fn middle_repr_rejects_removed_subcircuits() {
        let mut repr = MiddleRepr::new();
        let [a, b] = ["A", "B"].map(|name| repr.add_circuit(name));
        repr.clear_history();

        let args = AddComponentArgs::unlabeled(Subcircuit::new(b), (10, 10));
        repr.remove_circuit(b).unwrap();
        repr.commit();

        // B still exists internally because it can be restored:
        assert!(matches!(repr.circuit(a).add_component(args), Err(ReprEditErr::CircuitDoesNotExist)));
        repr.undo();
        let component = repr.circuit(a).add_component(args).unwrap();
        repr.circuit(a).remove_component(component).unwrap();
        repr.remove_circuit(b).unwrap();

        // B doesn't exist at all after this:
        repr.clear_history();
        assert!(matches!(repr.circuit(a).batch_add([args], []), Err(ReprEditErr::CircuitDoesNotExist)));
    }

    #[test]
    fn middle_repr_batch_edits_cancel_on_error() {
        let mut repr = MiddleRepr::new();
        let circuit_key = repr.add_circuit("Debug");
        let mut circuit = repr.circuit(circuit_key);

        let [p, q] = [(10, 10), (20, 10)];
        let args = AddComponentArgs::unlabeled(Constant::new(bitarr![1], Orientation::East), p);
        let kept = circuit.add_component(args).unwrap();
        let removed = circuit.add_component(args).unwrap();
        let wire = Wire::from_endpoints(p, q).unwrap();
        assert!(circuit.add_wire(wire));
        circuit.remove_component(removed).unwrap();

        assert!(matches!(
            circuit.batch_remove(&[kept, removed], &[wire]),
            Err(ReprEditErr::ComponentDoesNotExist)
        ));
        assert!(matches!(
            circuit.batch_construct_and_overwrite([(removed, args)], []),
            Err(ReprEditErr::ComponentDoesNotExist)
        ));
        assert!(matches!(
            circuit.batch_move(&[kept], &[], (-10, 0)),
            Err(ReprEditErr::ComponentOutOfBounds)
        ));
        assert!(matches!(
            circuit.batch_move(&[], &[wire], (-11, 0)),
            Err(ReprEditErr::WireOutOfBounds)
        ));
        assert_eq!(circuit.get_component(kept).unwrap().origin, p);
        assert!(circuit.get_wire_set().find_key(q).is_some());

        circuit.batch_remove(&[kept], &[wire]).unwrap();
        assert_eq!(circuit.get_components().count(), 0);
        assert!(circuit.get_wire_set().find_key(q).is_none());
    }

    #[test]
    fn middle_repr_batch_edits_prevent_overlaps() {
        let mut repr = MiddleRepr::new();
        let circuit_key = repr.add_circuit("Debug");
        let mut circuit = repr.circuit(circuit_key);

        let constant = |value, x| AddComponentArgs::unlabeled(Constant::new(value, Orientation::East), (x, 10));
        let [a, b] = circuit.batch_add([constant(bitarr![0], 10), constant(bitarr![0], 20)], []).unwrap()[..]
            else { panic!("expected 2 components") };

        assert!(matches!(circuit.batch_add([constant(bitarr![1], 10)], []), Err(ReprEditErr::ComponentOverlaps)));
        assert!(matches!(circuit.batch_move(&[a], &[], (10, 0)), Err(ReprEditErr::ComponentOverlaps)));
        assert!(matches!(
            circuit.batch_construct_and_overwrite([(a, constant(bitarr![0], 20))], []),
            Err(ReprEditErr::ComponentOverlaps)
        ));
        assert_eq!(circuit.get_components().count(), 2);
        assert_eq!(circuit.get_component(a).unwrap().origin, (10, 10));

        // Partial overlaps are fine, and components can take the place of ones moving with them:
        circuit.batch_add([constant(bitarr![0; 4], 10), constant(bitarr![0], 11)], []).unwrap();
        circuit.batch_move(&[a, b], &[], (10, 0)).unwrap();

        // Circuits which already have overlaps can still be edited:
        let args = constant(bitarr![0], 40);
        let keys = circuit.batch_add([args, args], []).unwrap();
        circuit.batch_construct_and_overwrite([(keys[0], constant(bitarr![1], 40))], []).unwrap();
        circuit.batch_move(&keys, &[], (5, 0)).unwrap();
        circuit.batch_move(&keys[..1], &[], (5, 0)).unwrap();
    }
}
