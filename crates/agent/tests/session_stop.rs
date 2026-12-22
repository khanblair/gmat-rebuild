mod scripted;

use std::sync::Arc;
use std::time::Duration;

use agent::{ApprovalDecision, EndReason, SessionEvent, SessionState, run_session};
use providers::Message;
use scripted::{
    Behavior, Script, Scripted, TestTools, approved, assert_history_complete, fast_config, link,
    text_reply, tool_reply, wait_for,
};
use tokio::sync::Notify;

fn user() -> Vec<Message> {
    vec![Message::User("go".into())]
}

fn tail_is_ended_stopped(events: &[SessionEvent]) -> bool {
    let n = events.len();
    n >= 2
        && events[n - 2] == SessionEvent::StateChanged(SessionState::Ended(EndReason::Stopped))
        && events[n - 1] == SessionEvent::Ended(EndReason::Stopped)
}

#[tokio::test]
async fn stop_while_streaming_keeps_the_partial_text() {
    let provider = Scripted::new(vec![Script::hang_after(&["par", "tial"])]);
    let tools = TestTools::default();
    let (link, mut rx) = link();
    let config = fast_config();
    let mut seen = Vec::new();

    let session = run_session(&provider, &tools, user(), &config, &link);
    let driver = async {
        wait_for(&mut rx, &mut seen, |e| {
            *e == SessionEvent::TextDelta("tial".into())
        })
        .await;
        link.stop.stop();
    };
    let (out, ()) = tokio::join!(session, driver);
    while let Ok(event) = rx.try_recv() {
        seen.push(event);
    }

    assert_eq!(out.reason, EndReason::Stopped);
    assert!(tail_is_ended_stopped(&seen));
    assert_eq!(out.messages.len(), 2);
    assert!(matches!(
        &out.messages[1],
        Message::Assistant { text, tool_calls, .. } if text == "partial" && tool_calls.is_empty()
    ));
    assert_history_complete(&out.messages);
}

#[tokio::test]
async fn stop_before_any_text_leaves_the_history_unchanged() {
    let provider = Scripted::new(vec![Script::hang_after(&[])]);
    let tools = TestTools::default();
    let (link, _rx) = link();
    let config = fast_config();

    let session = run_session(&provider, &tools, user(), &config, &link);
    let driver = async {
        tokio::time::sleep(Duration::from_millis(20)).await;
        link.stop.stop();
    };
    let (out, ()) = tokio::join!(session, driver);

    assert_eq!(out.reason, EndReason::Stopped);
    assert_eq!(out.messages.len(), 1);
}

#[tokio::test]
async fn stop_while_awaiting_approval_drops_the_wait_and_answers_every_call() {
    let provider = Scripted::new(vec![Script::reply(&[], tool_reply(&["a1", "a2"]))]);
    let (tools, decide) = TestTools::default().with_approval("a1");
    let (link, mut rx) = link();
    let config = fast_config();
    let mut seen = Vec::new();

    let session = run_session(&provider, &tools, user(), &config, &link);
    let driver = async {
        wait_for(&mut rx, &mut seen, |e| {
            matches!(e, SessionEvent::ApprovalNeeded { .. })
        })
        .await;
        link.stop.stop();
    };
    let (out, ()) = tokio::join!(session, driver);
    while let Ok(event) = rx.try_recv() {
        seen.push(event);
    }

    assert_eq!(out.reason, EndReason::Stopped);
    assert!(tail_is_ended_stopped(&seen));
    assert!(out.executed_call_ids.is_empty());
    assert!(tools.ran().is_empty());
    assert_eq!(provider.streams(), 1);
    // The wait was dropped, so nobody can approve it any more.
    assert!(decide.is_closed());
    assert!(decide.send(approved(Ok("late".into()))).is_err());
    let Some(Message::ToolResults(results)) = out.messages.last() else {
        panic!("no tool results: {:?}", out.messages);
    };
    assert_eq!(results.len(), 2);
    assert!(results.iter().all(|r| r.is_error));
    assert_history_complete(&out.messages);
}

