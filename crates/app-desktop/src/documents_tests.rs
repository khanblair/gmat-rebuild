//! Tests of the document tab model in `documents.rs`.

use super::*;

fn keys(documents: &Documents) -> Vec<&str> {
    documents
        .tabs()
        .iter()
        .map(|tab| tab.key.as_str())
        .collect()
}

fn focused_key(documents: &Documents) -> Option<&str> {
    documents.focused().map(|tab| tab.key.as_str())
}

#[test]
fn open_appends_and_focuses() {
    let mut docs = Documents::new();
    docs.open(DocKind::Script, "a.py", "a.py");
    docs.open(DocKind::Plot, "orbit", "Orbit");
    assert_eq!(keys(&docs), ["a.py", "orbit"]);
    assert_eq!(focused_key(&docs), Some("orbit"));
}

#[test]
fn opening_an_open_tab_only_focuses_it() {
    let mut docs = Documents::new();
    docs.open(DocKind::Script, "a.py", "a.py");
    docs.open(DocKind::Report, "r", "Report");
    docs.open(DocKind::Script, "a.py", "Renamed");
    assert_eq!(keys(&docs), ["a.py", "r"]);
    assert_eq!(focused_key(&docs), Some("a.py"));
    assert_eq!(docs.tabs()[0].title, "a.py");
}

#[test]
fn closing_focused_tab_focuses_right_neighbour() {
    let mut docs = Documents::new();
    docs.open(DocKind::Script, "a", "a");
    docs.open(DocKind::Script, "b", "b");
    docs.open(DocKind::Script, "c", "c");
    assert!(docs.focus(DocKind::Script, "b"));
    assert_eq!(docs.close(DocKind::Script, "b"), CloseOutcome::Closed);
    assert_eq!(focused_key(&docs), Some("c"));
}

#[test]
fn closing_last_tab_focuses_left_neighbour() {
    let mut docs = Documents::new();
    docs.open(DocKind::Script, "a", "a");
    docs.open(DocKind::Script, "b", "b");
    assert_eq!(docs.close(DocKind::Script, "b"), CloseOutcome::Closed);
    assert_eq!(focused_key(&docs), Some("a"));
}

#[test]
fn closing_the_only_tab_leaves_no_focus() {
    let mut docs = Documents::new();
    docs.open(DocKind::Script, "a", "a");
    assert_eq!(docs.close(DocKind::Script, "a"), CloseOutcome::Closed);
    assert!(docs.tabs().is_empty());
    assert!(docs.focused().is_none());
}

#[test]
fn closing_another_tab_keeps_focus_on_same_tab() {
    let mut docs = Documents::new();
    docs.open(DocKind::Script, "a", "a");
    docs.open(DocKind::Script, "b", "b");
    docs.open(DocKind::Script, "c", "c");
    assert_eq!(docs.close(DocKind::Script, "a"), CloseOutcome::Closed);
    assert_eq!(focused_key(&docs), Some("c"));
}

#[test]
fn unsaved_tab_needs_confirmation_then_closes_anyway() {
    let mut docs = Documents::new();
    docs.open(DocKind::Script, "a", "a");
    assert!(docs.set_unsaved(DocKind::Script, "a", true));
    assert_eq!(
        docs.close(DocKind::Script, "a"),
        CloseOutcome::NeedsConfirmation
    );
    assert_eq!(keys(&docs), ["a"]);
    assert!(docs.close_anyway(DocKind::Script, "a"));
    assert!(docs.tabs().is_empty());
}

#[test]
fn closing_a_tab_that_is_not_open_says_so() {
    let mut docs = Documents::new();
    assert_eq!(docs.close(DocKind::Plot, "x"), CloseOutcome::NotOpen);
    assert!(!docs.close_anyway(DocKind::Plot, "x"));
    assert!(!docs.focus(DocKind::Plot, "x"));
    assert!(!docs.set_unsaved(DocKind::Plot, "x", true));
}

#[test]
fn reopening_after_close_adds_at_the_end() {
    let mut docs = Documents::new();
    docs.open(DocKind::Script, "a", "a");
    docs.open(DocKind::Script, "b", "b");
    docs.close(DocKind::Script, "a");
    docs.open(DocKind::Script, "a", "a");
    assert_eq!(keys(&docs), ["b", "a"]);
    assert_eq!(focused_key(&docs), Some("a"));
}

