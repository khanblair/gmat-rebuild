//! Unit tests for the pure helpers of `summary_ops`: the matching of tree rows to summary entries,
//! the text for each case, the script check, the plain messages for the run registry's errors and
//! the coordinate system list.

use app_core::actions::ActionError;
use app_core::run_registry::RunRegistryError;
use ui::components::{CommandSummaryState, MessageRun};

use crate::resource_ops::ResourceRecord;
use crate::summary_ops::{
    BY_COMMAND_NOTE, DEFAULT_COORDINATE_SYSTEM, HOST_CLOSED, LIST_CUT, NESTED, NOT_IN_RUN,
    STILL_RUNNING, SummaryAnswer, SummaryEntry, TEXT_CUT, coordinate_systems, match_rows,
    newest_run_id, script_changed, state_for, summary_error,
};

fn entry(index: usize, command_type: &str, summary: &str) -> SummaryEntry {
    SummaryEntry {
        index,
        command_type: command_type.to_string(),
        summary: summary.to_string(),
        truncated: false,
    }
}

fn answer(entries: Vec<SummaryEntry>) -> SummaryAnswer {
    SummaryAnswer {
        run_id: "run-1".to_string(),
        mission: "missions/a.script".to_string(),
        script_sha256: "abc".to_string(),
        coordinate_system: DEFAULT_COORDINATE_SYSTEM.to_string(),
        list_truncated: false,
        entries,
    }
}

