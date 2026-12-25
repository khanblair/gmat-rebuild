//! The resource pages of the nine types with a designed layout, built from the field list the
//! engine really reports. `resource_forms_engine_fields.txt` holds that list, one field per
//! line as `type|name|engine type|ro or rw|default`. The ignored test compares it with the
//! engine, so a layout name the engine does not report fails here.

use std::sync::Arc;
use std::time::Duration;

use app_core::engine_catalog::{DescribeSource, EngineCatalog};
use engine_client::{DescribeError, DescribeReport, LaunchConfig};
use engine_protocol::{ResourceField, ResourceTypeFrame};
use ui::components::{FormRow, OTHER_TITLE, ResourceForm, layout_for};

use crate::resource_catalog::{CatalogState, field_specs_for};
use crate::resource_ops::{FieldRecord, ResourceDetail, ResourceRecord};
use crate::resource_rules::written_value;

const ENGINE_FIELDS: &str = include_str!("resource_forms_engine_fields.txt");

/// Script name of each type with the engine's name for it.
const TYPES: [(&str, &str); 9] = [
    ("Spacecraft", "Spacecraft"),
    ("ChemicalTank", "ChemicalTank"),
    ("ImpulsiveBurn", "ImpulsiveBurn"),
    ("ForceModel", "ForceModel"),
    ("Propagator", "PropSetup"),
    ("DifferentialCorrector", "DifferentialCorrector"),
    ("OrbitView", "OrbitView"),
    ("XYPlot", "XYPlot"),
    ("ReportFile", "ReportFile"),
];

/// A section of a designed page: its title and field names in order.
type Page = &'static [(&'static str, &'static [&'static str])];

/// The first sections of each page, as designed: title and field names in order.
const DESIGNED: [(&str, Page); 9] = [
    (
        "Spacecraft",
        &[
            ("Epoch", &["DateFormat", "Epoch"]),
            (
                "Orbit state",
                &[
                    "CoordinateSystem",
                    "DisplayStateType",
                    "SMA",
                    "ECC",
                    "INC",
                    "RAAN",
                    "AOP",
                    "TA",
                ],
            ),
            ("Mass", &["DryMass", "Tanks"]),
        ],
    ),
    (
        "ChemicalTank",
        &[
            ("Fuel", &["FuelMass", "FuelDensity", "Volume"]),
            ("Pressure", &["Pressure", "Temperature", "PressureModel"]),
        ],
    ),
    (
        "ImpulsiveBurn",
        &[
            ("Frame", &["CoordinateSystem", "Origin", "Axes"]),
            ("Delta-v", &["Element1", "Element2", "Element3"]),
            ("Mass", &["DecrementMass", "Isp"]),
        ],
    ),
    (
        "ForceModel",
        &[(
            "Forces",
            &["CentralBody", "PointMasses", "SRP", "ErrorControl"],
        )],
    ),
    (
        "Propagator",
        &[(
            "Integrator",
            &[
                "FM",
                "Type",
                "InitialStepSize",
                "Accuracy",
                "MinStep",
                "MaxStep",
                "MaxStepAttempts",
            ],
        )],
    ),
    (
        "DifferentialCorrector",
        &[
            (
                "Solver",
                &["Algorithm", "MaximumIterations", "DerivativeMethod"],
            ),
            ("Reporting", &["ShowProgress", "ReportStyle"]),
        ],
    ),
    (
        "OrbitView",
        &[(
            "View",
            &["Add", "CoordinateSystem", "ViewScaleFactor", "ShowPlot"],
        )],
    ),
    (
        "XYPlot",
        &[("Axes", &["XVariable", "YVariables", "ShowGrid"])],
    ),
    (
        "ReportFile",
        &[("File", &["Filename", "Add", "WriteHeaders", "Precision"])],
    ),
];

