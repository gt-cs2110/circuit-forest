//! Types which are passed between Rust and TypeScript.

use std::collections::HashMap;

use circuitsim_engine::engine::{CircuitKey, ValueKey};
use circuitsim_engine::middle_end::func::{self, Orientation, PhysicalComponentEnum};
use circuitsim_engine::middle_end::wire::Wire;
use circuitsim_engine::middle_end::{AddComponentArgs, ComponentKey};
use serde::{Deserialize, Serialize};
use slotmap::{Key, KeyData};
use tsify::Tsify;

use crate::Error;

/// Defines an ID type which represents a slotmap key.
///
/// These are strings in JS so that they can be compared by value and used in a `Map` or `Set`,
/// but the frontend should treat them as opaque.
macro_rules! id {
    ($Id:ident, $Key:ident, $ts:literal) => {
        #[derive(Serialize, Deserialize, Tsify, Clone, Debug, PartialEq, Eq, Hash)]
        pub struct $Id(#[tsify(type = $ts)] String);

        impl From<$Key> for $Id {
            fn from(key: $Key) -> Self {
                Self(format!("{:x}", key.data().as_ffi()))
            }
        }
        impl TryFrom<&$Id> for $Key {
            type Error = Error;

            fn try_from(id: &$Id) -> Result<Self, Error> {
                u64::from_str_radix(&id.0, 16)
                    .map(|n| KeyData::from_ffi(n).into())
                    .map_err(|_| Error::InvalidId)
            }
        }
    };
}
id!(CircuitId, CircuitKey, "string & { readonly __id: \"circuit\" }");
id!(ComponentId, ComponentKey, "string & { readonly __id: \"component\" }");
id!(MeshId, ValueKey, "string & { readonly __id: \"mesh\" }");

/// A point on the grid.
#[derive(Serialize, Deserialize, Tsify, Clone, Copy, Debug)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}
impl From<(i32, i32)> for Point {
    fn from((x, y): (i32, i32)) -> Self {
        Self { x, y }
    }
}
impl From<(u32, u32)> for Point {
    fn from((x, y): (u32, u32)) -> Self {
        // The middle end bounds coordinates to i32::MAX.
        Self { x: x as i32, y: y as i32 }
    }
}
impl TryFrom<Point> for (u32, u32) {
    type Error = Error;

    fn try_from(p: Point) -> Result<Self, Error> {
        match (p.x.try_into(), p.y.try_into()) {
            (Ok(x), Ok(y)) => Ok((x, y)),
            _ => Err(Error::OutOfBounds),
        }
    }
}

/// A straight line between two points, which describes a wire.
#[derive(Serialize, Deserialize, Tsify, Clone, Copy, Debug)]
pub struct Segment {
    pub start: Point,
    pub end: Point,
}
impl From<Wire> for Segment {
    fn from(wire: Wire) -> Self {
        let [start, end] = wire.endpoints();
        Self { start: start.into(), end: end.into() }
    }
}
impl TryFrom<Segment> for Wire {
    type Error = Error;

    fn try_from(s: Segment) -> Result<Self, Error> {
        Wire::from_endpoints(s.start.try_into()?, s.end.try_into()?).ok_or(Error::InvalidWire)
    }
}

/// The type of a component and the properties specific to that type.
#[derive(Serialize, Deserialize, Tsify, Clone, Debug)]
#[serde(tag = "type")]
pub enum ComponentProps {
    Pin(func::Pin),
    Constant(func::Constant),
    Splitter(func::Splitter),
    Power,
    Ground,
    Tunnel(func::Tunnel),
    Probe(func::Probe),
    Mux(func::Mux),
    Demux(func::Demux),
    Decoder(func::Decoder),
    Gate(func::Gate),
    Not(func::Not),
    TriState(func::TriState),
    Adder(func::Adder),
    Subtractor(func::Subtractor),
    Multiplier(func::Multiplier),
    Divider(func::Divider),
    Negator(func::Negator),
    Comparator(func::Comparator),
    Shifter(func::Shifter),
    BitExtender(func::BitExtender),
    Text(func::Text),
    Subcircuit { circuit: CircuitId },
}
impl TryFrom<&ComponentProps> for PhysicalComponentEnum {
    type Error = Error;

    fn try_from(props: &ComponentProps) -> Result<Self, Error> {
        Ok(match *props {
            ComponentProps::Pin(c) => c.into(),
            ComponentProps::Constant(c) => c.into(),
            ComponentProps::Splitter(c) => c.into(),
            ComponentProps::Power => func::Power.into(),
            ComponentProps::Ground => func::Ground.into(),
            ComponentProps::Tunnel(c) => c.into(),
            ComponentProps::Probe(c) => c.into(),
            ComponentProps::Mux(c) => c.into(),
            ComponentProps::Demux(c) => c.into(),
            ComponentProps::Decoder(c) => c.into(),
            ComponentProps::Gate(c) => c.into(),
            ComponentProps::Not(c) => c.into(),
            ComponentProps::TriState(c) => c.into(),
            ComponentProps::Adder(c) => c.into(),
            ComponentProps::Subtractor(c) => c.into(),
            ComponentProps::Multiplier(c) => c.into(),
            ComponentProps::Divider(c) => c.into(),
            ComponentProps::Negator(c) => c.into(),
            ComponentProps::Comparator(c) => c.into(),
            ComponentProps::Shifter(c) => c.into(),
            ComponentProps::BitExtender(c) => c.into(),
            ComponentProps::Text(c) => c.into(),
            ComponentProps::Subcircuit { ref circuit } => func::Subcircuit::new(circuit.try_into()?).into(),
        })
    }
}
impl From<PhysicalComponentEnum> for ComponentProps {
    fn from(inner: PhysicalComponentEnum) -> Self {
        match inner {
            PhysicalComponentEnum::Pin(c) => Self::Pin(c),
            PhysicalComponentEnum::Constant(c) => Self::Constant(c),
            PhysicalComponentEnum::Splitter(c) => Self::Splitter(c),
            PhysicalComponentEnum::Power(_) => Self::Power,
            PhysicalComponentEnum::Ground(_) => Self::Ground,
            PhysicalComponentEnum::Tunnel(c) => Self::Tunnel(c),
            PhysicalComponentEnum::Probe(c) => Self::Probe(c),
            PhysicalComponentEnum::Mux(c) => Self::Mux(c),
            PhysicalComponentEnum::Demux(c) => Self::Demux(c),
            PhysicalComponentEnum::Decoder(c) => Self::Decoder(c),
            PhysicalComponentEnum::Gate(c) => Self::Gate(c),
            PhysicalComponentEnum::Not(c) => Self::Not(c),
            PhysicalComponentEnum::TriState(c) => Self::TriState(c),
            PhysicalComponentEnum::Adder(c) => Self::Adder(c),
            PhysicalComponentEnum::Subtractor(c) => Self::Subtractor(c),
            PhysicalComponentEnum::Multiplier(c) => Self::Multiplier(c),
            PhysicalComponentEnum::Divider(c) => Self::Divider(c),
            PhysicalComponentEnum::Negator(c) => Self::Negator(c),
            PhysicalComponentEnum::Comparator(c) => Self::Comparator(c),
            PhysicalComponentEnum::Shifter(c) => Self::Shifter(c),
            PhysicalComponentEnum::BitExtender(c) => Self::BitExtender(c),
            PhysicalComponentEnum::Text(c) => Self::Text(c),
            PhysicalComponentEnum::Subcircuit(c) => Self::Subcircuit { circuit: c.key().into() },
        }
    }
}

/// Everything about a component which can be edited.
#[derive(Serialize, Deserialize, Tsify, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ComponentSpec {
    pub origin: Point,
    pub label: String,
    pub label_location: Orientation,
    pub props: ComponentProps,
}
impl From<AddComponentArgs<'_>> for ComponentSpec {
    fn from(args: AddComponentArgs<'_>) -> Self {
        Self {
            origin: args.origin.into(),
            label: args.label.to_string(),
            label_location: args.label_location,
            props: args.inner.into(),
        }
    }
}
impl<'a> TryFrom<&'a ComponentSpec> for AddComponentArgs<'a> {
    type Error = Error;

    fn try_from(spec: &'a ComponentSpec) -> Result<Self, Error> {
        Ok(Self {
            inner: (&spec.props).try_into()?,
            label: &spec.label,
            label_location: spec.label_location,
            origin: spec.origin.try_into()?,
        })
    }
}