#[test]
fn same_title_with_different_keys_are_two_tabs() {
    let mut docs = Documents::new();
    docs.open(DocKind::Resource, "spacecraft/A", "Spacecraft");
    docs.open(DocKind::Resource, "spacecraft/B", "Spacecraft");
    assert_eq!(docs.tabs().len(), 2);
    assert_eq!(
        docs.close(DocKind::Resource, "spacecraft/A"),
        CloseOutcome::Closed
    );
    assert_eq!(docs.tabs()[0].key, "spacecraft/B");
}

#[test]
fn same_key_with_different_kinds_are_two_tabs() {
    let mut docs = Documents::new();
    docs.open(DocKind::Plot, "run1", "Run 1");
    docs.open(DocKind::Report, "run1", "Run 1");
    assert_eq!(docs.tabs().len(), 2);
}

#[test]
fn rename_changes_key_and_title() {
    let mut docs = Documents::new();
    docs.open(DocKind::Resource, "Sat", "Sat");
    assert!(docs.rename(DocKind::Resource, "Sat", "Sat2", "Satellite 2"));
    assert_eq!(docs.position(DocKind::Resource, "Sat"), None);
    assert_eq!(docs.tabs()[0].key, "Sat2");
    assert_eq!(docs.tabs()[0].title, "Satellite 2");
}

#[test]
fn rename_onto_an_open_key_is_refused() {
    let mut docs = Documents::new();
    docs.open(DocKind::Resource, "A", "A");
    docs.open(DocKind::Resource, "B", "B");
    assert!(!docs.rename(DocKind::Resource, "A", "B", "B"));
    assert!(!docs.rename(DocKind::Resource, "Z", "Y", "Y"));
    assert_eq!(keys(&docs), ["A", "B"]);
}

#[test]
fn remove_drops_tab_and_moves_focus() {
    let mut docs = Documents::new();
    docs.open(DocKind::Resource, "A", "A");
    docs.open(DocKind::Resource, "B", "B");
    docs.set_unsaved(DocKind::Resource, "A", true);
    assert!(docs.remove(DocKind::Resource, "A"));
    assert_eq!(keys(&docs), ["B"]);
    assert_eq!(focused_key(&docs), Some("B"));
    assert!(!docs.remove(DocKind::Resource, "A"));
}

#[test]
fn scripts_and_forms_left_results_right_from_1600() {
    let mut docs = Documents::new();
    docs.open(DocKind::Script, "s", "s");
    docs.open(DocKind::Resource, "r", "r");
    docs.open(DocKind::Command, "c", "c");
    docs.open(DocKind::Plot, "p", "p");
    docs.open(DocKind::Report, "rep", "rep");
    assert_eq!(docs.tabs_in_group(Group::Left, 1600.0), [0, 1]);
    assert_eq!(docs.tabs_in_group(Group::Right, 1600.0), [2, 3, 4]);
}

#[test]
fn below_1600_there_is_one_group() {
    let mut docs = Documents::new();
    docs.open(DocKind::Script, "s", "s");
    docs.open(DocKind::Plot, "p", "p");
    assert!(!Documents::is_wide(1599.9));
    assert_eq!(docs.tabs_in_group(Group::Left, 1599.9), [0, 1]);
    assert!(docs.tabs_in_group(Group::Right, 1599.9).is_empty());
}

#[test]
fn resizing_keeps_every_tab_and_focus() {
    let mut docs = Documents::new();
    docs.open(DocKind::Script, "s", "s");
    docs.open(DocKind::Plot, "p", "p");
    docs.focus(DocKind::Script, "s");
    let before = docs.clone();
    let _ = docs.tabs_in_group(Group::Right, 1200.0);
    let _ = docs.tabs_in_group(Group::Right, 1800.0);
    assert_eq!(docs, before);
    assert_eq!(focused_key(&docs), Some("s"));
}

#[test]
fn a_preview_is_replaced_by_the_next_preview() {
    let mut docs = Documents::new();
    docs.open(DocKind::Script, "s", "s");
    docs.open_preview(DocKind::Resource, "A", "A");
    docs.open_preview(DocKind::Resource, "B", "B");
    docs.open_preview(DocKind::Resource, "C", "C");
    assert_eq!(keys(&docs), ["s", "C"]);
    assert!(docs.tabs()[1].preview);
    assert_eq!(focused_key(&docs), Some("C"));
}

