//! Window tests that Enter and Space act once on controls that also take a click. gpui
//! sends a click to a focused element on Enter and Space, so a control with its own key
//! handler acts twice. These tests send the full key press (down, then up), because
//! `simulate_keystrokes` sends only key down and never gives gpui's click.

mod common;

use std::{cell::RefCell, rc::Rc};

use common::*;
use gpui_kit::{
    Entity, EventEmitter, Subscription, TestAppContext, VisualTestContext, test::TestWindowExt as _,
};
use ui::components::{
    ApprovalCard, ApprovalCardEvent, ApprovalDecision, ApprovalRequest, ApprovalState, DiffContent,
    EngineMessage, MessageLevel, MessageList, MessageListEvent, MessageListState, MessageRun,
    ModeMenu, ModeMenuEvent, OutputTree, OutputTreeEvent, OutputTreeState, PermissionMode,
    RiskClass, RunOutcome, RunOutputFile, RunOutputFileKind, RunRecord, ToolCallItem, ToolCallRow,
    ToolCallRowEvent, ToolCallState,
};

type Events<E> = Rc<RefCell<Vec<E>>>;

/// Records every event that `entity` emits. Keep the subscription alive while recording.
fn record<T, E>(cx: &mut VisualTestContext, entity: &Entity<T>) -> (Events<E>, Subscription)
where
    T: EventEmitter<E> + 'static,
    E: Clone + 'static,
{
    let events: Events<E> = Rc::default();
    let captured = events.clone();
    let sub = cx.update(|_, app| {
        app.subscribe(entity, move |_, event: &E, _| {
            captured.borrow_mut().push(event.clone());
        })
    });
    (events, sub)
}

// ---------- Tool call row: the header toggles once per press ----------

fn tool_call_item() -> ToolCallItem {
    ToolCallItem {
        id: "tool-1".to_owned(),
        action: "Read".to_owned(),
        target: "mission.script".to_owned(),
        state: ToolCallState::Done,
        arguments: Vec::new(),
        detail: None,
        diff: DiffContent::None,
        expanded: false,
        undo: None,
    }
}

#[gpui_kit::test]
fn tool_call_header_enter_toggles_once(cx: &mut TestAppContext) {
    let (row, cx) = open_in_root(cx, |_, cx| ToolCallRow::new(tool_call_item(), cx));
    let (events, _sub) = record::<_, ToolCallRowEvent>(cx, &row);
    let focus = cx.update(|_, app| row.read(app).focus_handle().clone());
    focus_on(cx, &focus);

    press(cx, "enter");
    assert!(cx.update(|_, app| row.read(app).is_expanded()));
    assert_eq!(events.borrow().len(), 1, "one Enter emits one toggle");

    press(cx, "enter");
    assert!(!cx.update(|_, app| row.read(app).is_expanded()));
    assert_eq!(events.borrow().len(), 2);
}

#[gpui_kit::test]
fn tool_call_header_space_toggles_once(cx: &mut TestAppContext) {
    let (row, cx) = open_in_root(cx, |_, cx| ToolCallRow::new(tool_call_item(), cx));
    let (events, _sub) = record::<_, ToolCallRowEvent>(cx, &row);
    let focus = cx.update(|_, app| row.read(app).focus_handle().clone());
    focus_on(cx, &focus);

    press(cx, "space");
    assert!(cx.update(|_, app| row.read(app).is_expanded()));
    assert_eq!(events.borrow().len(), 1, "one Space emits one toggle");
}

// ---------- Permission mode menu ----------

#[gpui_kit::test]
fn mode_menu_trigger_enter_opens_once_and_space_reopens(cx: &mut TestAppContext) {
    let (menu, cx) = open_in_root(cx, |_, cx| ModeMenu::new(PermissionMode::Ask, cx));
    let trigger = cx.update(|_, app| menu.read(app).trigger_focus().clone());
    focus_on(cx, &trigger);

    press(cx, "enter");
    assert!(
        cx.update(|_, app| menu.read(app).is_open()),
        "Enter opens the menu"
    );

    press(cx, "escape");
    assert!(
        !cx.update(|_, app| menu.read(app).is_open()),
        "Escape closes it"
    );
    focus_on(cx, &trigger);

    press(cx, "space");
    assert!(
        cx.update(|_, app| menu.read(app).is_open()),
        "Space opens the menu"
    );
}

#[gpui_kit::test]
fn mode_menu_enter_on_an_option_selects_it_once(cx: &mut TestAppContext) {
    let (menu, cx) = open_in_root(cx, |_, cx| ModeMenu::new(PermissionMode::Ask, cx));
    let (events, _sub) = record::<_, ModeMenuEvent>(cx, &menu);
    let trigger = cx.update(|_, app| menu.read(app).trigger_focus().clone());
    focus_on(cx, &trigger);
    press(cx, "enter");
    press(cx, "down");
    press(cx, "enter");

    let expected = PermissionMode::ALL[PermissionMode::Ask.index() + 1];
    assert_eq!(cx.update(|_, app| menu.read(app).mode()), expected);
    assert_eq!(*events.borrow(), vec![ModeMenuEvent::Changed(expected)]);
    assert!(!cx.update(|_, app| menu.read(app).is_open()));
}

