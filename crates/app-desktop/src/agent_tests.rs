//! Headless window tests for `ToolCallRow`, `ApprovalCard`, and the agent panel.

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext as _, Entity, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, TestAppContext,
    VisualTestContext, base::Root, px, size, test::TestWindowExt as _,
};
use ui::components::{
    AgentEntry, AgentPanelEvent, AgentPanelState, ApprovalDecision, ApprovalRequest, ApprovalState,
    DiffContent, RiskClass, ToolCallItem, ToolCallState,
};

use crate::{actions, panels::agent_panel::AgentEntryView, shell::MainWindow};

fn open_window(cx: &mut TestAppContext) -> (Entity<MainWindow>, &mut VisualTestContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        ui::init_theme(cx).expect("embedded theme loads");
        actions::bind_keys(cx);
        cx.set_reduce_motion(true);
    });

    let mut shell: Option<Entity<MainWindow>> = None;
    let (_, visual_cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| MainWindow::new(window, cx));
        shell = Some(view.clone());
        Root::new(view, window, cx)
    });
    visual_cx.simulate_resize(size(px(1280.0), px(800.0)));
    settle(visual_cx);
    (shell.expect("main window created"), visual_cx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

fn press_key(cx: &mut VisualTestContext, key: &'static str) {
    let keystroke = Keystroke::parse(key).expect("valid keystroke");
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(KeyUpEvent { keystroke });
    settle(cx);
}

fn subscribe_events(
    shell: &Entity<MainWindow>,
    cx: &mut VisualTestContext,
) -> (Rc<RefCell<Vec<AgentPanelEvent>>>, gpui_kit::Subscription) {
    let events = Rc::new(RefCell::new(Vec::new()));
    let captured = events.clone();
    let sub = cx.update(|_, cx| {
        cx.subscribe(shell, move |_, event, _| {
            captured.borrow_mut().push(event.clone());
        })
    });
    (events, sub)
}

fn set_entries(shell: &Entity<MainWindow>, entries: Vec<AgentEntry>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.set_agent_state(AgentPanelState::Filled(entries), cx);
        });
    });
    settle(cx);
}

fn approval_request(id: &str, risk: RiskClass) -> ApprovalRequest {
    ApprovalRequest {
        id: id.to_owned(),
        action: "Edit Hohmann.script".to_owned(),
        changes_files: true,
        files: vec!["missions/Hohmann.script".to_owned()],
        arguments: vec![("mode".to_owned(), "replace".to_owned())],
        diff: DiffContent::Text {
            before: "GMAT Sat.SMA = 7000;\n".to_owned(),
            after: "GMAT Sat.SMA = 7200;\n".to_owned(),
        },
        risk,
        state: ApprovalState::Pending,
        incomplete_reason: None,
    }
}

fn tool_item(id: &str, state: ToolCallState) -> ToolCallItem {
    ToolCallItem {
        id: id.to_owned(),
        action: format!("Check {id}"),
        target: format!("missions/{id}.script"),
        state,
        arguments: vec![("flag".to_owned(), "val\u{202E}ue\x1b".to_owned())],
        detail: Some("detail".to_owned()),
        diff: DiffContent::Text {
            before: "old\n".to_owned(),
            after: "new\u{202E}\r\n".to_owned(),
        },
        expanded: false,
        undo: None,
    }
}

#[gpui_kit::test]
fn agent_panel_shows_empty_state_initially(cx: &mut TestAppContext) {
    let (_, cx) = open_window(cx);
    cx.update(|window, _| {
        assert!(window.try_find("agent-panel-empty").is_some());
        assert!(window.try_find("agent-entry-list").is_none());
    });
}

#[gpui_kit::test]
fn tool_call_rows_render_all_states_and_toggle_by_keyboard(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx);
    let (events, _sub) = subscribe_events(&shell, cx);

    let entries = vec![
        AgentEntry::ToolCall(tool_item("r1", ToolCallState::Running)),
        AgentEntry::ToolCall(tool_item("r2", ToolCallState::Done)),
        AgentEntry::ToolCall(tool_item("r3", ToolCallState::Failed)),
        AgentEntry::ToolCall(tool_item("r4", ToolCallState::Refused)),
    ];
    set_entries(&shell, entries, cx);

    cx.update(|window, _| {
        assert!(window.try_find("agent-panel-empty").is_none());
        assert!(window.try_find("tool-row-r1").is_some());
        assert!(window.try_find("tool-row-r2").is_some());
        assert!(window.try_find("tool-row-r3").is_some());
        assert!(window.try_find("tool-row-r4").is_some());
        assert!(window.try_find("tool-row-details-r2").is_none());
    });

    cx.update(|window, cx| {
        let AgentEntryView::ToolCall(row) = &shell.read(cx).agent_entries()[1] else {
            panic!("expected tool call row");
        };
        let focus = row.read(cx).focus_handle().clone();
        focus.focus(window, cx);
    });
    press_key(cx, "enter");
    settle(cx);

    cx.update(|window, _| {
        assert!(window.try_find("tool-row-details-r2").is_some());
        let line = window.find("tool-diff-r2-line-1");
        let label = line.label().expect("diff line label");
        assert!(label.contains("\\u{202E}"));
        assert!(label.contains("\\r"));
        assert!(!label.contains('\u{202E}'));
    });

    assert_eq!(
        *events.borrow(),
        vec![AgentPanelEvent::ToggleToolCall {
            id: "r2".to_owned()
        }]
    );
}

