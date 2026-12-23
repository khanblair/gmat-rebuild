//! Running the tool calls of one reply.

use std::time::Instant;

use providers::{Message, ToolCall, ToolResult};

use super::runner::Session;
use super::{EndReason, Limit, SessionEvent, SessionState};
use crate::question::answer_content;
use crate::{ApprovalDecision, CallStart, PendingCall, PendingQuestion, ToolError};

/// What came of one call.
struct CallEnd {
    result: ToolResult,
    /// The action ran, whether or not it succeeded.
    executed: bool,
}

impl Session<'_> {
    /// Run each call in order and record one result per call.
    ///
    /// Once a stop or a limit is seen, the calls left do not run; each gets an
    /// error result so the history stays complete.
    pub(super) async fn run_tool_calls(&mut self, calls: &[ToolCall]) {
        let mut results = Vec::with_capacity(calls.len());
        for call in calls {
            self.emit(SessionEvent::ToolStarted {
                id: call.id.clone(),
                name: call.name.clone(),
                arguments: call.arguments.clone(),
            });
            let end = match self.interruption() {
                Some(reason) => skipped(call, &reason),
                None => self.run_within_limit(call).await,
            };
            if end.executed {
                self.executed.push(call.id.clone());
            }
            self.emit(SessionEvent::ToolFinished {
                id: end.result.call_id.clone(),
                name: end.result.tool_name.clone(),
                is_error: end.result.is_error,
                content: end.result.content.clone(),
            });
            results.push(end.result);
        }
        self.messages.push(Message::ToolResults(results));
    }

    /// Runs the call unless the session has used its tool call limit. The call past the
    /// limit gets an error result and ends the session after this reply.
    async fn run_within_limit(&mut self, call: &ToolCall) -> CallEnd {
        let limit = self.config.max_tool_calls;
        if self.tool_calls >= limit {
            let reason = Limit::ToolCalls(limit);
            self.tool_limit_hit = Some(reason);
            return skipped(call, &EndReason::Limit(reason));
        }
        self.tool_calls += 1;
        self.run_one(call).await
    }

    async fn run_one(&mut self, call: &ToolCall) -> CallEnd {
        let tools = self.tools;
        match tools.start_call(call).await {
            CallStart::Run(action) => {
                self.set_state(SessionState::RunningTool);
                // Not raced with a stop: a running tool finishes.
                finished(call, action.await)
            }
            CallStart::Pending(pending) => self.wait_for_decision(call, pending).await,
            CallStart::Question(question) => self.wait_for_answer(call, question).await,
        }
    }

    /// Waits for the user's answer to a question. The wait is paused time, as an approval
    /// wait is. A stop ends it with no answer, and the result says so.
    async fn wait_for_answer(&mut self, call: &ToolCall, pending: PendingQuestion<'_>) -> CallEnd {
        let PendingQuestion { request, answer } = pending;
        self.set_state(SessionState::AwaitingAnswer);
        self.emit(SessionEvent::QuestionAsked {
            call_id: call.id.clone(),
            request: request.clone(),
        });
        let waiting_since = Instant::now();
        let reply = tokio::select! {
            biased;
            () = self.link.stop.stopped() => None,
            answered = answer => answered,
        };
        self.paused += waiting_since.elapsed();
        self.sync_limit();
        self.set_state(SessionState::RunningTool);
        CallEnd {
            result: ToolResult {
                call_id: call.id.clone(),
                tool_name: call.name.clone(),
                content: answer_content(&request, reply),
                is_error: false,
            },
            // A question is not an action. Its answer is never re-run.
            executed: false,
        }
    }

    async fn wait_for_decision(&mut self, call: &ToolCall, pending: PendingCall<'_>) -> CallEnd {
        self.set_state(SessionState::AwaitingApproval);
        self.emit(SessionEvent::ApprovalNeeded {
            call_id: call.id.clone(),
            request_id: pending.request_id,
        });
        let waiting_since = Instant::now();
        let decision = tokio::select! {
            biased;
            () = self.link.stop.stopped() => None,
            decided = pending.decision => Some(decided),
        };
        self.paused += waiting_since.elapsed();
        self.sync_limit();
        match decision {
            Some(ApprovalDecision::Approved(action)) => {
                self.set_state(SessionState::RunningTool);
                // Not raced with a stop: an approved action finishes too.
                finished(call, action.await)
            }
            Some(ApprovalDecision::Rejected(err) | ApprovalDecision::Cancelled(err)) => {
                self.set_state(SessionState::RunningTool);
                not_run(call, &err.message)
            }
            None => skipped(call, &EndReason::Stopped),
        }
    }
}

fn finished(call: &ToolCall, outcome: Result<String, ToolError>) -> CallEnd {
    let (content, is_error) = match outcome {
        Ok(content) => (content, false),
        Err(err) => (format!("error: {err}"), true),
    };
    CallEnd {
        result: ToolResult {
            call_id: call.id.clone(),
            tool_name: call.name.clone(),
            content,
            is_error,
        },
        executed: true,
    }
}

fn not_run(call: &ToolCall, why: &str) -> CallEnd {
    CallEnd {
        result: ToolResult {
            call_id: call.id.clone(),
            tool_name: call.name.clone(),
            content: format!("error: not run, {why}"),
            is_error: true,
        },
        executed: false,
    }
}

fn skipped(call: &ToolCall, reason: &EndReason) -> CallEnd {
    not_run(call, &format!("the session ended ({reason})"))
}
