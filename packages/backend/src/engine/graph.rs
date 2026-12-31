//! Types for describing the structure of a circuit.
//! 
//! This module notably includes:
//! - [`CircuitGraph`]: The main structure for a circuit
//! - [`ValueNode`]: Nodes which represent wires
//! - [`FunctionNode`]: Nodes which represent components

use std::collections::HashSet;
use std::num::NonZero;
use std::ops::{Index, IndexMut};

use slotmap::{SlotMap, SparseSecondaryMap, new_key_type};

use crate::engine::{CircuitGraphMap, CircuitKey};
use crate::engine::func::{Component, ComponentFn, PortProperties};

new_key_type! {
    /// Key type for maps to values.
    pub struct ValueKey;
    /// Key type for maps to functions.
    pub struct FunctionKey;
}

/// A struct which identifies a port (from its function node and port index).
#[derive(PartialEq, Eq, PartialOrd, Ord, Clone, Copy, Hash, Debug)]
pub struct FunctionPort {
    /// The function node which is associated with this port.
    pub gate: FunctionKey,
    /// The port's index on the function node.
    pub index: usize
}

/// A node which represents a wire (which can hold some value).
/// 
/// This node may only connect to function node ports.
#[derive(Default, Debug)]
pub struct ValueNode {
    /// The current bitsize.
    /// 
    /// This is used to check for bitsize mismatches.
    /// This is None if there is nothing or mismatched bitsizes
    /// connecting to or from this node.
    pub(crate) bitsize: Option<u8>,

    /// Ports this node is connected to.
    pub(crate) links: HashSet<FunctionPort>
}
impl ValueNode {
    /// Creates a new value node without a specified bitsize.
    pub fn new() -> Self {
        Default::default()
    }
}


/// A node which represents a function or component.
/// 
/// This node has ports which may only connect to value nodes.
#[derive(Debug)]
pub struct FunctionNode {
    /// The actual function that is applied.
    pub(crate) func: ComponentFn,
    /// The properties of this function's ports.
    pub(crate) port_props: Vec<PortProperties>,
    // Value nodes each port is connected to (if connected to a port).
    pub(crate) links: Vec<Option<ValueKey>>,
    /// A monotonic index which allows functions to be ordered.
    /// This is particularly useful for ordering inputs and outputs
    /// (especially for the purposes of subcircuits).
    /// 
    /// This value is set when it is added to a [`CircuitGraph`],
    /// and is `None` otherwise.
    pub(crate) order: Option<NonZero<usize>>,
}
impl FunctionNode {
    /// Creates a new function node with the specified component function type.
    pub fn new(func: ComponentFn, graphs: &CircuitGraphMap) -> Self {
        let port_props = func.ports(graphs);
        let links = vec![None; port_props.len()];
        
        Self { func, links, port_props, order: None }
    }
}

/// A circuit structure.
pub struct CircuitGraph {
    /// All value nodes of the circuit.
    pub(crate) values: SlotMap<ValueKey, ValueNode>,
    /// All function nodes of the circuit.
    pub(crate) functions: SlotMap<FunctionKey, FunctionNode>,
    /// Monotonic order index counter, used to assign order values to functions.
    order_index: NonZero<usize>,
    /// A map which indicates how many times a subcircuit is referenced in this graph.
    /// 
    /// Note that a circuit should not be deleted unless they have no references.
    subcircuit_refs: SparseSecondaryMap<CircuitKey, usize>
}
impl CircuitGraph {
    /// Adds a new value node to the graph and returns its index.
    pub fn add_value(&mut self) -> ValueKey {
        self.values.insert(ValueNode::new())
    }

    /// Adds a new function node to the graph (using the provided component function)
    /// and returns its index.
    pub fn add_function(&mut self, mut node: FunctionNode) -> FunctionKey {
        node.order.replace(self.order_index);
        self.order_index = self.order_index.checked_add(1).unwrap();

        if let ComponentFn::Subcircuit(c) = node.func {
            *self.subcircuit_ref_count(c.key()) += 1;
        }
        self.functions.insert(node)
    }

    /// Removes a value node.
    /// 
    /// This function deletes the node and any edges connected to it.
    /// It also returns whether the action was successful.
    pub fn remove_value(&mut self, value: ValueKey) -> bool {
        if let Some(ValueNode { bitsize: _, links }) = self.values.remove(value) {
            for FunctionPort { gate, index } in links {
                let result = self.functions[gate].links[index].take();
                debug_assert_eq!(result, Some(value), "Removal of function port should have yielded correct key");
            }
            true
        } else {
            false
        }
    }
    /// Removes a function node.
    /// 
    /// This function deletes the node and any edges connected to it.
    /// It also returns whether the action was successful.
    pub fn remove_function(&mut self, gate: FunctionKey) -> bool {
        if self.functions.contains_key(gate) {
            self.clear_edges(gate);
            let node = self.functions.remove(gate).unwrap();

            if let ComponentFn::Subcircuit(c) = node.func {
                *self.subcircuit_ref_count(c.key()) -= 1;
            }
            true
        } else {
            false
        }
    }

