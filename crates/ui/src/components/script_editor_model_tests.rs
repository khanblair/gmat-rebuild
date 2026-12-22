//! Unit tests for the script editor model: edits, find, completion, problems.

use std::ops::Range;

use crate::components::script_editor_model::*;

fn sel(text: &str, from: &str) -> Range<usize> {
    let start = text.find(from).expect("marker present");
    start..start + from.len()
}

#[test]
fn line_offset_counts_from_one() {
    let text = "a\nbb\nccc";
    assert_eq!(line_offset(text, 1), Some(0));
    assert_eq!(line_offset(text, 2), Some(2));
    assert_eq!(line_offset(text, 3), Some(5));
    assert_eq!(line_offset(text, 4), None);
    assert_eq!(line_offset(text, 0), None);
}

#[test]
fn comment_then_uncomment_restores_the_text() {
    let text = "Create Spacecraft sat;\n  sat.Ex = 7000;\n";
    let selection = 0..text.len() - 1;
    let commented = toggle_comment(text, selection.clone()).expect("edit");
    assert_eq!(
        commented.replacement,
        "%Create Spacecraft sat;\n  %sat.Ex = 7000;"
    );
    let mut after = text.to_owned();
    after.replace_range(commented.range.clone(), &commented.replacement);
    let back = toggle_comment(&after, commented.selection_after()).expect("edit");
    assert_eq!(back.replacement, "Create Spacecraft sat;\n  sat.Ex = 7000;");
}

#[test]
fn comment_leaves_blank_lines_alone() {
    let text = "a\n\nb";
    let edit = toggle_comment(text, 0..text.len()).expect("edit");
    assert_eq!(edit.replacement, "%a\n\n%b");
}

#[test]
fn selection_ending_after_a_line_break_skips_the_next_line() {
    let text = "one\ntwo\n";
    let edit = toggle_comment(text, 0..4).expect("edit");
    assert_eq!(edit.range, 0..3);
    assert_eq!(edit.replacement, "%one");
}

#[test]
fn indent_and_outdent_round_trip() {
    let text = "BeginMissionSequence\nRun;";
    let selection = sel(text, text);
    let indented = change_indent(text, selection.clone(), false).expect("edit");
    assert_eq!(indented.replacement, "   BeginMissionSequence\n   Run;");
    let mut after = text.to_owned();
    after.replace_range(indented.range.clone(), &indented.replacement);
    let back = change_indent(&after, indented.selection_after(), true).expect("edit");
    assert_eq!(back.replacement, text);
}

#[test]
fn outdent_removes_at_most_one_step() {
    let text = "  x\n\ty";
    let edit = change_indent(text, 0..text.len(), true).expect("edit");
    assert_eq!(edit.replacement, "x\ny");
}

#[test]
fn find_wraps_and_respects_case() {
    let text = "Sat.Ex = 1\nsat.ex = 2\n";
    assert_eq!(find_next(text, "sat.ex", 0, true), Some(11..17));
    assert_eq!(find_next(text, "sat.ex", 0, false), Some(0..6));
    assert_eq!(find_next(text, "sat.ex", 1, false), Some(11..17));
    assert_eq!(find_next(text, "sat.ex", 12, false), Some(0..6));
    assert_eq!(find_next(text, "missing", 0, false), None);
    assert_eq!(find_next(text, "", 0, false), None);
}

#[test]
fn replace_all_counts_matches() {
    let (out, count) = replace_all("Sat sat SAT", "sat", "x", false);
    assert_eq!(out, "x x x");
    assert_eq!(count, 3);
    let (out, count) = replace_all("Sat sat", "sat", "x", true);
    assert_eq!(out, "Sat x");
    assert_eq!(count, 1);
}

#[test]
fn completion_offers_resource_types_after_create() {
    let source = CompletionSource::new(vec![
        "Spacecraft".to_owned(),
        "ImpulsiveBurn".to_owned(),
        "Propagator".to_owned(),
    ]);
    assert_eq!(source.items_for("Create Sp"), vec!["Spacecraft"]);
    assert_eq!(
        source.items_for("Create "),
        vec!["Spacecraft", "ImpulsiveBurn", "Propagator"]
    );
    assert!(source.items_for("Create").is_empty());
    assert!(source.items_for("Sp").is_empty());
}

#[test]
fn completion_offers_fields_after_a_dot_only_for_known_names() {
    let source = CompletionSource::new(Vec::new()).with_fields(
        "sat",
        vec!["Epoch".to_owned(), "Ex".to_owned(), "Ecc".to_owned()],
    );
    assert_eq!(
        source.items_for("  sat.E"),
        vec!["Epoch".to_owned(), "Ex".to_owned(), "Ecc".to_owned()]
    );
    assert!(source.items_for("other.E").is_empty());
    assert!(source.items_for("sat.Ex").is_empty());
}

#[test]
fn diagnostics_sorted_and_wrap() {
    let list = DiagnosticList::new(vec![
        ScriptDiagnostic {
            line: 9,
            severity: DiagnosticSeverity::Error,
            message: "b".into(),
        },
        ScriptDiagnostic {
            line: 2,
            severity: DiagnosticSeverity::Warning,
            message: "a".into(),
        },
    ]);
    assert_eq!(list.items()[0].line, 2);
    assert_eq!(list.next_after(0), Some(0));
    assert_eq!(list.next_after(2), Some(1));
    assert_eq!(list.next_after(9), Some(0));
    assert!(list.has_line(9));
    assert!(!list.has_line(3));
}

#[test]
fn read_only_blocks_editing_only() {
    assert!(ScriptSyncState::ReadOnly.blocks_editing());
    for state in ScriptSyncState::ALL
        .iter()
        .filter(|s| **s != ScriptSyncState::ReadOnly)
    {
        assert!(!state.blocks_editing(), "{state:?} allows editing");
    }
}
