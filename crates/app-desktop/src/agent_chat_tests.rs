//! Plain tests for the agent conversation state: text, tool rows, approvals, end lines.

use agent::{EndReason, SessionEvent, SessionState};
use providers::Message;
use serde_json::json;
use ui::components::{
    AgentTurnState, ApprovalDecision, ConversationItem, PermissionMode, QuestionAnswer,
    QuestionStatus, ToolCallState, TurnEnd,
};

use crate::agent_chat::AgentChat;

fn text_of(item: &ConversationItem) -> Option<&str> {
    match item {
        ConversationItem::AgentText { text, .. } => Some(text),
        _ => None,
    }
}

#[test]
fn text_answer_streams_into_one_message_and_ends_done() {
    let mut chat = AgentChat::new();
    chat.begin_turn("hello");
    assert!(chat.is_busy());
    chat.apply(SessionEvent::TextDelta("Hel".into()));
    chat.apply(SessionEvent::TextDelta("lo".into()));
    chat.apply(SessionEvent::Ended(EndReason::Done));

    // A clean finish adds no end line, so the items are the user message and one text.
    assert_eq!(chat.items.len(), 2);
    assert_eq!(text_of(&chat.items[1]), Some("Hello"));
    assert_eq!(chat.turn, AgentTurnState::Ended(TurnEnd::Done));
    assert!(!chat.is_busy());
}

#[test]
fn tool_call_row_shows_result_and_error() {
    let mut chat = AgentChat::new();
    chat.begin_turn("run it");
    chat.apply(SessionEvent::ToolStarted {
        id: "c1".into(),
        name: "run_mission".into(),
        arguments: json!({ "mission": "Hohmann.script" }),
    });
    match &chat.items[1] {
        ConversationItem::ToolCall(row) => assert_eq!(row.state, ToolCallState::Running),
        other => panic!("expected a tool row, got {other:?}"),
    }
    chat.apply(SessionEvent::ToolFinished {
        id: "c1".into(),
        name: "run_mission".into(),
        is_error: true,
        content: "error: refused".into(),
    });
    match &chat.items[1] {
        ConversationItem::ToolCall(row) => {
            assert_eq!(row.state, ToolCallState::Failed);
            assert_eq!(row.detail.as_deref(), Some("error: refused"));
            assert!(row.arguments.iter().any(|(k, _)| k == "mission"));
        }
        other => panic!("expected a tool row, got {other:?}"),
    }
}

#[test]
fn answer_only_for_the_request_on_screen() {
    let mut chat = AgentChat::new();
    chat.begin_turn("edit");
    chat.apply(SessionEvent::ApprovalNeeded {
        call_id: "c1".into(),
        request_id: "req-1".into(),
    });
    assert_eq!(chat.pending_id(), Some("req-1"));
    assert!(!chat.answer("req-2", ApprovalDecision::Allow));
    assert_eq!(chat.pending_id(), Some("req-1"));
    assert!(chat.answer("req-1", ApprovalDecision::Refuse));
    assert_eq!(chat.pending_id(), None);
    assert!(!chat.answer("req-1", ApprovalDecision::Allow));
}

#[test]
fn stop_and_limit_end_lines_carry_the_reason() {
    let mut chat = AgentChat::new();
    chat.begin_turn("x");
    chat.apply(SessionEvent::ApprovalNeeded {
        call_id: "c1".into(),
        request_id: "req-1".into(),
    });
    chat.apply(SessionEvent::Ended(EndReason::Stopped));
    assert_eq!(chat.pending_id(), None);
    assert_eq!(chat.turn, AgentTurnState::Ended(TurnEnd::Stopped));

    chat.begin_turn("y");
    chat.apply(SessionEvent::Ended(EndReason::Error(
        "provider failed".into(),
    )));
    match chat.items.last() {
        Some(ConversationItem::EndLine { kind, detail }) => {
            assert_eq!(*kind, TurnEnd::Error);
            assert_eq!(detail.as_deref(), Some("error: provider failed"));
        }
        other => panic!("expected an end line, got {other:?}"),
    }
}

#[test]
fn history_is_kept_and_cleared_on_mission_switch() {
    let mut chat = AgentChat::new();
    chat.begin_turn("first");
    chat.apply(SessionEvent::TextDelta("answer".into()));
    chat.keep_history(vec![Message::User("first".into())]);
    assert_eq!(chat.history.len(), 1);

    chat.set_mode(PermissionMode::Auto);
    chat.clear();
    assert!(chat.items.is_empty());
    assert!(chat.history.is_empty());
    assert_eq!(chat.turn, AgentTurnState::Idle);
    assert_eq!(chat.mode, PermissionMode::Auto);
}

#[test]
fn state_events_map_to_turn_states() {
    let mut chat = AgentChat::new();
    chat.apply(SessionEvent::StateChanged(SessionState::AwaitingApproval));
    assert_eq!(chat.turn, AgentTurnState::AwaitingApproval);
    chat.apply(SessionEvent::StateChanged(SessionState::RunningTool));
    assert_eq!(chat.turn, AgentTurnState::RunningTool);
}

