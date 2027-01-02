//! WebAssembly bindings for the middle end.
//!
//! This should only convert types. Anything which edits or queries a circuit should be in
//! [`circuitsim_engine::middle_end`].

mod types;

use std::collections::HashMap;

use circuitsim_engine::engine::state::ValueIssue;
use circuitsim_engine::engine::{CircuitKey, FunctionPort, ValueKey};
use circuitsim_engine::middle_end::func::{PhysicalComponent, PhysicalComponentKind};
use circuitsim_engine::middle_end::serialize::{CircuitFile, SerdeError};
use circuitsim_engine::middle_end::wire::Wire;
use circuitsim_engine::middle_end::{MiddleCircuit, MiddleRepr, ReprEditErr};
use tsify::{Ts, Tsify};
use wasm_bindgen::prelude::*;

use types::*;

/// Errors are thrown as a JS `Error` with the display message.
#[derive(Debug)]
pub enum Error {
    InvalidId,
    InvalidWire,
    InvalidValue,
    OutOfBounds,
    UnsupportedComponent(&'static str),
    Convert(tsify::Error),
    Edit(ReprEditErr),
    File(SerdeError),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidId => write!(f, "invalid ID"),
            Self::InvalidWire => write!(f, "wires must be horizontal or vertical"),
            Self::InvalidValue => write!(f, "invalid value"),
            Self::OutOfBounds => write!(f, "position is out of bounds"),
            Self::UnsupportedComponent(name) => write!(f, "{name} components are not supported yet"),
            Self::Convert(e) => e.fmt(f),
            Self::Edit(e) => e.fmt(f),
            Self::File(e) => e.fmt(f),
        }
    }
}
impl From<Error> for JsValue {
    fn from(e: Error) -> Self {
        JsError::new(&e.to_string()).into()
    }
}
impl From<tsify::Error> for Error {
    fn from(e: tsify::Error) -> Self {
        Self::Convert(e)
    }
}
impl From<ReprEditErr> for Error {
    fn from(e: ReprEditErr) -> Self {
        Self::Edit(e)
    }
}
impl From<SerdeError> for Error {
    fn from(e: SerdeError) -> Self {
        Self::File(e)
    }
}
type Result<T, E = Error> = std::result::Result<T, E>;

#[wasm_bindgen(start)]
fn start() {
    console_error_panic_hook::set_once();
}

fn parse_file(text: &str) -> Result<CircuitFile> {
    let file = CircuitFile::from_sim(text)?;
    // Placing these panics until their `init_bounds` is implemented.
    for component in file.circuits.iter().flat_map(|c| &c.components) {
        if component.name == PhysicalComponentKind::Subcircuit {
            return Err(Error::UnsupportedComponent("Subcircuit"))
        }
    }
    Ok(file)
}

/// A set of circuits, which is saved as one file.
#[wasm_bindgen]
#[derive(Default)]
pub struct Project {
    repr: MiddleRepr,
}

#[wasm_bindgen(js_class = Project)]
impl Project {
    /// Creates a project with no circuits.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    #[wasm_bindgen(js_name = fromSim)]
    pub fn from_sim(text: &str) -> Result<Self> {
        let file = parse_file(text)?;
        Ok(Self { repr: file.try_into()? })
    }

    #[wasm_bindgen(js_name = toSim)]
    pub fn to_sim(&self) -> Result<String> {
        Ok(self.repr.to_circuit_file()?.to_sim()?)
    }

    pub fn circuits(&self) -> Result<Vec<Ts<CircuitInfo>>> {
        self.repr.circuits()
            .map(|(key, name)| Ok(CircuitInfo { id: key.into(), name: name.to_string() }.into_ts()?))
            .collect()
    }

    /// Adds a circuit with an unused name.
    #[wasm_bindgen(js_name = addCircuit)]
    pub fn add_circuit(&mut self) -> Result<Ts<CircuitId>> {
        let name = (1..)
            .map(|n| format!("Circuit {n}"))
            .find(|name| self.repr.circuits().all(|(_, other)| other != name))
            .expect("there should always be an unused name");
        Ok(CircuitId::from(self.repr.add_circuit(&name)).into_ts()?)
    }

    #[wasm_bindgen(js_name = renameCircuit)]
    pub fn rename_circuit(&mut self, circuit: Ts<CircuitId>, name: &str) -> Result<()> {
        Ok(self.repr.rename_circuit(Self::key(circuit)?, name)?)
    }

    /// Moves a circuit to an index in the list of circuits.
    #[wasm_bindgen(js_name = moveCircuit)]
    pub fn move_circuit(&mut self, circuit: Ts<CircuitId>, index: usize) -> Result<()> {
        Ok(self.repr.move_circuit(Self::key(circuit)?, index)?)
    }

