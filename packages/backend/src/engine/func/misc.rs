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

    /// The circuit this component refers to.
    pub fn key(&self) -> CircuitKey {
        self.key
    }
}
impl Component for Subcircuit {
    fn ports(&self, graphs: &CircuitGraphMap) -> Vec<PortProperties> {
        let graph = &graphs[self.key];
        
        let (keys, index) = graph.get_all_io();
        keys.into_iter()
            .enumerate()
            .map(|(i, k)| PortProperties {
                ty: match i < index {
                    true => PortType::Input,
                    false => PortType::Output
                },
                bitsize: match graph[k].func {
                    ComponentFn::Input(n) => n.get_bitsize(),
                    ComponentFn::Output(n) => n.get_bitsize(),
                    _ => unreachable!()
                }
            })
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
        let (keys, index) = graph.get_all_io();

        for (&gate, &value) in std::iter::zip(&keys[..index], ctx.new_ports) {
            let result = circuit_replace_port(graph, &mut st.functions[gate], &mut st.transient, FunctionPort { gate, index: 0 }, value);
            assert!(result.is_ok(), "Port update should have the correct bitsize");
        }

        st.propagate(ctx.graphs, self.key);

        keys[index..]
            .iter()
            .enumerate()
            .map(|(i, &gate)| PortUpdate {
                index: index + i,
                value: st.functions[gate].get_port(0),
            })
            .collect()
    }
}