#[derive(Deserialize, Tsify)]
pub struct ComponentUpdate {
    pub id: ComponentId,
    pub spec: ComponentSpec,
}

/// Components and wires which should be edited together.
#[derive(Deserialize, Tsify)]
pub struct Items {
    pub components: Vec<ComponentId>,
    pub wires: Vec<Segment>,
}
impl Items {
    pub fn into_keys(self) -> Result<(Vec<ComponentKey>, Vec<Wire>), Error> {
        Ok((
            self.components.iter().map(TryFrom::try_from).collect::<Result<_, _>>()?,
            self.wires.into_iter().map(TryFrom::try_from).collect::<Result<_, _>>()?,
        ))
    }
}

/// Components and wires which aren't in a circuit yet.
#[derive(Serialize, Deserialize, Tsify)]
pub struct NewItems {
    pub components: Vec<ComponentSpec>,
    pub wires: Vec<Segment>,
}

/// The physical shape of a component, relative to its origin.
#[derive(Serialize, Tsify)]
pub struct Shape {
    pub bounds: Bounds,
    pub ports: Vec<Point>,
}

#[derive(Serialize, Tsify, Clone, Copy)]
pub struct Bounds {
    pub min: Point,
    pub max: Point,
}
impl<P: Into<Point>> From<[P; 2]> for Bounds {
    fn from([min, max]: [P; 2]) -> Self {
        Self { min: min.into(), max: max.into() }
    }
}

