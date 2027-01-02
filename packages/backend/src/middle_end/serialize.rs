//! Package which defines how a middle-end component is serialized (and deserialized)
//! into the .sim representation.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::fs;

use serde::{Deserialize, Serialize, Serializer};
use strum::IntoDiscriminant;
use thiserror::Error;

use crate::engine::CircuitKey;
use crate::middle_end::{AddComponentArgs, ComponentKey, ComponentProps, ReprEditErr, Wire};
use crate::middle_end::func::{Orientation, PComDeserCtx, PhysicalComponentEnum, PhysicalComponentKind};

/// An error which can occur when serializing or deserializing a `.sim` file.
#[derive(Debug, Error)]
pub enum SerdeError {
    /// Error which occurs when reading a file.
    #[error("failed to read .sim file '{}': {source}", path.display())]
    ReadFile {
        /// The path which was read.
        path: PathBuf,
        /// The error.
        source: std::io::Error,
    },
    /// Error which occurs when writing a file.
    #[error("failed to write .sim file '{}': {source}", path.display())]
    WriteFile {
        /// The path which was written to.
        path: PathBuf,
        /// The error.
        source: std::io::Error,
    },
    /// Error which occurs during file deserialization
    #[error("failed to deserialize .sim JSON: {0}")]
    Deserialize(serde_json::Error),
    /// Error which occurs during file serialization.
    #[error("failed to serialize .sim JSON: {0}")]
    Serialize(serde_json::Error),
    /// Error which occurs when constructing the middle representation.
    #[error("failed to create repr: {0}")]
    ReprCreation(ReprEditErr),
}
impl From<ReprEditErr> for SerdeError {
    fn from(value: ReprEditErr) -> Self {
        Self::ReprCreation(value)
    }
}

/// A serialized version of the middle-end representation,
/// which is used when saving and loading from .sim files.
#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
pub struct CircuitFile {
    /// CircuitSim version.
    pub version: String,

    /// Global bit size (1-32)
    #[serde(rename = "globalBitSize")]
    pub global_bitsize: u32,

    /// Clock speed
    #[serde(rename = "clockSpeed")]
    pub clock_speed: u32,

    /// All defined circuits in this file.
    pub circuits: Vec<CircuitInfo>,

    /// A set of hashes which keeps track of all updates to the file.
    #[serde(rename = "revisionSignatures")]
    pub revision_signatures: Vec<String>,
}

impl CircuitFile {
    /// Reads a string into a [`CircuitFile`].
    pub fn from_sim(s: &str) -> Result<Self, SerdeError> {
        serde_json::from_str(s).map_err(SerdeError::Deserialize)
    }
    /// Converts a [`CircuitFile`] into a string.
    pub fn to_sim(&self) -> Result<String, SerdeError> {
        serde_json::to_string_pretty(self).map_err(SerdeError::Serialize)
    }
    /// Reads code from a `.sim` file into a [`CircuitFile`].
    pub fn read_sim_file(path: &Path) -> Result<Self, SerdeError> {
        let s = fs::read_to_string(path).map_err(|source| SerdeError::ReadFile {
            path: path.to_path_buf(),
            source,
        })?;
        Self::from_sim(&s)
    }
    /// Writes a [`CircuitFile`] into a `.sim` file.
    pub fn write_sim_file(&self, path: &Path) -> Result<(), SerdeError> {
        let s = self.to_sim()?;
        fs::write(path, s).map_err(|source| SerdeError::WriteFile {
            path: path.to_path_buf(),
            source,
        })?;
        Ok(())
    }
}

/// Serialized version of a single circuit.
#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
pub struct CircuitInfo {
    /// Name of the circuit.
    pub name: String,

    /// Components in the circuit.
    pub components: Vec<ComponentInfo>,

    /// Wires in circuit.
    pub wires: Vec<Wire>,
}

/// Serialized version of a component in a circuit.
#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
pub struct ComponentInfo {
    /// Component type.
    pub name: PhysicalComponentKind,
    /// Position x.
    pub x: u32,
    /// Position y.
    pub y: u32,
    /// Properties of the component.
    pub properties: ComponentPropertiesInfo,
}

/// Serialized version of the properties of a component.
/// 
/// This is stored in the "properties" field of a [`ComponentInfo`].
#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ComponentPropertiesInfo {
    /// Label.
    pub label: String,
    /// Location of label.
    pub label_location: Orientation,
    /// Internal properties of component.
    #[serde(flatten)]
    pub inner: serde_json::Value,
}

impl Serialize for super::MiddleRepr {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
        where S: Serializer
    {
        self.to_circuit_file()
            .map_err(serde::ser::Error::custom)?
            .serialize(serializer)
    }
}
impl CircuitFile {
    fn new(circuits: Vec<CircuitInfo>) -> Self {
        let version = format!("foret-{}", {
            option_env!("CARGO_PKG_VERSION")
                .unwrap_or("unknown")
        });

        Self {
            version,
            // TODO: these fields aren't currently tracked anywhere
            global_bitsize: 1,
            clock_speed: 64,
            //
            circuits,
            // TODO: compute these
            revision_signatures: vec![],
        }
    }
}
impl super::MiddleRepr {
    /// Converts all circuits into their serialized version.
    pub fn to_circuit_file(&self) -> Result<CircuitFile, SerdeError> {
        let circuits = self.order.iter()
            .map(|&ck| &self.physical[ck])
            .map(|area| Ok(CircuitInfo {
                name: area.name.to_string(),
                components: area.components.values()
                    .map(|props| self.serialize_component(props))
                    .collect::<Result<_, _>>()?,
                wires: area.wires.wires().collect()
            }))
            .collect::<Result<_, SerdeError>>()?;

        Ok(CircuitFile::new(circuits))
    }

