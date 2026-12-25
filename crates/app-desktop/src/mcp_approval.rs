//! The approver the MCP server asks, and the approved run it returns. A request waits here for
//! the window's card; dropping the request before a verdict tells the window it was withdrawn.

use std::sync::Arc;

use app_core::actions::{ActionError, ActionSession, PendingSummary};
use app_core::audit::Actor;
use mcp::{ApprovedRun, Approver, BoxedFuture, Verdict};
use tokio::sync::{mpsc, oneshot};

use crate::mcp_wiring::NO_LONGER_PENDING;

/// What the approver sends to the window.
pub(crate) enum McpEvent {
    /// A request waits for a decision. The window shows it when the slot is free.
    Ask(McpAsk),
    /// The server withdrew a request (client gone, time limit or socket stop).
    Withdraw(String),
    /// A `run.start` waits until the window says no Apply is in progress. Dropping the sender
    /// refuses the call.
    Hold(oneshot::Sender<()>),
}

/// The result of an MCP run that was held for an Apply and never reached the session.
pub(crate) const NOT_STARTED: &str =
    "The run did not start: the app stopped serving this mission while an edit was being applied.";

/// One MCP request waiting for the user. Dropping it refuses the request.
pub(crate) struct McpAsk {
    pub(crate) id: String,
    pub(crate) session: Arc<ActionSession>,
    pub(crate) reply: oneshot::Sender<Verdict>,
}

/// Approves for one MCP client. The server holds it; the window answers its requests.
struct WindowApprover {
    session: Arc<ActionSession>,
    events: mpsc::UnboundedSender<McpEvent>,
}

/// The approver the server holds for one mission's socket.
pub(crate) fn window_approver(
    session: Arc<ActionSession>,
    events: mpsc::UnboundedSender<McpEvent>,
) -> Arc<dyn Approver> {
    Arc::new(WindowApprover { session, events })
}

impl Approver for WindowApprover {
    fn decide(&self, request: PendingSummary) -> BoxedFuture<'_, Verdict> {
        let session = Arc::clone(&self.session);
        let events = self.events.clone();
        Box::pin(async move {
            let (reply, answer) = oneshot::channel();
            let mut guard = WithdrawOnDrop {
                events: events.clone(),
                id: request.id.clone(),
                armed: true,
            };
            let ask = McpAsk {
                id: request.id,
                session,
                reply,
            };
            if events.send(McpEvent::Ask(ask)).is_err() {
                return refused(NO_LONGER_PENDING);
            }
            let verdict = answer.await.unwrap_or_else(|_| refused(NO_LONGER_PENDING));
            guard.armed = false;
            verdict
        })
    }

    fn before_run_start(&self) -> BoxedFuture<'_, Result<(), String>> {
        let events = self.events.clone();
        Box::pin(async move {
            let (reply, released) = oneshot::channel();
            let not_started = || NOT_STARTED.to_owned();
            events
                .send(McpEvent::Hold(reply))
                .map_err(|_| not_started())?;
            released.await.map_err(|_| not_started())
        })
    }
}

/// Tells the window the request was withdrawn when the approver's future is dropped before a
/// verdict: a client cancel, a disconnect, the time limit or a socket stop.
struct WithdrawOnDrop {
    events: mpsc::UnboundedSender<McpEvent>,
    id: String,
    armed: bool,
}

impl Drop for WithdrawOnDrop {
    fn drop(&mut self) {
        if self.armed {
            let _ = self.events.send(McpEvent::Withdraw(self.id.clone()));
        }
    }
}

pub(crate) fn refused(reason: &str) -> Verdict {
    Verdict::Refuse(reason.to_owned())
}

/// The approved run for `ask`. It runs on a blocking thread. A started run is listed by the
/// session, so the window follows it like any other run.
pub(crate) fn approved_run(ask: &McpAsk, grant_edits: bool) -> ApprovedRun {
    let session = Arc::clone(&ask.session);
    let id = ask.id.clone();
    Box::pin(async move {
        let blocking = tokio::task::spawn_blocking(move || {
            // The allowance is the MCP client's own: it does not cover the agent's edits.
            if grant_edits {
                let _ = session.allow_edit_for_session_as(Actor::Mcp);
            }
            session.approve(&id)
        });
        match blocking.await {
            Ok(result) => result,
            Err(_) => Err(ActionError::InvalidArguments {
                action: "approve".to_owned(),
                message: "the approval thread stopped early".to_owned(),
            }),
        }
    })
}