#[test]
fn a_kept_tab_stays_when_the_next_preview_opens() {
    let mut docs = Documents::new();
    docs.open_preview(DocKind::Resource, "A", "A");
    assert!(docs.keep(DocKind::Resource, "A"));
    docs.open_preview(DocKind::Resource, "B", "B");
    assert_eq!(keys(&docs), ["A", "B"]);
    assert!(!docs.tabs()[0].preview);
    assert!(docs.tabs()[1].preview);
}

#[test]
fn a_dirty_preview_is_not_replaced() {
    let mut docs = Documents::new();
    docs.open_preview(DocKind::Resource, "A", "A");
    docs.set_unsaved(DocKind::Resource, "A", true);
    docs.open_preview(DocKind::Resource, "B", "B");
    assert_eq!(keys(&docs), ["A", "B"]);
}

#[test]
fn opening_a_preview_for_an_open_tab_only_focuses_it() {
    let mut docs = Documents::new();
    docs.open(DocKind::Resource, "A", "A");
    docs.open_preview(DocKind::Resource, "B", "B");
    docs.open_preview(DocKind::Resource, "A", "A");
    assert_eq!(keys(&docs), ["A", "B"]);
    assert_eq!(focused_key(&docs), Some("A"));
    assert!(!docs.tabs()[0].preview);
}

#[test]
fn keep_on_a_tab_that_is_not_open_says_so() {
    let mut docs = Documents::new();
    assert!(!docs.keep(DocKind::Resource, "A"));
}

#[test]
fn a_renamed_tab_keeps_its_preview_flag() {
    let mut docs = Documents::new();
    docs.open_preview(DocKind::Resource, "Sat", "Sat");
    assert!(docs.rename(DocKind::Resource, "Sat", "Sat2", "Sat2"));
    assert!(docs.tabs()[0].preview);
}

#[test]
fn step_moves_focus_through_open_tabs_and_wraps() {
    let mut docs = Documents::new();
    docs.open(DocKind::Script, "a", "a");
    docs.open(DocKind::Plot, "p", "Plot");
    docs.open(DocKind::Report, "r", "Report");
    docs.focus(DocKind::Script, "a");
    let next = |docs: &mut Documents, forward| {
        let (kind, key) = docs.neighbour(forward).expect("a tab");
        docs.focus(kind, &key);
    };
    next(&mut docs, true);
    assert_eq!(focused_key(&docs), Some("p"));
    next(&mut docs, false);
    next(&mut docs, false);
    assert_eq!(focused_key(&docs), Some("r"));
    next(&mut docs, true);
    assert_eq!(focused_key(&docs), Some("a"));
}

#[test]
fn no_tabs_have_no_neighbour() {
    assert!(Documents::new().neighbour(true).is_none());
}

#[test]
fn the_plot_tab_is_offered_once_for_each_set_of_plots() {
    let mut docs = Documents::new();
    docs.open(DocKind::Script, "a", "a");
    assert!(!docs.offer_plot("p", false));
    assert!(docs.offer_plot("p", true));
    assert_eq!(focused_key(&docs), Some("a"));
    docs.remove(DocKind::Plot, "p");
    assert!(!docs.offer_plot("p", true), "a closed tab stays closed");
    assert!(!docs.offer_plot("p", false));
    assert!(docs.offer_plot("p", true));
}

#[test]
fn drop_kinds_removes_every_tab_of_those_kinds() {
    let mut docs = Documents::new();
    docs.open(DocKind::Script, "s", "s");
    docs.open_preview(DocKind::Resource, "R", "R");
    docs.open(DocKind::Plot, "p", "Plot");
    docs.open(DocKind::Report, "r", "Report");
    docs.drop_kinds(&[DocKind::Resource, DocKind::Plot, DocKind::Report]);
    assert_eq!(keys(&docs), ["s"]);
    assert_eq!(focused_key(&docs), Some("s"));
}

