mod scripted;

use std::time::Duration;

use agent::{EndReason, Limit, SessionConfig, SessionEvent, run_session};
use providers::{Message, ProviderError};
use scripted::{
    Behavior, Script, Scripted, TestTools, assert_history_complete, drain, fast_config, link,
    rate_limited, server_error, text_reply, tool_reply, with_usage,
};

fn user() -> Vec<Message> {
    vec![Message::User("go".into())]
}

#[tokio::test]
async fn turn_limit_ends_after_the_tool_results_are_recorded() {
    let provider = Scripted::new(vec![
        Script::reply(&[], tool_reply(&["c1"])),
        Script::reply(&[], tool_reply(&["c2"])),
    ]);
    let config = SessionConfig {
        max_turns: 2,
        ..fast_config()
    };
    let (link, mut rx) = link();
    let out = run_session(&provider, &TestTools::default(), user(), &config, &link).await;

    assert_eq!(out.reason, EndReason::Limit(Limit::Turns(2)));
    assert_eq!(out.executed_call_ids, ["c1", "c2"]);
    // User, then an assistant message and its results, twice.
    assert_eq!(out.messages.len(), 5);
    assert_history_complete(&out.messages);
    assert_eq!(
        drain(&mut rx).last(),
        Some(&SessionEvent::Ended(EndReason::Limit(Limit::Turns(2))))
    );
}

#[tokio::test]
async fn wall_time_limit_drops_the_stream_and_keeps_the_partial_text() {
    let provider = Scripted::new(vec![Script::hang_after(&["par", "tial"])]);
    let config = SessionConfig {
        max_wall_time: Some(Duration::from_millis(50)),
        ..fast_config()
    };
    let (link, _rx) = link();
    let out = run_session(&provider, &TestTools::default(), user(), &config, &link).await;

    let limit = EndReason::Limit(Limit::WallTime(Duration::from_millis(50)));
    assert_eq!(out.reason, limit);
    assert!(matches!(
        out.messages.last(),
        Some(Message::Assistant { text, .. }) if text == "partial"
    ));
    assert_history_complete(&out.messages);
}

#[tokio::test]
async fn wall_time_limit_after_a_tool_records_its_result_then_ends() {
    let provider = Scripted::new(vec![
        Script::reply(&[], tool_reply(&["c1", "c2"])),
        Script::reply(&[], text_reply("never")),
    ]);
    let tools = TestTools::default().with("c1", Behavior::Sleep(Duration::from_millis(120)));
    let config = SessionConfig {
        max_wall_time: Some(Duration::from_millis(60)),
        ..fast_config()
    };
    let (link, _rx) = link();
    let out = run_session(&provider, &tools, user(), &config, &link).await;

    assert!(matches!(out.reason, EndReason::Limit(Limit::WallTime(_))));
    assert_eq!(out.executed_call_ids, ["c1"]);
    assert_eq!(provider.streams(), 1);
    assert_history_complete(&out.messages);
}

#[tokio::test]
async fn time_waiting_for_approval_does_not_count_against_the_limit() {
    let provider = Scripted::new(vec![
        Script::reply(&[], tool_reply(&["a1"])),
        Script::reply(&[], text_reply("done")),
    ]);
    let (tools, decide) = TestTools::default().with_approval("a1");
    let config = SessionConfig {
        max_wall_time: Some(Duration::from_millis(150)),
        ..fast_config()
    };
    let (link, _rx) = link();
    let session = run_session(&provider, &tools, user(), &config, &link);
    let driver = async {
        tokio::time::sleep(Duration::from_millis(400)).await;
        decide
            .send(scripted::approved(Ok("approved".into())))
            .unwrap();
    };
    let (out, ()) = tokio::join!(session, driver);

    assert_eq!(out.reason, EndReason::Done);
    assert_eq!(out.executed_call_ids, ["a1"]);
}

#[tokio::test]
async fn token_limit_skips_the_calls_of_the_reply_that_went_over() {
    let provider = Scripted::new(vec![
        Script::reply(&[], with_usage(tool_reply(&["c1"]), 60)),
        Script::reply(&[], with_usage(tool_reply(&["c2"]), 60)),
        Script::reply(&[], text_reply("never")),
    ]);
    let tools = TestTools::default();
    let config = SessionConfig {
        max_total_tokens: Some(100),
        ..fast_config()
    };
    let (link, _rx) = link();
    let out = run_session(&provider, &tools, user(), &config, &link).await;

    assert_eq!(out.reason, EndReason::Limit(Limit::Tokens(100)));
    assert_eq!(out.executed_call_ids, ["c1"]);
    assert_eq!(provider.streams(), 2);
    let Some(Message::ToolResults(results)) = out.messages.last() else {
        panic!("no tool results: {:?}", out.messages);
    };
    assert!(results[0].is_error && results[0].call_id == "c2");
    assert_history_complete(&out.messages);
}

