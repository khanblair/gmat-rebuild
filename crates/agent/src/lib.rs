//! Multi-turn agent tool loop over the `providers` trait.

#![forbid(unsafe_code)]

mod action_tools;
mod approval;
mod approval_desk;
mod evaluation;
mod evaluation_checks;
mod evaluation_run;
mod plan;
mod question;
mod session;
mod view;

use std::time::Duration;

use futures::StreamExt;
use futures::future::BoxFuture;
use providers::{
    Message, Provider, ProviderError, Reply, StreamEvent, ToolCall, ToolDef, ToolResult,
};
use thiserror::Error;

pub use action_tools::{ActionTools, DEFAULT_RUN_POLL, DEFAULT_RUN_WAIT};
pub use approval::{ApprovalDecision, CallStart, PendingCall, PendingQuestion};
pub use approval_desk::{ApprovalDesk, ApprovedAction};
pub use evaluation::{
    ApprovalRecord, CheckDefinition, CheckReport, EvaluationError, EvaluationReport,
    EvaluationWorkspace, StartingFile, TaskDefinition, TaskReport, evaluate_task,
    prepare_workspace,
};
pub use plan::PROPOSE_PLAN_TOOL;
pub use question::{
    ASK_USER_TOOL, AskAnswer, AskOption, AskRequest, QuestionDesk, ask_user_definition,
};
pub use session::{
    DEFAULT_SYSTEM_PROMPT, EndReason, Limit, SessionConfig, SessionEvent, SessionLink,
    SessionOutcome, SessionState, StopHandle, run_session,
};
pub use view::{
    VIEW_ARRANGE_TOOL, VIEW_OPEN_TOOL, VIEW_SNAPSHOT_TOOL, ViewAnswer, ViewCall, ViewDesk,
    ViewKind, ViewRequest,
};

pub(crate) const MAX_RETRY_WAIT: Duration = Duration::from_secs(60);

/// Error returned when a tool fails to run.
#[derive(Debug, Clone, Error)]
#[error("{message}")]
pub struct ToolError {
    pub message: String,
}

impl ToolError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

/// Tool registry exposed to the agent loop.
pub trait Tools: Send + Sync {
    fn definitions(&self) -> Vec<ToolDef>;
    fn call<'a>(&'a self, call: &'a ToolCall) -> BoxFuture<'a, Result<String, ToolError>>;

    /// Begin a call for a session. The default runs it through `call`. A tool
    /// set that needs approval returns `CallStart::Pending`. The session does
    /// not race this future with a stop, so work done here (for example a
    /// blocking action moved to a thread) finishes and is recorded.
    fn start_call<'a>(&'a self, call: &'a ToolCall) -> BoxFuture<'a, CallStart<'a>> {
        Box::pin(async move { CallStart::Run(self.call(call)) })
    }
    /// True once a plan was stored in this turn. The session ends the turn after the calls of
    /// the reply that proposed it. The default is no plan.
    fn plan_proposed(&self) -> bool {
        false
    }
}

/// Execution limits and retry settings for a single agent run.
#[derive(Debug, Clone)]
pub struct AgentConfig {
    pub max_turns: usize,
    pub max_retries: usize,
    pub base_backoff: Duration,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            max_turns: 50,
            max_retries: 3,
            base_backoff: Duration::from_millis(200),
        }
    }
}

/// Errors produced by the agent loop, keeping the history and calls completed so far.
#[derive(Debug, Error)]
pub enum AgentError {
    #[error("provider error: {source}")]
    Provider {
        #[source]
        source: ProviderError,
        messages: Vec<Message>,
        executed_call_ids: Vec<String>,
    },
    #[error("turn limit reached ({limit})")]
    TurnLimit {
        limit: usize,
        messages: Vec<Message>,
        executed_call_ids: Vec<String>,
    },
}

impl AgentError {
    pub fn messages(&self) -> &[Message] {
        match self {
            Self::Provider { messages, .. } | Self::TurnLimit { messages, .. } => messages,
        }
    }

    pub fn executed_call_ids(&self) -> &[String] {
        match self {
            Self::Provider {
                executed_call_ids, ..
            }
            | Self::TurnLimit {
                executed_call_ids, ..
            } => executed_call_ids,
        }
    }
}

/// Final state after the agent loop finishes.
#[derive(Debug, Clone)]
pub struct AgentOutcome {
    pub text: String,
    pub turns: usize,
    pub messages: Vec<Message>,
    pub executed_call_ids: Vec<String>,
}

