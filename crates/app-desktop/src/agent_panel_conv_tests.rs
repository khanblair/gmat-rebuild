//! Headless window tests for `AgentPanel` streaming, approvals, wrapping, and virtualization.

use gpui_kit::{ElementId, Modifiers, TestAppContext, px, test::TestWindowExt as _};
use ui::components::{
    AgentConversationState, AgentPanelEvent, AgentTurnState, ApprovalDecision, ApprovalRequest,
    ApprovalState, ConversationItem, DiffContent, PermissionMode, RiskClass, ToolCallItem,
    ToolCallState, TurnEnd,
};

use crate::agent_panel_tests::{open_window, set_conversation, settle, subscribe_events};

fn sample_approval(id: &str) -> ApprovalRequest {
    ApprovalRequest {
        id: id.to_owned(),
        action: "Edit Hohmann.script".to_owned(),
        changes_files: true,
        files: vec!["missions/Hohmann.script".to_owned()],
        arguments: vec![("field".to_owned(), "SMA".to_owned())],
        diff: DiffContent::Text {
            before: "GMAT Sat.SMA = 7000;\n".to_owned(),
            after: "GMAT Sat.SMA = 7200;\n".to_owned(),
        },
        risk: RiskClass::Edit,
        state: ApprovalState::Pending,
        incomplete_reason: None,
    }
}

fn sample_tool(id: &str) -> ToolCallItem {
    ToolCallItem {
        id: id.to_owned(),
        action: "Read Hohmann.script".to_owned(),
        target: "missions/Hohmann.script".to_owned(),
        state: ToolCallState::Done,
        arguments: vec![],
        detail: None,
        diff: DiffContent::None,
        expanded: false,
        undo: None,
    }
}

#[gpui_kit::test]
fn streaming_text_appends_to_single_message_and_escapes_untrusted_chars(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);
    let panel = cx.update(|_, cx| shell.read(cx).agent_panel().clone());

    cx.update(|_, cx| {
        panel.update(cx, |this, cx| {
            this.append_agent_text("Hello, ", cx);
            this.append_agent_text("world\u{202E}!\x1b[31m\r", cx);
        });
    });
    settle(cx);

    cx.update(|window, cx| {
        assert_eq!(panel.read(cx).row_count(), 1);
        let msg = window.find("agent-msg-agent-stream-1");
        let label = msg.label().expect("streamed msg label");
        assert!(label.contains("Hello, world\\u{202E}!\\u{001B}[31m\\r"));
        assert!(!label.contains('\u{202E}'));
        assert!(!label.contains('\x1b'));
    });

    set_conversation(
        &shell,
        AgentConversationState {
            mode: PermissionMode::Ask,
            turn_state: AgentTurnState::Streaming,
            items: vec![
                ConversationItem::AgentText {
                    id: "a1".to_owned(),
                    text: "First".to_owned(),
                },
                ConversationItem::ToolCall(sample_tool("t1")),
            ],
        },
        cx,
    );
    cx.update(|_, cx| {
        panel.update(cx, |this, cx| {
            this.append_agent_text("After tool", cx);
        });
    });
    settle(cx);

    cx.update(|window, cx| {
        assert_eq!(panel.read(cx).row_count(), 3);
        let after = window.find("agent-msg-agent-stream-2");
        let label = after.label().expect("after label");
        assert!(label.contains("After tool"));
    });
}

#[gpui_kit::test]
fn streamed_carriage_return_then_line_feed_is_one_line_break(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);
    let panel = cx.update(|_, cx| shell.read(cx).agent_panel().clone());

    cx.update(|_, cx| {
        panel.update(cx, |this, cx| {
            this.append_agent_text("a\r", cx);
            this.append_agent_text("\nb", cx);
        });
    });
    settle(cx);

    cx.update(|window, cx| {
        assert_eq!(panel.read(cx).row_count(), 1);
        let msg = window.find("agent-msg-agent-stream-1");
        assert_eq!(msg.label().expect("streamed msg label"), "Agent: a\nb");
    });
}

#[gpui_kit::test]
fn approval_card_inside_conversation_emits_decision(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);
    let (events, _sub) = subscribe_events(&shell, cx);

    set_conversation(
        &shell,
        AgentConversationState {
            mode: PermissionMode::Ask,
            turn_state: AgentTurnState::AwaitingApproval,
            items: vec![
                ConversationItem::UserMessage {
                    id: "u1".to_owned(),
                    text: "Raise SMA to 7200 km.".to_owned(),
                },
                ConversationItem::AgentText {
                    id: "a1".to_owned(),
                    text: "I will update Hohmann.script.".to_owned(),
                },
                ConversationItem::ToolCall(sample_tool("t1")),
                ConversationItem::Approval(sample_approval("ap-1")),
            ],
        },
        cx,
    );

    let allow_pt = cx.update(|window, _| window.find("approval-allow-ap-1").bounds().center());
    cx.simulate_click(allow_pt, Modifiers::default());
    settle(cx);

    assert_eq!(
        *events.borrow(),
        vec![AgentPanelEvent::ApprovalAction {
            id: "ap-1".to_owned(),
            decision: ApprovalDecision::Allow,
        }]
    );
}