#[gpui_kit::test]
fn external_approval_has_no_session_button_and_enter_on_card_does_not_allow(
    cx: &mut TestAppContext,
) {
    let (shell, cx) = open_window(cx);
    let (events, _sub) = subscribe_events(&shell, cx);

    set_entries(
        &shell,
        vec![AgentEntry::Approval(approval_request(
            "ext-1",
            RiskClass::External,
        ))],
        cx,
    );

    cx.update(|window, cx| {
        assert!(window.try_find("approval-card-ext-1").is_some());
        assert!(window.try_find("approval-session-ext-1").is_none());
        assert!(window.try_find("approval-allow-ext-1").is_some());
        assert!(window.try_find("approval-refuse-ext-1").is_some());

        let AgentEntryView::Approval(card) = &shell.read(cx).agent_entries()[0] else {
            panic!("expected approval card");
        };
        assert!(!card.read(cx).allow_focus().is_focused(window));
        card.read(cx).card_focus().clone().focus(window, cx);
    });

    settle(cx);
    press_key(cx, "enter");
    press_key(cx, "space");
    assert!(
        events.borrow().is_empty(),
        "Enter or Space on external card must not allow it"
    );

    verify_external_explicit_button_events(&shell, &events, cx);
}

fn verify_external_explicit_button_events(
    shell: &Entity<MainWindow>,
    events: &Rc<RefCell<Vec<AgentPanelEvent>>>,
    cx: &mut VisualTestContext,
) {
    cx.update(|window, cx| {
        let AgentEntryView::Approval(card) = &shell.read(cx).agent_entries()[0] else {
            panic!("expected approval card");
        };
        card.read(cx).refuse_focus().clone().focus(window, cx);
    });
    settle(cx);
    press_key(cx, "enter");

    cx.update(|window, cx| {
        let AgentEntryView::Approval(card) = &shell.read(cx).agent_entries()[0] else {
            panic!("expected approval card");
        };
        assert_eq!(card.read(cx).request().state, ApprovalState::Pending);
        card.read(cx).allow_focus().clone().focus(window, cx);
    });
    settle(cx);
    press_key(cx, "enter");

    cx.update(|_, cx| {
        let AgentEntryView::Approval(card) = &shell.read(cx).agent_entries()[0] else {
            panic!("expected approval card");
        };
        assert_eq!(card.read(cx).request().state, ApprovalState::Pending);
    });

    assert_eq!(
        *events.borrow(),
        vec![
            AgentPanelEvent::ApprovalAction {
                id: "ext-1".to_owned(),
                decision: ApprovalDecision::Refuse,
            },
            AgentPanelEvent::ApprovalAction {
                id: "ext-1".to_owned(),
                decision: ApprovalDecision::Allow,
            },
        ]
    );
}

#[gpui_kit::test]
fn edit_approval_shows_session_button_and_emits_decision(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx);
    let (events, _sub) = subscribe_events(&shell, cx);

    set_entries(
        &shell,
        vec![AgentEntry::Approval(approval_request(
            "edit-1",
            RiskClass::Edit,
        ))],
        cx,
    );

    let session_center =
        cx.update(|window, _| window.find("approval-session-edit-1").bounds().center());
    cx.simulate_click(session_center, Modifiers::default());
    settle(cx);

    assert_eq!(
        *events.borrow(),
        vec![AgentPanelEvent::ApprovalAction {
            id: "edit-1".to_owned(),
            decision: ApprovalDecision::AllowEditsForSession,
        }]
    );
}