    /// When connecting another port to the value node,
    /// update the value node's current bitsize with
    /// the new connection (with specified bitsize).
    fn attach_bitsize(&mut self, key: ValueKey, bitsize: u8) {
        self.values[key].bitsize = match self.values[key].links.len() {
            2.. => self.values[key].bitsize.filter(|&s| s == bitsize),
            _ => Some(bitsize)
        }
    }
    /// Recalculate the bitsize, based on all of the node's links.
    fn recalculate_bitsize(&mut self, key: ValueKey) {
        // None if no elements or conflicting elements
        // Some(n) if there's exactly one
        fn reduce(mut it: impl Iterator<Item=u8>) -> Option<u8> {
            let bitsize = it.next()?;
            it.all(|s| bitsize == s).then_some(bitsize)
        }

        // Iterator of all function ports connecting to & from value
        let bitsize_it = self.values[key].links.iter()
            .map(|p| self.functions[p.gate].port_props[p.index].bitsize);
        self.values[key].bitsize = reduce(bitsize_it);
    }

    /// Connect a value node to a function port.
    /// 
    /// If connecting the port required dislodging a different value key,
    /// that key is returned.
    pub fn connect(&mut self, wire: ValueKey, port: FunctionPort) -> Option<ValueKey> {
        let disconnected = self.disconnect(port);
        self.functions[port.gate].links[port.index].replace(wire);

        self.values[wire].links.insert(port);
        self.attach_bitsize(wire, self.functions[port.gate].port_props[port.index].bitsize);
        disconnected
    }
    /// Disconnect an associated value node from a function port.
    /// 
    /// This returns the value key that was disconnected (if one exists).
    pub fn disconnect(&mut self, port: FunctionPort) -> Option<ValueKey> {
        let old_port = self.functions[port.gate].links[port.index];
        // If there was something there, remove it from the other side:
        if let Some(node) = old_port {
            let result = self.values[node].links.remove(&port);
            debug_assert!(result, "Gate should've been removed from assigned value node");

            self.recalculate_bitsize(node);
        }
        old_port
    }
    /// Clears all ports from a function node.
    pub fn clear_edges(&mut self, gate: FunctionKey) {
        for index in 0..self.functions[gate].links.len() {
            let Some(node) = self.functions[gate].links[index].take() else { continue };

            let result = self.values[node].links.remove(&FunctionPort { gate, index });
            debug_assert!(result, "Gate should've been removed from assigned value node");
            self.recalculate_bitsize(node);
        }
    }

    /// Joins a set of keys, merging all the ports into the specified `main` node.
    pub fn join(&mut self, main: ValueKey, to_merge: impl IntoIterator<Item=ValueKey>) {
        // Connect all to one value key:
        for k in to_merge {
            // Take out the links from this node:
            let links = std::mem::take(&mut self.values[k].links);

            // Update all function ports to connect to the new node:
            for &p in &links {
                self.functions[p.gate].links[p.index].replace(main);
            }
            // Add these links to the new combined link:
            self.values[main].links.extend(links);

            // Remove key from graph
            self.values.remove(k);
        }
        self.recalculate_bitsize(main);
    }

    /// Gets the function keys for all inputs and outputs for the circuit.
    /// 
    /// This returns the input/output list and an index, such that
    /// - `0..index` => all the inputs
    /// - `index..` => all the outputs
    /// 
    /// Each half is ordered in function order.
    pub(crate) fn get_all_io(&self) -> (Vec<FunctionKey>, usize) {
        let mut io: Vec<_> = self.functions.keys()
            .filter(|&k| matches!(self[k].func, ComponentFn::Input(_) | ComponentFn::Output(_)))
            .collect();

        io.sort_by_key(|&k| {
            let f = &self[k];
            let is_output = matches!(f.func, ComponentFn::Output(_));
            let order = f.order.expect("expected order to exist");
            (is_output, order)
        });
        let index = io.partition_point(|&k| !matches!(self[k].func, ComponentFn::Output(_)));

        (io, index)
    }

    fn subcircuit_ref_count(&mut self, circuit: CircuitKey) -> &mut usize {
        self.subcircuit_refs.entry(circuit)
            .expect("circuit to still exist")
            .or_default()

    }

    /// Checks whether the given circuit uses the specified subcircuit.
    pub(crate) fn uses_subcircuit(&self, circuit: CircuitKey) -> bool {
        self.subcircuit_refs.get(circuit).is_some_and(|&n| n > 0)
    }
}

impl Default for CircuitGraph {
    fn default() -> Self {
        Self {
            values: Default::default(),
            functions: Default::default(),
            order_index: NonZero::new(1).unwrap(),
            subcircuit_refs: Default::default()
        }
    }
}
impl Index<ValueKey> for CircuitGraph {
    type Output = ValueNode;

