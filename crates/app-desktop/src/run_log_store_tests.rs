//! Unit tests for the window-side log store: no line twice, and the bounds.

use app_core::run_log::{MAX_LOG_BYTES, MAX_LOG_LINES, RunMessage, RunMessages};
use ui::components::{EngineMessage, MessageLevel};

use crate::run_log_store::{RunLogStore, merge_logged_errors};

fn read_of(seqs: std::ops::RangeInclusive<u64>, text_len: usize) -> RunMessages {
    RunMessages {
        dropped: 0,
        messages: seqs
            .map(|seq| RunMessage {
                seq,
                text: format!("{seq:>0width$}", width = text_len),
                received: String::new(),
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

#[test]
fn an_error_row_takes_the_time_of_its_logged_line_and_is_shown_once() {
    let row = |level, text: &str, time: Option<&str>| EngineMessage {
        level,
        text: text.to_owned(),
        line: None,
        time: time.map(str::to_owned),
    };
    let mut shown = vec![
        row(MessageLevel::Error, "Hardware Exception: too full", None),
        row(
            MessageLevel::Error,
            "Command Exception: bad\n   \"  4: A;\"",
            None,
        ),
    ];
    let mut logged = vec![
        row(MessageLevel::Info, "Creating core engine", Some("07:00:01")),
        row(
            MessageLevel::Info,
            "Hardware Exception: too full",
            Some("07:00:02"),
        ),
        row(
            MessageLevel::Info,
            "1: a.script: Command Exception: bad",
            Some("07:00:03"),
        ),
    ];

    merge_logged_errors(&mut shown, &mut logged);

    assert_eq!(shown[0].time.as_deref(), Some("07:00:02"));
    assert_eq!(shown[1].time.as_deref(), Some("07:00:03"));
    // The whole error text is in the error row. A part of one stays in the log.
    let left: Vec<&str> = logged.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(
        left,
        [
            "Creating core engine",
            "1: a.script: Command Exception: bad"
        ]
    );
}
