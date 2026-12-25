//! Tests for the panel fields built from the engine catalog, with a fake describe source.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use app_core::engine_catalog::{DescribeSource, EngineCatalog};
use engine_client::{DescribeError, DescribeReport, LaunchConfig};
use engine_protocol::{ResourceField, ResourceTypeFrame};
use ui::components::FieldKind;
use ui::components::{Control, ResourceForm};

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
        choices: Vec::new(),
        unit: None,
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
                value_truncated: false,
            })
            .collect(),
        fields_truncated: false,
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

    let script = [("SMA", "7000"), ("Id", "Flight1")];
    let specs = engine_field_specs(fields, &detail(None, &script));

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
fn engine_unit_is_shown_beside_its_field_and_a_placeholder_is_left_out() {
    let mut pressure = field("Pressure", "Real", Some(false));
    pressure.unit = Some("kPa".to_owned());
    let mut coefficient = field("SolarCoeff1", "Real", Some(false));
    coefficient.unit = Some("kW?".to_owned());
    let specs = engine_field_specs(&[pressure, coefficient], &detail(None, &[]));
    assert_eq!(specs[0].unit.as_deref(), Some("kPa"));
    assert_eq!(specs[1].unit, None, "a placeholder unit is left out");
    let mystery = engine_field_specs(&[], &detail(None, &[("Mystery", "3")]));
    assert_eq!(mystery[0].unit, None, "a script-only field has no unit");
}

#[test]
fn a_unit_the_app_knows_fills_in_where_the_engine_gives_none() {
    let fields = [
        field("SMA", "Real", None),
        field("TA", "Real", None),
        field("VX", "Real", None),
        field("DryMass", "Real", None),
        field("Cd", "Real", None),
    ];
    let units: Vec<Option<String>> = engine_field_specs(&fields, &detail(None, &[]))
        .into_iter()
        .map(|spec| spec.unit)
        .collect();
    let want = [Some("km"), Some("deg"), Some("km/s"), Some("kg"), None];
    assert_eq!(units, want.map(|unit| unit.map(str::to_owned)));

    let mut burn = detail(None, &[]);
    burn.record.type_name = "ImpulsiveBurn".to_owned();
    let element = [
        field("Element1", "Real", None),
        field("Isp", "Real", None),
        field("DecrementMass", "Boolean", None),
    ];
    let specs = engine_field_specs(&element, &burn);
    assert_eq!(specs[0].unit.as_deref(), Some("km/s"));
    assert_eq!(specs[1].unit.as_deref(), Some("s"));
    assert_eq!(specs[2].unit, None);
}

#[test]
fn engine_choices_become_the_allowed_values_and_an_over_cap_list_is_dropped() {
    let mut format = field("DateFormat", "Enumeration", Some(false));
    format.choices = vec!["UTCGregorian".to_owned(), "TAIModJulian".to_owned()];
    let mut too_many = field("Other", "Enumeration", Some(false));
    too_many.choices = (0..257).map(|index| index.to_string()).collect();
    let specs = engine_field_specs(&[format, too_many], &detail(None, &[]));
    assert_eq!(specs[0].allowed, ["UTCGregorian", "TAIModJulian"]);
    assert_eq!(specs[0].value, "", "the choices do not set the value");
    assert!(
        specs[1].allowed.is_empty(),
        "a list over the cap is dropped whole"
    );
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
fn a_read_only_field_with_nothing_to_show_is_left_out() {
    let empty = field("Element1Units", "String", Some(true));
    let mut defaulted = field("StateType", "String", Some(true));
    defaulted.default = Some("Cartesian".to_owned());
    let unset = field("Id", "String", Some(false));
    let fields = [empty, defaulted, unset];
    let specs = engine_field_specs(&fields, &detail(None, &[]));
    let names: Vec<&str> = specs.iter().map(|spec| spec.name.as_str()).collect();
    assert_eq!(names, ["StateType", "Id"]);

    let mut cut = detail(None, &[]);
    cut.fields_truncated = true;
    assert_eq!(
        engine_field_specs(&fields, &cut).len(),
        3,
        "a cut list hides none"
    );
}

#[test]
fn include_resource_is_read_only_in_every_field() {
    let fields = spacecraft_report().resource_types[0].fields.clone();
    let specs = engine_field_specs(&fields, &detail(Some("inc.txt"), &[("SMA", "7000")]));

    assert!(!specs.is_empty());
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
fn add_menu_omits_math_parameters_and_noncreatable_parity_types() {
    let mut report = spacecraft_report();
    for name in [
        "Abs",
        "Sin",
        "SMA",
        "UTCGregorian",
        "CelestialBody",
        "FieldOfView",
        "SolarSystem",
    ] {
        report.resource_types.push(ResourceTypeFrame {
            name: name.to_owned(),
            fields: Vec::new(),
            fields_truncated: false,
            skipped_fields: 0,
        });
    }
    let catalog = EngineCatalog::new(
        Some(config()),
        Arc::new(FakeSource {
            report,
            calls: std::sync::atomic::AtomicUsize::new(0),
        }),
    );
    let state = CatalogState::from_answer(catalog.catalog());

    let groups = addable_types_for(&state);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].1, ["Spacecraft"]);
}

