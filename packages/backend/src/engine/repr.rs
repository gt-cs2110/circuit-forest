//! Module which combines the graph & state structs
//! to create the main engine circuit representation.

use slotmap::{SecondaryMap, SlotMap, new_key_type};

use crate::bitarray::{BitArray, MismatchedBitsizes};
use crate::engine::graph::{self, CircuitGraph, FunctionKey, FunctionPort, ValueKey};
use crate::engine::state::{CircuitState, FunctionState, TransientState};
use crate::engine::func::{self, ComponentFn};

/// Errors which can occur from editing engine circuits.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum CircuitEditErr {
    /// Occurs when trying to add a subcircuit function which would result in a reference loop.
    #[error("adding this subcircuit would result in a reference loop")]
    SubcircuitLoop
}
/// Internal method to ignore subcircuit loop errors (when the function being added is not a subcircuit).
fn ignore_sl(r: CircuitEditErr) -> ! {
    match r {
        CircuitEditErr::SubcircuitLoop => unreachable!("only existing edit error pertains to subcircuits, which this is not"),
    }
}
new_key_type! {
    /// Key type for maps to circuits.
    pub struct CircuitKey;
}

/// The map of circuit graphs.
pub(super) type CircuitGraphMap = SlotMap<CircuitKey, CircuitGraph>;
/// A group of circuits.
/// 
/// This encompasses multiple circuits.
/// Circuits within this CircuitForest 
/// can use any circuit within the forest
/// as a subcircuit.
#[derive(Default)]
pub struct CircuitForest {
    pub(crate) graphs: CircuitGraphMap,
    pub(crate) states: SecondaryMap<CircuitKey, CircuitState>,
}
impl CircuitForest {
    /// Creates an empty [`CircuitForest`].
    pub fn new() -> Self {
        Default::default()
    }

    /// Adds a new circuit to the forest and returns the circuit key to it.
    pub fn add_circuit(&mut self) -> CircuitKey {
        let key = self.graphs.insert(Default::default());
        self.states.insert(key, Default::default());
        key
    }

    /// Removes a circuit from the forest, returning whether it existed.
    ///
    /// The circuit should not be used as a subcircuit in any other circuit.
    pub fn remove_circuit(&mut self, key: CircuitKey) -> bool {
        self.states.remove(key);
        self.graphs.remove(key).is_some()
    }

    /// Adds a new circuit to the forest and returns a mutable reference to it.
    pub fn new_circuit(&mut self) -> Circuit<'_> {
        let key = self.add_circuit();
        self.circuit(key)
    }

    /// Gets a mutable reference to the circuit specified by the key.
    pub fn circuit(&mut self, key: CircuitKey) -> Circuit<'_> {
        Circuit { forest: self, key }
    }

    /// Gets the graph associated with this key.
    pub fn graph(&self, k: CircuitKey) -> &CircuitGraph {
        &self.graphs[k]
    }
    /// Gets the top level state associated with this key.
    pub fn top_level_state(&self, k: CircuitKey) -> &CircuitState {
        &self.states[k]
    }
}
impl std::fmt::Debug for CircuitForest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use crate::engine::debug::DebugMap;

        f.debug_struct("CircuitForest")
            .field("graphs", &DebugMap(&self.graphs))
            .field("states", &DebugMap(&self.states))
            .finish()
    }
}
/// A mutable view of a circuit, 
/// which includes its structure ([`CircuitGraph`]) and its state ([`CircuitState`]).
#[derive(Debug)]
pub struct Circuit<'a> {
    forest: &'a mut CircuitForest,
    key: CircuitKey
}

/// Basic macro to pretend Circuit has the "graph" and "state" fields.
/// 
/// This cannot be done with a function
/// because this is returning a place rather than a value.
macro_rules! circ {
    ($self:ident.$field:ident) => { $self.forest.$field[$self.key] }
}

