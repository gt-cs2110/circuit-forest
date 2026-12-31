use crate::engine::state::{CircuitState, InnerFunctionState};
use crate::engine::{CircuitGraphMap, CircuitKey, FunctionPort, circuit_replace_port};
use crate::engine::func::{Component, ComponentFn, PortProperties, PortType, PortUpdate, RunContext};

/// A subcircuit component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub struct Subcircuit {
    key: CircuitKey
}
impl Subcircuit {
    /// Creates a new instance of the NOT gate with specified bitsize.
    pub fn new(key: CircuitKey) -> Self {
        Self { key }
    }
}
impl Component for Subcircuit {
    fn ports(&self, graphs: &CircuitGraphMap) -> Vec<PortProperties> {
        let graph = &graphs[self.key];

        let mut entries: Vec<_> = graph.functions.values()
            .filter_map(|f| {
                let props = match f.func {
                    ComponentFn::Input(n)  => Some(PortProperties { ty: PortType::Input,  bitsize: n.get_bitsize() }),
                    ComponentFn::Output(n) => Some(PortProperties { ty: PortType::Output, bitsize: n.get_bitsize() }),
                    _ => None
                }?;

                Some((f.order.expect("function node to have an order"), props))
            })
            .collect();
        
        // Fixed order
        entries.sort_by_key(|p| p.0);
        entries.into_iter()
            .map(|(_, p)| p)
            .collect()
    }

    fn initialize_inner_state(&self, graphs: &CircuitGraphMap) -> Option<InnerFunctionState> {
        Some(InnerFunctionState::Subcircuit(CircuitState::init_from_graph(graphs, self.key)))
    }

    fn run_inner(&self, ctx: RunContext<'_>) -> Vec<PortUpdate> {
        let Some(InnerFunctionState::Subcircuit(st)) = ctx.inner_state else {
            unreachable!("Subcircuit's inner state was unexpectedly not a CircuitState");
        };

        let graph = &ctx.graphs[self.key];
        let mut i = 0;
        for ((gate, func_state), &value) in st.functions.iter_mut()
            .filter(|&(k, _)| matches!(&graph[k].func, ComponentFn::Input(_)))
            .zip(ctx.new_ports)
        {
            let result = circuit_replace_port(graph, func_state, &mut st.transient, FunctionPort { gate, index: 0 }, value);
            assert!(result.is_ok(), "Port update should have the correct bitsize");

            i += 1;
        }

        st.propagate(ctx.graphs, self.key);
        st.functions.iter()
            .filter(|&(k, _)| matches!(&graph[k].func, ComponentFn::Output(_)))
            .map(|(_, f)| f.get_port(0))
            .zip(i..)
            .map(|(value, index)| PortUpdate { index, value })
            .collect()
    }
}