#[test]
fn dropping_the_focused_kind_moves_focus_to_a_remaining_tab() {
    let mut docs = Documents::new();
    docs.open(DocKind::Script, "s", "s");
    docs.open(DocKind::Plot, "p", "Plot");
    docs.drop_kinds(&[DocKind::Plot]);
    assert_eq!(focused_key(&docs), Some("s"));
}

#[test]
fn at_1600_the_right_group_remembers_its_own_tab() {
    let mut docs = Documents::new();
    docs.open(DocKind::Script, "s", "s");
    docs.open(DocKind::Plot, "p", "Plot");
    docs.open(DocKind::Report, "r", "Report");
    docs.focus(DocKind::Plot, "p");
    docs.focus(DocKind::Script, "s");
    let right = docs.group_selected(Group::Right, 1600.0).unwrap();
    assert_eq!(docs.tabs()[right].key, "p");
    let left = docs.group_selected(Group::Left, 1600.0).unwrap();
    assert_eq!(docs.tabs()[left].key, "s");
}

#[test]
fn at_1600_a_focused_right_tab_shows_in_the_right_group() {
    let mut docs = Documents::new();
    docs.open(DocKind::Script, "s", "s");
    docs.open(DocKind::Report, "r", "Report");
    assert_eq!(docs.group_selected(Group::Right, 1600.0), Some(1));
    assert_eq!(docs.group_selected(Group::Left, 1600.0), Some(0));
}

#[test]
fn below_1600_the_one_group_shows_the_focused_tab_only() {
    let mut docs = Documents::new();
    docs.open(DocKind::Script, "s", "s");
    docs.open(DocKind::Plot, "p", "Plot");
    assert_eq!(docs.group_selected(Group::Left, 960.0), Some(1));
    assert_eq!(docs.group_selected(Group::Right, 960.0), None);
}

#[test]
fn a_remembered_group_tab_that_closed_falls_back_to_the_first_in_group() {
    let mut docs = Documents::new();
    docs.open(DocKind::Plot, "p1", "Plot");
    docs.open(DocKind::Report, "r", "Report");
    docs.open(DocKind::Plot, "p2", "Plot");
    docs.focus(DocKind::Plot, "p2");
    docs.focus(DocKind::Report, "r");
    assert_eq!(docs.close(DocKind::Plot, "p2"), CloseOutcome::Closed);
    let right = docs.group_selected(Group::Right, 1600.0).unwrap();
    assert_eq!(docs.tabs()[right].key, "r");
    docs.focus(DocKind::Plot, "p1");
    docs.focus(DocKind::Report, "r");
    docs.remove(DocKind::Report, "r");
    let right = docs.group_selected(Group::Right, 1600.0).unwrap();
    assert_eq!(docs.tabs()[right].key, "p1");
}

#[test]
fn a_summary_tab_is_retitled_and_keeps_its_place_and_focus() {
    let mut docs = Documents::new();
    docs.open(DocKind::Script, "s", "s");
    docs.open(DocKind::Command, "summary", "Summary: Propagate");
    docs.open(DocKind::Plot, "p", "Plot");
    assert!(docs.set_title(DocKind::Command, "summary", "Summary: Maneuver"));
    assert_eq!(docs.tabs()[1].key, "summary");
    assert_eq!(docs.tabs()[1].title, "Summary: Maneuver");
    assert_eq!(focused_key(&docs), Some("p"));
    assert!(!docs.set_title(DocKind::Command, "other", "Summary: x"));
}

#[test]
fn a_summary_tab_opened_again_is_focused_not_duplicated() {
    let mut docs = Documents::new();
    docs.open(DocKind::Script, "s", "s");
    docs.open(DocKind::Command, "summary", "Summary");
    docs.focus(DocKind::Script, "s");
    docs.open(DocKind::Command, "summary", "Summary");
    assert_eq!(keys(&docs), ["s", "summary"]);
    assert_eq!(focused_key(&docs), Some("summary"));
}

#[test]
fn a_summary_tab_sits_in_the_right_group_from_1600() {
    let mut docs = Documents::new();
    docs.open(DocKind::Script, "s", "s");
    docs.open(DocKind::Command, "summary", "Summary");
    assert_eq!(docs.tabs_in_group(Group::Right, 1600.0), [1]);
    assert_eq!(docs.tabs_in_group(Group::Left, 1600.0), [0]);
}
