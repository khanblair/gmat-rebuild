//! Types for tool calls that wait for a decision made outside the agent.

use std::fmt;

use futures::future::BoxFuture;

use crate::{AskAnswer, AskRequest, ToolError};

/// What was decided about a call that needed approval.
///
/// The agent crate cannot approve anything. Whoever holds the other end of
/// the decision (the action layer) resolves the future with one of these.
/// The decision runs nothing: approval hands back the action's future, and the
/// session awaits it after it moves to `running-tool`. A stop that arrives
/// before that point drops only an action that has not started.
pub enum ApprovalDecision<'a> {
    /// Approved. Awaiting the future runs the action.
    Approved(BoxFuture<'a, Result<String, ToolError>>),
    /// The user said no. The action does not run.
    Rejected(ToolError),
    /// The request was withdrawn before a decision. The action does not run.
    Cancelled(ToolError),
}

impl fmt::Debug for ApprovalDecision<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Approved(_) => f.write_str("Approved(..)"),
            Self::Rejected(err) => f.debug_tuple("Rejected").field(err).finish(),
            Self::Cancelled(err) => f.debug_tuple("Cancelled").field(err).finish(),
        }
    }
}

/// A call that is held until someone decides.
pub struct PendingCall<'a> {
    /// Identifies the approval request for the panel.
    pub request_id: String,
    /// Resolves when the decision is made. Dropping it withdraws the wait.
    pub decision: BoxFuture<'a, ApprovalDecision<'a>>,
}

/// A question the agent asks the user. It is not an approval: its answer is
/// conversation text only.
pub struct PendingQuestion<'a> {
    /// The checked question, shown in the chat.
    pub request: AskRequest,
    /// Resolves with the user's answer, or `None` when the wait ends with no answer.
    pub answer: BoxFuture<'a, Option<AskAnswer>>,
}

/// How a tool call begins.
pub enum CallStart<'a> {
    /// No approval needed. The future runs the action.
    Run(BoxFuture<'a, Result<String, ToolError>>),
    /// The action needs approval first.
    Pending(PendingCall<'a>),
    /// The agent asks the user a question and waits for the answer.
    Question(PendingQuestion<'a>),
}