/// Run the agent loop until the model returns no tool calls or `max_turns` is reached.
///
/// Each tool call in a reply runs once; retries happen only before any tool in that turn runs.
/// Rate-limit and 5xx errors are retried up to `config.max_retries` times with backoff,
/// stopping immediately if the required wait exceeds 60 seconds.
pub async fn run_agent(
    provider: &dyn Provider,
    tools: &dyn Tools,
    mut messages: Vec<Message>,
    config: &AgentConfig,
) -> Result<AgentOutcome, AgentError> {
    let defs = tools.definitions();
    let mut executed_call_ids: Vec<String> = Vec::new();

    for turn in 1..=config.max_turns {
        let reply = match call_with_retry(provider, &messages, &defs, config).await {
            Ok(reply) => reply,
            Err(source) => {
                return Err(AgentError::Provider {
                    source,
                    messages,
                    executed_call_ids,
                });
            }
        };
        let text = reply.text.clone();
        let tool_calls = reply.tool_calls.clone();

        messages.push(Message::Assistant {
            text: reply.text,
            tool_calls: reply.tool_calls,
            provider_data: reply.provider_data,
        });

        if tool_calls.is_empty() {
            return Ok(AgentOutcome {
                text,
                turns: turn,
                messages,
                executed_call_ids,
            });
        }

        let results = execute_tool_calls(tools, &tool_calls, &mut executed_call_ids).await;
        messages.push(Message::ToolResults(results));
    }

    Err(AgentError::TurnLimit {
        limit: config.max_turns,
        messages,
        executed_call_ids,
    })
}

async fn execute_tool_calls(
    tools: &dyn Tools,
    calls: &[ToolCall],
    executed_call_ids: &mut Vec<String>,
) -> Vec<ToolResult> {
    let mut results = Vec::with_capacity(calls.len());
    for call in calls {
        let result = match tools.call(call).await {
            Ok(content) => ToolResult {
                call_id: call.id.clone(),
                tool_name: call.name.clone(),
                content,
                is_error: false,
            },
            Err(err) => ToolResult {
                call_id: call.id.clone(),
                tool_name: call.name.clone(),
                content: format!("error: {err}"),
                is_error: true,
            },
        };
        executed_call_ids.push(call.id.clone());
        results.push(result);
    }
    results
}

async fn call_with_retry(
    provider: &dyn Provider,
    messages: &[Message],
    tools: &[ToolDef],
    config: &AgentConfig,
) -> Result<Reply, ProviderError> {
    for attempt in 0..=config.max_retries {
        match collect_reply(provider, messages, tools).await {
            Ok(reply) => return Ok(reply),
            Err(err) if err.is_retryable() && attempt < config.max_retries => {
                let delay = retry_delay(&err, config.base_backoff, attempt);
                if delay > MAX_RETRY_WAIT {
                    return Err(err);
                }
                tokio::time::sleep(delay).await;
            }
            Err(err) => return Err(err),
        }
    }
    Err(ProviderError::IncompleteStream)
}

pub(crate) fn retry_delay(err: &ProviderError, base: Duration, attempt: usize) -> Duration {
    if let Some(server_delay) = err.retry_after() {
        return server_delay;
    }
    let factor = 1u32.checked_shl(attempt as u32).unwrap_or(u32::MAX);
    base.saturating_mul(factor)
}