#[test]
fn concrete_field_of_view_types_are_addable_hardware() {
    let mut report = spacecraft_report();
    for name in ["ConicalFOV", "RectangularFOV", "CustomFOV"] {
        report.resource_types.push(ResourceTypeFrame {
            name: name.to_owned(),
            fields: Vec::new(),
            fields_truncated: false,
            skipped_fields: 0,
        });
    }
    let catalog = EngineCatalog::new(
        Some(config()),
        Arc::new(FakeSource {
            report,
            calls: std::sync::atomic::AtomicUsize::new(0),
        }),
    );
    let state = CatalogState::from_answer(catalog.catalog());

    let groups = addable_types_for(&state);
    let hardware = groups
        .iter()
        .find(|(group, _)| *group == ui::components::ResourceGroup::Hardware)
        .map(|(_, types)| types.clone())
        .unwrap_or_default();
    assert_eq!(hardware, ["ConicalFOV", "RectangularFOV", "CustomFOV"]);
}

#[test]
fn built_in_hardware_offers_the_concrete_field_of_view_types() {
    let groups = crate::resource_ops::addable_types();
    let hardware = groups
        .iter()
        .find(|(group, _)| *group == ui::components::ResourceGroup::Hardware)
        .map(|(_, types)| types.clone())
        .unwrap_or_default();
    for name in ["ConicalFOV", "RectangularFOV", "CustomFOV"] {
        assert!(
            hardware.iter().any(|offered| offered == name),
            "{name} is offered"
        );
    }
}

#[test]
fn propagator_uses_prop_setup_fields_and_is_offered_by_its_script_name() {
    let mut report = spacecraft_report();
    report.resource_types.push(ResourceTypeFrame {
        name: "PropSetup".to_owned(),
        fields: ["Type", "FM", "InitialStepSize", "Accuracy"]
            .into_iter()
            .map(|name| field(name, "Real", None))
            .collect(),
        fields_truncated: false,
        skipped_fields: 0,
    });
    let catalog = EngineCatalog::new(
        Some(config()),
        Arc::new(FakeSource {
            report,
            calls: std::sync::atomic::AtomicUsize::new(0),
        }),
    );
    let state = CatalogState::from_answer(catalog.catalog());
    let mut propagator = detail(None, &[("InitialStepSize", "60")]);
    propagator.record.type_name = "Propagator".to_owned();

    let groups = addable_types_for(&state);
    assert!(groups.iter().any(|(group, types)| {
        *group == ui::components::ResourceGroup::Propagators
            && types.len() == 1
            && types[0] == "Propagator"
    }));
    let specs = field_specs_for(&state, &propagator);
    let names: Vec<&str> = specs.iter().map(|spec| spec.name.as_str()).collect();
    assert_eq!(names, ["Type", "FM", "InitialStepSize", "Accuracy"]);
    assert_eq!(specs[2].value, "60");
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
                ("Id", "Flight1"),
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

#[test]
fn a_cut_value_cannot_be_edited_or_written_from_either_panel_view() {
    let full = "x".repeat(1025);
    let mut detail = detail(None, &[("ArrayValue", &full[..1024])]);
    detail.fields[0].value_truncated = true;
    let engine = spacecraft_report().resource_types[0].fields.clone();
    let specs = engine_field_specs(&engine, &detail);
    let index = specs
        .iter()
        .position(|field| field.name == "ArrayValue")
        .expect("cut field");
    assert!(specs[index].read_only);
    let mut form = ResourceForm::ready("Sat", "Spacecraft", specs);
    assert_eq!(
        form.field(index).expect("field").control(),
        Control::ReadOnly
    );
    assert!(!form.set_value(index, "shorter"));
    assert!(form.changes().is_empty());

    let specs = crate::resource_ops::field_specs(&detail);
    assert!(specs[0].read_only);
    let mut form = ResourceForm::ready("Sat", "Spacecraft", specs);
    assert!(!form.set_value(0, "shorter"));
    assert!(form.changes().is_empty());
}

#[test]
fn omitted_later_assignments_disable_all_panel_edits() {
    let mut detail = detail(None, &[("SMA", "7000")]);
    detail.fields_truncated = true;
    assert!(
        engine_field_specs(&spacecraft_report().resource_types[0].fields, &detail)
            .iter()
            .all(|field| field.read_only)
    );
    assert!(
        crate::resource_ops::field_specs(&detail)
            .iter()
            .all(|field| field.read_only)
    );
}