impl Circuit<'_> {
    /// Adds an input function node and value node (a wire connecting from the input)
    /// using the passed value.
    pub fn add_input(&mut self, arr: BitArray) -> (FunctionKey, ValueKey) {
        let func = self.add_function_node(func::Input::new(arr.len()))
            .unwrap_or_else(|e| ignore_sl(e));
        let value = self.add_value_node();
        
        let result = self.replace_port(FunctionPort { gate: func, index: 0 }, arr);
        debug_assert!(result.is_ok(), "Port was set to value with incorrect bitsize");

        self.connect_all(func, &[value]);

        (func, value)
    }
    
    /// Adds an input function node and value node (a wire connecting from the input)
    /// using the passed value.
    pub fn add_output(&mut self, bitsize: u8) -> (FunctionKey, ValueKey) {
        let func = self.add_function_node(func::Output::new(bitsize))
            .unwrap_or_else(|e| ignore_sl(e));
        let value = self.add_value_node();

        self.connect_all(func, &[value]);

        (func, value)
    }
    
    /// Create a value node (essentially a wire) with the specified bitsize.
    pub fn add_value_node(&mut self) -> ValueKey {
        let key = circ!(self.graphs).add_value();
        circ!(self.states).init_value(key);
        key
    }

    /// Create a function node with the passed component function.
    pub fn add_function_node<F: Into<ComponentFn>>(&mut self, f: F) -> Result<FunctionKey, CircuitEditErr> {
        let key = graph::add_function(&mut self.forest.graphs, self.key, f.into())?;
        circ!(self.states).init_func(key, &circ!(self.graphs).functions[key].func, &self.forest.graphs);
        Ok(key)
    }

    /// Removes a value node and any state linking to it.
    pub fn remove_value_node(&mut self, value: ValueKey) -> bool {
        if let Some(vnode) = circ!(self.graphs).values.get(value) {
            // Update transient state:
            circ!(self.states).transient.functions.extend(vnode.links.iter().map(|l| l.gate));

            // Value nodes which shared a net with this node through passive ports need to be re-resolved:
            let net_neighbors: Vec<_> = vnode.links.iter()
                .filter(|&&p| circ!(self.graphs).is_passive(p))
                .flat_map(|p| circ!(self.graphs)[p.gate].links.iter().flatten().copied())
                .filter(|&k| k != value)
                .collect();
            for k in net_neighbors {
                circ!(self.states).transient.mark_update(k, true);
            }

            circ!(self.graphs).remove_value(value);
            circ!(self.states).remove_node_value(value);
            true
        } else {
            false
        }
    }

    /// Removes a value node and any state linking to it.
    pub fn remove_function_node(&mut self, gate: FunctionKey) -> bool {
        if let Some(fnode) = circ!(self.graphs).functions.get(gate) {
            // Update transient state:
            for &ml in &fnode.links {
                if let Some(l) = ml {
                    circ!(self.states).transient.mark_update(l, true);
                }
            }
            
            circ!(self.graphs).remove_function(gate);
            circ!(self.states).remove_function_value(gate);
            true
        } else {
            false
        }
    }

    /// Connects a set of ports to the specified value key.
    pub fn connect(&mut self, nk: ValueKey, ports: impl IntoIterator<Item=FunctionPort>) {
        for port in ports {
            if let Some(dk) = circ!(self.graphs).connect(nk, port) {
                circ!(self.states).transient.mark_update(dk, true);
            }
        }
        circ!(self.states).transient.mark_update(nk, true);
    }

    /// Connect a wire to a port in the Circuit's graph.
    pub fn connect_one(&mut self, wire: ValueKey, port: FunctionPort) {
        self.connect(wire, [port]);
    }

    /// Clear the function node of connections and connect all of the passed ports to it.
    pub fn connect_all(&mut self, gate: FunctionKey, ports: &[ValueKey]) {
        circ!(self.graphs).clear_edges(gate);
        ports.iter().copied()
            .enumerate()
            .for_each(|(index, wire)| self.connect_one(wire, FunctionPort { gate, index }));
    }

    /// Propagates an update through the circuit
    /// (until the circuit stabilizes or an oscillation occurs).
    /// 
    /// The provided `input` argument indicates which value nodes were updated.
    /// 
    /// This returns whether the run completes in full and does not result in oscillation.
    pub fn run(&mut self, inputs: &[ValueKey]) -> bool {
        // Propagate once to resolve any unresolved transient state.
        // If successful, then repropagate updates from the specified inputs.
        self.propagate() && {
            for &inp in inputs.iter() {
                circ!(self.states).transient.mark_update(inp, false);
            }
            self.propagate()
        }
    }

    /// Pushes transient state, propagating any updates through
    /// (until the circuit stabilizes or an oscillation occurs).
    /// 
    /// This returns whether the propagation completes in full and does not result in oscillation.
    pub fn propagate(&mut self) -> bool {
        circ!(self.states).propagate(&self.forest.graphs, self.key)
    }

    /// Gets the current circuit graph.
    pub fn graph(&self) -> &CircuitGraph {
        &circ!(self.graphs)
    }

    /// Gets current circuit state.
    pub fn state(&self) -> &CircuitState {
        &circ!(self.states)
    }

    /// Updates a [`ValueNode`] with the specified value, raising `Err` if bitsizes do not match.
    /// 
    /// If [`Circuit::propagate`] is called after this, the update propagates to the rest of the graph.
    /// 
    /// [`ValueNode`]: super::graph::ValueNode
    pub fn replace_value(&mut self, key: ValueKey, val: BitArray) -> Result<(), MismatchedBitsizes> {
        circ!(self.states)[key].replace_value(val)?;

        circ!(self.states).transient.mark_update(key, false);
        Ok(())
    }
    /// Updates the port of a [`FunctionNode`] with the specified value, raising `Err` if bitsizes do not match.
    /// 
    /// If [`Circuit::propagate`] is called after this, the update propagates to the rest of the graph.
    pub fn replace_port(&mut self, port: FunctionPort, val: BitArray) -> Result<(), MismatchedBitsizes> {
        let state = &mut circ!(self.states);
        circuit_replace_port(&circ!(self.graphs), &mut state.functions[port.gate], &mut state.transient, port, val)
    }

    /// Joins a set of value nodes into one.
    pub fn join(&mut self, main: ValueKey, to_merge: &[ValueKey]) {
        circ!(self.graphs).join(main, to_merge.iter().copied());
        // Remove all invalidated nodes
        for &k in to_merge {
            circ!(self.states).remove_node_value(k);
        }

        circ!(self.states).transient.mark_update(main, true);
    }

    /// This is just used to implement [`ValueFinalizer`].
    pub(crate) fn update_key(&mut self, key: ValueKey) {
        circ!(self.states).transient.mark_update(key, true);
    }

    /// Sets the input state for the input.
    #[allow(dead_code)]
    pub(crate) fn set_input(&mut self, key: FunctionKey, value: BitArray) -> Result<(), MismatchedBitsizes> {
        assert!(matches!(circ!(self.graphs).functions[key].func, ComponentFn::Input(_)), "Expected input function");
        self.replace_port(FunctionPort { gate: key, index: 0 }, value)?;

        Ok(())
    }

    /// Sets the input state for the input.
    #[allow(dead_code)]
    pub(crate) fn get_output(&mut self, key: FunctionKey) -> BitArray {
        assert!(matches!(circ!(self.graphs).functions[key].func, ComponentFn::Output(_)), "Expected output function");
        circ!(self.states).get_port_value(FunctionPort { gate: key, index: 0 })
    }
}

