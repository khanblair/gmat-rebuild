//! A trailing `%` comment is never a field, relations keep their operator, and a value that would
//! change the statement's structure is refused.

use super::CommandForm;

fn names(form: &CommandForm) -> Vec<&str> {
    form.fields().iter().map(|field| field.name()).collect()
}

fn value<'a>(form: &'a CommandForm, name: &str) -> &'a str {
    form.field(name)
        .unwrap_or_else(|| panic!("missing field {name}"))
        .value()
}

#[test]
fn toggle_ignores_a_trailing_comment() {
    let mut form = CommandForm::new("Toggle", "Toggle Plot1 On % show");
    assert_eq!(value(&form, "Enabled"), "On");
    assert_eq!(value(&form, "Plots"), "Plot1");
    assert!(form.set_field("Enabled", "Off"));
    assert_eq!(form.statement(), "Toggle Plot1 Off % show");
}

#[test]
fn report_ignores_a_trailing_comment() {
    let mut form = CommandForm::new("Report", "Report R Sat.X % note");
    assert_eq!(value(&form, "Parameters"), "Sat.X");
    assert!(form.set_field("Parameters", "Sat.Z"));
    assert_eq!(form.statement(), "Report R Sat.Z % note");
}

#[test]
fn assignment_ignores_a_trailing_comment() {
    let mut form = CommandForm::new("Assignment", "x = 5 % note");
    assert_eq!(value(&form, "Expression"), "5");
    assert!(form.set_field("Expression", "6"));
    assert_eq!(form.statement(), "x = 6 % note");
}

#[test]
fn if_ignores_a_trailing_comment_with_a_brace() {
    let mut form = CommandForm::new("If", "If x > 1 % a { note");
    assert_eq!(value(&form, "Condition"), "x > 1");
    assert!(form.set_field("Condition", "x > 2"));
    assert_eq!(form.statement(), "If x > 2 % a { note");
}

#[test]
fn while_ignores_a_trailing_comment() {
    let mut form = CommandForm::new("While", "While x < 3 % note");
    assert!(form.set_field("Condition", "x < 4"));
    assert_eq!(form.statement(), "While x < 4 % note");
}

#[test]
fn for_ignores_a_trailing_comment() {
    let mut form = CommandForm::new("For", "For i = 1:2 % note");
    assert_eq!(value(&form, "Range"), "1:2");
    assert!(form.set_field("Range", "1:3"));
    assert_eq!(form.statement(), "For i = 1:3 % note");
}

#[test]
fn propagate_ignores_a_brace_inside_a_comment() {
    let form = CommandForm::new("Propagate", "Propagate Prop(Sat) % {Sat.ElapsedSecs = 60}");
    assert_eq!(names(&form), ["Propagator", "Spacecraft"]);
}

#[test]
fn target_ignores_a_brace_inside_a_comment() {
    let form = CommandForm::new("Target", "Target DC % {SolveMode = Solve}");
    assert_eq!(names(&form), ["Targeter"]);
}

#[test]
fn a_percent_sign_inside_quotes_is_not_a_comment() {
    let mut form = CommandForm::new("Report", "Report 'pct%' Results Sat.X;");
    assert_eq!(value(&form, "Parameters"), "Sat.X");
    assert!(form.set_field("Parameters", "Sat.Y"));
    assert_eq!(form.statement(), "Report 'pct%' Results Sat.Y;");
}

#[test]
fn nonlinear_constraint_in_a_call_keeps_the_operator_as_its_own_part() {
    let mut form = CommandForm::new("NonlinearConstraint", "NonlinearConstraint Yukon1(G<=8);");
    assert_eq!(names(&form), ["Solver", "Left", "Operator", "Right"]);
    assert_eq!(value(&form, "Left"), "G");
    assert_eq!(value(&form, "Operator"), "<=");
    assert_eq!(value(&form, "Right"), "8");
    assert!(form.set_field("Left", "H"));
    assert_eq!(value(&form, "Operator"), "<=");
    assert_eq!(form.statement(), "NonlinearConstraint Yukon1(H<=8);");
    assert!(form.set_field("Operator", ">="));
    assert_eq!(form.statement(), "NonlinearConstraint Yukon1(H>=8);");
}

#[test]
fn nonlinear_constraint_bare_keeps_the_operator_as_its_own_part() {
    let mut form = CommandForm::new("NonlinearConstraint", "NonlinearConstraint RMAG>=6000;");
    assert_eq!(names(&form), ["Left", "Operator", "Right"]);
    assert_eq!(value(&form, "Left"), "RMAG");
    assert_eq!(value(&form, "Operator"), ">=");
    assert!(form.set_field("Right", "7000"));
    assert_eq!(value(&form, "Operator"), ">=");
    assert_eq!(form.statement(), "NonlinearConstraint RMAG>=7000;");
}

#[test]
fn a_value_with_a_semicolon_is_refused_and_the_statement_stays() {
    let mut form = CommandForm::new("Report", "Report 'state' Results Sat.X Sat.Y;");
    assert!(form.field_problem("Parameters", "Sat.X; Sat.Y").is_some());
    assert!(!form.set_field("Parameters", "Sat.X; Sat.Y"));
    assert_eq!(form.statement(), "Report 'state' Results Sat.X Sat.Y;");
}

#[test]
fn a_semicolon_inside_quotes_is_allowed() {
    let mut form = CommandForm::new("Write", "Write mySat;");
    assert!(form.set_field("Objects", "'a;b'"));
    assert_eq!(form.statement(), "Write 'a;b';");
}

#[test]
fn a_value_with_a_line_break_is_refused() {
    let mut form = CommandForm::new("Write", "Write mySat;");
    assert!(!form.set_field("Objects", "a\nb"));
    assert_eq!(form.statement(), "Write mySat;");
}

#[test]
fn a_value_with_an_unbalanced_bracket_or_brace_is_refused() {
    let mut form = CommandForm::new("Achieve", "Achieve DC(Sat.RMAG = 42165);");
    assert!(!form.set_field("Value", "43000)"));
    assert!(!form.set_field("Value", "{43000"));
    assert_eq!(form.statement(), "Achieve DC(Sat.RMAG = 42165);");
    assert!(form.set_field("Value", "43000"));
}

#[test]
fn a_value_with_an_unbalanced_quote_is_refused() {
    let mut form = CommandForm::new("Write", "Write mySat;");
    assert!(!form.set_field("Objects", "'abc"));
    assert_eq!(form.statement(), "Write mySat;");
}

#[test]
fn a_value_with_an_unquoted_percent_sign_is_refused() {
    let mut form = CommandForm::new("Toggle", "Toggle Plot1 On;");
    assert!(!form.set_field("Enabled", "On % note"));
    assert_eq!(form.statement(), "Toggle Plot1 On;");
}

#[test]
fn a_statement_box_may_end_with_a_semicolon_but_not_hold_two_commands() {
    let mut form = CommandForm::new("BeginFileThrust", "BeginFileThrust custom syntax;");
    assert!(!form.set_field("BeginFileThrust", "a; b"));
    assert_eq!(form.statement(), "BeginFileThrust custom syntax;");
    assert!(form.set_field("BeginFileThrust", "changed;"));
    assert_eq!(form.statement(), "changed;");
}
