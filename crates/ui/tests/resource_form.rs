//! Model tests for the resource property page: kinds, controls, edits, errors, groups and search.

use ui::components::{
    Control, FieldGroup, FieldKind, FieldSpec, FormRow, FormStatus, ResourceForm, field_row_height,
    readable_label,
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

fn sample() -> ResourceForm {
    let mut sma = spec("SMA", FieldKind::Real, "7000");
    sma.unit = Some("km".to_owned());
    let mut format = spec("DateFormat", FieldKind::Text, "UTCGregorian");
    format.allowed = vec!["UTCGregorian".to_owned(), "TAIModJulian".to_owned()];
    let mut epoch = spec("Epoch", FieldKind::Text, "26 Dec 2026");
    epoch.read_only = true;
    let plugin = spec("Plugin", FieldKind::Reference, "Earth");
    let weird = spec(
        "Mystery",
        FieldKind::Unknown("Quaternion".to_owned()),
        "1 0 0 0",
    );
    let flag = spec("Drag", FieldKind::Boolean, "false");
    // A type with no designed layout, so these rows keep the generic groups.
    ResourceForm::ready(
        "Sat",
        "Gizmo",
        vec![sma, format, epoch, plugin, weird, flag],
    )
}

#[test]
fn engine_type_names_map_to_kinds() {
    assert_eq!(FieldKind::from_engine_type("Real"), FieldKind::Real);
    assert_eq!(FieldKind::from_engine_type("String"), FieldKind::Text);
    assert_eq!(FieldKind::from_engine_type("Boolean"), FieldKind::Boolean);
    assert_eq!(
        FieldKind::from_engine_type("Reference"),
        FieldKind::Reference
    );
    assert_eq!(
        FieldKind::from_engine_type("Quaternion"),
        FieldKind::Unknown("Quaternion".to_owned())
    );
}

#[test]
fn each_field_gets_a_control_and_unknown_kinds_get_text() {
    let form = sample();
    let controls: Vec<Control> = form.fields().iter().map(|f| f.control()).collect();
    assert_eq!(
        controls,
        vec![
            Control::Text,
            Control::Choice,
            Control::ReadOnly,
            Control::Text,
            Control::Text,
            Control::Choice,
        ]
    );
}

#[test]
fn changes_hold_only_edited_fields() {
    let mut form = sample();
    assert_eq!(form.status(), FormStatus::Clean);
    assert!(form.set_value(0, "7100"));
    assert_eq!(form.status(), FormStatus::Modified);
    let changes = form.changes();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].name, "SMA");
    assert_eq!(changes[0].value, "7100");
}

#[test]
fn read_only_and_unchanged_values_are_refused() {
    let mut form = sample();
    assert!(!form.set_value(2, "other"), "read-only field refuses edits");
    assert!(!form.set_value(0, "7000"), "same value is not an edit");
    assert!(!form.set_value(99, "x"), "unknown index is refused");
    assert_eq!(form.modified_count(), 0);
}

#[test]
fn revert_restores_script_values() {
    let mut form = sample();
    form.set_value(0, "1");
    form.set_value(5, "true");
    form.revert();
    assert_eq!(form.modified_count(), 0);
    assert_eq!(form.field(0).map(|f| f.value()), Some("7000"));
}

#[test]
fn revert_drops_the_message_about_a_typed_value_and_keeps_the_others() {
    let mut form = sample();
    form.set_value(0, "7000x");
    assert!(form.set_error("SMA", Some("7000x is not a number.".to_owned())));
    form.revert();
    assert_eq!(form.status(), FormStatus::Clean);

    // A message about the script's own value stays, because revert does not change it.
    assert!(form.set_error("SMA", Some("SMA is out of range".to_owned())));
    form.revert();
    assert_eq!(form.status(), FormStatus::Invalid);
}