pub(crate) fn circuit_replace_port(
    graph: &CircuitGraph,
    func_state: &mut FunctionState,
    transient: &mut TransientState,
    port: FunctionPort,
    val: BitArray
) -> Result<(), MismatchedBitsizes> {
    func_state.replace_port(port.index, val)?;

    if let Some(wire) = graph[port.gate].links[port.index] {
        transient.mark_update(wire, true);
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::bitarr;
    use func::{Gate, GateKind, Not, ComponentFn};

    #[test]
    fn test_replace() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();
        
        let value = bitarr![0; 8]; // Create a 8 bit BitArray 
        let key = circuit.add_value_node();

        // replace should succeed
        assert!(circuit.replace_value(key, value).is_ok());

        // intentionally wrong bitsize should fail
        let wrong_value = bitarr![0; 16]; // 16 bits instead of 8
        assert!(circuit.replace_value(key, wrong_value).is_err());
    }
    #[test]
    fn test_join() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();

        let value1 = circuit.add_value_node();
        let value2 = circuit.add_value_node();

        let and =  ComponentFn::Gate(Gate::new(GateKind::And, 8, 2));
        let not= ComponentFn::Not(Not::new(8));

        let func1 = circuit.add_function_node(and).unwrap();
        let func2 = circuit.add_function_node(not).unwrap();

        // Connect value1 to func1, value2 to func2
        circuit.connect_one(value1, FunctionPort { gate: func1, index: 0 });
        circuit.connect_one(value2, FunctionPort { gate: func2, index: 0 });

        // Join value2 into value1
        circuit.join(value1, &[value2]);

        assert_eq!(circuit.forest.graphs[circuit.key].values[value1].links.len(), 2);
        assert!(!circuit.state().values.contains_key(value2));
        assert!(circuit.state().values.contains_key(value1));

        // Verify transients
        assert!(circuit.state().transient.values.contains_key(value1));
    }
    #[test]
    fn test_split_off() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();

        let value1 = circuit.add_value_node();

        let and =  ComponentFn::Gate(Gate::new(GateKind::And, 8, 2));
        let not= ComponentFn::Not(Not::new(8));

        let func1 = circuit.add_function_node(and).unwrap();
        let func2 = circuit.add_function_node(not).unwrap();

        circuit.connect_one(value1, FunctionPort { gate: func1, index: 0 });
        circuit.connect_one(value1, FunctionPort { gate: func2, index: 0 });

        // Split off func2 from value1
        let value2 = circuit.add_value_node();
        circuit.connect_one(value2, FunctionPort { gate: func2, index: 0 });

        // Verify graphs and state
        assert_eq!(circuit.forest.graphs[circuit.key].values[value1].links.len(), 1);
        assert_eq!(circuit.forest.graphs[circuit.key].values[value2].links.len(), 1);

        assert!(circuit.state().values.contains_key(value1));
        assert!(circuit.state().values.contains_key(value2));

        // Verify transients
        assert!(circuit.state().transient.values.contains_key(value1));
        assert!(circuit.state().transient.values.contains_key(value2));
    }
}