async fn collect_reply(
    provider: &dyn Provider,
    messages: &[Message],
    tools: &[ToolDef],
) -> Result<Reply, ProviderError> {
    let mut stream = provider.stream(messages, tools).await?;
    while let Some(event) = stream.next().await {
        if let StreamEvent::Done(reply) = event? {
            return Ok(reply);
        }
    }
    Err(ProviderError::IncompleteStream)
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    use providers::EventStream;
    use serde_json::json;

    use super::*;

    struct ScriptedProvider {
        steps: Mutex<VecDeque<Result<Reply, ProviderError>>>,
        calls: AtomicUsize,
    }

    impl ScriptedProvider {
        fn new(steps: Vec<Result<Reply, ProviderError>>) -> Self {
            Self {
                steps: Mutex::new(steps.into()),
                calls: AtomicUsize::new(0),
            }
        }
    }

    impl Provider for ScriptedProvider {
        fn stream<'a>(
            &'a self,
            _messages: &'a [Message],
            _tools: &'a [ToolDef],
        ) -> BoxFuture<'a, Result<EventStream<'a>, ProviderError>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let next = self
                .steps
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(Err(ProviderError::IncompleteStream));
            Box::pin(async move {
                let reply = next?;
                let s = futures::stream::iter(vec![Ok(StreamEvent::Done(reply))]);
                Ok(Box::pin(s) as EventStream<'a>)
            })
        }
    }

    struct CountingTool {
        calls: AtomicUsize,
    }

    impl CountingTool {
        fn new() -> Self {
            Self {
                calls: AtomicUsize::new(0),
            }
        }
    }

    impl Tools for CountingTool {
        fn definitions(&self) -> Vec<ToolDef> {
            vec![ToolDef {
                name: "compute_dv".to_string(),
                description: "Compute delta-v".to_string(),
                schema: json!({ "type": "object" }),
            }]
        }

        fn call<'a>(&'a self, call: &'a ToolCall) -> BoxFuture<'a, Result<String, ToolError>> {
            let n = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
            let alt = call.arguments["alt_km"].as_i64().unwrap_or(0);
            Box::pin(async move { Ok(format!("run {n} alt {alt}")) })
        }
    }

    fn tool_reply(id: &str, alt_km: i64) -> Reply {
        Reply {
            text: String::new(),
            tool_calls: vec![ToolCall {
                id: id.to_string(),
                name: "compute_dv".to_string(),
                arguments: json!({ "alt_km": alt_km }),
            }],
            stop_reason: Some("tool_use".to_string()),
            provider_data: None,
            usage: None,
        }
    }

    fn text_reply(text: &str) -> Reply {
        Reply {
            text: text.to_string(),
            tool_calls: Vec::new(),
            stop_reason: Some("end_turn".to_string()),
            provider_data: None,
            usage: None,
        }
    }

    fn fast_cfg(max_turns: usize) -> AgentConfig {
        AgentConfig {
            max_turns,
            max_retries: 3,
            base_backoff: Duration::from_millis(1),
        }
    }

    #[tokio::test]
    async fn repeated_tool_call_id_across_turns_runs_each_time() {
        let provider = ScriptedProvider::new(vec![
            Ok(tool_reply("call#compute_dv#0", 400)),
            Ok(tool_reply("call#compute_dv#0", 800)),
            Ok(text_reply("done")),
        ]);
        let tools = CountingTool::new();
        let out = run_agent(
            &provider,
            &tools,
            vec![Message::User("compute".into())],
            &fast_cfg(5),
        )
        .await
        .unwrap();

        assert_eq!(out.turns, 3);
        assert_eq!(tools.calls.load(Ordering::SeqCst), 2);
        assert_eq!(
            out.executed_call_ids,
            vec!["call#compute_dv#0", "call#compute_dv#0"]
        );
    }

    #[tokio::test]
    async fn turn_limit_error_carries_history_and_executed_calls() {
        let provider =
            ScriptedProvider::new(vec![Ok(tool_reply("c1", 400)), Ok(tool_reply("c2", 800))]);
        let tools = CountingTool::new();
        let err = run_agent(
            &provider,
            &tools,
            vec![Message::User("loop".into())],
            &fast_cfg(2),
        )
        .await
        .unwrap_err();

        assert!(matches!(err, AgentError::TurnLimit { limit: 2, .. }));
        assert_eq!(err.executed_call_ids(), &["c1", "c2"]);
        // User + (Assistant + ToolResults) * 2
        assert_eq!(err.messages().len(), 5);
    }

    #[tokio::test]
    async fn provider_error_after_tool_run_carries_history_and_executed_calls() {
        let provider = ScriptedProvider::new(vec![
            Ok(tool_reply("c1", 400)),
            Err(ProviderError::Request {
                status: Some(400),
                message: "bad request".to_string(),
            }),
        ]);
        let tools = CountingTool::new();
        let err = run_agent(
            &provider,
            &tools,
            vec![Message::User("go".into())],
            &fast_cfg(5),
        )
        .await
        .unwrap_err();

        assert!(matches!(err, AgentError::Provider { .. }));
        assert_eq!(err.executed_call_ids(), &["c1"]);
        // User + Assistant(turn 1) + ToolResults(turn 1)
        assert_eq!(err.messages().len(), 3);
    }

    #[tokio::test]
    async fn retry_after_above_60s_returns_rate_limit_without_sleeping() {
        let provider = ScriptedProvider::new(vec![
            Err(ProviderError::RateLimited {
                status: 429,
                message: "try later".to_string(),
                retry_after_ms: Some(61_000),
            }),
            Ok(text_reply("should not be reached")),
        ]);
        let tools = CountingTool::new();
        let start = Instant::now();
        let err = run_agent(
            &provider,
            &tools,
            vec![Message::User("hi".into())],
            &fast_cfg(3),
        )
        .await
        .unwrap_err();

        assert!(start.elapsed() < Duration::from_secs(1));
        assert_eq!(provider.calls.load(Ordering::SeqCst), 1);
        assert!(matches!(
            err,
            AgentError::Provider {
                source: ProviderError::RateLimited {
                    status: 429,
                    retry_after_ms: Some(61_000),
                    ..
                },
                ..
            }
        ));
    }
}
