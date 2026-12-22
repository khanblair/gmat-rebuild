//! Unit tests for the window-side log store: no line twice, and the bounds.

use app_core::run_log::{MAX_LOG_BYTES, MAX_LOG_LINES, RunMessage, RunMessages};
use ui::components::MessageLevel;

use crate::run_log_store::RunLogStore;

fn read_of(seqs: std::ops::RangeInclusive<u64>, text_len: usize) -> RunMessages {
    RunMessages {
        dropped: 0,
        messages: seqs
            .map(|seq| RunMessage {
                seq,
                text: format!("{seq:>0width$}", width = text_len),
            })
            .collect(),
    }
}

#[test]
fn applying_an_overlapping_read_keeps_each_line_once() {
    let mut store = RunLogStore::new("run-1");
    assert!(store.apply(&read_of(1..=3, 4)));
    assert!(store.apply(&read_of(2..=4, 4)));
    assert_eq!(store.last_seq(), 4);

    let shown = store.engine_messages();
    assert_eq!(shown.len(), 4, "one row per line, no notice");
    assert!(shown.iter().all(|row| row.level == MessageLevel::Info));
}

#[test]
fn an_empty_read_changes_nothing() {
    let mut store = RunLogStore::new("run-1");
    assert!(!store.apply(&RunMessages::default()));
    assert!(!store.has_lines());
    assert!(store.engine_messages().is_empty());
}

#[test]
fn lines_past_the_count_bound_are_dropped_and_counted() {
    let mut store = RunLogStore::new("run-1");
    let total = MAX_LOG_LINES as u64 + 100;
    store.apply(&read_of(1..=total, 1));

    assert_eq!(store.last_seq(), total);
    let shown = store.engine_messages();
    assert_eq!(shown.len(), MAX_LOG_LINES + 1, "notice plus held lines");
    assert_eq!(shown[0].level, MessageLevel::Warning);
    assert!(shown[0].text.starts_with("100 earlier engine messages"));
}

#[test]
fn held_lines_stay_within_the_byte_bound() {
    let mut store = RunLogStore::new("run-1");
    store.apply(&read_of(1..=100, 4096));

    let shown = store.engine_messages();
    let held_bytes: usize = shown
        .iter()
        .filter(|row| row.level == MessageLevel::Info)
        .map(|row| row.text.len())
        .sum();
    assert!(held_bytes <= MAX_LOG_BYTES, "held {held_bytes} bytes");
    assert!(shown.len() < 101, "some lines must be dropped");
}

#[test]
fn a_gap_from_app_core_drops_is_counted() {
    // The window held 1..=5, then app-core kept only 101..=110.
    let mut store = RunLogStore::new("run-1");
    store.apply(&read_of(1..=5, 2));
    store.apply(&read_of(101..=110, 2));

    let shown = store.engine_messages();
    assert_eq!(shown[0].level, MessageLevel::Warning);
    assert!(shown[0].text.starts_with("95 earlier engine messages"));
    assert_eq!(shown.len(), 1 + 15);
}
