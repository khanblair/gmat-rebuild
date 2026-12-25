//! Tests for the designed section layouts of common resource types, and how a page places its
//! fields in them: order, "Other", empty sections, search, collapse and errors on headings.

use ui::components::{
    Control, FieldKind, FieldSpec, FormRow, FormStatus, ResourceForm, SectionSpec, layout_for,
};

fn spec(name: &str, kind: FieldKind, value: &str) -> FieldSpec {
    FieldSpec {
        name: name.to_owned(),
        kind,
        value: value.to_owned(),
        allowed: Vec::new(),
        unit: None,
        read_only: false,
        default: None,
    }
}

fn real(name: &str) -> FieldSpec {
    spec(name, FieldKind::Real, "1")
}

fn titles(layout: &[SectionSpec]) -> Vec<&'static str> {
    layout.iter().map(|section| section.title).collect()
}

/// Every engine name a layout places, checked against the names in the GMAT source.
fn assert_names_in_source(type_name: &str, source: &[&str]) {
    let layout = layout_for(type_name).expect("type has a layout");
    for section in layout {
        // A mark such as "*elements" stands for names chosen by another field's value.
        for name in section.fields.iter().filter(|name| !name.starts_with('*')) {
            assert!(
                source.contains(name),
                "{type_name} layout names {name}, which the GMAT source does not list"
            );
        }
    }
}

// The name lists below are the PARAMETER_LABEL / PARAMETER_TEXT tables of the GMAT source,
// copied from these files. A rename in GMAT needs a change here as well.

// third_party/gmat/src/base/spacecraft/Spacecraft.cpp (PARAMETER_LABEL)
const SPACECRAFT_SOURCE: &[&str] = &[
    "Epoch",
    "Element1",
    "Element2",
    "Element3",
    "Element4",
    "Element5",
    "Element6",
    "Element1Units",
    "Element2Units",
    "Element3Units",
    "Element4Units",
    "Element5Units",
    "Element6Units",
    "StateType",
    "DisplayStateType",
    "AnomalyType",
    "CoordinateSystem",
    "DryMass",
    "DateFormat",
    "Cd",
    "Cr",
    "CdSigma",
    "CrSigma",
    "DragArea",
    "SRPArea",
    "Tanks",
    "Thrusters",
    "PowerSystem",
    "TotalMass",
    "Attitude",
    "SPADSRPFile",
    "SPADDragFile",
];

// third_party/gmat/src/base/forcemodel/ODEModel.cpp (PARAMETER_TEXT)
const FORCE_MODEL_SOURCE: &[&str] = &[
    "CentralBody",
    "PrimaryBodies",
    "PolyhedralBodies",
    "PointMasses",
    "Drag",
    "SRP",
    "RelativisticCorrection",
    "ErrorControl",
    "CoordinateSystemList",
];

// third_party/gmat/src/base/propagator/PropSetup.cpp (PARAMETER_TEXT)
// and third_party/gmat/src/base/propagator/Integrator.cpp (PARAMETER_TEXT)
const PROPAGATOR_SOURCE: &[&str] = &[
    "FM",
    "Type",
    "InitialStepSize",
    "Accuracy",
    "ErrorThreshold",
    "SmallestInterval",
    "MinStep",
    "MaxStep",
    "MaxStepAttempts",
    "LowerError",
    "TargetError",
    "StopIfAccuracyIsViolated",
];

// third_party/gmat/src/base/burn/Burn.cpp (PARAMETER_TEXT)
// and third_party/gmat/src/base/burn/ImpulsiveBurn.cpp (PARAMETER_TEXT)
// and third_party/gmat/src/base/burn/FiniteBurn.cpp (PARAMETER_TEXT)
const BURN_SOURCE: &[&str] = &[
    "CoordinateSystem",
    "Origin",
    "Axes",
    "Element1",
    "Element2",
    "Element3",
    "SpacecraftName",
    "DecrementMass",
    "Tank",
    "Isp",
    "GravitationalAccel",
    "DeltaTankMass",
    "Thrusters",
    "Tanks",
    "BurnScaleFactor",
    "ThrottleLogicAlgorithm",
];

