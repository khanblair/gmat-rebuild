//! Message list tests: the filter shows one kind, counts match the rows,
//! a one-line row is 20 px high, and the filter segments fit their bar.

mod common;

use common::*;
use gpui_kit::{
    AppContext as _, TestAppContext, VisualTestContext, base::Root, px, size,
    test::TestWindowExt as _,
};
use ui::{
    components::{
        EngineMessage, MESSAGE_WRAP_COLS, MessageFilter, MessageLevel, MessageList, MessageListRow,
        MessageListState, MessageRun, flatten_message_rows,
    },
    tokens::CONTROL_HEIGHT,
};

fn msg(level: MessageLevel, text: &str) -> EngineMessage {
    EngineMessage {
        level,
        text: text.to_owned(),
        line: None,
        time: None,
    }
}

fn sample_runs() -> Vec<MessageRun> {
    vec![
        MessageRun {
            id: "run-1".to_owned(),
            mission_name: "Alpha.script".to_owned(),
            started_at: "2026-12-22T09:00:00Z".to_owned(),
            messages: vec![
                msg(MessageLevel::Error, "Cannot find Sat"),
                msg(MessageLevel::Warning, "Targeter off by 120 km"),
                msg(MessageLevel::Info, "Loaded spacecraft"),
                msg(MessageLevel::Info, "Mission completed"),
            ],
        },
        MessageRun {
            id: "run-2".to_owned(),
            mission_name: "Beta.script".to_owned(),
            started_at: "2026-12-22T12:00:00Z".to_owned(),
            messages: vec![
                msg(MessageLevel::Warning, "Slow to converge"),
                msg(MessageLevel::Error, "First line\nsecond line"),
            ],
        },
    ]
}

fn message_rows(rows: &[MessageListRow]) -> Vec<&MessageListRow> {
    rows.iter().filter(|row| row.is_message()).collect()
}

fn has_line_break(row: &MessageListRow) -> bool {
    matches!(row, MessageListRow::Message { text, .. } if text.contains('\n'))
}

#[test]
fn filter_shows_only_the_picked_kind() {
    for filter in [
        MessageFilter::Error,
        MessageFilter::Warning,
        MessageFilter::Info,
    ] {
        let flat = flatten_message_rows(&sample_runs(), filter, MESSAGE_WRAP_COLS);
        let rows = message_rows(&flat.rows);
        assert!(!rows.is_empty(), "{filter:?} has rows");
        for row in rows {
            let MessageListRow::Message { level, .. } = row else {
                panic!("message_rows returned a run header");
            };
            assert!(filter.matches(*level), "{filter:?} shows {level:?}");
        }
    }
}

#[test]
fn counts_match_the_rows_for_every_filter() {
    let runs = sample_runs();
    for filter in MessageFilter::ALL.iter().copied() {
        let flat = flatten_message_rows(&runs, filter, MESSAGE_WRAP_COLS);
        assert_eq!(
            message_rows(&flat.rows).len(),
            flat.total_counts.for_filter(filter),
            "{filter:?}"
        );
    }
}

#[test]
fn one_line_row_is_24_px_and_each_extra_line_adds_16() {
    let flat = flatten_message_rows(&sample_runs(), MessageFilter::All, MESSAGE_WRAP_COLS);
    let rows = message_rows(&flat.rows);
    let one_line = rows
        .iter()
        .find(|row| !has_line_break(row))
        .expect("one-line message present");
    assert_eq!(one_line.height_px(), 24.0);
    let two_lines = rows
        .iter()
        .find(|row| has_line_break(row))
        .expect("two-line message present");
    assert_eq!(two_lines.height_px(), 40.0);
}

fn open_list(cx: &mut TestAppContext) -> &mut VisualTestContext {
    setup(cx);
    let (_, visual) = cx.add_window_view(|window, cx| {
        let entity = cx.new(|cx| MessageList::new(MessageListState::Filled(sample_runs()), cx));
        Root::new(entity, window, cx)
    });
    visual.simulate_resize(size(px(900.0), px(600.0)));
    settle(visual);
    visual
}

#[gpui_kit::test]
fn one_line_row_is_24_px_on_screen(cx: &mut TestAppContext) {
    let cx = open_list(cx);
    cx.update(|window, _| {
        // Newest run first: row 0 is its header, row 1 its two-line error,
        // row 2 its one-line warning.
        let row = window.find("message-row-2").bounds();
        assert_eq!(row.size.height, px(24.0));
    });
}

#[gpui_kit::test]
fn filter_segments_fit_inside_the_filter_bar(cx: &mut TestAppContext) {
    let cx = open_list(cx);
    cx.update(|window, _| {
        let bar = window.find("messages-filter-bar").bounds();
        let segments = window.find("messages-filter-segments").bounds();
        assert!(segments.size.height <= px(CONTROL_HEIGHT));
        let center = segments.center();
        assert!(center.y >= bar.top() && center.y <= bar.bottom());
        assert!(segments.right() <= bar.right());
    });
}