    #[wasm_bindgen(js_name = removeCircuit)]
    pub fn remove_circuit(&mut self, circuit: Ts<CircuitId>) -> Result<()> {
        Ok(self.repr.remove_circuit(Self::key(circuit)?)?)
    }

    /// Groups every edit since the last commit so that they're undone together.
    pub fn commit(&mut self) {
        self.repr.commit();
    }

    /// Makes the current state the earliest one which can be returned to.
    #[wasm_bindgen(js_name = clearHistory)]
    pub fn clear_history(&mut self) {
        self.repr.clear_history();
    }

    #[wasm_bindgen(js_name = canUndo)]
    pub fn can_undo(&self) -> bool {
        self.repr.can_undo()
    }
    #[wasm_bindgen(js_name = canRedo)]
    pub fn can_redo(&self) -> bool {
        self.repr.can_redo()
    }

    /// Identifies the state as of the last commit. Undo and redo return to the same revisions.
    pub fn revision(&self) -> u64 {
        self.repr.revision()
    }

    /// Undoes the last commit, returning the circuit whose contents or name changed (if any).
    pub fn undo(&mut self) -> Result<Option<Ts<CircuitId>>> {
        Ok(self.repr.undo().map(|k| CircuitId::from(k).into_ts()).transpose()?)
    }
    /// Redoes the last undone commit, returning the same thing as `undo`.
    pub fn redo(&mut self) -> Result<Option<Ts<CircuitId>>> {
        Ok(self.repr.redo().map(|k| CircuitId::from(k).into_ts()).transpose()?)
    }

    /// Gets the layout of a circuit.
    pub fn view(&mut self, circuit: Ts<CircuitId>) -> Result<Ts<CircuitView>> {
        let circuit = self.circuit(circuit)?;
        let state = circuit.get_circuit_state();
        let wire_set = circuit.get_wire_set();

        let components = circuit.get_components()
            .map(|(key, c)| {
                let mut names = c.inner.port_names().into_iter();
                let ports = c.ports.iter()
                    .enumerate()
                    .map(|(index, &position)| PortView {
                        position: position.into(),
                        name: names.next(),
                        mesh: wire_set.find_key(position).map(Into::into),
                        bitsize: c.gate.map(|gate| state.get_port_value(FunctionPort { gate, index }).len()),
                    })
                    .collect();
                Ok(ComponentView {
                    id: key.into(),
                    spec: ComponentSpec {
                        origin: c.origin.into(),
                        label: c.label.clone(),
                        label_location: c.label_location,
                        props: c.inner.into(),
                    },
                    bounds: c.bounds.into(),
                    ports,
                    input: circuit.get_input(key).map(|v| v.to_string()),
                })
            })
            .collect::<Result<_>>()?;
        let wires = wire_set.wire_values_iter()
            .map(|(wire, key)| WireView { segment: wire.into(), mesh: key.into() })
            .collect();

        Ok(CircuitView { components, wires }.into_ts()?)
    }

    /// Simulates a circuit and returns the state of its meshes.
    pub fn simulate(&mut self, circuit: Ts<CircuitId>) -> Result<Ts<Meshes>> {
        let mut circuit = self.circuit(circuit)?;
        circuit.propagate();

        let state = circuit.get_circuit_state();
        let wire_set = circuit.get_wire_set();

        let mut drivers: HashMap<ValueKey, Vec<Driver>> = wire_set.wire_values_iter()
            .map(|(_, key)| (key, Vec::new()))
            .collect();
        for (_, c) in circuit.get_components() {
            for (index, &position) in c.ports.iter().enumerate() {
                let Some(key) = wire_set.find_key(position) else { continue };
                let drivers = drivers.entry(key).or_default();
                let value = c.gate.and_then(|gate| circuit.get_driven_value(FunctionPort { gate, index }));
                if let Some(value) = value {
                    drivers.push(Driver { position: position.into(), value: value.to_string() });
                }
            }
        }

        let meshes = drivers.into_iter()
            .map(|(key, drivers)| {
                let issues = state.get_issues(key);
                let issue = if issues.contains(&ValueIssue::MismatchedBitsizes) {
                    Some(Issue::MismatchedBitsizes)
                } else if issues.contains(&ValueIssue::ShortCircuit) {
                    Some(Issue::ShortCircuit)
                } else if issues.contains(&ValueIssue::OscillationDetected) {
                    Some(Issue::Oscillation)
                } else {
                    None
                };
                (key.into(), MeshView { value: state.get_node_value(key).to_string(), issue, drivers })
            })
            .collect();
        Ok(Meshes(meshes).into_ts()?)
    }