#[tokio::test]
async fn token_limit_fires_when_the_provider_reports_no_usage() {
    // A reply with no usage is estimated from its size. Any reply is more than
    // one token, so the limit ends the session before the call runs.
    let provider = Scripted::new(vec![
        Script::reply(&[], tool_reply(&["c1"])),
        Script::reply(&[], tool_reply(&["c2"])),
        Script::reply(&[], text_reply("finished")),
    ]);
    let config = SessionConfig {
        max_total_tokens: Some(1),
        ..fast_config()
    };
    let (link, _rx) = link();
    let out = run_session(&provider, &TestTools::default(), user(), &config, &link).await;

    assert_eq!(out.reason, EndReason::Limit(Limit::Tokens(1)));
    assert!(
        out.executed_call_ids.is_empty(),
        "{:?}",
        out.executed_call_ids
    );
}

#[tokio::test]
async fn failed_call_before_any_text_is_retried() {
    let provider = Scripted::new(vec![
        Script::fail_start(rate_limited()),
        Script::reply(&["ok"], text_reply("ok")),
    ]);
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
    assert_eq!(provider.streams(), 2);
    assert_eq!(*provider.seen_lens.lock().unwrap(), [1, 1]);
    assert!(drain(&mut rx).contains(&SessionEvent::TextDelta("ok".into())));
}

#[tokio::test]
async fn no_retry_after_a_text_delta_was_sent() {
    let provider = Scripted::new(vec![
        Script::fail_after(&["half"], server_error()),
        Script::reply(&["whole"], text_reply("whole")),
    ]);
    let (link, mut rx) = link();
    let out = run_session(
        &provider,
        &TestTools::default(),
        user(),
        &fast_config(),
        &link,
    )
    .await;

    assert!(matches!(out.reason, EndReason::Error(_)));
    assert_eq!(provider.streams(), 1);
    assert!(matches!(
        out.messages.last(),
        Some(Message::Assistant { text, .. }) if text == "half"
    ));
    let events = drain(&mut rx);
    assert!(!events.contains(&SessionEvent::TextDelta("whole".into())));
    assert_history_complete(&out.messages);
}

#[tokio::test]
async fn retries_stop_at_the_configured_count_and_end_with_an_error() {
    let provider = Scripted::new(vec![
        Script::fail_start(server_error()),
        Script::fail_start(server_error()),
        Script::reply(&[], text_reply("never")),
    ]);
    let config = SessionConfig {
        max_retries: 1,
        ..fast_config()
    };
    let (link, _rx) = link();
    let out = run_session(&provider, &TestTools::default(), user(), &config, &link).await;

    assert!(matches!(&out.reason, EndReason::Error(m) if m.contains("503")));
    assert_eq!(provider.streams(), 2);
    assert_eq!(out.messages.len(), 1);
}

#[tokio::test]
async fn error_that_is_not_retryable_ends_at_once() {
    let provider = Scripted::new(vec![Script::fail_start(ProviderError::Request {
        status: Some(401),
        message: "bad key".to_string(),
    })]);
    let (link, _rx) = link();
    let out = run_session(
        &provider,
        &TestTools::default(),
        user(),
        &fast_config(),
        &link,
    )
    .await;

    assert!(matches!(out.reason, EndReason::Error(_)));
    assert_eq!(provider.streams(), 1);
}

#[tokio::test]
async fn error_after_a_tool_ran_keeps_every_call_answered() {
    let provider = Scripted::new(vec![
        Script::reply(&[], tool_reply(&["c1", "c2"])),
        Script::fail_start(ProviderError::Request {
            status: Some(400),
            message: "bad request".to_string(),
        }),
    ]);
    let (link, _rx) = link();
    let out = run_session(
        &provider,
        &TestTools::default(),
        user(),
        &fast_config(),
        &link,
    )
    .await;

    assert!(matches!(out.reason, EndReason::Error(_)));
    assert_eq!(out.executed_call_ids, ["c1", "c2"]);
    assert_history_complete(&out.messages);
}