#[test]
fn findings_read_as_kind_what_and_where() {
    use app_core::run_check::RunFinding;
    let found = RunFinding {
        kind: "python".into(),
        name: "Sat.Load".into(),
        location: "Hohmann.script line 4".into(),
    };
    assert_eq!(
        crate::agent_chat::finding_line(&found),
        "python: Sat.Load (at Hohmann.script line 4)"
    );
    let no_place = RunFinding {
        kind: "check-failed".into(),
        name: "engine did not answer".into(),
        location: String::new(),
    };
    assert_eq!(
        crate::agent_chat::finding_line(&no_place),
        "check-failed: engine did not answer"
    );
}

#[test]
fn no_mission_notice_is_not_sent_as_history() {
    let mut chat = AgentChat::new();
    chat.fail_turn("Open a mission first.");
    assert!(chat.history.is_empty());
    assert_eq!(chat.turn, AgentTurnState::Ended(TurnEnd::Error));
}

fn ask(question: &str) -> agent::AskRequest {
    agent::AskRequest {
        question: question.into(),
        options: vec![
            agent::AskOption {
                label: "LEO".into(),
                description: String::new(),
            },
            agent::AskOption {
                label: "GEO".into(),
                description: "36000 km".into(),
            },
        ],
        multi_select: false,
    }
}

fn question_status(chat: &AgentChat, id: &str) -> QuestionStatus {
    chat.items
        .iter()
        .find_map(|item| match item {
            ConversationItem::Question(request) if request.id == id => Some(request.status.clone()),
            _ => None,
        })
        .expect("question card")
}

#[test]
fn question_card_shows_then_records_the_answer() {
    let mut chat = AgentChat::new();
    chat.begin_turn("pick");
    chat.apply(SessionEvent::StateChanged(SessionState::AwaitingAnswer));
    chat.apply(SessionEvent::QuestionAsked {
        call_id: "q1".into(),
        request: ask("Which orbit?"),
    });
    assert_eq!(chat.turn, AgentTurnState::AwaitingAnswer);
    assert_eq!(question_status(&chat, "q1"), QuestionStatus::Open);

    let answer = QuestionAnswer {
        chosen: vec![1],
        typed: None,
    };
    assert!(chat.answer_question("q1", &answer));
    assert_eq!(
        question_status(&chat, "q1"),
        QuestionStatus::Answered(answer.clone())
    );
    // A second answer to the same card is refused.
    assert!(!chat.answer_question("q1", &answer));
}

#[test]
fn an_answer_never_clears_a_permission_request() {
    let mut chat = AgentChat::new();
    chat.begin_turn("go");
    chat.apply(SessionEvent::ApprovalNeeded {
        call_id: "c9".into(),
        request_id: "req-9".into(),
    });
    chat.apply(SessionEvent::QuestionAsked {
        call_id: "q2".into(),
        request: ask("Proceed?"),
    });
    let answer = QuestionAnswer {
        chosen: vec![0],
        typed: None,
    };
    assert!(chat.answer_question("q2", &answer));
    assert_eq!(chat.pending_id(), Some("req-9"));
}

#[test]
fn ending_the_turn_expires_an_open_question() {
    let mut chat = AgentChat::new();
    chat.begin_turn("pick");
    chat.apply(SessionEvent::QuestionAsked {
        call_id: "q3".into(),
        request: ask("Which orbit?"),
    });
    chat.apply(SessionEvent::Ended(EndReason::Stopped));
    assert_eq!(question_status(&chat, "q3"), QuestionStatus::Expired);
    let answer = QuestionAnswer {
        chosen: vec![0],
        typed: None,
    };
    assert!(!chat.answer_question("q3", &answer));
}

fn thinking_texts(chat: &AgentChat) -> Vec<String> {
    chat.items
        .iter()
        .filter_map(|item| match item {
            ConversationItem::Thinking { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn reasoning_streams_into_one_row_and_stays_out_of_history() {
    let mut chat = AgentChat::new();
    chat.begin_turn("plan a transfer");
    chat.apply(SessionEvent::ReasoningDelta("Check ".into()));
    chat.apply(SessionEvent::ReasoningDelta("Hohmann.".into()));
    chat.apply(SessionEvent::TextDelta("Done.".into()));

    assert_eq!(thinking_texts(&chat), vec!["Check Hohmann.".to_owned()]);
    // Only the user's message is in the history. Reasoning is never sent back.
    assert!(chat.history.is_empty());
}

#[test]
fn reasoning_text_is_bounded_in_the_row() {
    let mut chat = AgentChat::new();
    chat.begin_turn("long");
    let long = "x".repeat(ui::components::MAX_THINKING_CHARS + 500);
    chat.apply(SessionEvent::ReasoningDelta(long));
    chat.apply(SessionEvent::ReasoningDelta("more".into()));
    let texts = thinking_texts(&chat);
    assert_eq!(texts.len(), 1);
    assert!(texts[0].chars().count() <= ui::components::MAX_THINKING_CHARS + 40);
    assert!(texts[0].ends_with("[more reasoning not shown]"));
}