fn engine_types() -> Vec<ResourceTypeFrame> {
    let mut types: Vec<ResourceTypeFrame> = Vec::new();
    for line in ENGINE_FIELDS.lines() {
        let parts: Vec<&str> = line.splitn(5, '|').collect();
        let [kind, name, field_type, access, default] = parts[..] else {
            panic!("bad fixture line: {line}");
        };
        if types.last().is_none_or(|last| last.name != kind) {
            types.push(ResourceTypeFrame {
                name: kind.to_owned(),
                fields: Vec::new(),
                fields_truncated: false,
                skipped_fields: 0,
            });
        }
        let field = ResourceField {
            name: name.to_owned(),
            field_type: field_type.to_owned(),
            read_only: Some(access == "ro"),
            default: (default != "-").then(|| default.to_owned()),
            choices: Vec::new(),
            unit: None,
        };
        types
            .last_mut()
            .expect("a type was pushed")
            .fields
            .push(field);
    }
    types
}

struct Fixture;

impl DescribeSource for Fixture {
    fn describe(&self, _: &LaunchConfig, _: Duration) -> Result<DescribeReport, DescribeError> {
        Ok(DescribeReport {
            resource_types: engine_types(),
            commands: Vec::new(),
            resource_types_truncated: false,
            commands_truncated: false,
            skipped_fields: 0,
            skipped_types: 0,
        })
    }
}

fn catalog() -> CatalogState {
    let config = LaunchConfig::new(
        "host".into(),
        "engine".into(),
        "mission.script".into(),
        std::env::temp_dir(),
        true,
    );
    let catalog = EngineCatalog::new(Some(config), Arc::new(Fixture));
    CatalogState::from_answer(catalog.catalog())
}

fn page(kind: &str, script: &[(&str, &str)]) -> ResourceForm {
    let detail = ResourceDetail {
        record: ResourceRecord {
            name: "Thing".to_owned(),
            type_name: kind.to_owned(),
            include: None,
        },
        fields: script
            .iter()
            .map(|(path, value)| FieldRecord {
                path: (*path).to_owned(),
                value: (*value).to_owned(),
                value_truncated: false,
            })
            .collect(),
        fields_truncated: false,
    };
    ResourceForm::ready("Thing", kind, field_specs_for(&catalog(), &detail))
}

/// The field names of each section, in order.
fn sections(form: &ResourceForm) -> Vec<(String, Vec<String>)> {
    form.sections()
        .into_iter()
        .map(|section| {
            let names = section
                .members
                .iter()
                .filter_map(|&index| form.field(index))
                .map(|field| field.name().to_owned())
                .collect();
            (section.title, names)
        })
        .collect()
}

fn scripted(kind: &str) -> &'static [(&'static str, &'static str)] {
    match kind {
        "Spacecraft" => &[("DisplayStateType", "Keplerian"), ("SMA", "6700")],
        "Propagator" => &[("Type", "RungeKutta89"), ("MaxStep", "2700")],
        _ => &[],
    }
}

#[test]
fn every_designed_field_is_in_its_section_in_order() {
    for (kind, designed) in DESIGNED {
        let shown = sections(&page(kind, scripted(kind)));
        for (position, (title, names)) in designed.iter().enumerate() {
            let (found, members) = &shown[position];
            assert_eq!(found, title, "{kind}");
            assert_eq!(members, names, "{kind} {title}");
        }
        let other: Vec<&String> = shown
            .iter()
            .filter(|(title, _)| title == OTHER_TITLE)
            .flat_map(|(_, members)| members)
            .collect();
        for name in designed.iter().flat_map(|(_, names)| *names) {
            assert!(!other.iter().any(|left| left == name), "{kind} {name}");
        }
    }
}

#[test]
fn every_layout_name_is_a_field_the_engine_reports() {
    let types = engine_types();
    for (kind, engine_kind) in TYPES {
        let engine = types
            .iter()
            .find(|known| known.name == engine_kind)
            .expect("type in the fixture");
        for section in layout_for(kind).expect("a layout") {
            for name in section.fields.iter().filter(|name| !name.starts_with('*')) {
                assert!(
                    engine.fields.iter().any(|field| field.name == *name),
                    "{kind} layout names {name}, which the engine does not report"
                );
            }
        }
    }
}