    /// Adds all of the items, or none of them if this throws. Returns the IDs of the components.
    #[wasm_bindgen(js_name = addItems)]
    pub fn add_items(&mut self, circuit: Ts<CircuitId>, items: Ts<NewItems>) -> Result<Vec<Ts<ComponentId>>> {
        let NewItems { components, wires } = items.to_rust()?;
        let components = components.iter()
            .map(TryFrom::try_from)
            .collect::<Result<Vec<_>>>()?;
        let wires = wires.into_iter()
            .map(TryFrom::try_from)
            .collect::<Result<Vec<_>>>()?;
        self.circuit(circuit)?.batch_add(components, wires)?
            .into_iter()
            .map(|key| Ok(ComponentId::from(key).into_ts()?))
            .collect()
    }

    /// Converts items to text which can be read with `parseItems`.
    #[wasm_bindgen(js_name = copyItems)]
    pub fn copy_items(&self, circuit: Ts<CircuitId>, items: Ts<Items>) -> Result<String> {
        let (components, wires) = items.to_rust()?.into_keys()?;
        Ok(self.repr.copy_items(Self::key(circuit)?, &components, &wires)?.to_sim()?)
    }

    /// Reads items which may have been copied from a different project.
    #[wasm_bindgen(js_name = parseItems)]
    pub fn parse_items(&self, text: &str) -> Result<Ts<NewItems>> {
        let file = parse_file(text)?;
        let (components, wires) = self.repr.read_items(&file)?;
        Ok(NewItems {
            components: components.into_iter().map(Into::into).collect(),
            wires: wires.into_iter().map(Into::into).collect(),
        }.into_ts()?)
    }

    /// Adds wires, returning whether anything changed.
    #[wasm_bindgen(js_name = addWires)]
    pub fn add_wires(&mut self, circuit: Ts<CircuitId>, wires: Vec<Ts<Segment>>) -> Result<bool> {
        let wires = wires.iter()
            .map(|w| Wire::try_from(w.to_rust()?))
            .collect::<Result<Vec<_>>>()?;
        let mut circuit = self.circuit(circuit)?;

        let mut changed = false;
        for wire in wires {
            changed |= circuit.add_wire(wire);
        }
        Ok(changed)
    }

    /// Updates all of the components, or none of them if this throws.
    #[wasm_bindgen(js_name = updateComponents)]
    pub fn update_components(&mut self, circuit: Ts<CircuitId>, updates: Vec<Ts<ComponentUpdate>>) -> Result<()> {
        let updates = updates.iter()
            .map(|u| Ok(u.to_rust()?))
            .collect::<Result<Vec<_>>>()?;
        let items = updates.iter()
            .map(|u| Ok(((&u.id).try_into()?, (&u.spec).try_into()?)))
            .collect::<Result<Vec<_>>>()?;
        Ok(self.circuit(circuit)?.batch_construct_and_overwrite(items, [])?)
    }

    /// Sets the bits of an input pin.
    #[wasm_bindgen(js_name = setInput)]
    pub fn set_input(&mut self, circuit: Ts<CircuitId>, component: Ts<ComponentId>, value: &str) -> Result<()> {
        let key = (&component.to_rust()?).try_into()?;
        let value = value.parse().map_err(|_| Error::InvalidValue)?;
        Ok(self.circuit(circuit)?.set_input(key, value)?)
    }

    /// Moves all of the items, or none of them if this throws.
    #[wasm_bindgen(js_name = moveItems)]
    pub fn move_items(&mut self, circuit: Ts<CircuitId>, items: Ts<Items>, delta: Ts<Point>) -> Result<()> {
        let delta = delta.to_rust()?;
        let (components, wires) = items.to_rust()?.into_keys()?;
        Ok(self.circuit(circuit)?.batch_move(&components, &wires, (delta.x, delta.y))?)
    }

    /// Removes all of the items, or none of them if this throws.
    #[wasm_bindgen(js_name = removeItems)]
    pub fn remove_items(&mut self, circuit: Ts<CircuitId>, items: Ts<Items>) -> Result<()> {
        let (components, wires) = items.to_rust()?.into_keys()?;
        Ok(self.circuit(circuit)?.batch_remove(&components, &wires)?)
    }
}
impl Project {
    fn key(id: Ts<CircuitId>) -> Result<CircuitKey> {
        (&id.to_rust()?).try_into()
    }

    fn circuit(&mut self, id: Ts<CircuitId>) -> Result<MiddleCircuit<'_>> {
        let key = Self::key(id)?;
        Ok(self.repr.try_circuit(key).ok_or(ReprEditErr::CircuitDoesNotExist)?)
    }
}

/// Computes the shape of a component which hasn't been placed.
#[wasm_bindgen(js_name = componentShape)]
pub fn component_shape(props: Ts<ComponentProps>, label: &str) -> Result<Ts<Shape>> {
    let props = props.to_rust()?;
    let mut repr = MiddleRepr::new();
    let key = repr.add_circuit("");
    let shape = repr.circuit(key).component_bounds((&props).try_into()?, label);
    Ok(Shape {
        bounds: shape.bounds.into(),
        ports: shape.ports.into_iter().map(Into::into).collect(),
    }.into_ts()?)
}
