//! Unit tests for the table cursor keys.

use super::{PAGE_ROWS, row_after_key};

#[test]
fn arrow_keys_move_one_row_and_stop_at_the_ends() {
    assert_eq!(row_after_key("down", 0, 10), Some(1));
    assert_eq!(row_after_key("down", 9, 10), Some(9));
    assert_eq!(row_after_key("up", 5, 10), Some(4));
    assert_eq!(row_after_key("up", 0, 10), Some(0));
}

#[test]
fn page_keys_move_a_page_and_stop_at_the_ends() {
    assert_eq!(row_after_key("pagedown", 0, 100), Some(PAGE_ROWS));
    assert_eq!(row_after_key("pagedown", 90, 100), Some(99));
    assert_eq!(row_after_key("pageup", 50, 100), Some(50 - PAGE_ROWS));
    assert_eq!(row_after_key("pageup", 3, 100), Some(0));
}

#[test]
fn home_and_end_jump_to_the_first_and_last_row() {
    assert_eq!(row_after_key("home", 42, 100), Some(0));
    assert_eq!(row_after_key("end", 42, 100), Some(99));
    assert_eq!(row_after_key("home", 0, 0), Some(0));
    assert_eq!(row_after_key("end", 0, 0), Some(0));
}

#[test]
fn other_keys_are_not_handled() {
    assert_eq!(row_after_key("a", 0, 10), None);
    assert_eq!(row_after_key("enter", 0, 10), None);
}

#[test]
fn an_empty_table_keeps_row_zero() {
    assert_eq!(row_after_key("down", 0, 0), Some(0));
    assert_eq!(row_after_key("pagedown", 0, 0), Some(0));
}
