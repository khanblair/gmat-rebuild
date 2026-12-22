//! Scripted provider and tools for session tests.
#![allow(dead_code)]

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use agent::{
    ApprovalDecision, CallStart, PendingCall, SessionConfig, SessionEvent, SessionLink, StopHandle,
    ToolError, Tools,
};
use futures::StreamExt;
use futures::future::BoxFuture;
use providers::{
    EventStream, Message, Provider, ProviderError, Reply, StreamEvent, TokenUsage, ToolCall,
    ToolDef,
};
use serde_json::json;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::sync::{Notify, oneshot};

enum Item {
    Event(Result<StreamEvent, ProviderError>),
    Wait(Duration),
}

/// What one call to the provider does.
pub struct Script {
    start_error: Option<ProviderError>,
    items: Vec<Item>,
    hang: bool,
}

impl Script {
    /// Stream the deltas, then finish with `reply`.
    pub fn reply(deltas: &[&str], reply: Reply) -> Self {
        let mut items: Vec<Item> = deltas.iter().map(|d| delta(d)).collect();
        items.push(Item::Event(Ok(StreamEvent::Done(reply))));
        Self {
            start_error: None,
            items,
            hang: false,
        }
    }

    /// Stream the deltas, then wait forever.
    pub fn hang_after(deltas: &[&str]) -> Self {
        Self {
            start_error: None,
            items: deltas.iter().map(|d| delta(d)).collect(),
            hang: true,
        }
    }

    /// Fail before any event.
    pub fn fail_start(err: ProviderError) -> Self {
        Self {
            start_error: Some(err),
            items: Vec::new(),
            hang: false,
        }
    }

    /// Stream the deltas, then fail.
    pub fn fail_after(deltas: &[&str], err: ProviderError) -> Self {
        let mut items: Vec<Item> = deltas.iter().map(|d| delta(d)).collect();
        items.push(Item::Event(Err(err)));
        Self {
            start_error: None,
            items,
            hang: false,
        }
    }

    /// Wait, then finish with `reply`.
    pub fn slow(wait: Duration, reply: Reply) -> Self {
        Self {
            start_error: None,
            items: vec![Item::Wait(wait), Item::Event(Ok(StreamEvent::Done(reply)))],
            hang: false,
        }
    }
}

fn delta(text: &str) -> Item {
    Item::Event(Ok(StreamEvent::TextDelta(text.to_string())))
}

pub struct Scripted {
    scripts: Mutex<VecDeque<Script>>,
    pub streams_started: AtomicUsize,
    /// History length seen by each call.
    pub seen_lens: Mutex<Vec<usize>>,
}

impl Scripted {
    pub fn new(scripts: Vec<Script>) -> Self {
        Self {
            scripts: Mutex::new(scripts.into()),
            streams_started: AtomicUsize::new(0),
            seen_lens: Mutex::new(Vec::new()),
        }
    }

    pub fn streams(&self) -> usize {
        self.streams_started.load(Ordering::SeqCst)
    }
}

async fn next_item(item: Item) -> Option<Result<StreamEvent, ProviderError>> {
    match item {
        Item::Event(event) => Some(event),
        Item::Wait(wait) => {
            tokio::time::sleep(wait).await;
            None
        }
    }
}

/// A decision with an action that owns everything it needs.
pub type Decision = ApprovalDecision<'static>;

/// Approved: the action succeeds or fails at once when awaited.
pub fn approved(result: Result<String, ToolError>) -> Decision {
    ApprovalDecision::Approved(Box::pin(async move { result }))
}

async fn decision<'a>(rx: oneshot::Receiver<Decision>) -> ApprovalDecision<'a> {
    // `ApprovalDecision` is invariant in its lifetime, so rebuild it.
    match rx.await {
        Ok(ApprovalDecision::Approved(action)) => ApprovalDecision::Approved(action),
        Ok(ApprovalDecision::Rejected(err)) => ApprovalDecision::Rejected(err),
        Ok(ApprovalDecision::Cancelled(err)) => ApprovalDecision::Cancelled(err),
        Err(_) => ApprovalDecision::Cancelled(ToolError::new("approval dropped")),
    }
}

impl Provider for Scripted {
    fn stream<'a>(
        &'a self,
        messages: &'a [Message],
        _tools: &'a [ToolDef],
    ) -> BoxFuture<'a, Result<EventStream<'a>, ProviderError>> {
        self.streams_started.fetch_add(1, Ordering::SeqCst);
        self.seen_lens.lock().unwrap().push(messages.len());
        let script = self.scripts.lock().unwrap().pop_front();
        Box::pin(async move {
            let script = script.ok_or(ProviderError::IncompleteStream)?;
            if let Some(err) = script.start_error {
                return Err(err);
            }
            let events = futures::stream::iter(script.items).filter_map(next_item);
            let stream: EventStream<'a> = if script.hang {
                Box::pin(events.chain(futures::stream::pending()))
            } else {
                Box::pin(events)
            };
            Ok(stream)
        })
    }
}

pub fn usage(total: u64) -> Option<TokenUsage> {
    Some(TokenUsage {
        input_tokens: total / 2,
        output_tokens: total - total / 2,
        total_tokens: total,
    })
}

pub fn text_reply(text: &str) -> Reply {
    Reply {
        text: text.to_string(),
        tool_calls: Vec::new(),
        stop_reason: Some("end_turn".to_string()),
        provider_data: None,
        usage: None,
    }
}

