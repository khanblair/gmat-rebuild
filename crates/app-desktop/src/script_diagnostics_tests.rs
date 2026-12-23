//! Tests for the load-error marks: a quoted line marks only when the editor holds that text.

use engine_protocol::LoadErrorFrame;
use ui::components::DiagnosticSeverity;

use crate::script_diagnostics::load_error_marks;

const SCRIPT: &str =
    "Create Spacecraft Sat;\n    GSFC.HorizonMaskFileName = 'mask.txt';\nBeginMissionSequence;\n";

fn error(message: &str, lines: Vec<u32>) -> LoadErrorFrame {
    LoadErrorFrame {
        message: message.to_owned(),
        lines,
    }
}

fn marked(errors: &[LoadErrorFrame], text: &str) -> Vec<usize> {
    load_error_marks(errors, text)
        .iter()
        .map(|item| item.line)
        .collect()
}

#[test]
fn quoted_line_that_matches_the_editor_is_marked() {
    let errors = [error(
        "Unknown field in line:    \" 2: GSFC.HorizonMaskFileName = 'mask.txt';\"",
        vec![2],
    )];
    let marks = load_error_marks(&errors, SCRIPT);
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0].line, 2);
    assert_eq!(marks[0].severity, DiagnosticSeverity::Error);
}

#[test]
fn quoted_line_that_does_not_match_the_editor_gets_no_mark() {
    let errors = [error(
        "Unknown field in line:    \" 2: SOME.OTHER.Field = 1;\"",
        vec![2],
    )];
    assert!(marked(&errors, SCRIPT).is_empty());
}

#[test]
fn quoted_line_past_the_end_of_the_script_gets_no_mark() {
    let errors = [error(
        "Bad line in line:    \" 40: Sat.SMA = 1;\"",
        vec![40],
    )];
    assert!(marked(&errors, SCRIPT).is_empty());
}

#[test]
fn message_without_quote_marks_the_listed_lines_that_exist() {
    let errors = [error("Unknown command", vec![0, 3, 99])];
    assert_eq!(marked(&errors, SCRIPT), vec![3]);
}

#[test]
fn message_with_quote_that_is_not_numbered_marks_the_listed_lines() {
    let errors = [error("Could not open \"mask.txt\"", vec![1])];
    assert_eq!(marked(&errors, SCRIPT), vec![1]);
}

#[test]
fn only_the_quoted_line_is_marked_when_a_listed_line_differs() {
    let errors = [error(
        "Bad value in line:    \" 2: GSFC.HorizonMaskFileName = 'mask.txt';\"",
        vec![7],
    )];
    assert_eq!(marked(&errors, SCRIPT), vec![2]);
}

/// Engine output: the quoted `"abc"` is a field value, not a line quote.
#[test]
fn engine_field_error_marks_its_quoted_line_only() {
    let script = "Create Spacecraft Sat;\nGMAT Sat.DryMass = abc;\n";
    let errors = [error(
        "**** ERROR **** Interpreter Exception: The value of \"abc\" for field \"DryMass\" on \
         object \"Sat\" is not an allowed value. The allowed value is Real number in line:    \
         \"   2: GMAT Sat.DryMass = abc;\"   ========================================",
        vec![2],
    )];
    assert_eq!(marked(&errors, script), vec![2]);
}

/// Engine output with two errors in one message: each `in line:` quote is marked.
#[test]
fn engine_message_with_two_line_quotes_marks_both_lines() {
    let script = "Create Spacecraft Sat;\nGMAT Sat.DisplayStateType = Nonsense;\nGMAT Sat.NoSuchField = 3;\n";
    let errors = [error(
        "**** ERROR **** SpaceObject Exception Thrown: Unknown state element representation: \
         Nonsense in line:    \"   2: GMAT Sat.DisplayStateType = Nonsense;\"  2: \
         /tmp/badfield.script: **** ERROR **** Interpreter Exception: The field name \
         \"NoSuchField\" on object \"Sat\" is not permitted in line:    \"   3: GMAT \
         Sat.NoSuchField = 3;\"   ========================================",
        vec![2, 3],
    )];
    assert_eq!(marked(&errors, script), vec![2, 3]);
}

/// Engine output whose quoted line text differs from the editor: no mark at all.
#[test]
fn engine_quoted_line_that_differs_from_the_editor_gets_no_mark() {
    let script = "Create Spacecraft Sat;\nGMAT Sat.DryMass = 10;\n";
    let errors = [error(
        "**** ERROR **** Interpreter Exception: The value of \"abc\" for field \"DryMass\" on \
         object \"Sat\" is not an allowed value. The allowed value is Real number in line:    \
         \"   2: GMAT Sat.DryMass = abc;\"   ========================================",
        vec![2],
    )];
    assert!(marked(&errors, script).is_empty());
}