// third_party/gmat/src/base/solver/DifferentialCorrector.cpp (PARAMETER_TEXT)
// and third_party/gmat/src/base/solver/Solver.cpp (PARAMETER_TEXT)
const DIFFERENTIAL_CORRECTOR_SOURCE: &[&str] = &[
    "Goals",
    "DerivativeMethod",
    "Algorithm",
    "ShowProgress",
    "ReportStyle",
    "ReportFile",
    "MaximumIterations",
];

// third_party/gmat/src/base/subscriber/ReportFile.cpp (PARAMETER_TEXT)
const REPORT_FILE_SOURCE: &[&str] = &[
    "Filename",
    "FullPathFileName",
    "Precision",
    "Add",
    "WriteHeaders",
    "LeftJustify",
    "ZeroFill",
    "FixedWidth",
    "Delimiter",
    "ColumnWidth",
    "WriteReport",
    "AppendToExistingFile",
];

// third_party/gmat/src/base/subscriber/OrbitView.cpp (PARAMETER_TEXT), with Add, CoordinateSystem
// and ShowPlot from its base classes OrbitPlot.cpp and Subscriber.cpp.
const ORBIT_VIEW_SOURCE: &[&str] = &[
    "Add",
    "CoordinateSystem",
    "ShowPlot",
    "ShowLabels",
    "ViewPointRef",
    "ViewPointReference",
    "ViewPointRefType",
    "ViewPointRefVector",
    "ViewPointVector",
    "ViewPointVectorType",
    "ViewPointVectorVector",
    "ViewDirection",
    "ViewDirectionType",
    "ViewDirectionVector",
    "ViewScaleFactor",
    "ViewUpCoordinateSystem",
    "ViewUpAxis",
    "CelestialPlane",
];

// third_party/gmat/plugins/DataInterfacePlugin/src/base/datainterface/FileInterface.cpp and
// DataInterface.cpp (PARAMETER_LABEL)
const FILE_INTERFACE_SOURCE: &[&str] = &["Filename", "Format", "SelectedFields", "SupportedFields"];

#[test]
fn spacecraft_layout_sections_and_names() {
    let layout = layout_for("Spacecraft").expect("layout");
    assert_eq!(
        titles(layout),
        [
            "Epoch",
            "Orbit state",
            "Mass",
            "Ballistic",
            "Attitude",
            "Hardware"
        ]
    );
    assert_names_in_source("Spacecraft", SPACECRAFT_SOURCE);
}

#[test]
fn force_model_layout_sections_and_names() {
    let layout = layout_for("ForceModel").expect("layout");
    assert_eq!(titles(layout), ["Forces", "More forces"]);
    assert_names_in_source("ForceModel", FORCE_MODEL_SOURCE);
}

#[test]
fn propagator_layout_sections_and_names() {
    let layout = layout_for("Propagator").expect("layout");
    assert_eq!(titles(layout), ["Integrator", "Error control"]);
    assert_names_in_source("Propagator", PROPAGATOR_SOURCE);
}

#[test]
fn impulsive_burn_layout_sections_and_names() {
    let layout = layout_for("ImpulsiveBurn").expect("layout");
    assert_eq!(
        titles(layout),
        ["Frame", "Delta-v", "Mass", "Tank", "Spacecraft"]
    );
    assert_names_in_source("ImpulsiveBurn", BURN_SOURCE);
}

#[test]
fn finite_burn_layout_sections_and_names() {
    let layout = layout_for("FiniteBurn").expect("layout");
    assert_eq!(titles(layout), ["Frame", "Thrusters", "Spacecraft"]);
    assert_names_in_source("FiniteBurn", BURN_SOURCE);
}

#[test]
fn differential_corrector_layout_sections_and_names() {
    let layout = layout_for("DifferentialCorrector").expect("layout");
    assert_eq!(
        titles(layout),
        ["Solver", "Reporting", "Report file and goals"]
    );
    assert_names_in_source("DifferentialCorrector", DIFFERENTIAL_CORRECTOR_SOURCE);
}

