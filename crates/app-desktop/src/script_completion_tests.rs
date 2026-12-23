//! Unit tests for the names the script editor may complete.

use std::sync::Arc;

use app_core::engine_catalog::Catalog;
use engine_client::DescribeReport;
use engine_protocol::{ResourceField, ResourceTypeFrame};

use super::{completion_names, engine_type_name};
use crate::resource_catalog::CatalogState;
use crate::resource_ops::ResourceRecord;

fn field(name: &str) -> ResourceField {
    ResourceField {
        name: name.to_owned(),
        field_type: "Real".to_owned(),
        read_only: None,
        default: None,
        choices: Vec::new(),
        unit: None,
    }
}

fn frame(name: &str, fields: &[&str]) -> ResourceTypeFrame {
    ResourceTypeFrame {
        name: name.to_owned(),
        fields: fields.iter().map(|name| field(name)).collect(),
        fields_truncated: false,
        skipped_fields: 0,
    }
}

/// A ready catalog with Spacecraft, the engine's PropSetup, and a type the add menu does not list.
fn ready_state() -> CatalogState {
    let report = DescribeReport {
        resource_types: vec![
            frame("Spacecraft", &["DryMass"]),
            frame("PropSetup", &["InitialStepSize", "Accuracy"]),
            frame("NotInTheTable", &["Hidden"]),
        ],
        commands: Vec::new(),
        resource_types_truncated: false,
        commands_truncated: false,
        skipped_types: 0,
        skipped_fields: 0,
    };
    CatalogState::Ready(Arc::new(Catalog::from_report(report)))
}

fn record(name: &str, type_name: &str) -> ResourceRecord {
    ResourceRecord {
        name: name.to_owned(),
        type_name: type_name.to_owned(),
        include: None,
    }
}

#[test]
fn create_offers_add_menu_names_and_never_the_engine_internal_name() {
    let offered = completion_names(&ready_state(), &[]).items_for("Create ");
    assert!(offered.contains(&"Spacecraft".to_owned()));
    assert!(offered.contains(&"Propagator".to_owned()));
    assert!(!offered.contains(&"PropSetup".to_owned()));
    assert!(!offered.contains(&"NotInTheTable".to_owned()));
}

#[test]
fn a_propagator_completes_the_prop_setup_fields() {
    let source = completion_names(&ready_state(), &[record("Prop", "Propagator")]);
    let mut fields = source.items_for("Prop.");
    fields.sort();
    assert_eq!(fields, ["Accuracy", "InitialStepSize"]);
}

#[test]
fn engine_type_name_maps_only_the_propagator() {
    assert_eq!(engine_type_name("Propagator"), "PropSetup");
    assert_eq!(engine_type_name("Spacecraft"), "Spacecraft");
}
