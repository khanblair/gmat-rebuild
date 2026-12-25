use super::{known_choices, settable, shown_default, shown_value, written_value};

#[test]
fn quoted_values_lose_their_quotes_and_get_them_back() {
    for (kind, field, script) in [
        ("Spacecraft", "Epoch", "'01 Jan 2027 12:00:00.000'"),
        ("ReportFile", "Filename", "'Hohmann_report.txt'"),
    ] {
        let shown = shown_value(kind, field, script.to_owned());
        assert!(!shown.contains('\''), "{shown}");
        assert_eq!(written_value(kind, field, shown), script);
    }
}

#[test]
fn typed_quotes_are_not_doubled() {
    let written = written_value("ReportFile", "Filename", "'a.txt'".to_owned());
    assert_eq!(written, "'a.txt'");
}

#[test]
fn other_fields_and_empty_values_are_left_alone() {
    assert_eq!(
        written_value("Spacecraft", "SMA", "7000".to_owned()),
        "7000"
    );
    assert_eq!(written_value("ReportFile", "Filename", String::new()), "");
    assert_eq!(
        shown_value("Spacecraft", "Id", "'x'".to_owned()),
        "'x'",
        "only the listed fields are unquoted"
    );
}

#[test]
fn probe_names_and_unset_marks_are_no_default() {
    assert_eq!(shown_default(Some("DescribeProbe372.txt")), None);
    assert_eq!(
        shown_default(Some("DifferentialCorrectorDescribeProbe366.data")),
        None
    );
    assert_eq!(shown_default(Some("-999.999")), None);
    assert_eq!(shown_default(Some("850")), Some("850".to_owned()));
}

#[test]
fn integrator_settings_open_only_for_integrators() {
    assert!(settable("Propagator", "Accuracy", "RungeKutta89"));
    assert!(!settable("Propagator", "Accuracy", "SPK"));
    assert!(!settable("Propagator", "LowerError", "RungeKutta89"));
    assert!(settable(
        "Propagator",
        "LowerError",
        "AdamsBashforthMoulton"
    ));
    assert!(!settable("Spacecraft", "Accuracy", "RungeKutta89"));
}

#[test]
fn choices_are_given_only_for_full_lists() {
    assert_eq!(
        known_choices("ForceModel", "SRP", "OnOff"),
        Some(vec!["On".to_owned(), "Off".to_owned()])
    );
    let sets = known_choices("Spacecraft", "DisplayStateType", "Enumeration");
    assert_eq!(sets.map(|list| list.len()), Some(14));
    assert_eq!(
        known_choices("Spacecraft", "CoordinateSystem", "Object"),
        None
    );
    assert_eq!(known_choices("Propagator", "Type", "Object"), None);
}
