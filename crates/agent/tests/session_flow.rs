mod scripted;

use agent::{
    ApprovalDecision, DEFAULT_SYSTEM_PROMPT, EndReason, SessionEvent, SessionState, ToolError,
    Tools, run_session,
};
use futures::future::BoxFuture;
use providers::{Message, ToolCall, ToolDef};
use scripted::{
    Behavior, Decision, Script, Scripted, TestTools, approved, assert_history_complete, drain,
    fast_config, link, text_reply, tool_reply, with_usage,
};
use serde_json::json;
use tokio::sync::oneshot;

fn user() -> Vec<Message> {
    vec![Message::User("go".into())]
}

fn started(id: &str) -> SessionEvent {
    SessionEvent::ToolStarted {
        id: id.to_string(),
        name: "compute_dv".to_string(),
        arguments: json!({ "alt_km": 400 }),
    }
}

fn finished(id: &str, is_error: bool, content: &str) -> SessionEvent {
    SessionEvent::ToolFinished {
        id: id.to_string(),
        name: "compute_dv".to_string(),
        is_error,
        content: content.to_string(),
    }
}

fn ended(reason: EndReason) -> [SessionEvent; 2] {
    [
        SessionEvent::StateChanged(SessionState::Ended(reason.clone())),
        SessionEvent::Ended(reason),
    ]
}

#[tokio::test]
async fn text_reply_events_arrive_in_order() {
    let provider = Scripted::new(vec![Script::reply(&["Hel", "lo"], text_reply("Hello"))]);
    let (link, mut rx) = link();
    let out = run_session(
        &provider,
        &TestTools::default(),
        user(),
        &fast_config(),
        &link,
    )
    .await;

    assert_eq!(out.reason, EndReason::Done);
    assert_eq!(out.turns, 1);
    let mut expected = vec![
        SessionEvent::StateChanged(SessionState::Streaming),
        SessionEvent::TextDelta("Hel".into()),
        SessionEvent::TextDelta("lo".into()),
    ];
    expected.extend(ended(EndReason::Done));
    assert_eq!(drain(&mut rx), expected);
    assert!(matches!(
        out.messages.last(),
        Some(Message::Assistant { text, .. }) if text == "Hello"
    ));
}

#[tokio::test]
async fn tool_call_events_arrive_in_order() {
    let provider = Scripted::new(vec![
        Script::reply(&[], tool_reply(&["c1"])),
        Script::reply(&["done"], text_reply("done")),
    ]);
    let tools = TestTools::default();
    let (link, mut rx) = link();
    let out = run_session(&provider, &tools, user(), &fast_config(), &link).await;

    assert_eq!(out.reason, EndReason::Done);
    assert_eq!(out.turns, 2);
    assert_eq!(out.executed_call_ids, ["c1"]);
    let mut expected = vec![
        SessionEvent::StateChanged(SessionState::Streaming),
        started("c1"),
        SessionEvent::StateChanged(SessionState::RunningTool),
        finished("c1", false, "dv for c1"),
        SessionEvent::StateChanged(SessionState::Streaming),
        SessionEvent::TextDelta("done".into()),
    ];
    expected.extend(ended(EndReason::Done));
    assert_eq!(drain(&mut rx), expected);
    assert_history_complete(&out.messages);
}

#[tokio::test]
async fn failing_tool_is_an_error_result_and_still_counts_as_executed() {
    let provider = Scripted::new(vec![
        Script::reply(&[], tool_reply(&["c1"])),
        Script::reply(&[], text_reply("it failed")),
    ]);
    let tools = TestTools::default().with("c1", Behavior::Fail("orbit diverged"));
    let (link, mut rx) = link();
    let out = run_session(&provider, &tools, user(), &fast_config(), &link).await;

    assert_eq!(out.reason, EndReason::Done);
    assert_eq!(out.executed_call_ids, ["c1"]);
    assert!(drain(&mut rx).contains(&finished("c1", true, "error: orbit diverged")));
}

#[tokio::test]
async fn approved_call_returns_the_action_result() {
    let provider = Scripted::new(vec![
        Script::reply(&[], tool_reply(&["c1"])),
        Script::reply(&[], text_reply("ok")),
    ]);
    let (tools, decide) = TestTools::default().with_approval("c1");
    decide.send(approved(Ok("dv 3.94".into()))).unwrap();
    let (link, mut rx) = link();
    let out = run_session(&provider, &tools, user(), &fast_config(), &link).await;

    assert_eq!(out.reason, EndReason::Done);
    assert_eq!(out.executed_call_ids, ["c1"]);
    let mut expected = vec![
        SessionEvent::StateChanged(SessionState::Streaming),
        started("c1"),
        SessionEvent::StateChanged(SessionState::AwaitingApproval),
        SessionEvent::ApprovalNeeded {
            call_id: "c1".into(),
            request_id: "req-c1".into(),
        },
        SessionEvent::StateChanged(SessionState::RunningTool),
        finished("c1", false, "dv 3.94"),
        SessionEvent::StateChanged(SessionState::Streaming),
    ];
    expected.extend(ended(EndReason::Done));
    assert_eq!(drain(&mut rx), expected);
    assert_history_complete(&out.messages);
}

