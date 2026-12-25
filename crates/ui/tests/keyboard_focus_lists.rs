//! Keyboard window tests for the message list, tool call row, diff view and output tree.

mod common;

use common::*;
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext, base::Root, px, size};
use ui::components::{
    DiffContent, DiffView, EngineMessage, MessageFilter, MessageLevel, MessageList,
    MessageListState, MessageRun, OutputTree, OutputTreeState, RunOutcome, RunRecord, ToolCallItem,
    ToolCallRow, ToolCallState, compute_line_diff,
};

// ---------- Message list filters ----------

fn open_message_list(cx: &mut TestAppContext) -> (Entity<MessageList>, &mut VisualTestContext) {
    setup(cx);
    let run = MessageRun {
        id: "run-1".to_owned(),
        mission_name: "Mission".to_owned(),
        started_at: "2026-01-01T00:00:00Z".to_owned(),
        messages: vec![
            EngineMessage {
                level: MessageLevel::Error,
                text: "boom".to_owned(),
                line: None,
                time: None,
            },
            EngineMessage {
                level: MessageLevel::Info,
                text: "ok".to_owned(),
                line: None,
                time: None,
            },
        ],
    };
    let mut list: Option<Entity<MessageList>> = None;
    let (_, visual) = cx.add_window_view(|window, cx| {
        let entity = cx.new(|cx| MessageList::new(MessageListState::Filled(vec![run]), cx));
        list = Some(entity.clone());
        Root::new(entity, window, cx)
    });
    visual.simulate_resize(size(px(900.0), px(600.0)));
    settle(visual);
    (list.expect("list created"), visual)
}

#[gpui_kit::test]
fn message_filter_buttons_are_tab_stops(cx: &mut TestAppContext) {
    let (list, cx) = open_message_list(cx);
    let error = cx.update(|_, app| list.read(app).filter_focus(MessageFilter::Error).clone());
    assert!(tab_reaches(cx, &error), "Tab reaches the Errors filter");
    shift_tab_round_trip(cx, &error, true);
}

#[gpui_kit::test]
fn enter_on_message_filter_applies_it(cx: &mut TestAppContext) {
    let (list, cx) = open_message_list(cx);
    let error = cx.update(|_, app| list.read(app).filter_focus(MessageFilter::Error).clone());
    focus_on(cx, &error);
    press(cx, "enter");
    assert_eq!(
        cx.update(|_, app| list.read(app).filter()),
        MessageFilter::Error
    );

    let info = cx.update(|_, app| list.read(app).filter_focus(MessageFilter::Info).clone());
    focus_on(cx, &info);
    press(cx, "space");
    assert_eq!(
        cx.update(|_, app| list.read(app).filter()),
        MessageFilter::Info
    );
}

// ---------- Tool call row, diff view, output tree ----------

#[gpui_kit::test]
fn tool_call_row_is_a_tab_stop(cx: &mut TestAppContext) {
    let item = ToolCallItem {
        id: "tool-1".to_owned(),
        action: "Read".to_owned(),
        target: "mission.script".to_owned(),
        state: ToolCallState::Done,
        arguments: Vec::new(),
        detail: None,
        diff: DiffContent::None,
        expanded: false,
        undo: None,
    };
    let (row, cx) = open_in_root(cx, |_, cx| ToolCallRow::new(item, cx));
    let focus = cx.update(|_, app| row.read(app).focus_handle().clone());
    assert!(tab_reaches(cx, &focus), "Tab reaches the tool call row");
}

#[gpui_kit::test]
fn diff_view_is_a_tab_stop(cx: &mut TestAppContext) {
    let diff = compute_line_diff("a\nb\n", "a\nc\n");
    let (view, cx) = open_in_root(cx, |_, cx| DiffView::new("diff-test", diff, cx));
    let focus = cx.update(|_, app| view.read(app).focus_handle().clone());
    assert!(tab_reaches(cx, &focus), "Tab reaches the diff view");
}

#[gpui_kit::test]
fn output_tree_is_a_tab_stop(cx: &mut TestAppContext) {
    let run = RunRecord {
        id: "run-1".to_owned(),
        mission_name: "Mission".to_owned(),
        started_at: "2026-01-01T00:00:00Z".to_owned(),
        outcome: RunOutcome::Completed,
        reason: None,
        files: Vec::new(),
    };
    let state = OutputTreeState::Filled(vec![run]);
    let (tree, cx) = open_in_root(cx, |_, cx| OutputTree::new(state, cx));
    let focus = cx.update(|_, app| tree.read(app).focus_handle().clone());
    assert!(tab_reaches(cx, &focus), "Tab reaches the output tree");
}