    /// Converts some of the components and wires in a circuit into a file with only those items.
    ///
    /// These can be added to any circuit with [`MiddleRepr::read_items`] and [`MiddleCircuit::batch_add`].
    ///
    /// [`MiddleRepr::read_items`]: super::MiddleRepr::read_items
    /// [`MiddleCircuit::batch_add`]: super::MiddleCircuit::batch_add
    pub fn copy_items(&self, circuit: CircuitKey, components: &[ComponentKey], wires: &[Wire]) -> Result<CircuitFile, SerdeError> {
        if !self.order.contains(&circuit) {
            return Err(ReprEditErr::CircuitDoesNotExist.into());
        }
        let area = &self.physical[circuit];
        let components = components.iter()
            .map(|&k| {
                let props = area.components.get(k)
                    .ok_or(ReprEditErr::ComponentDoesNotExist)?;
                self.serialize_component(props)
            })
            .collect::<Result<_, _>>()?;

        Ok(CircuitFile::new(vec![CircuitInfo {
            name: area.name.to_string(),
            components,
            wires: wires.to_vec(),
        }]))
    }

    fn serialize_component(&self, props: &ComponentProps) -> Result<ComponentInfo, SerdeError> {
        let (x, y) = props.origin;
        Ok(ComponentInfo {
            name: props.inner.discriminant(),
            x, y,
            properties: ComponentPropertiesInfo {
                label: props.label.to_string(),
                label_location: props.label_location,
                inner: props.inner.serialize_with_ctx(self, serde_json::value::Serializer)
                    .map_err(SerdeError::Serialize)?,
            },
        })
    }

    /// Reads the items in a file created by [`MiddleRepr::copy_items`], which may be from a different representation.
    ///
    /// Subcircuits refer to the circuit with the same name in this representation.
    ///
    /// [`MiddleRepr::copy_items`]: super::MiddleRepr::copy_items
    pub fn read_items<'a>(&self, file: &'a CircuitFile) -> Result<(Vec<AddComponentArgs<'a>>, Vec<Wire>), SerdeError> {
        let Some(circuit) = file.circuits.first() else { return Ok(Default::default()) };
        let circuit_map = self.circuits()
            .map(|(key, name)| (name.to_string(), key))
            .collect();
        Ok((circuit.component_args(&circuit_map)?, circuit.wires.clone()))
    }
}
impl CircuitInfo {
    fn component_args(&self, circuit_map: &HashMap<String, CircuitKey>) -> Result<Vec<AddComponentArgs<'_>>, SerdeError> {
        self.components.iter()
            .map(|c| c.to_args(circuit_map))
            .collect()
    }
}
impl ComponentInfo {
    fn to_args(&self, circuit_map: &HashMap<String, CircuitKey>) -> Result<AddComponentArgs<'_>, SerdeError> {
        let ComponentInfo { name: kind, x, y, properties } = self;
        let ComponentPropertiesInfo { label, label_location, inner } = properties;

        let inner = PhysicalComponentEnum::deserialize_with_ctx(
            PComDeserCtx { kind: *kind, circuit_map },
            inner
        ).map_err(SerdeError::Deserialize)?;

        Ok(AddComponentArgs {
            inner,
            label,
            label_location: *label_location,
            origin: (*x, *y)
        })
    }
}

impl TryFrom<CircuitFile> for super::MiddleRepr {
    type Error = SerdeError;

    fn try_from(value: CircuitFile) -> Result<Self, Self::Error> {
        // TODO: Validate version, global_bitsize, clock_speed, each component

        let mut repr = super::MiddleRepr::new();
        let mut circuit_map = HashMap::new();
        for c in &value.circuits {
            let key = repr.add_circuit(&c.name);
            if circuit_map.insert(c.name.to_string(), key).is_some() {
                return Err(ReprEditErr::CircuitNameTaken(c.name.to_string()).into());
            }
        }
        
        for c in &value.circuits {
            repr.circuit(circuit_map[&c.name])
                .batch_add(c.component_args(&circuit_map)?, c.wires.iter().copied())?;
        }
        Ok(repr)
    }
}

/// Applies serialization with state (context).
pub trait SerializeWithCtx<Ctx> {
    /// Serializes with the provided serializer, using the given context.
    fn serialize_with_ctx<S>(&self, ctx: &Ctx, serializer: S) -> Result<S::Ok, S::Error>
        where S: Serializer;
}
impl<Ctx, T: Serialize> SerializeWithCtx<Ctx> for T {
    fn serialize_with_ctx<S>(&self, _: &Ctx, serializer: S) -> Result<S::Ok, S::Error>
        where S: Serializer
    {
        self.serialize(serializer)
    }
}

/// Applies deserialization with state (context).
/// 
/// Note that [`serde::DeserializeSeed`] also does deserialization with state.
/// The difference is that this trait automatically implements deserialization for all contexts
///     if the type implements [`Deserialize`],
///     which is useful for making uniform calls.
pub trait DeserializeWithCtx<'de, Ctx>: Sized {
    /// Deserializes with the provided desiralizer, using the given context.
    fn deserialize_with_ctx<D>(ctx: Ctx, deserializer: D) -> Result<Self, D::Error>
        where D: serde::Deserializer<'de>;
}
impl<'de, Ctx, T: Deserialize<'de>> DeserializeWithCtx<'de, Ctx> for T {
    fn deserialize_with_ctx<D>(_: Ctx, deserializer: D) -> Result<Self, D::Error>
        where D: serde::Deserializer<'de>
    {
        Self::deserialize(deserializer)
    }
}
