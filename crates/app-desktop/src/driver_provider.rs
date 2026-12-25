//! The agent's provider in `driver` builds, which are used to take screenshots of the app.
//!
//! It replies from a script and opens no connection. A driver build never builds a real
//! provider for the agent: without a script it answers every message with an error.
//!
//! `PERIAPSIS_DRIVER_AGENT_SCRIPT` names a JSON file. It holds a list of replies, used in order,
//! one for each request the agent makes. Each reply is an object with any of these fields:
//! `think` (reasoning), `text`, `calls` (a list of `{"name", "args"}`), `error` (the request
//! fails with this message), `pause_ms` (waited before the reply ends) and `tokens` (usage).

use std::collections::VecDeque;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use futures::StreamExt as _;
use futures::future::BoxFuture;
use providers::{
    EventStream, Message, Provider, ProviderError, Reply, StreamEvent, TokenUsage, ToolCall,
    ToolDef,
};
use serde_json::Value;

const SCRIPT_VARIABLE: &str = "PERIAPSIS_DRIVER_AGENT_SCRIPT";

/// One provider for the whole process, so the script goes on from one message to the next.
static SCRIPTED: LazyLock<Arc<dyn Provider>> = LazyLock::new(|| Arc::new(Scripted::load()));

/// The scripted provider.
pub(crate) fn scripted() -> Arc<dyn Provider> {
    Arc::clone(&SCRIPTED)
}

struct Scripted {
    /// The replies still to give, each with the number of its request.
    steps: Mutex<VecDeque<(usize, Value)>>,
}

impl Scripted {
    fn load() -> Self {
        let steps =
            read_script().unwrap_or_else(|message| vec![serde_json::json!({ "error": message })]);
        Self {
            steps: Mutex::new(steps.into_iter().enumerate().collect()),
        }
    }
}

fn read_script() -> Result<Vec<Value>, String> {
    let path = std::env::var_os(SCRIPT_VARIABLE).ok_or_else(|| {
        format!("This is a driver build: set {SCRIPT_VARIABLE} to use the agent.")
    })?;
    let text = std::fs::read_to_string(path).map_err(|err| format!("No script: {err}"))?;
    serde_json::from_str(&text).map_err(|err| format!("The script is not a list: {err}"))
}

/// The events of one scripted reply, in the order a provider streams them.
fn events(number: usize, step: &Value) -> Vec<StreamEvent> {
    let text = step["text"].as_str().unwrap_or_default().to_owned();
    let tool_calls: Vec<ToolCall> = step["calls"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(ix, call)| ToolCall {
            id: format!("driver-{number}-{ix}"),
            name: call["name"].as_str().unwrap_or_default().to_owned(),
            arguments: call["args"].clone(),
        })
        .collect();
    let mut events = Vec::new();
    if let Some(think) = step["think"].as_str() {
        events.push(StreamEvent::ReasoningDelta(think.to_owned()));
    }
    if !text.is_empty() {
        events.push(StreamEvent::TextDelta(text.clone()));
    }
    events.push(StreamEvent::Done(Reply {
        text,
        tool_calls,
        stop_reason: None,
        provider_data: None,
        usage: step["tokens"].as_u64().map(|total_tokens| TokenUsage {
            total_tokens,
            ..TokenUsage::default()
        }),
    }));
    events
}

/// The pause comes before the last event, so the panel shows the turn running.
async fn after_pause(event: StreamEvent, pause: Duration) -> Result<StreamEvent, ProviderError> {
    if matches!(event, StreamEvent::Done(_)) {
        tokio::time::sleep(pause).await;
    }
    Ok(event)
}

impl Provider for Scripted {
    fn stream<'a>(
        &'a self,
        _messages: &'a [Message],
        _tools: &'a [ToolDef],
    ) -> BoxFuture<'a, Result<EventStream<'a>, ProviderError>> {
        let next = self
            .steps
            .lock()
            .ok()
            .and_then(|mut steps| steps.pop_front());
        Box::pin(async move {
            let (number, step) = next.unwrap_or_else(|| {
                (
                    0,
                    serde_json::json!({ "text": "The script has no more replies." }),
                )
            });
            if let Some(message) = step["error"].as_str() {
                return Err(ProviderError::Request {
                    status: None,
                    message: message.to_owned(),
                });
            }
            let pause = Duration::from_millis(step["pause_ms"].as_u64().unwrap_or_default());
            let stream = futures::stream::iter(events(number, &step))
                .then(move |event| after_pause(event, pause));
            Ok(Box::pin(stream) as EventStream<'a>)
        })
    }
}