#[test]
fn every_field_stays_reachable() {
    for (kind, _) in TYPES {
        let form = page(kind, scripted(kind));
        let mut listed: Vec<usize> = form
            .sections()
            .into_iter()
            .flat_map(|section| section.members)
            .collect();
        listed.sort_unstable();
        assert_eq!(
            listed,
            (0..form.fields().len()).collect::<Vec<_>>(),
            "{kind}"
        );
    }
}

#[test]
fn the_element_fields_follow_the_state_type_and_keep_what_the_script_sets() {
    let form = page("Spacecraft", &[("X", "7000"), ("SMA", "6700")]);
    let orbit = sections(&form).swap_remove(1).1;
    for name in ["X", "Y", "Z", "VX", "VY", "VZ", "SMA"] {
        assert!(orbit.iter().any(|shown| shown == name), "{name}");
    }

    // With no DisplayStateType, the elements the script sets say which set is in use.
    let form = page("Spacecraft", &[("SMA", "6700"), ("ECC", "0.01")]);
    let orbit = sections(&form).swap_remove(1).1;
    assert!(orbit.iter().any(|shown| shown == "AOP"), "{orbit:?}");
    assert!(!orbit.iter().any(|shown| shown == "VX"), "{orbit:?}");
}

#[test]
fn another_element_set_starts_closed_and_opens_with_the_picker() {
    let mut form = page("Spacecraft", &[("DisplayStateType", "Keplerian")]);
    let shown = |form: &ResourceForm, name: &str| {
        let index = form.index_of(name).expect("field");
        form.rows().contains(&FormRow::Field(index))
    };
    assert!(shown(&form, "SMA"));
    assert!(!shown(&form, "VX"), "the other sets start closed");

    let picker = form.index_of("DisplayStateType").expect("picker");
    form.set_value(picker, "Cartesian");

    assert!(shown(&form, "VX"));
    assert!(!shown(&form, "SMA"));
}

#[test]
fn quoted_values_are_shown_bare_and_written_back_in_quotes() {
    let script = "'01 Jan 2027 12:00:00.000'";
    let form = page("Spacecraft", &[("Epoch", script)]);
    let field = form
        .index_of("Epoch")
        .and_then(|index| form.field(index))
        .expect("epoch");
    assert_eq!(field.value(), "01 Jan 2027 12:00:00.000");
    assert!(!field.is_modified(), "showing it is no edit");
    let written = written_value("Spacecraft", "Epoch", field.value().to_owned());
    assert_eq!(written, script);
}

#[test]
fn no_probe_name_or_unset_mark_reaches_the_page() {
    for (kind, _) in TYPES {
        for field in page(kind, &[]).fields() {
            let default = field.default_text().unwrap_or_default();
            assert!(!default.contains("Probe"), "{kind} {default}");
            assert_ne!(default, "-999.999", "{kind} {}", field.name());
        }
    }
}

#[test]
#[ignore = "needs GMAT_HOST and GMAT_ENGINE"]
fn the_field_list_matches_the_engine() {
    let host = std::env::var("GMAT_HOST").expect("GMAT_HOST");
    let engine = std::env::var("GMAT_ENGINE").expect("GMAT_ENGINE");
    let script = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/check-clean.script");
    let out = std::env::temp_dir().join(format!("gmat-forms-{}", std::process::id()));
    std::fs::create_dir_all(&out).expect("temp dir");
    let config = LaunchConfig::new(host.into(), engine.into(), script, out.clone(), true);
    let report = engine_client::describe(&config, Duration::from_secs(60)).expect("describe");
    let _ = std::fs::remove_dir_all(&out);

    for expected in engine_types() {
        let real = report
            .resource_types
            .iter()
            .find(|known| known.name == expected.name)
            .expect("type");
        let names = |frame: &ResourceTypeFrame| -> Vec<String> {
            frame
                .fields
                .iter()
                .map(|field| field.name.clone())
                .collect()
        };
        assert_eq!(names(real), names(&expected), "{}", expected.name);
    }
}