#[test]
fn engine_error_makes_the_page_invalid_until_cleared() {
    let mut form = sample();
    assert!(form.set_error("SMA", Some("SMA must be positive".to_owned())));
    assert_eq!(form.status(), FormStatus::Invalid);
    assert_eq!(
        form.field(0).and_then(|f| f.error()),
        Some("SMA must be positive")
    );
    form.set_value(0, "8000");
    assert_eq!(
        form.field(0).and_then(|f| f.error()),
        None,
        "an edit drops the old message"
    );
    assert!(
        !form.set_error("Nope", Some("x".to_owned())),
        "unknown name is reported"
    );
}

#[test]
fn loading_page_has_no_rows_and_reports_loading() {
    let form = ResourceForm::loading("Sat", "Spacecraft");
    assert!(form.is_loading());
    assert_eq!(form.status(), FormStatus::Loading);
    assert!(form.rows().is_empty());
}

#[test]
fn rows_group_fields_and_skip_empty_groups() {
    let form = sample();
    let rows = form.rows();
    assert_eq!(
        rows,
        vec![
            FormRow::Group(FieldGroup::Values),
            FormRow::Field(0),
            FormRow::Field(1),
            FormRow::Field(4),
            FormRow::Field(5),
            FormRow::Group(FieldGroup::Links),
            FormRow::Field(3),
            FormRow::Group(FieldGroup::ReadOnly),
            FormRow::Field(2),
        ]
    );
}

#[test]
fn search_matches_exact_name_and_label_ignoring_case() {
    let mut form = sample();
    form.set_query("dateformat");
    assert_eq!(
        form.rows(),
        vec![FormRow::Group(FieldGroup::Values), FormRow::Field(1)]
    );
    form.set_query("  Spacecraft-free words  ");
    assert!(form.rows().is_empty());
    form.set_query("date format");
    assert_eq!(
        form.rows(),
        vec![FormRow::Group(FieldGroup::Values), FormRow::Field(1)]
    );
    form.set_query("");
    assert_eq!(form.rows().len(), 9);
}

#[test]
fn two_hundred_fields_give_two_hundred_plus_headings() {
    let specs: Vec<FieldSpec> = (0..200)
        .map(|i| spec(&format!("Field{i}"), FieldKind::Real, "1"))
        .collect();
    let form = ResourceForm::ready("Big", "Gizmo", specs);
    assert_eq!(form.rows().len(), 201);
}

#[test]
fn labels_come_from_engine_names() {
    assert_eq!(
        readable_label("EccentricityAnomaly"),
        "Eccentricity anomaly"
    );
    assert_eq!(readable_label("SMA"), "SMA");
}

#[test]
fn group_of_matches_the_rows() {
    let form = sample();
    assert_eq!(form.group_of(3), Some(FieldGroup::Links));
    assert_eq!(form.group_of(2), Some(FieldGroup::ReadOnly));
    assert_eq!(form.group_of(42), None);
}

#[test]
fn error_row_grows_with_the_message() {
    let short = field_row_height(None);
    let long = field_row_height(Some(&"x".repeat(200)));
    assert!(
        long > short + 30.0,
        "long message needs more height: {long} vs {short}"
    );
}

#[test]
fn unset_field_has_the_engine_default_and_the_script_text_is_unchanged() {
    let mut mass = spec("DryMass", FieldKind::Real, "");
    mass.default = Some("850".to_owned());
    let form = ResourceForm::ready("Sat", "Spacecraft", vec![mass]);
    let field = form.field(0).expect("DryMass is listed");
    assert_eq!(field.value(), "");
    assert_eq!(field.default_text(), Some("850"));
    assert!(!field.is_modified());
    assert_eq!(form.modified_count(), 0);
    assert!(form.changes().is_empty());
}

#[test]
fn field_without_an_engine_default_has_none() {
    let form = ResourceForm::ready("Sat", "Spacecraft", vec![spec("Name", FieldKind::Text, "")]);
    assert_eq!(form.field(0).expect("Name is listed").default_text(), None);
}
