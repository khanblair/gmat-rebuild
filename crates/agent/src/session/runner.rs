//! The session loop: stream a reply, run its tool calls, repeat.

use std::time::{Duration, Instant};

use futures::StreamExt;
use providers::{Message, Provider, ProviderError, ProviderKind, Reply, StreamEvent, ToolDef};

use super::{
    EndReason, Limit, SessionConfig, SessionEvent, SessionLink, SessionOutcome, SessionState,
};
use crate::{MAX_RETRY_WAIT, Tools, retry_delay};

/// Why one attempt to read a reply did not give a reply.
enum Failure {
    Provider(ProviderError),
    Ended(EndReason),
}

pub(super) struct Session<'a> {
    pub(super) provider: &'a dyn Provider,
    pub(super) tools: &'a dyn Tools,
    pub(super) config: &'a SessionConfig,
    pub(super) link: &'a SessionLink,
    pub(super) messages: Vec<Message>,
    pub(super) executed: Vec<String>,
    state: SessionState,
    started: Instant,
    /// Time spent waiting for approvals. It does not count against the limit.
    pub(super) paused: Duration,
    tokens: u64,
    /// Tokens the provider reported, without any estimate.
    reported_tokens: u64,
    turns: usize,
    /// Tool calls that have run or started a run in this session.
    pub(super) tool_calls: usize,
    /// Set once a call is refused for the tool call limit. Ends the session.
    pub(super) tool_limit_hit: Option<Limit>,
}

/// Run one session to its end.
///
/// The model replies, its tool calls run, and this repeats until the model
/// replies without a tool call, the user stops it, a limit is reached or the
/// provider fails. Progress goes out on `link.events`; a missing receiver does
/// not stop the session. Whatever the end, every tool call in the returned
/// history has a result.
///
/// While a reply streams, a stop or the time limit drops the stream and keeps
/// the text so far. While a call waits for approval, a stop drops the wait.
/// A tool that is running is never cut short: it finishes, its result is
/// recorded, and then the session ends.
pub async fn run_session(
    provider: &dyn Provider,
    tools: &dyn Tools,
    messages: Vec<Message>,
    config: &SessionConfig,
    link: &SessionLink,
) -> SessionOutcome {
    let session = Session {
        provider,
        tools,
        config,
        link,
        messages,
        executed: Vec::new(),
        state: SessionState::Idle,
        started: Instant::now(),
        paused: Duration::ZERO,
        tokens: 0,
        reported_tokens: 0,
        turns: 0,
        tool_calls: 0,
        tool_limit_hit: None,
    };
    session.run().await
}