fn assert_wrapped_and_escaped(window: &mut gpui_kit::Window) {
    let panel_bounds = window.find("agent-panel").bounds();
    assert!(window.find("mode-menu-trigger").bounds().right() <= panel_bounds.right());
    assert!(window.find("agent-close").bounds().right() <= panel_bounds.right());

    for id in ["agent-msg-u-long", "agent-msg-a-long", "agent-end-line-2"] {
        let bounds = window.find(id).bounds();
        assert!(bounds.right() <= panel_bounds.right(), "{id} overflowed");
        assert!(bounds.size.height >= px(64.0), "{id} did not wrap");
    }

    for (id, expected, raw) in [
        ("agent-msg-u-long", "\\u{2066}", '\u{2066}'),
        ("agent-msg-a-long", "\\u{202E}", '\u{202E}'),
        ("agent-end-line-2", "\\u{0000}", '\0'),
    ] {
        let el = window.find(id);
        let label = el.label().expect("row label");
        assert!(label.contains(expected), "{id} missing {expected}");
        assert!(!label.contains(raw), "{id} leaked raw control char");
    }
}

#[gpui_kit::test]
fn long_text_and_escaped_text_wrap_within_minimum_window_width(cx: &mut TestAppContext) {
    // Tall enough for every row at once: the list draws only the rows in view.
    let (shell, cx) = open_window(cx, 960.0, 1000.0);
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.toggle_agent_panel(window, cx));
    });
    settle(cx);

    let long_word = "A".repeat(180);
    set_conversation(
        &shell,
        AgentConversationState {
            mode: PermissionMode::Ask,
            turn_state: AgentTurnState::Ended(TurnEnd::Error),
            items: vec![
                ConversationItem::UserMessage {
                    id: "u-long".to_owned(),
                    text: format!("user-{long_word}\u{2066}"),
                },
                ConversationItem::AgentText {
                    id: "a-long".to_owned(),
                    text: format!("agent-{long_word}\u{202E}"),
                },
                ConversationItem::EndLine {
                    kind: TurnEnd::Error,
                    detail: Some(format!("err-{long_word}\x00")),
                },
            ],
        },
        cx,
    );

    cx.update(|window, _| assert_wrapped_and_escaped(window));
}

fn verify_tail_follow_and_scroll_up(
    panel: &gpui_kit::Entity<ui::components::AgentPanel>,
    cx: &mut gpui_kit::VisualTestContext,
) {
    cx.update(|_, cx| {
        panel.update(cx, |this, cx| {
            this.append_agent_text(" More streamed words.", cx);
        });
    });
    settle(cx);
    cx.update(|window, cx| {
        assert!(panel.read(cx).is_following_tail(cx));
        let last = window.find("agent-msg-m-199");
        assert!(
            last.label()
                .expect("last label")
                .contains("More streamed words.")
        );
    });

    cx.update(|_, cx| {
        let scroller = panel.read(cx).scroller_state().clone();
        scroller.update(cx, |s, cx| s.scroll_to_item(0, cx));
    });
    settle(cx);
    cx.update(|_, cx| {
        panel.update(cx, |this, cx| this.append_agent_text(" Tail delta.", cx));
    });
    settle(cx);
    cx.update(|window, cx| {
        assert!(!panel.read(cx).is_following_tail(cx));
        assert!(
            window
                .try_find(ElementId::Name("agent-msg-m-0".into()))
                .is_some()
        );
    });
}

#[gpui_kit::test]
fn long_conversation_virtualizes_and_follows_tail_only_at_bottom(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);
    let total = 200;
    let items: Vec<ConversationItem> = (0..total)
        .map(|ix| ConversationItem::AgentText {
            id: format!("m-{ix}"),
            text: format!("Message number {ix} about Hohmann transfer orbit."),
        })
        .collect();

    set_conversation(
        &shell,
        AgentConversationState {
            mode: PermissionMode::Ask,
            turn_state: AgentTurnState::Streaming,
            items,
        },
        cx,
    );

    let panel = cx.update(|_, cx| shell.read(cx).agent_panel().clone());
    cx.update(|window, cx| {
        assert!(window.try_find("agent-msg-m-0").is_none());
        assert!(window.try_find("agent-msg-m-199").is_some());
        let rendered = panel.read(cx).rendered_indices();
        assert!(!rendered.is_empty() && rendered.len() < total / 2);
        assert!(panel.read(cx).is_following_tail(cx));
    });

    verify_tail_follow_and_scroll_up(&panel, cx);
}