// ---------- Output tree: each press activates the row once ----------

fn output_tree_state() -> OutputTreeState {
    OutputTreeState::Filled(vec![RunRecord {
        id: "run-1".to_owned(),
        mission_name: "Mission".to_owned(),
        started_at: "2026-01-01T00:00:00Z".to_owned(),
        outcome: RunOutcome::Completed,
        reason: None,
        files: Vec::new(),
    }])
}

#[gpui_kit::test]
fn output_tree_enter_and_space_activate_the_row_once_each(cx: &mut TestAppContext) {
    let (tree, cx) = open_in_root(cx, |_, cx| OutputTree::new(output_tree_state(), cx));
    let (events, _sub) = record::<_, OutputTreeEvent>(cx, &tree);
    let focus = cx.update(|_, app| tree.read(app).focus_handle().clone());
    focus_on(cx, &focus);

    let selects = |events: &Events<OutputTreeEvent>| {
        events
            .borrow()
            .iter()
            .filter(|event| matches!(event, OutputTreeEvent::Select(_)))
            .count()
    };
    press(cx, "enter");
    assert_eq!(selects(&events), 1, "one Enter selects the row once");
    press(cx, "space");
    assert_eq!(selects(&events), 2, "one Space selects the row once");
}

#[gpui_kit::test]
fn output_tree_keys_and_click_fold_the_logs_row(cx: &mut TestAppContext) {
    let state = OutputTreeState::Filled(vec![RunRecord {
        id: "run-1".to_owned(),
        mission_name: "Mission".to_owned(),
        started_at: "2026-01-01T00:00:00Z".to_owned(),
        outcome: RunOutcome::Completed,
        reason: None,
        files: vec![RunOutputFile {
            id: "output/GmatLog.txt".to_owned(),
            name: "GmatLog.txt".to_owned(),
            kind: RunOutputFileKind::Log,
        }],
    }]);
    let (tree, cx) = open_in_root(cx, |_, cx| OutputTree::new(state, cx));
    let focus = cx.update(|_, app| tree.read(app).focus_handle().clone());
    focus_on(cx, &focus);
    let rows = |cx: &mut VisualTestContext| cx.update(|_, app| tree.read(app).rows().len());

    press(cx, "home");
    press(cx, "right");
    assert_eq!(rows(cx), 2, "the run shows its folded Logs row");
    press(cx, "down");
    press(cx, "right");
    assert_eq!(rows(cx), 3, "Right unfolds the logs");
    press(cx, "left");
    assert_eq!(rows(cx), 2, "Left folds them");
    press(cx, "enter");
    assert_eq!(rows(cx), 3, "one Enter unfolds them once");
    press(cx, "space");
    assert_eq!(rows(cx), 2, "one Space folds them once");
    cx.update(|window, app| window.click("output-row-1", app));
    settle(cx);
    assert_eq!(rows(cx), 3, "a click unfolds them");
}

// ---------- Message list: Enter and Space open a line once ----------

fn message_list_state() -> MessageListState {
    MessageListState::Filled(vec![MessageRun {
        id: "run-1".to_owned(),
        mission_name: "Mission".to_owned(),
        started_at: "2026-01-01T00:00:00Z".to_owned(),
        messages: vec![EngineMessage {
            level: MessageLevel::Error,
            text: "boom".to_owned(),
            line: Some(3),
            time: None,
        }],
    }])
}

#[gpui_kit::test]
fn message_row_enter_and_space_open_the_line_once_each(cx: &mut TestAppContext) {
    let (list, cx) = open_in_root(cx, |_, cx| MessageList::new(message_list_state(), cx));
    let (events, _sub) = record::<_, MessageListEvent>(cx, &list);
    let focus = cx.update(|_, app| list.read(app).focus_handle().clone());
    focus_on(cx, &focus);
    press(cx, "home");

    press(cx, "enter");
    assert_eq!(events.borrow().len(), 1, "one Enter opens the line once");
    press(cx, "space");
    assert_eq!(events.borrow().len(), 2, "one Space opens the line once");
}

// ---------- Approval card: Refuse acts once ----------

fn approval_request() -> ApprovalRequest {
    ApprovalRequest {
        id: "req-1".to_owned(),
        action: "Read a file".to_owned(),
        changes_files: false,
        files: Vec::new(),
        arguments: Vec::new(),
        diff: DiffContent::None,
        risk: RiskClass::Read,
        state: ApprovalState::Pending,
        incomplete_reason: None,
    }
}

#[gpui_kit::test]
fn approval_refuse_enter_decides_once(cx: &mut TestAppContext) {
    let (card, cx) = open_in_root(cx, |_, cx| ApprovalCard::new(approval_request(), cx));
    let (events, _sub) = record::<_, ApprovalCardEvent>(cx, &card);
    let refuse = cx.update(|_, app| card.read(app).refuse_focus().clone());
    focus_on(cx, &refuse);

    press(cx, "enter");
    let decisions = events
        .borrow()
        .iter()
        .filter(|event| {
            matches!(
                event,
                ApprovalCardEvent::Decision {
                    decision: ApprovalDecision::Refuse,
                    ..
                }
            )
        })
        .count();
    assert_eq!(decisions, 1, "one Enter sends one refusal");
}