#[gpui_kit::test]
fn control_and_direction_chars_are_escaped_in_approval_card(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx);
    let mut req = approval_request("esc-1", RiskClass::Edit);
    req.action = "Write safe\u{202E}txt.sh\x1b".to_owned();
    req.files = vec!["dir/\u{2066}hidden.script\r".to_owned()];
    req.arguments = vec![("arg".to_owned(), "a\u{200F}b\x00c".to_owned())];
    req.diff = DiffContent::Text {
        before: "old\n".to_owned(),
        after: "new\u{202E}line\r\n".to_owned(),
    };
    set_entries(&shell, vec![AgentEntry::Approval(req)], cx);

    cx.update(|window, _| {
        let card = window.find("approval-card-esc-1");
        let card_label = card.label().expect("card label");
        assert!(card_label.contains("\\u{202E}"));
        assert!(card_label.contains("\\u{001B}"));
        assert!(!card_label.contains('\u{202E}'));

        let diff_line = window.find("approval-diff-esc-1-line-1");
        let diff_label = diff_line.label().expect("diff label");
        assert!(diff_label.contains("\\u{202E}"));
        assert!(diff_label.contains("\\r"));
        assert!(!diff_label.contains('\u{202E}'));
    });
}

#[gpui_kit::test]
fn unshowable_content_disables_both_allow_buttons(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx);
    let (events, _sub) = subscribe_events(&shell, cx);

    let mut req = approval_request("inc-1", RiskClass::Edit);
    req.diff = DiffContent::Unavailable {
        reason: "Binary file cannot be displayed.".to_owned(),
    };
    set_entries(&shell, vec![AgentEntry::Approval(req)], cx);

    let (allow_center, session_center, refuse_center) = cx.update(|window, cx| {
        let AgentEntryView::Approval(card) = &shell.read(cx).agent_entries()[0] else {
            panic!("expected approval card");
        };
        assert!(!card.read(cx).request().allow_enabled());
        assert!(!card.read(cx).request().session_allow_enabled());
        (
            window.find("approval-allow-inc-1").bounds().center(),
            window.find("approval-session-inc-1").bounds().center(),
            window.find("approval-refuse-inc-1").bounds().center(),
        )
    });

    cx.simulate_click(allow_center, Modifiers::default());
    cx.simulate_click(session_center, Modifiers::default());
    settle(cx);
    assert!(
        events.borrow().is_empty(),
        "disabled allow buttons must emit no event"
    );

    cx.simulate_click(refuse_center, Modifiers::default());
    settle(cx);
    assert_eq!(
        *events.borrow(),
        vec![AgentPanelEvent::ApprovalAction {
            id: "inc-1".to_owned(),
            decision: ApprovalDecision::Refuse,
        }]
    );
}

#[gpui_kit::test]
fn forbidden_approval_disables_allow_and_hides_session_button(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx);
    let (events, _sub) = subscribe_events(&shell, cx);

    set_entries(
        &shell,
        vec![AgentEntry::Approval(approval_request(
            "forb-1",
            RiskClass::Forbidden,
        ))],
        cx,
    );

    let allow_center = cx.update(|window, cx| {
        assert!(window.try_find("approval-session-forb-1").is_none());
        let AgentEntryView::Approval(card) = &shell.read(cx).agent_entries()[0] else {
            panic!("expected approval card");
        };
        assert!(!card.read(cx).request().allow_enabled());
        window.find("approval-allow-forb-1").bounds().center()
    });
    cx.simulate_click(allow_center, Modifiers::default());
    settle(cx);
    assert!(events.borrow().is_empty());
}

#[gpui_kit::test]
fn large_diff_in_approval_card_scrolls_to_last_line(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx);
    let count = 350;
    let mut req = approval_request("big-1", RiskClass::Edit);
    req.diff = DiffContent::Text {
        before: (0..count).map(|i| format!("old-{i}\n")).collect(),
        after: (0..count).map(|i| format!("new-{i}\n")).collect(),
    };
    set_entries(&shell, vec![AgentEntry::Approval(req)], cx);

    cx.update(|_, cx| {
        let AgentEntryView::Approval(card) = &shell.read(cx).agent_entries()[0] else {
            panic!("expected approval card");
        };
        let diff_view = card.read(cx).diff_view().expect("diff view built").clone();
        assert!(diff_view.read(cx).diff().used_fallback);
        assert_eq!(diff_view.read(cx).line_count(), count * 2);
        diff_view.update(cx, |view, cx| {
            view.scroll_to_line(count * 2 - 1, cx);
        });
    });
    settle(cx);

    cx.update(|window, _| {
        let last = window.find("approval-diff-big-1-line-699");
        let label = last.label().expect("last line label");
        assert!(label.contains("new-349"));
    });
}