    fn index(&self, index: ValueKey) -> &Self::Output {
        &self.values[index]
    }
}
impl IndexMut<ValueKey> for CircuitGraph {
    fn index_mut(&mut self, index: ValueKey) -> &mut Self::Output {
        &mut self.values[index]
    }
}
impl Index<FunctionKey> for CircuitGraph {
    type Output = FunctionNode;

    fn index(&self, index: FunctionKey) -> &Self::Output {
        &self.functions[index]
    }
}
impl IndexMut<FunctionKey> for CircuitGraph {
    fn index_mut(&mut self, index: FunctionKey) -> &mut Self::Output {
        &mut self.functions[index]
    }
}
impl std::fmt::Debug for CircuitGraph {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use crate::engine::debug::DebugMap;

        f.debug_struct("CircuitGraph")
            .field("values", &DebugMap(&self.values))
            .field("functions", &DebugMap(&self.functions))
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::func::{ComponentFn, Gate, GateKind, Not, Subcircuit};

    #[test]
    fn test_join() {
        let mut graph = CircuitGraph::default();
        let graphs = CircuitGraphMap::default();

        // Create value nodes
        let value1 = graph.add_value();
        let value2 = graph.add_value();

        // Create function nodes (and gate, not gate)
        let and = ComponentFn::Gate(Gate::new(GateKind::And, 8, 2));
        let not = ComponentFn::Not(Not::new(8));

        let func1 = graph.add_function(FunctionNode::new(and, &graphs));
        let func2 = graph.add_function(FunctionNode::new(not, &graphs));

        // Connect value1 to func1 and value2 to func2
        graph.connect(value1, FunctionPort { gate: func1, index: 0 });
        graph.connect(value2, FunctionPort { gate: func2, index: 0 });

        // Join value2 to value1
        graph.join(value1, [value2]);

        // Verify value1
        assert_eq!(graph.values[value1].links.len(), 2);
        assert!(graph.values[value1].links.contains(&FunctionPort { gate: func1, index: 0 }));
        assert!(graph.values[value1].links.contains(&FunctionPort { gate: func2, index: 0 }));

        // Verify function nodes
        assert_eq!(graph.functions[func1].links[0], Some(value1));
        assert_eq!(graph.functions[func2].links[0], Some(value1));

        // Verify value2 was removed
        assert!(!graph.values.contains_key(value2));
    }

    #[test]
    fn test_split_off() {
        let mut graph = CircuitGraph::default();
        let graphs = CircuitGraphMap::default();

        // Create value node
        let value1 = graph.add_value();

        // Create function nodes (and gate, not gate)
        let and = ComponentFn::Gate(Gate::new(GateKind::And, 8, 2));
        let not = ComponentFn::Not(Not::new(8));

        let func1 = graph.add_function(FunctionNode::new(and, &graphs));
        let func2 = graph.add_function(FunctionNode::new(not, &graphs));

        // Connect value1 to both functions
        graph.connect(value1, FunctionPort { gate: func1, index: 0 });
        graph.connect(value1, FunctionPort { gate: func2, index: 0 });

        // Split off func2 port
        let value2 = graph.add_value();
        assert_eq!(graph.connect(value2, FunctionPort { gate: func2, index: 0 }), Some(value1));

        // Verify value1 links
        assert_eq!(graph.values[value1].links.len(), 1);
        assert!(graph.values[value1].links.contains(&FunctionPort { gate: func1, index: 0 }));

        // Verify value2 linkss
        assert_eq!(graph.values[value2].links.len(), 1);
        assert!(graph.values[value2].links.contains(&FunctionPort { gate: func2, index: 0 }));

        // Verify function nodes
        assert_eq!(graph.functions[func1].links[0], Some(value1));
        assert_eq!(graph.functions[func2].links[0], Some(value2));
    }

    #[test]
    fn test_subcircuit_ref() {
        let mut graphs = CircuitGraphMap::default();

        let g0 = graphs.insert(Default::default());
        let g1 = graphs.insert(Default::default());

        let sc = ComponentFn::Subcircuit(Subcircuit::new(g0));

        let f0 = {
            let node = FunctionNode::new(sc, &graphs);
            graphs[g1].add_function(node)
        };
        assert_eq!(graphs[g1].subcircuit_refs[g0], 1);
        
        let f1 = {
            let node = FunctionNode::new(sc, &graphs);
            graphs[g1].add_function(node)
        };
        assert_eq!(graphs[g1].subcircuit_refs[g0], 2);
        
        graphs[g1].remove_function(f0);
        assert_eq!(graphs[g1].subcircuit_refs[g0], 1);
        graphs[g1].remove_function(f1);
        assert!(graphs[g1].subcircuit_refs.get(g0).is_none_or(|&n| n == 0));
    }
}