impl Session<'_> {
    async fn run(mut self) -> SessionOutcome {
        self.sync_limit();
        let defs = self.tools.definitions();
        let reason = loop {
            if let Some(reason) = self.interruption() {
                break reason;
            }
            if self.turns >= self.config.max_turns {
                break EndReason::Limit(Limit::Turns(self.config.max_turns));
            }
            if let Some(reason) = self.take_turn(&defs).await {
                break reason;
            }
        };
        self.set_state(SessionState::Ended(reason.clone()));
        self.emit(SessionEvent::Ended(reason.clone()));
        SessionOutcome {
            reason,
            messages: self.messages,
            executed_call_ids: self.executed,
            turns: self.turns,
            tokens: self.tokens,
            reported_tokens: self.reported_tokens,
        }
    }

    pub(super) fn emit(&self, event: SessionEvent) {
        // No receiver is not a reason to stop the session.
        let _ = self.link.events.send(event);
    }

    pub(super) fn set_state(&mut self, state: SessionState) {
        if self.state != state {
            self.state = state.clone();
            self.emit(SessionEvent::StateChanged(state));
        }
    }

    fn active_elapsed(&self) -> Duration {
        self.started.elapsed().saturating_sub(self.paused)
    }

    /// Publishes the instant the time limit runs out on the stop handle, so
    /// a tool that waits (a run wait) can end when the session does. The
    /// instant is `started + max_wall_time + paused`, the same rule as
    /// `active_elapsed`.
    pub(super) fn sync_limit(&self) {
        let at = self
            .config
            .max_wall_time
            .map(|max| self.started + max + self.paused);
        self.link.stop.set_limit_at(at);
    }

    /// A stop or a limit that is already reached.
    pub(super) fn interruption(&self) -> Option<EndReason> {
        if self.link.stop.is_stopped() {
            return Some(EndReason::Stopped);
        }
        if let Some(limit) = self.tool_limit_hit {
            return Some(EndReason::Limit(limit));
        }
        if let Some(max) = self.config.max_wall_time
            && self.active_elapsed() >= max
        {
            return Some(EndReason::Limit(Limit::WallTime(max)));
        }
        if let Some(max) = self.config.max_total_tokens
            && self.tokens >= max
        {
            return Some(EndReason::Limit(Limit::Tokens(max)));
        }
        None
    }

    /// Resolves when the user stops or the time limit runs out.
    async fn interrupted(&self) -> EndReason {
        let time_limit = async {
            match self.config.max_wall_time {
                Some(max) => {
                    tokio::time::sleep(max.saturating_sub(self.active_elapsed())).await;
                    EndReason::Limit(Limit::WallTime(max))
                }
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            () = self.link.stop.stopped() => EndReason::Stopped,
            reason = time_limit => reason,
        }
    }

    /// One reply and its tool calls. `Some` means the session ends.
    async fn take_turn(&mut self, defs: &[ToolDef]) -> Option<EndReason> {
        self.turns += 1;
        self.set_state(SessionState::Streaming);
        let mut partial = String::new();
        let reply = match self.read_reply(defs, &mut partial).await {
            Ok(reply) => reply,
            Err(reason) => {
                self.keep_partial_text(partial);
                return Some(reason);
            }
        };
        let (used, reported) = match &reply.usage {
            Some(usage) => (usage.total_tokens, usage.total_tokens),
            None => (self.estimate_tokens(&reply), 0),
        };
        self.tokens = self.tokens.saturating_add(used);
        self.reported_tokens = self.reported_tokens.saturating_add(reported);
        let calls = reply.tool_calls.clone();
        self.messages.push(Message::Assistant {
            text: reply.text,
            tool_calls: reply.tool_calls,
            provider_data: reply.provider_data,
        });
        if calls.is_empty() {
            return Some(EndReason::Done);
        }
        self.run_tool_calls(&calls).await;
        // A stored plan ends the turn: the user answers it before the agent goes on.
        if self.tools.plan_proposed() {
            return Some(EndReason::Done);
        }
        None
    }

    /// Tokens for a reply that reported no usage: the bytes of the messages
    /// sent and of the reply, at about four bytes per token, rounded up. Call
    /// it before the reply is added to the history.
    fn estimate_tokens(&self, reply: &Reply) -> u64 {
        let sent = serde_json::to_string(&self.messages).map_or(0, |json| json.len());
        let received = reply.text.len()
            + reply
                .tool_calls
                .iter()
                .map(|call| call.name.len() + call.arguments.to_string().len())
                .sum::<usize>();
        ((sent + received) as u64).div_ceil(4)
    }

    fn keep_partial_text(&mut self, partial: String) {
        if !partial.is_empty() {
            self.messages.push(Message::Assistant {
                text: partial,
                tool_calls: Vec::new(),
                provider_data: None,
            });
        }
    }

    /// Read one reply, retrying a failed call only while no text went out.
    async fn read_reply(&self, defs: &[ToolDef], partial: &mut String) -> Result<Reply, EndReason> {
        let mut attempt = 0;
        loop {
            let err = match self.read_once(defs, partial).await {
                Ok(reply) => return Ok(reply),
                Err(Failure::Ended(reason)) => return Err(reason),
                Err(Failure::Provider(err)) => err,
            };
            let may_retry =
                err.is_retryable() && partial.is_empty() && attempt < self.config.max_retries;
            let delay = retry_delay(&err, self.config.base_backoff, attempt);
            if !may_retry || delay > MAX_RETRY_WAIT {
                return Err(EndReason::Error(self.provider_failure(&err)));
            }
            tokio::select! {
                reason = self.interrupted() => return Err(reason),
                () = tokio::time::sleep(delay) => {}
            }
            attempt += 1;
        }
    }

    /// The error text for a failed provider call, naming the provider first.
    /// `ProviderError` text is already free of keys and request bodies.
    fn provider_failure(&self, err: &ProviderError) -> String {
        let name = self
            .provider
            .kind()
            .map_or("AI provider", ProviderKind::display_name);
        format!("{name} request failed: {err}")
    }

    async fn read_once(&self, defs: &[ToolDef], partial: &mut String) -> Result<Reply, Failure> {
        tokio::select! {
            biased;
            reason = self.interrupted() => Err(Failure::Ended(reason)),
            result = self.stream_reply(defs, partial) => result.map_err(Failure::Provider),
        }
    }

    async fn stream_reply(
        &self,
        defs: &[ToolDef],
        partial: &mut String,
    ) -> Result<Reply, ProviderError> {
        let mut stream = self.provider.stream(&self.messages, defs).await?;
        while let Some(event) = stream.next().await {
            match event? {
                StreamEvent::TextDelta(delta) => self.push_delta(delta, partial),
                StreamEvent::ReasoningDelta(delta) => self.push_reasoning(delta),
                StreamEvent::Done(reply) => return Ok(reply),
                StreamEvent::ToolCall(_) => {}
            }
        }
        Err(ProviderError::IncompleteStream)
    }

    fn push_reasoning(&self, delta: String) {
        if !delta.is_empty() {
            self.emit(SessionEvent::ReasoningDelta(delta));
        }
    }

    fn push_delta(&self, delta: String, partial: &mut String) {
        if !delta.is_empty() {
            partial.push_str(&delta);
            self.emit(SessionEvent::TextDelta(delta));
        }
    }
}