pub fn tool_reply(ids: &[&str]) -> Reply {
    Reply {
        text: String::new(),
        tool_calls: ids
            .iter()
            .map(|id| ToolCall {
                id: (*id).to_string(),
                name: "compute_dv".to_string(),
                arguments: json!({ "alt_km": 400 }),
            })
            .collect(),
        stop_reason: Some("tool_use".to_string()),
        provider_data: None,
        usage: None,
    }
}

pub fn with_usage(mut reply: Reply, total: u64) -> Reply {
    reply.usage = usage(total);
    reply
}

pub fn rate_limited() -> ProviderError {
    ProviderError::RateLimited {
        status: 429,
        message: "slow down".to_string(),
        retry_after_ms: Some(1),
    }
}

pub fn server_error() -> ProviderError {
    ProviderError::Server {
        status: 503,
        message: "down".to_string(),
    }
}

/// What a tool does for one call id.
pub enum Behavior {
    Fail(&'static str),
    /// Say it started, then wait for `release`.
    Gate {
        started: Arc<Notify>,
        release: Arc<Notify>,
    },
    /// Sleep, then succeed.
    Sleep(Duration),
    /// Ask for approval; the test decides through the sender.
    Approval(oneshot::Receiver<Decision>),
}

/// Tools that succeed unless a call id has a `Behavior`.
#[derive(Default)]
pub struct TestTools {
    behaviors: Mutex<HashMap<String, Behavior>>,
    /// Call ids whose action body ran.
    pub ran: Mutex<Vec<String>>,
}

impl TestTools {
    pub fn with(self, id: &str, behavior: Behavior) -> Self {
        self.behaviors
            .lock()
            .unwrap()
            .insert(id.to_string(), behavior);
        self
    }

    /// A call that waits for approval. Send the decision on the sender.
    pub fn with_approval(self, id: &str) -> (Self, oneshot::Sender<Decision>) {
        let (tx, rx) = oneshot::channel();
        (self.with(id, Behavior::Approval(rx)), tx)
    }

    pub fn ran(&self) -> Vec<String> {
        self.ran.lock().unwrap().clone()
    }
}

impl Tools for TestTools {
    fn definitions(&self) -> Vec<ToolDef> {
        vec![ToolDef {
            name: "compute_dv".to_string(),
            description: "Compute delta-v".to_string(),
            schema: json!({ "type": "object" }),
        }]
    }

    fn call<'a>(&'a self, _call: &'a ToolCall) -> BoxFuture<'a, Result<String, ToolError>> {
        Box::pin(async { Err(ToolError::new("use start_call")) })
    }

    fn start_call<'a>(&'a self, call: &'a ToolCall) -> BoxFuture<'a, CallStart<'a>> {
        Box::pin(std::future::ready(self.begin(call)))
    }
}

impl TestTools {
    fn begin<'a>(&'a self, call: &'a ToolCall) -> CallStart<'a> {
        let behavior = self.behaviors.lock().unwrap().remove(&call.id);
        if let Some(Behavior::Approval(rx)) = behavior {
            return CallStart::Pending(PendingCall {
                request_id: format!("req-{}", call.id),
                decision: Box::pin(decision(rx)),
            });
        }
        let id = call.id.clone();
        CallStart::Run(Box::pin(async move {
            match behavior {
                Some(Behavior::Fail(message)) => return Err(ToolError::new(message)),
                Some(Behavior::Gate { started, release }) => {
                    started.notify_one();
                    release.notified().await;
                }
                Some(Behavior::Sleep(wait)) => tokio::time::sleep(wait).await,
                Some(Behavior::Approval(_)) | None => {}
            }
            self.ran.lock().unwrap().push(id.clone());
            Ok(format!("dv for {id}"))
        }))
    }
}

pub fn fast_config() -> SessionConfig {
    SessionConfig {
        max_turns: 10,
        max_retries: 3,
        base_backoff: Duration::from_millis(1),
        max_wall_time: None,
        max_total_tokens: None,
        max_tool_calls: 50,
    }
}

pub fn link() -> (SessionLink, UnboundedReceiver<SessionEvent>) {
    let (events, rx) = unbounded_channel();
    (
        SessionLink {
            events,
            stop: StopHandle::new(),
        },
        rx,
    )
}

/// Every event already sent.
pub fn drain(rx: &mut UnboundedReceiver<SessionEvent>) -> Vec<SessionEvent> {
    let mut events = Vec::new();
    while let Ok(event) = rx.try_recv() {
        events.push(event);
    }
    events
}

/// Wait until an event matches, keeping the ones seen on the way.
pub async fn wait_for(
    rx: &mut UnboundedReceiver<SessionEvent>,
    seen: &mut Vec<SessionEvent>,
    matches: impl Fn(&SessionEvent) -> bool,
) {
    while let Some(event) = rx.recv().await {
        let hit = matches(&event);
        seen.push(event);
        if hit {
            return;
        }
    }
    panic!("events ended before the expected one");
}

/// Every assistant tool call is answered, in order, by the next message.
pub fn assert_history_complete(messages: &[Message]) {
    for (index, message) in messages.iter().enumerate() {
        let Message::Assistant { tool_calls, .. } = message else {
            continue;
        };
        if tool_calls.is_empty() {
            continue;
        }
        let Some(Message::ToolResults(results)) = messages.get(index + 1) else {
            panic!("tool calls at {index} have no results: {messages:?}");
        };
        let wanted: Vec<&str> = tool_calls.iter().map(|c| c.id.as_str()).collect();
        let got: Vec<&str> = results.iter().map(|r| r.call_id.as_str()).collect();
        assert_eq!(wanted, got, "results do not match calls at {index}");
    }
}
