//! Session tests: the tool call limit, with a scripted provider and a counting tool set.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use futures::future::BoxFuture;
use providers::{
    EventStream, Message, Provider, ProviderError, ProviderKind, Reply, StreamEvent, TokenUsage,
    ToolCall, ToolDef,
};
use serde_json::json;
use tokio::sync::mpsc;

use crate::session::{EndReason, Limit, SessionConfig, SessionEvent, SessionLink, StopHandle};
use crate::{ToolError, Tools, run_session};

struct Scripted {
    steps: Mutex<VecDeque<Reply>>,
}

impl Provider for Scripted {
    fn stream<'a>(
        &'a self,
        _messages: &'a [Message],
        _tools: &'a [ToolDef],
    ) -> BoxFuture<'a, Result<EventStream<'a>, ProviderError>> {
        let next = self.steps.lock().unwrap().pop_front();
        Box::pin(async move {
            let reply = next.unwrap_or_else(|| reply_text("done"));
            let events = vec![Ok(StreamEvent::Done(reply))];
            Ok(Box::pin(futures::stream::iter(events)) as EventStream<'a>)
        })
    }
}

#[derive(Default)]
struct CountingTools {
    runs: AtomicUsize,
}

impl Tools for CountingTools {
    fn definitions(&self) -> Vec<ToolDef> {
        vec![ToolDef {
            name: "step".to_string(),
            description: "one step".to_string(),
            schema: json!({ "type": "object" }),
        }]
    }

    fn call<'a>(&'a self, _call: &'a ToolCall) -> BoxFuture<'a, Result<String, ToolError>> {
        self.runs.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Ok("ran".to_string()) })
    }
}

fn reply_text(text: &str) -> Reply {
    Reply {
        text: text.to_owned(),
        tool_calls: Vec::new(),
        stop_reason: None,
        provider_data: None,
        usage: None,
    }
}

fn reply_calls(ids: &[&str]) -> Reply {
    Reply {
        text: String::new(),
        tool_calls: ids
            .iter()
            .map(|id| ToolCall {
                id: (*id).to_owned(),
                name: "step".to_owned(),
                arguments: json!({}),
            })
            .collect(),
        stop_reason: None,
        provider_data: None,
        usage: None,
    }
}

fn link() -> (SessionLink, mpsc::UnboundedReceiver<SessionEvent>) {
    let (tx, rx) = mpsc::unbounded_channel();
    (
        SessionLink {
            events: tx,
            stop: StopHandle::new(),
        },
        rx,
    )
}

#[tokio::test]
async fn reply_without_usage_counts_toward_the_token_limit() {
    // 400 bytes of reply text estimate to about 100 tokens, over the 50 limit,
    // so the session ends after the first reply and never asks for a second.
    let long = "a".repeat(400);
    // The reply has a tool call, so the loop goes on to the limit check.
    let first = Reply {
        text: long,
        ..reply_calls(&["c1"])
    };
    let provider = Scripted {
        steps: Mutex::new(VecDeque::from([first, reply_text("unused")])),
    };
    let config = SessionConfig {
        max_turns: 10,
        max_retries: 0,
        base_backoff: std::time::Duration::from_millis(1),
        max_wall_time: None,
        max_total_tokens: Some(50),
        max_tool_calls: 50,
    };
    let (link, _rx) = link();
    let tools = CountingTools::default();
    let outcome = run_session(
        &provider,
        &tools,
        vec![Message::User("hi".into())],
        &config,
        &link,
    )
    .await;
    assert_eq!(outcome.reason, EndReason::Limit(Limit::Tokens(50)));
    assert_eq!(outcome.turns, 1);
    assert!(outcome.messages.len() >= 2, "history must keep the reply");
    assert!(outcome.tokens >= 50, "tokens counted: {}", outcome.tokens);
}

