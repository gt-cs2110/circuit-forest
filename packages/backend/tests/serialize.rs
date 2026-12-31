#![cfg(feature="serde")]

use std::path::Path;

use circuitsim_engine::middle_end::func::{Ground, Orientation, Power};
use circuitsim_engine::middle_end::serialize::{CircuitFile, SerdeError};
use circuitsim_engine::middle_end::{AddComponentArgs, MiddleRepr};

const LATCHES: &str = include_str!("serialize/latches.sim");

#[test]
#[ignore] // FIXME: Reenable these tests when legacy circuit files are supported
fn parse_test_sim() -> Result<(), SerdeError> {
    let parsed = CircuitFile::from_sim(LATCHES)?;

    assert_eq!(parsed.version, "1.9.1 2110 version");
    assert_eq!(parsed.global_bitsize, 1);
    assert_eq!(parsed.clock_speed, 1);
    assert!(!parsed.circuits.is_empty());
    assert!(!parsed.revision_signatures.is_empty());
    Ok(())
}

#[test]
#[ignore]
fn parse_test_sim_then_serialize() -> Result<(), SerdeError> {
    let parsed = CircuitFile::from_sim(LATCHES)?;
    let serialized = parsed.to_sim()?;
    let reparsed = CircuitFile::from_sim(&serialized)?;

    assert_eq!(parsed, reparsed);
    Ok(())
}

#[test]
#[ignore]
fn read_test_sim() -> Result<(), SerdeError> {
    let parsed = CircuitFile::from_sim(LATCHES)?;

    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/serialize/latches.sim");
    let loaded = CircuitFile::read_sim_file(&path)?;

    assert_eq!(parsed, loaded);
    Ok(())
}

const SIMPLE_AND: &str = include_str!("serialize/simple_and.sim");

#[test]
#[ignore]
fn parse_test_sim_simple_and() -> Result<(), SerdeError> {
    let parsed = CircuitFile::from_sim(SIMPLE_AND)?;

    assert_eq!(parsed.version, "1.11.2-CE");
    assert_eq!(parsed.global_bitsize, 1);
    assert_eq!(parsed.clock_speed, 1);
    assert!(!parsed.circuits.is_empty());
    assert!(!parsed.revision_signatures.is_empty());
    Ok(())
}
#[test]
#[ignore]
fn read_test_sim_simple_and() -> Result<(), SerdeError> {
    let parsed = CircuitFile::from_sim(SIMPLE_AND)?;

    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/serialize/simple_and.sim");
    let loaded = CircuitFile::read_sim_file(&path)?;

    assert_eq!(parsed, loaded);
    Ok(())
}

#[test]
fn save_load_components_without_properties() -> Result<(), SerdeError> {
    let mut repr = MiddleRepr::new();
    let key = repr.add_circuit("main");
    let mut circuit = repr.circuit(key);
    for (inner, origin) in [(Power.into(), (5, 5)), (Ground.into(), (10, 5))] {
        circuit.add_component(AddComponentArgs {
            inner,
            label: "",
            label_location: Orientation::North,
            origin,
        })?;
    }

    let file = repr.to_circuit_file()?;
    let reloaded = MiddleRepr::try_from(CircuitFile::from_sim(&file.to_sim()?)?)?;
    assert_eq!(reloaded.to_circuit_file()?.circuits, file.circuits);
    Ok(())
}