#[tokio::test]
async fn approved_call_that_fails_counts_as_executed() {
    let provider = Scripted::new(vec![
        Script::reply(&[], tool_reply(&["c1"])),
        Script::reply(&[], text_reply("ok")),
    ]);
    let (tools, decide) = TestTools::default().with_approval("c1");
    decide
        .send(approved(Err(ToolError::new("write failed"))))
        .unwrap();
    let (link, mut rx) = link();
    let out = run_session(&provider, &tools, user(), &fast_config(), &link).await;

    assert_eq!(out.executed_call_ids, ["c1"]);
    assert!(drain(&mut rx).contains(&finished("c1", true, "error: write failed")));
}

#[tokio::test]
async fn rejected_call_gives_the_model_an_error_and_does_not_run() {
    let provider = Scripted::new(vec![
        Script::reply(&[], tool_reply(&["c1"])),
        Script::reply(&[], text_reply("understood")),
    ]);
    let (tools, decide) = TestTools::default().with_approval("c1");
    decide
        .send(ApprovalDecision::Rejected(ToolError::new(
            "rejected by the user",
        )))
        .unwrap();
    let (link, mut rx) = link();
    let out = run_session(&provider, &tools, user(), &fast_config(), &link).await;

    assert_eq!(out.reason, EndReason::Done);
    assert!(out.executed_call_ids.is_empty());
    let mut expected = vec![
        SessionEvent::StateChanged(SessionState::Streaming),
        started("c1"),
        SessionEvent::StateChanged(SessionState::AwaitingApproval),
        SessionEvent::ApprovalNeeded {
            call_id: "c1".into(),
            request_id: "req-c1".into(),
        },
        // The state leaves awaiting-approval as soon as it is decided.
        SessionEvent::StateChanged(SessionState::RunningTool),
        finished("c1", true, "error: not run, rejected by the user"),
        SessionEvent::StateChanged(SessionState::Streaming),
    ];
    expected.extend(ended(EndReason::Done));
    assert_eq!(drain(&mut rx), expected);
    assert_history_complete(&out.messages);
}

#[tokio::test]
async fn cancelled_call_gives_the_model_an_error_and_does_not_run() {
    let provider = Scripted::new(vec![
        Script::reply(&[], tool_reply(&["c1"])),
        Script::reply(&[], text_reply("understood")),
    ]);
    let (tools, decide) = TestTools::default().with_approval("c1");
    decide
        .send(ApprovalDecision::Cancelled(ToolError::new(
            "request withdrawn",
        )))
        .unwrap();
    let (link, mut rx) = link();
    let out = run_session(&provider, &tools, user(), &fast_config(), &link).await;

    assert_eq!(out.reason, EndReason::Done);
    assert!(out.executed_call_ids.is_empty());
    assert!(drain(&mut rx).contains(&finished("c1", true, "error: not run, request withdrawn")));
    assert_history_complete(&out.messages);
}

#[tokio::test]
async fn approval_sender_dropped_counts_as_cancelled() {
    let provider = Scripted::new(vec![
        Script::reply(&[], tool_reply(&["c1"])),
        Script::reply(&[], text_reply("understood")),
    ]);
    let (tools, decide): (_, oneshot::Sender<Decision>) = TestTools::default().with_approval("c1");
    drop(decide);
    let (link, _rx) = link();
    let out = run_session(&provider, &tools, user(), &fast_config(), &link).await;

    assert_eq!(out.reason, EndReason::Done);
    assert!(out.executed_call_ids.is_empty());
    assert_history_complete(&out.messages);
}

struct PlainTools;

impl Tools for PlainTools {
    fn definitions(&self) -> Vec<ToolDef> {
        Vec::new()
    }

    fn call<'a>(&'a self, call: &'a ToolCall) -> BoxFuture<'a, Result<String, ToolError>> {
        Box::pin(async move { Ok(format!("plain {}", call.id)) })
    }
}

#[tokio::test]
async fn tools_that_only_implement_call_still_work_in_a_session() {
    let provider = Scripted::new(vec![
        Script::reply(&[], tool_reply(&["c1"])),
        Script::reply(&[], text_reply("ok")),
    ]);
    let (link, mut rx) = link();
    let out = run_session(&provider, &PlainTools, user(), &fast_config(), &link).await;

    assert_eq!(out.executed_call_ids, ["c1"]);
    assert!(drain(&mut rx).contains(&finished("c1", false, "plain c1")));
}

#[tokio::test]
async fn session_continues_when_nobody_reads_events() {
    let provider = Scripted::new(vec![
        Script::reply(&[], tool_reply(&["c1"])),
        Script::reply(&["hi"], with_usage(text_reply("hi"), 10)),
    ]);
    let (link, rx) = link();
    drop(rx);
    let out = run_session(
        &provider,
        &TestTools::default(),
        user(),
        &fast_config(),
        &link,
    )
    .await;
    assert_eq!(out.reason, EndReason::Done);
}

#[test]
fn default_prompt_requires_tool_outcomes_and_tool_numbers() {
    assert!(DEFAULT_SYSTEM_PROMPT.contains("tool result shows its outcome"));
    assert!(DEFAULT_SYSTEM_PROMPT.contains("Give a number only when it comes from a tool result"));
    assert!(DEFAULT_SYSTEM_PROMPT.contains("short, plain sentences"));
}
