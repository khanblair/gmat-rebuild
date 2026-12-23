//! Agent session: one user turn that streams, calls tools and can be stopped.

mod runner;
mod tool_phase;

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use providers::Message;
use serde_json::Value;

use crate::AskRequest;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::watch;

pub use runner::run_session;

/// A system prompt the caller may put first in the history.
pub const DEFAULT_SYSTEM_PROMPT: &str = "\
You help the user write, run and check GMAT missions.
Use the tools for every fact about the mission or a run.
Never say a run worked, finished or converged until a tool result shows its outcome.
Read the solver status in the run result before you call a run converged.
Give a number only when it comes from a tool result. If you have no such number, say so.
Do not guess, round or work out values yourself.
When a tool fails or is refused, say what happened and what you will try next.
Use short, plain sentences.
";

/// Why a session ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EndReason {
    /// The model replied without calling a tool.
    Done,
    /// The user stopped the session.
    Stopped,
    /// A limit was reached.
    Limit(Limit),
    /// The provider failed. The text is already free of keys.
    Error(String),
}

impl fmt::Display for EndReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Done => write!(f, "done"),
            Self::Stopped => write!(f, "stopped"),
            Self::Limit(limit) => write!(f, "{limit}"),
            Self::Error(message) => write!(f, "error: {message}"),
        }
    }
}

/// A limit that ends a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    Turns(usize),
    /// Tool calls run in this session. Calls past the limit do not run.
    ToolCalls(usize),
    WallTime(Duration),
    Tokens(u64),
}

impl fmt::Display for Limit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Turns(n) => write!(f, "turn limit reached ({n})"),
            Self::ToolCalls(n) => write!(f, "tool call limit reached ({n})"),
            Self::WallTime(d) => write!(f, "time limit reached ({} s)", d.as_secs()),
            Self::Tokens(n) => write!(f, "token limit reached ({n})"),
        }
    }
}

/// State of the session, as in the agent turn state machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionState {
    Idle,
    Streaming,
    AwaitingApproval,
    /// Waiting for the user to answer a question from the agent.
    AwaitingAnswer,
    RunningTool,
    Ended(EndReason),
}

/// Something the panel needs to show.
#[derive(Debug, Clone, PartialEq)]
pub enum SessionEvent {
    StateChanged(SessionState),
    TextDelta(String),
    /// Reasoning the model streams. It is for display only: it never enters the history
    /// and is never sent back to a provider.
    ReasoningDelta(String),
    /// Sent for every call in a reply, including a call that is skipped
    /// because the session is ending (its result then says it did not run).
    ToolStarted {
        id: String,
        name: String,
        arguments: Value,
    },
    ApprovalNeeded {
        call_id: String,
        request_id: String,
    },
    /// The agent asks the user a question. The answer comes back on `QuestionDesk`.
    QuestionAsked {
        call_id: String,
        request: AskRequest,
    },
    ToolFinished {
        id: String,
        name: String,
        is_error: bool,
        content: String,
    },
    /// The last event of a session.
    Ended(EndReason),
}

/// Limits and retry settings for one session.
#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub max_turns: usize,
    pub max_retries: usize,
    pub base_backoff: Duration,
    /// Time waiting for an approval does not count. `None` means no limit.
    pub max_wall_time: Option<Duration>,
    /// Counted from the usage the provider reports. A reply that reports none
    /// is estimated from its size, at about four bytes per token. `None` means
    /// no limit.
    pub max_total_tokens: Option<u64>,
    /// Tool calls one session may run, over all replies. A call past the limit does not run
    /// and gets an error result, and the session ends with `Limit::ToolCalls`.
    pub max_tool_calls: usize,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            max_turns: 50,
            max_retries: 3,
            base_backoff: Duration::from_millis(200),
            max_wall_time: Some(Duration::from_secs(10 * 60)),
            max_total_tokens: Some(1_000_000),
            max_tool_calls: 50,
        }
    }
}

#[cfg(test)]
mod tests;

/// Cloneable handle that asks a session to stop. It also tells the tools when
/// the session's time limit runs out, so a tool that waits can end in time.
#[derive(Debug, Clone)]
pub struct StopHandle {
    flag: Arc<watch::Sender<bool>>,
    limit_at: Arc<Mutex<Option<Instant>>>,
}

impl Default for StopHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl StopHandle {
    pub fn new() -> Self {
        Self {
            flag: Arc::new(watch::Sender::new(false)),
            limit_at: Arc::new(Mutex::new(None)),
        }
    }

    /// When the session's time limit runs out, or `None` when it has no
    /// limit. Time spent waiting for approval moves this later, as it does
    /// for the session.
    pub fn limit_at(&self) -> Option<Instant> {
        *self.limit_at.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Set by the session as it runs.
    pub(crate) fn set_limit_at(&self, at: Option<Instant>) {
        *self.limit_at.lock().unwrap_or_else(PoisonError::into_inner) = at;
    }

    /// Ask the session to stop. Stopping twice does nothing more.
    pub fn stop(&self) {
        self.flag.send_replace(true);
    }

    pub fn is_stopped(&self) -> bool {
        *self.flag.borrow()
    }

    pub(crate) async fn stopped(&self) {
        let mut rx = self.flag.subscribe();
        // The sender lives in `self`, so the wait cannot fail.
        let _ = rx.wait_for(|stopped| *stopped).await;
    }
}

/// The channel a session reports on, and the handle that stops it.
#[derive(Debug, Clone)]
pub struct SessionLink {
    pub events: UnboundedSender<SessionEvent>,
    pub stop: StopHandle,
}

/// What a session leaves behind.
#[derive(Debug, Clone)]
pub struct SessionOutcome {
    pub reason: EndReason,
    /// Every tool call in this history has a result, so it can be sent again.
    pub messages: Vec<Message>,
    /// Calls whose action ran, in order. Never run these again.
    pub executed_call_ids: Vec<String>,
    /// Replies the model started.
    pub turns: usize,
    /// Tokens counted against the limit: the reported total, plus an estimate for
    /// each reply that reported no usage.
    pub tokens: u64,
    /// Total tokens that providers reported, with no estimate added. Zero when
    /// no reply reported usage. Show this figure to the user.
    pub reported_tokens: u64,
}
