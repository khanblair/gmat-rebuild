//! Tests of the summary tab's title in `summary_book.rs`.

use super::*;

#[test]
fn the_summary_tab_title_uses_the_command_name() {
    assert_eq!(
        summary_title(Some(("Propagate", Some("Orbit")))),
        "Summary: Orbit"
    );
}

#[test]
fn the_summary_tab_title_uses_the_type_when_the_command_has_no_name() {
    assert_eq!(
        summary_title(Some(("Propagate", None))),
        "Summary: Propagate"
    );
}

#[test]
fn an_empty_command_name_counts_as_no_name() {
    assert_eq!(
        summary_title(Some(("Propagate", Some("")))),
        "Summary: Propagate"
    );
}

#[test]
fn the_summary_tab_title_without_a_command_is_plain() {
    assert_eq!(summary_title(None), "Summary");
}
