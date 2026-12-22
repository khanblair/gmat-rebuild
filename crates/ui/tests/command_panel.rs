//! Command form parsing and statement-preserving rewrite tests.

use ui::components::{CommandForm, CommandLayout};

fn value<'a>(form: &'a CommandForm, name: &str) -> &'a str {
    form.field(name)
        .unwrap_or_else(|| panic!("missing field {name}"))
        .value()
}

/// Designed commands: (command type, statement, field, replacement, old value).
const DESIGNED_CASES: &[(&str, &str, &str, &str, &str)] = &[
    (
        "Propagate",
        "  Propagate 'coast' Prop(Sat) {Sat.ElapsedSecs = 60};  ",
        "Stop conditions",
        "Sat.ElapsedSecs = 120",
        "Sat.ElapsedSecs = 60",
    ),
    (
        "Maneuver",
        "Maneuver 'burn' TOI(Sat);",
        "Burn",
        "LOI",
        "TOI",
    ),
    (
        "BeginFiniteBurn",
        "BeginFiniteBurn 'start' FiniteBurn1(Sat);",
        "Finite burn",
        "FiniteBurn2",
        "FiniteBurn1",
    ),
    (
        "EndFiniteBurn",
        "EndFiniteBurn 'stop' FiniteBurn1(Sat);",
        "Finite burn",
        "FiniteBurn2",
        "FiniteBurn1",
    ),
    (
        "Target",
        "Target 'solve' DC {SolveMode = Solve};",
        "Targeter",
        "DC2",
        "DC",
    ),
    (
        "Vary",
        "Vary DC(TOI.Element1 = 0.5, {Upper = 3});",
        "Initial value",
        "0.75",
        "0.5",
    ),
    (
        "Achieve",
        "Achieve DC(Sat.RMAG = 42165, {Tolerance = 0.1});",
        "Value",
        "43000",
        "42165",
    ),
    (
        "Optimize",
        "Optimize 'solve' NLP {ExitMode = DiscardAndContinue};",
        "Optimizer",
        "NLP2",
        "NLP",
    ),
    (
        "Minimize",
        "Minimize NLP(CostFunction);",
        "Objective",
        "FuelCost",
        "CostFunction",
    ),
    (
        "NonlinearConstraint",
        "NonlinearConstraint NLP(Sat.RMAG = 42165);",
        "Right",
        "43000",
        "42165",
    ),
    (
        "Report",
        "Report 'state' Results Sat.X Sat.Y;",
        "Parameters",
        "Sat.X Sat.Z",
        "Sat.X Sat.Y",
    ),
    (
        "Toggle",
        "Toggle 'plots' OrbitView Off;",
        "Enabled",
        "On",
        "Off",
    ),
    (
        "Assignment",
        "  burnDuration = 300;  ",
        "Expression",
        "600",
        "300",
    ),
    (
        "If",
        "If 'check' Sat.TA > 90;",
        "Condition",
        "Sat.TA < 90",
        "Sat.TA > 90",
    ),
    ("For", "For 'loop' I = 1:1:3;", "Range", "1:1:5", "1:1:3"),
    (
        "While",
        "While 'coast' Sat.ElapsedDays < 10.0;",
        "Condition",
        "Sat.ElapsedDays < 5.0",
        "Sat.ElapsedDays < 10.0",
    ),
];

#[test]
fn designed_commands_parse_and_rewrite_without_normalizing_the_statement() {
    for (command_type, statement, field, replacement, old_value) in DESIGNED_CASES.iter().copied() {
        let mut form = CommandForm::new(command_type, statement);
        assert_eq!(form.layout(), CommandLayout::Designed, "{command_type}");
        assert_eq!(form.statement(), statement, "{command_type} round trip");
        assert_eq!(value(&form, field), old_value, "{command_type} field value");
        assert!(form.set_field(field, replacement), "{command_type} edit");
        assert_ne!(form.statement(), statement, "{command_type} changed");
        assert!(
            form.statement().contains(replacement),
            "{command_type} replacement"
        );
        assert_eq!(
            value(&form, field),
            replacement,
            "{command_type} updated value"
        );
    }
}

#[test]
fn every_designed_command_round_trips_exactly_when_unchanged() {
    let statements = [
        ("Propagate", "Propagate Prop(Sat) {Sat.ElapsedSecs = 60};"),
        ("Maneuver", "Maneuver Burn(Sat);"),
        ("BeginFiniteBurn", "BeginFiniteBurn Burn(Sat);"),
        ("EndFiniteBurn", "EndFiniteBurn Burn(Sat);"),
        ("Target", "Target DC {SolveMode = Solve};"),
        ("Vary", "Vary DC(Burn.Element1 = 0.5);"),
        ("Achieve", "Achieve DC(Sat.RMAG = 42165);"),
        ("Optimize", "Optimize NLP {ExitMode = SaveAndContinue};"),
        ("Minimize", "Minimize NLP(Cost);"),
        (
            "NonlinearConstraint",
            "NonlinearConstraint NLP(Sat.RMAG = 42165);",
        ),
        ("Report", "Report Results Sat.X;"),
        ("Toggle", "Toggle Plot On;"),
        ("Assignment", "x = y + 1;"),
        ("If", "If x > 0;"),
        ("For", "For i = 1:1:3;"),
        ("While", "While x < 3;"),
    ];

    for (command_type, statement) in statements {
        let form = CommandForm::new(command_type, statement);
        assert_eq!(form.statement(), statement, "{command_type}");
        assert!(!form.is_modified(), "{command_type}");
    }
}

#[test]
fn unsupported_and_unrecognized_text_stays_in_one_editable_statement_field() {
    let statement = "BeginFileThrust 'raw label' custom syntax;\n";
    let mut form = CommandForm::new("BeginFileThrust", statement);
    assert_eq!(form.layout(), CommandLayout::Statement);
    assert_eq!(form.fields().len(), 1);
    assert_eq!(form.fields()[0].name(), "BeginFileThrust");
    assert_eq!(form.fields()[0].value(), statement);
    assert_eq!(form.statement(), statement);

    assert!(form.set_field("BeginFileThrust", "changed;"));
    assert_eq!(form.statement(), "changed;");
}

#[test]
fn malformed_designed_statement_falls_back_without_losing_text() {
    let statement = "Propagate a future GMAT syntax that this panel does not know;";
    let form = CommandForm::new("Propagate", statement);
    assert_eq!(form.layout(), CommandLayout::Statement);
    assert_eq!(
        form.field("Propagate").map(|field| field.value()),
        Some(statement)
    );
}

#[test]
fn braced_options_inside_a_solver_call_are_exposed_and_rewritten() {
    let statement = "Vary DC(TOI.Element1 = 0.5, {Upper = 3.14159, MaxStep = 0.2});";
    let mut form = CommandForm::new("Vary", statement);
    assert_eq!(value(&form, "Upper"), "3.14159");
    assert_eq!(value(&form, "MaxStep"), "0.2");

    assert!(form.set_field("MaxStep", "0.1"));
    assert_eq!(
        form.statement(),
        "Vary DC(TOI.Element1 = 0.5, {Upper = 3.14159, MaxStep = 0.1});"
    );
}