#[tokio::test]
async fn stop_while_a_tool_runs_lets_it_finish_and_records_the_result() {
    let started = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let provider = Scripted::new(vec![Script::reply(&[], tool_reply(&["t1", "t2"]))]);
    let tools = TestTools::default().with(
        "t1",
        Behavior::Gate {
            started: started.clone(),
            release: release.clone(),
        },
    );
    let (link, mut rx) = link();
    let config = fast_config();

    let session = run_session(&provider, &tools, user(), &config, &link);
    let driver = async {
        started.notified().await;
        link.stop.stop();
        release.notify_one();
    };
    let (out, ()) = tokio::join!(session, driver);
    let mut seen = Vec::new();
    while let Ok(event) = rx.try_recv() {
        seen.push(event);
    }

    assert_eq!(out.reason, EndReason::Stopped);
    assert!(tail_is_ended_stopped(&seen));
    assert_eq!(out.executed_call_ids, ["t1"]);
    assert_eq!(tools.ran(), ["t1"]);
    assert_eq!(provider.streams(), 1);
    let Some(Message::ToolResults(results)) = out.messages.last() else {
        panic!("no tool results: {:?}", out.messages);
    };
    assert_eq!(results[0].content, "dv for t1");
    assert!(!results[0].is_error);
    assert!(results[1].is_error, "the second call must not run");
    assert_history_complete(&out.messages);
}

#[tokio::test]
async fn stop_while_an_approved_action_runs_lets_it_finish_and_records_it_as_executed() {
    let started = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let provider = Scripted::new(vec![Script::reply(&[], tool_reply(&["a1", "a2"]))]);
    let (tools, decide) = TestTools::default().with_approval("a1");
    let (link, mut rx) = link();
    let config = fast_config();
    let mut seen = Vec::new();

    let action = {
        let (started, release) = (started.clone(), release.clone());
        async move {
            started.notify_one();
            release.notified().await;
            Ok("action result".to_string())
        }
    };
    let session = run_session(&provider, &tools, user(), &config, &link);
    let driver = async {
        wait_for(&mut rx, &mut seen, |e| {
            matches!(e, SessionEvent::ApprovalNeeded { .. })
        })
        .await;
        decide
            .send(ApprovalDecision::Approved(Box::pin(action)))
            .unwrap();
        started.notified().await;
        // The action is running now.
        link.stop.stop();
        release.notify_one();
    };
    let (out, ()) = tokio::join!(session, driver);
    while let Ok(event) = rx.try_recv() {
        seen.push(event);
    }

    assert_eq!(out.reason, EndReason::Stopped);
    assert!(tail_is_ended_stopped(&seen));
    assert!(seen.contains(&SessionEvent::StateChanged(SessionState::RunningTool)));
    assert_eq!(out.executed_call_ids, ["a1"]);
    assert_eq!(provider.streams(), 1);
    let Some(Message::ToolResults(results)) = out.messages.last() else {
        panic!("no tool results: {:?}", out.messages);
    };
    assert_eq!(results[0].content, "action result");
    assert!(!results[0].is_error);
    assert!(results[1].is_error, "the second call must not run");
    assert!(tools.ran().is_empty());
    assert_history_complete(&out.messages);
}

#[tokio::test]
async fn stop_set_before_the_session_starts_ends_it_at_once() {
    let provider = Scripted::new(vec![Script::reply(&[], text_reply("never"))]);
    let (link, _rx) = link();
    link.stop.stop();
    let out = run_session(
        &provider,
        &TestTools::default(),
        user(),
        &fast_config(),
        &link,
    )
    .await;

    assert_eq!(out.reason, EndReason::Stopped);
    assert_eq!(provider.streams(), 0);
    assert_eq!(out.messages.len(), 1);
}

#[tokio::test]
async fn a_stopped_history_can_be_sent_again() {
    let provider = Scripted::new(vec![
        Script::reply(&[], tool_reply(&["a1"])),
        Script::reply(&["fine"], text_reply("fine")),
    ]);
    let (tools, _decide) = TestTools::default().with_approval("a1");
    let (link, mut rx) = link();
    let config = fast_config();
    let mut seen = Vec::new();

    let session = run_session(&provider, &tools, user(), &config, &link);
    let driver = async {
        wait_for(&mut rx, &mut seen, |e| {
            matches!(e, SessionEvent::ApprovalNeeded { .. })
        })
        .await;
        link.stop.stop();
    };
    let (first, ()) = tokio::join!(session, driver);
    assert_eq!(first.reason, EndReason::Stopped);

    let mut history = first.messages;
    history.push(Message::User("continue".into()));
    let (link2, _rx2) = scripted::link();
    let second = run_session(&provider, &TestTools::default(), history, &config, &link2).await;
    assert_eq!(second.reason, EndReason::Done);
    assert_history_complete(&second.messages);
}
