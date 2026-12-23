//! The approval loop of one evaluation, and the wind-down that ends what the
//! evaluation started. The fixed policy approves `read` and `edit` requests and
//! refuses `external` and `forbidden` ones. A request id the session does not
//! hold is refused too, so the agent is not left waiting on it.

use std::sync::Arc;

use app_core::actions::{ActionError, ActionSession};
use app_core::permissions::RiskClass;
use providers::{Message, Provider};
use serde_json::json;
use tokio::sync::mpsc;

use crate::evaluation::{ApprovalRecord, EvaluationError};
use crate::{
    ApprovalDesk, SessionConfig, SessionEvent, SessionLink, SessionOutcome, StopHandle, run_session,
};

#[cfg(test)]
mod tests;

/// What the approval loop needs besides the provider, the messages and the config.
pub(crate) struct ApprovalContext<'a> {
    pub tools: &'a crate::ActionTools,
    pub session: Arc<ActionSession>,
    pub desk: ApprovalDesk,
    pub stop: StopHandle,
}

/// Runs the session to its end, answering each approval request on the fixed
/// policy. Records are kept in `approvals` even when the run returns an error.
pub(crate) async fn run_with_approvals<P: Provider>(
    provider: &P,
    context: ApprovalContext<'_>,
    messages: Vec<Message>,
    config: &SessionConfig,
    approvals: &mut Vec<ApprovalRecord>,
) -> Result<SessionOutcome, EvaluationError> {
    let ApprovalContext {
        tools,
        session,
        desk,
        stop,
    } = context;
    let (events, mut receiver) = mpsc::unbounded_channel();
    let link = SessionLink { events, stop };
    let run = run_session(provider, tools, messages, config, &link);
    tokio::pin!(run);
    loop {
        tokio::select! {
            outcome = &mut run => return Ok(outcome),
            event = receiver.recv() => match event {
                Some(SessionEvent::ApprovalNeeded { request_id, .. }) => {
                    handle_approval(&session, &desk, &request_id, approvals).await?;
                }
                Some(_) => {}
                None => return Err(approval_error(
                    "agent event channel closed before the session ended",
                )),
            },
        }
    }
}

async fn handle_approval(
    session: &Arc<ActionSession>,
    desk: &ApprovalDesk,
    request_id: &str,
    records: &mut Vec<ApprovalRecord>,
) -> Result<(), EvaluationError> {
    let pending = session
        .pending_requests()
        .map_err(|error| approval_error(error.to_string()))?;
    let Some(request) = pending.into_iter().find(|request| request.id == request_id) else {
        refuse_unknown(session, desk, request_id, records);
        return Ok(());
    };
    let allowed = matches!(request.risk, RiskClass::Read | RiskClass::Edit);
    records.push(ApprovalRecord {
        request_id: request.id.clone(),
        action: request.action.clone(),
        risk: Some(request.risk),
        decision: if allowed { "approved" } else { "refused" }.to_string(),
    });
    if !allowed {
        session
            .reject(request_id)
            .map_err(|error| approval_error(error.to_string()))?;
        let _ = desk.reject(request_id);
        return Ok(());
    }
    let decider = Arc::clone(session);
    let id = request_id.to_string();
    let action: crate::ApprovedAction = Box::pin(async move {
        tokio::task::spawn_blocking(move || decider.approve(&id))
            .await
            .map_err(|_| ActionError::LockPoisoned)
            .and_then(|result| result)
    });
    if !desk.approve(request_id, action) {
        return Err(approval_error(format!(
            "approval request {request_id} was no longer waiting"
        )));
    }
    Ok(())
}

/// An id the session does not hold. It is refused in the session and on the
/// desk, so the agent stops waiting, and the evaluation goes on.
fn refuse_unknown(
    session: &ActionSession,
    desk: &ApprovalDesk,
    request_id: &str,
    records: &mut Vec<ApprovalRecord>,
) {
    // Both calls fail for an unknown id; that is the expected case here.
    let _ = session.reject(request_id);
    let _ = desk.reject(request_id);
    records.push(ApprovalRecord {
        request_id: request_id.to_string(),
        action: "unknown".to_string(),
        risk: None,
        decision: "refused: request id is not pending in the session".to_string(),
    });
}

/// Ends what the evaluation left running, on every exit: the agent's turn, the
/// session's unanswered requests, and each run the agent started. A run that has
/// already ended refuses the stop, which is fine.
pub(crate) async fn wind_down(
    session: Arc<ActionSession>,
    desk: ApprovalDesk,
    stop: StopHandle,
    run_ids: Vec<String>,
) {
    stop.stop();
    desk.cancel_all();
    let _ = tokio::task::spawn_blocking(move || end_session_work(&session, &run_ids)).await;
}

/// Rejects the requests still waiting and stops the given runs. Blocking.
fn end_session_work(session: &ActionSession, run_ids: &[String]) {
    if let Ok(pending) = session.pending_requests() {
        for request in pending {
            let _ = session.reject(&request.id);
        }
    }
    for run_id in run_ids {
        let _ = session.run_as_user("run.stop", json!({ "run_id": run_id }));
    }
}

/// Ends the turn and the runs the evaluation started when the evaluation
/// future is dropped before its normal wind-down, for example on a timeout,
/// a cancel or a panic in the provider. Call `disarm` once `wind_down` has
/// run. A drop cannot await, so the blocking part runs on a thread of its own.
pub(crate) struct WindDownGuard {
    session: Arc<ActionSession>,
    desk: ApprovalDesk,
    stop: StopHandle,
    tools: Arc<crate::ActionTools>,
    armed: bool,
}

impl WindDownGuard {
    pub(crate) fn new(
        session: Arc<ActionSession>,
        desk: ApprovalDesk,
        stop: StopHandle,
        tools: Arc<crate::ActionTools>,
    ) -> Self {
        Self {
            session,
            desk,
            stop,
            tools,
            armed: true,
        }
    }

    pub(crate) fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for WindDownGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        self.stop.stop();
        self.desk.cancel_all();
        let session = Arc::clone(&self.session);
        let run_ids = self.tools.started_runs();
        // A failed spawn leaves the session stopped; nothing here may panic.
        let _ = std::thread::Builder::new()
            .name("evaluation-wind-down".to_string())
            .spawn(move || end_session_work(&session, &run_ids));
    }
}

fn approval_error(message: impl Into<String>) -> EvaluationError {
    EvaluationError::Approval {
        message: message.into(),
    }
}