#[derive(Serialize, Tsify)]
pub struct CircuitInfo {
    pub id: CircuitId,
    pub name: String,
}

/// The layout of a circuit. This only changes when the circuit is edited.
#[derive(Serialize, Tsify)]
pub struct CircuitView {
    pub components: Vec<ComponentView>,
    pub wires: Vec<WireView>,
}
#[derive(Serialize, Tsify)]
pub struct ComponentView {
    pub id: ComponentId,
    pub spec: ComponentSpec,
    pub bounds: Bounds,
    pub ports: Vec<PortView>,
    /// The bits an input pin is set to, from most to least significant. Only input pins have this.
    pub input: Option<String>,
}
#[derive(Serialize, Tsify)]
pub struct PortView {
    pub position: Point,
    /// What this port is for, unless it's clear from how the component looks.
    pub name: Option<String>,
    /// Ports and wires with the same mesh are connected, including through tunnels.
    pub mesh: Option<MeshId>,
    /// The bitsize this port needs. Ports which work with any bitsize (e.g., tunnels) don't have this.
    pub bitsize: Option<u8>,
}
#[derive(Serialize, Tsify)]
pub struct WireView {
    pub segment: Segment,
    pub mesh: MeshId,
}

/// The state of every mesh in a circuit. This can change without the layout changing.
#[derive(Serialize, Tsify)]
#[serde(transparent)]
pub struct Meshes(pub HashMap<MeshId, MeshView>);

/// The state of ports and wires which are connected to each other.
#[derive(Serialize, Tsify)]
pub struct MeshView {
    /// The bits in this mesh, from most to least significant (`0`, `1`, `X`, or `Z`).
    pub value: String,
    pub issue: Option<Issue>,
    /// The ports which are outputting a value. Their values are different if there is a short circuit.
    pub drivers: Vec<Driver>,
}
#[derive(Serialize, Tsify)]
pub struct Driver {
    pub position: Point,
    pub value: String,
}

/// A problem with a mesh.
#[derive(Serialize, Tsify, Clone, Copy)]
pub enum Issue {
    MismatchedBitsizes,
    ShortCircuit,
    Oscillation,
}