#[test]
fn report_file_layout_sections_and_names() {
    let layout = layout_for("ReportFile").expect("layout");
    assert_eq!(titles(layout), ["File", "Format", "Output"]);
    assert_names_in_source("ReportFile", REPORT_FILE_SOURCE);
}

#[test]
fn orbit_view_layout_sections_and_names() {
    let layout = layout_for("OrbitView").expect("layout");
    assert_eq!(
        titles(layout),
        ["View", "View point", "View direction", "Drawing"]
    );
    assert_names_in_source("OrbitView", ORBIT_VIEW_SOURCE);
}

// third_party/gmat/src/base/hardware/ChemicalTank.cpp and FuelTank.cpp (PARAMETER_TEXT)
const CHEMICAL_TANK_SOURCE: &[&str] = &[
    "FuelMass",
    "FuelDensity",
    "Volume",
    "Pressure",
    "Temperature",
    "PressureModel",
];

// third_party/gmat/src/base/subscriber/XyPlot.cpp (PARAMETER_TEXT)
const XY_PLOT_SOURCE: &[&str] = &["XVariable", "YVariables", "ShowGrid"];

#[test]
fn chemical_tank_and_xy_plot_layout_sections_and_names() {
    let layout = layout_for("ChemicalTank").expect("layout");
    assert_eq!(titles(layout), ["Fuel", "Pressure"]);
    assert_names_in_source("ChemicalTank", CHEMICAL_TANK_SOURCE);
    let layout = layout_for("XYPlot").expect("layout");
    assert_eq!(titles(layout), ["Axes"]);
    assert_names_in_source("XYPlot", XY_PLOT_SOURCE);
}

#[test]
fn file_interface_layout_sections_and_names() {
    let layout = layout_for("FileInterface").expect("layout");
    assert_eq!(titles(layout), ["File", "Format", "Fields"]);
    assert_names_in_source("FileInterface", FILE_INTERFACE_SOURCE);
}

#[test]
fn file_interface_panel_groups_reported_fields_into_sections() {
    let form = ResourceForm::ready(
        "tvhf",
        "FileInterface",
        vec![
            spec("SupportedFields", FieldKind::Text, ""),
            spec("Format", FieldKind::Text, "TVHF_ASCII"),
            spec("Filename", FieldKind::Text, "statevec.txt"),
        ],
    );
    assert_eq!(form.section_title(0).as_deref(), Some("File"));
    assert_eq!(form.section_title(1).as_deref(), Some("Format"));
    assert_eq!(form.section_title(2).as_deref(), Some("Fields"));
    assert_eq!(form.section_title(3), None);
    assert_eq!(
        form.rows(),
        vec![
            FormRow::Section(0),
            FormRow::Field(2),
            FormRow::Section(1),
            FormRow::Field(1),
            FormRow::Section(2),
            FormRow::Field(0),
        ]
    );
}

#[test]
fn file_interface_panel_shows_no_field_the_engine_does_not_report() {
    let form = ResourceForm::ready(
        "tvhf",
        "FileInterface",
        vec![spec("Filename", FieldKind::Text, "statevec.txt")],
    );
    assert_eq!(form.sections().len(), 1);
    assert_eq!(form.section_title(0).as_deref(), Some("File"));
    assert_eq!(form.rows(), vec![FormRow::Section(0), FormRow::Field(0)]);
}

#[test]
fn other_types_have_no_layout() {
    assert!(layout_for("Gizmo").is_none());
    assert!(layout_for("Propagate").is_none());
}

#[test]
fn fields_are_listed_in_layout_order_not_caller_order() {
    let form = ResourceForm::ready("Sat", "Spacecraft", vec![real("Cd"), real("Epoch")]);
    assert_eq!(
        form.rows(),
        vec![
            FormRow::Section(0),
            FormRow::Field(1),
            FormRow::Section(1),
            FormRow::Field(0),
        ]
    );
}