fn kinds(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

/// The sequence GMAT reports for a mission that starts with a `BeginMissionSequence`.
fn sample_entries() -> Vec<SummaryEntry> {
    vec![
        entry(0, "BeginMissionSequence", "start"),
        entry(1, "Propagate", "after P1"),
        entry(2, "Propagate", "after P2"),
    ]
}

fn filled(state: CommandSummaryState) -> String {
    match state {
        CommandSummaryState::Filled(text) => text,
        other => panic!("expected filled text, got {other:?}"),
    }
}

#[test]
fn rows_match_entries_of_the_same_type_in_order() {
    let found = match_rows(&kinds(&["Propagate", "Propagate"]), &sample_entries());
    assert_eq!(found, Some(vec![1, 2]));
}

#[test]
fn a_row_with_no_entry_left_cannot_be_matched() {
    let found = match_rows(&kinds(&["Propagate", "Maneuver"]), &sample_entries());
    assert_eq!(found, None);
}

#[test]
fn rows_out_of_summary_order_cannot_be_matched() {
    let entries = vec![entry(0, "Propagate", "a"), entry(1, "Maneuver", "b")];
    let found = match_rows(&kinds(&["Maneuver", "Propagate"]), &entries);
    assert_eq!(found, None);
}

#[test]
fn a_row_matches_its_own_summary_text() {
    let rows = kinds(&["Propagate", "Propagate"]);
    let state = state_for(&answer(sample_entries()), &rows, &[1], false);
    assert_eq!(filled(state), "after P2");
}

#[test]
fn a_changed_script_shows_the_list_by_command_even_when_rows_match() {
    let rows = kinds(&["Propagate", "Propagate"]);
    let text = filled(state_for(&answer(sample_entries()), &rows, &[1], true));
    assert!(text.starts_with(BY_COMMAND_NOTE));
    assert!(text.contains("Command 2 (Propagate)\nafter P2"));
}

#[test]
fn a_nested_command_says_it_has_no_summary() {
    let state = state_for(
        &answer(sample_entries()),
        &kinds(&["Propagate"]),
        &[0, 2],
        false,
    );
    assert_eq!(state, CommandSummaryState::Error(NESTED.to_string()));
}

#[test]
fn a_row_the_run_did_not_have_says_so() {
    let rows = kinds(&["Propagate", "Propagate"]);
    let state = state_for(&answer(sample_entries()), &rows, &[5], false);
    assert_eq!(state, CommandSummaryState::Error(NOT_IN_RUN.to_string()));
}

#[test]
fn unmatched_rows_show_the_list_by_command_with_the_last_run_note() {
    let state = state_for(
        &answer(sample_entries()),
        &kinds(&["Maneuver"]),
        &[0],
        false,
    );
    let text = filled(state);
    assert!(text.starts_with(BY_COMMAND_NOTE));
    assert!(text.contains("Command 1 (Propagate)\nafter P1"));
    assert!(text.contains("Command 2 (Propagate)\nafter P2"));
}

#[test]
fn a_cut_command_text_is_marked_as_cut() {
    let mut cut = entry(1, "Propagate", "long text");
    cut.truncated = true;
    let entries = vec![entry(0, "BeginMissionSequence", "start"), cut];
    let text = filled(state_for(
        &answer(entries),
        &kinds(&["Propagate"]),
        &[0],
        false,
    ));
    assert!(text.starts_with("long text"));
    assert!(text.ends_with(TEXT_CUT));
}

#[test]
fn a_cut_list_is_marked_as_cut() {
    let mut cut_answer = answer(sample_entries());
    cut_answer.list_truncated = true;
    let rows = kinds(&["Propagate", "Propagate"]);
    let text = filled(state_for(&cut_answer, &rows, &[0], false));
    assert!(text.ends_with(LIST_CUT));
}

#[test]
fn no_selected_command_shows_the_empty_state() {
    let state = state_for(
        &answer(sample_entries()),
        &kinds(&["Propagate"]),
        &[],
        false,
    );
    assert_eq!(state, CommandSummaryState::Empty);
}

#[test]
fn the_script_counts_as_changed_when_the_editor_or_the_mission_differ() {
    let saved = answer(sample_entries());
    assert!(!script_changed(&saved, Some("missions/a.script"), true));
    assert!(script_changed(&saved, Some("missions/a.script"), false));
    assert!(script_changed(&saved, Some("missions/b.script"), true));
    assert!(script_changed(&saved, None, true));
}

#[test]
fn a_run_that_is_still_going_has_a_plain_message() {
    let err = ActionError::Run(Box::new(RunRegistryError::SummaryNotReady {
        id: "run-1".to_string(),
    }));
    assert_eq!(summary_error(&err), STILL_RUNNING);
}

#[test]
fn a_closed_host_asks_for_a_new_run() {
    let err = ActionError::Run(Box::new(RunRegistryError::SummaryHostGone {
        id: "run-1".to_string(),
    }));
    assert_eq!(summary_error(&err), HOST_CLOSED);
}

#[test]
fn other_errors_keep_their_own_text() {
    let err = ActionError::Run(Box::new(RunRegistryError::SlotLimit));
    assert!(summary_error(&err).starts_with("The command summary could not be read."));
}

#[test]
fn the_newest_run_is_the_one_with_the_latest_start() {
    let run = |id: &str, started_at: &str| MessageRun {
        id: id.to_string(),
        mission_name: "Mission".to_string(),
        started_at: started_at.to_string(),
        messages: Vec::new(),
    };
    let runs = vec![
        run("older", "2026-12-22T10:00:00Z"),
        run("newer", "2026-12-23T09:00:00Z"),
    ];
    assert_eq!(newest_run_id(&runs), Some("newer".to_string()));
    assert_eq!(newest_run_id(&[]), None);
}

#[test]
fn coordinate_systems_start_with_the_default_and_add_each_mission_system_once() {
    let record = |name: &str, type_name: &str| ResourceRecord {
        name: name.to_string(),
        type_name: type_name.to_string(),
        include: None,
    };
    let records = vec![
        record("Sat", "Spacecraft"),
        record("MoonFixed", "CoordinateSystem"),
        record("MoonFixed", "CoordinateSystem"),
        record("EarthMJ2000Eq", "CoordinateSystem"),
    ];
    assert_eq!(
        coordinate_systems(&records),
        vec![
            DEFAULT_COORDINATE_SYSTEM.to_string(),
            "MoonFixed".to_string()
        ]
    );
}
