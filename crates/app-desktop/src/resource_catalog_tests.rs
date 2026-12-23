//! Tests for the panel fields built from the engine catalog, with a fake describe source.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use app_core::engine_catalog::{DescribeSource, EngineCatalog};
use engine_client::{DescribeError, DescribeReport, LaunchConfig};
use engine_protocol::{ResourceField, ResourceTypeFrame};
use ui::components::FieldKind;

use crate::resource_catalog::{
    CatalogState, addable_types_for, engine_field_specs, field_specs_for,
};
use crate::resource_ops::{FieldRecord, ResourceDetail, ResourceRecord};

/// Answers every describe call with one fixed report and counts the calls.
struct FakeSource {
    report: DescribeReport,
    calls: std::sync::atomic::AtomicUsize,
}

impl DescribeSource for FakeSource {
    fn describe(
        &self,
        _config: &LaunchConfig,
        _time_limit: Duration,
    ) -> Result<DescribeReport, DescribeError> {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(self.report.clone())
    }
}

fn field(name: &str, field_type: &str, read_only: Option<bool>) -> ResourceField {
    ResourceField {
        name: name.to_owned(),
        field_type: field_type.to_owned(),
        read_only,
        default: None,
    }
}

fn spacecraft_report() -> DescribeReport {
    DescribeReport {
        resource_types: vec![ResourceTypeFrame {
            name: "Spacecraft".to_owned(),
            fields: vec![
                field("SMA", "Real", None),
                field("Id", "String", Some(true)),
                field("Epoch", "Real", None),
            ],
            fields_truncated: false,
            skipped_fields: 0,
        }],
        commands: Vec::new(),
        resource_types_truncated: false,
        commands_truncated: false,
        skipped_types: 0,
        skipped_fields: 0,
    }
}

fn config() -> LaunchConfig {
    LaunchConfig::new(
        PathBuf::from("host"),
        PathBuf::from("engine"),
        PathBuf::from("mission.script"),
        PathBuf::from("run"),
        true,
    )
}

fn detail(include: Option<&str>, fields: &[(&str, &str)]) -> ResourceDetail {
    ResourceDetail {
        record: ResourceRecord {
            name: "Sat".to_owned(),
            type_name: "Spacecraft".to_owned(),
            include: include.map(str::to_owned),
        },
        fields: fields
            .iter()
            .map(|(path, value)| FieldRecord {
                path: (*path).to_owned(),
                value: (*value).to_owned(),
            })
            .collect(),
    }
}

#[test]
fn engine_fields_come_from_the_catalog_with_their_types() {
    let source = Arc::new(FakeSource {
        report: spacecraft_report(),
        calls: std::sync::atomic::AtomicUsize::new(0),
    });
    let catalog = EngineCatalog::new(Some(config()), source.clone());
    let types = catalog.catalog().expect("catalog");
    let fields = types.fields("Spacecraft").expect("Spacecraft fields");

    let specs = engine_field_specs(fields, &detail(None, &[("SMA", "7000")]));

    let names: Vec<&str> = specs.iter().map(|spec| spec.name.as_str()).collect();
    assert_eq!(names, ["SMA", "Id", "Epoch"]);
    assert_eq!(specs[0].kind, FieldKind::Real);
    assert_eq!(specs[0].value, "7000");
    assert_eq!(specs[1].kind, FieldKind::Text);
    assert!(specs[1].read_only, "engine read-only flag is kept");
    assert_eq!(specs[2].value, "", "an unset field is empty");
    assert!(!specs[2].read_only);
    assert_eq!(source.calls.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[test]
fn engine_default_is_carried_to_an_unset_field_and_not_into_its_value() {
    let mut mass = field("DryMass", "Real", Some(false));
    mass.default = Some("850".to_owned());
    let specs = engine_field_specs(&[mass], &detail(None, &[]));
    assert_eq!(specs[0].default.as_deref(), Some("850"));
    assert_eq!(specs[0].value, "", "the script does not set the field");
}

#[test]
fn script_field_the_engine_does_not_list_stays_as_text() {
    let fields = spacecraft_report().resource_types[0].fields.clone();
    let specs = engine_field_specs(&fields, &detail(None, &[("Mystery", "3")]));

    let last = specs.last().expect("a field");
    assert_eq!(last.name, "Mystery");
    assert_eq!(last.kind, FieldKind::Text);
    assert_eq!(last.value, "3");
}

#[test]
fn include_resource_is_read_only_in_every_field() {
    let fields = spacecraft_report().resource_types[0].fields.clone();
    let specs = engine_field_specs(&fields, &detail(Some("inc.txt"), &[]));

    assert!(specs.iter().all(|spec| spec.read_only));
}

#[test]
fn no_engine_means_no_catalog_and_the_caller_keeps_the_script_view() {
    let catalog = EngineCatalog::new(
        None,
        Arc::new(FakeSource {
            report: spacecraft_report(),
            calls: std::sync::atomic::AtomicUsize::new(0),
        }),
    );
    assert!(catalog.catalog().is_err());
}

#[test]
fn add_menu_lists_the_catalog_types_grouped() {
    let source = Arc::new(FakeSource {
        report: spacecraft_report(),
        calls: std::sync::atomic::AtomicUsize::new(0),
    });
    let catalog = EngineCatalog::new(Some(config()), source);
    let state = CatalogState::from_answer(catalog.catalog());

    let groups = addable_types_for(&state);

    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].0, ui::components::ResourceGroup::Spacecraft);
    assert_eq!(groups[0].1, ["Spacecraft"]);
}

#[test]
fn no_engine_keeps_the_built_in_add_menu_and_the_script_fields() {
    let state = CatalogState::from_answer(
        EngineCatalog::new(
            None,
            Arc::new(FakeSource {
                report: spacecraft_report(),
                calls: std::sync::atomic::AtomicUsize::new(0),
            }),
        )
        .catalog(),
    );
    assert!(matches!(state, CatalogState::NotConfigured));
    assert_eq!(
        addable_types_for(&state),
        crate::resource_ops::addable_types()
    );

    let specs = field_specs_for(&state, &detail(None, &[("SMA", "7000")]));
    assert_eq!(specs.len(), 1, "only the script's field");
}

#[test]
fn a_repeated_script_field_shows_its_last_value_once() {
    let fields = spacecraft_report().resource_types[0].fields.clone();
    let specs = engine_field_specs(
        &fields,
        &detail(
            None,
            &[
                ("SMA", "7000"),
                ("SMA", "7100"),
                ("Mystery", "1"),
                ("Mystery", "2"),
            ],
        ),
    );

    let names: Vec<&str> = specs.iter().map(|spec| spec.name.as_str()).collect();
    assert_eq!(names, ["SMA", "Id", "Epoch", "Mystery"]);
    assert_eq!(specs[0].value, "7100", "the last assignment is applied");
    assert_eq!(specs[3].value, "2", "the last assignment is applied");
}

#[test]
fn without_a_catalog_a_repeated_field_is_listed_once_with_its_last_value() {
    let specs =
        crate::resource_ops::field_specs(&detail(None, &[("SMA", "7000"), ("SMA", "7100")]));

    assert_eq!(specs.len(), 1);
    assert_eq!(specs[0].name, "SMA");
    assert_eq!(specs[0].value, "7100");
}