#[test]
fn unnamed_field_goes_to_last_other_section_and_is_kept() {
    let form = ResourceForm::ready("Sat", "Spacecraft", vec![real("Mystery"), real("Epoch")]);
    assert_eq!(form.section_title(0).as_deref(), Some("Epoch"));
    assert_eq!(form.section_title(1).as_deref(), Some("Other"));
    assert_eq!(form.section_title(2), None);
    assert_eq!(
        form.rows(),
        vec![
            FormRow::Section(0),
            FormRow::Field(1),
            FormRow::Section(1),
            FormRow::Field(0),
        ]
    );
}

#[test]
fn layout_name_the_caller_does_not_give_is_skipped_and_empty_section_not_drawn() {
    let form = ResourceForm::ready("Sat", "Spacecraft", vec![real("Cd")]);
    assert_eq!(form.sections().len(), 1);
    assert_eq!(form.section_title(0).as_deref(), Some("Ballistic"));
    assert_eq!(form.rows(), vec![FormRow::Section(0), FormRow::Field(0)]);
}

#[test]
fn every_field_is_listed_exactly_once() {
    let names = ["Epoch", "Cd", "Mystery", "Tanks", "Other1", "Element2"];
    let specs: Vec<FieldSpec> = names.iter().map(|name| real(name)).collect();
    let form = ResourceForm::ready("Sat", "Spacecraft", specs);
    let mut listed: Vec<usize> = form
        .rows()
        .into_iter()
        .filter_map(|row| match row {
            FormRow::Field(index) => Some(index),
            _ => None,
        })
        .collect();
    listed.sort_unstable();
    assert_eq!(listed, (0..names.len()).collect::<Vec<_>>());
}

#[test]
fn search_hides_sections_with_no_match() {
    let mut form = ResourceForm::ready(
        "Sat",
        "Spacecraft",
        vec![real("Epoch"), real("Cd"), real("Tanks")],
    );
    form.set_query("cd");
    // Sections are Epoch (0), Mass (1) and Ballistic (2). Only Ballistic matches.
    assert_eq!(form.rows(), vec![FormRow::Section(2), FormRow::Field(1)]);
    form.set_query("nothing here");
    assert!(form.rows().is_empty());
}

#[test]
fn collapsed_section_hides_fields_but_keeps_its_heading() {
    let mut form = ResourceForm::ready("Sat", "Spacecraft", vec![real("Epoch"), real("Cd")]);
    form.toggle_section(0);
    assert!(!form.section_expanded(0));
    assert_eq!(
        form.rows(),
        vec![FormRow::Section(0), FormRow::Section(1), FormRow::Field(1)]
    );
    form.toggle_section(0);
    assert!(form.section_expanded(0));
    assert_eq!(form.rows().len(), 4);
}

#[test]
fn search_shows_fields_of_collapsed_sections() {
    let mut form = ResourceForm::ready("Sat", "Spacecraft", vec![real("Epoch")]);
    form.toggle_section(0);
    form.set_query("epoch");
    assert!(form.section_expanded(0));
    assert_eq!(form.rows(), vec![FormRow::Section(0), FormRow::Field(0)]);
}

#[test]
fn error_in_collapsed_section_is_counted_on_its_heading() {
    let mut form = ResourceForm::ready("Sat", "Spacecraft", vec![real("Epoch"), real("SMA")]);
    assert!(form.set_error("SMA", Some("SMA out of range".to_owned())));
    form.toggle_section(1);
    assert_eq!(form.section_error_count(1), 1);
    assert_eq!(form.section_error_count(0), 0);
    assert_eq!(form.status(), FormStatus::Invalid);
}

#[test]
fn designed_page_keeps_controls_and_read_only_rules() {
    let mut epoch = real("Epoch");
    epoch.read_only = true;
    let mut format = spec("DateFormat", FieldKind::Text, "UTCGregorian");
    format.allowed = vec!["UTCGregorian".to_owned(), "TAIModJulian".to_owned()];
    let form = ResourceForm::ready("Sat", "Spacecraft", vec![epoch, format]);
    assert_eq!(form.field(0).map(|f| f.control()), Some(Control::ReadOnly));
    assert_eq!(form.field(1).map(|f| f.control()), Some(Control::Choice));
}