#[tokio::test]
async fn tool_call_limit_stops_extra_calls_and_keeps_history_valid() {
    let provider = Scripted {
        steps: Mutex::new(VecDeque::from(vec![reply_calls(&["a", "b", "c"])])),
    };
    let tools = CountingTools::default();
    let config = SessionConfig {
        max_tool_calls: 2,
        ..SessionConfig::default()
    };
    let (link, _rx) = link();
    let outcome = run_session(
        &provider,
        &tools,
        vec![Message::User("go".into())],
        &config,
        &link,
    )
    .await;

    assert_eq!(outcome.reason, EndReason::Limit(Limit::ToolCalls(2)));
    assert_eq!(
        tools.runs.load(Ordering::SeqCst),
        2,
        "the third call did not run"
    );
    assert_eq!(outcome.executed_call_ids, vec!["a", "b"]);

    // Every tool call in the history has a result, the refused one an error.
    let results = outcome
        .messages
        .iter()
        .find_map(|message| match message {
            Message::ToolResults(results) => Some(results.clone()),
            _ => None,
        })
        .expect("tool results recorded");
    let ids: Vec<&str> = results.iter().map(|r| r.call_id.as_str()).collect();
    assert_eq!(ids, vec!["a", "b", "c"]);
    assert!(results[2].is_error);
    assert!(results[2].content.contains("tool call limit reached (2)"));
}

#[tokio::test]
async fn calls_within_the_limit_all_run() {
    let provider = Scripted {
        steps: Mutex::new(VecDeque::from(vec![
            reply_calls(&["a", "b"]),
            reply_text("ok"),
        ])),
    };
    let tools = CountingTools::default();
    let config = SessionConfig {
        max_tool_calls: 2,
        ..SessionConfig::default()
    };
    let (link, _rx) = link();
    let outcome = run_session(
        &provider,
        &tools,
        vec![Message::User("go".into())],
        &config,
        &link,
    )
    .await;
    assert_eq!(outcome.reason, EndReason::Done);
    assert_eq!(tools.runs.load(Ordering::SeqCst), 2);
}

/// A provider that always fails with the same error, and names its kind.
struct Failing {
    kind: Option<ProviderKind>,
}

impl Provider for Failing {
    fn stream<'a>(
        &'a self,
        _messages: &'a [Message],
        _tools: &'a [ToolDef],
    ) -> BoxFuture<'a, Result<EventStream<'a>, ProviderError>> {
        Box::pin(async {
            Err(ProviderError::Request {
                status: Some(401),
                message: "invalid x-api-key".to_string(),
            })
        })
    }

    fn kind(&self) -> Option<ProviderKind> {
        self.kind
    }
}

async fn run_plain(provider: &dyn Provider) -> crate::session::SessionOutcome {
    let config = SessionConfig {
        max_retries: 0,
        ..SessionConfig::default()
    };
    let (link, _rx) = link();
    let tools = CountingTools::default();
    run_session(
        provider,
        &tools,
        vec![Message::User("hi".into())],
        &config,
        &link,
    )
    .await
}

#[tokio::test]
async fn reported_tokens_count_only_provider_usage() {
    let usage = Reply {
        usage: Some(TokenUsage {
            input_tokens: 10,
            output_tokens: 5,
            total_tokens: 15,
        }),
        ..reply_text("done")
    };
    let provider = Scripted {
        steps: Mutex::new(VecDeque::from([usage])),
    };
    let outcome = run_plain(&provider).await;
    assert_eq!(outcome.reported_tokens, 15);
    assert_eq!(outcome.tokens, 15);
}

#[tokio::test]
async fn estimated_tokens_are_not_reported() {
    let provider = Scripted {
        steps: Mutex::new(VecDeque::from([reply_text(&"a".repeat(400))])),
    };
    let outcome = run_plain(&provider).await;
    assert!(
        outcome.tokens >= 100,
        "estimate counted: {}",
        outcome.tokens
    );
    assert_eq!(outcome.reported_tokens, 0, "no usage was reported");
}

#[tokio::test]
async fn provider_error_names_the_provider_and_hides_the_key() {
    let provider = Failing {
        kind: Some(ProviderKind::Anthropic),
    };
    let outcome = run_plain(&provider).await;
    let EndReason::Error(text) = &outcome.reason else {
        panic!("expected a provider error, got {:?}", outcome.reason);
    };
    assert!(text.starts_with("Anthropic request failed"), "text: {text}");
    assert!(text.contains("invalid x-api-key"), "cause kept: {text}");
    assert!(!text.contains("sk-"), "no key-like text: {text}");
}

#[tokio::test]
async fn provider_without_a_kind_is_named_generically() {
    let outcome = run_plain(&Failing { kind: None }).await;
    let EndReason::Error(text) = &outcome.reason else {
        panic!("expected a provider error, got {:?}", outcome.reason);
    };
    assert!(
        text.starts_with("AI provider request failed"),
        "text: {text}"
    );
}
