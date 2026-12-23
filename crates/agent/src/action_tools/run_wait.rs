//! Waiting for a run that `run.start` began.

use std::sync::Arc;
use std::time::Duration;

use app_core::actions::{ActionOutput, CallOutcome};
use app_core::runs::{RunOutcome, RunState};
use serde_json::json;
use tokio::time::Instant;

use super::ActionTools;
use crate::ToolError;

/// What `run.status` said at one poll.
struct RunView {
    state: RunState,
    outcome: Option<RunOutcome>,
    reason: Option<String>,
    live: bool,
}

impl RunView {
    fn summary(&self, run_id: &str, wait: &str) -> String {
        json!({
            "run_id": run_id,
            "state": self.state,
            "outcome": self.outcome,
            "live": self.live,
            "wait": wait,
            "reason": self.reason,
        })
        .to_string()
    }
}

impl ActionTools {
    /// Poll `run.status` until the run ends, the user stops the turn, the wait
    /// limit passes or the session's time limit passes. The answer carries the
    /// run id and why the wait ended. A failed status check is an error that
    /// also names the run. The run is not stopped here; the app stops the runs
    /// of a stopped turn.
    pub(super) async fn wait_for_run(&self, run_id: &str) -> Result<String, ToolError> {
        let deadline = Instant::now() + self.run_wait;
        let session_end = self.stop.limit_at().map(Instant::from_std);
        let end = session_end.map_or(deadline, |at| at.min(deadline));
        loop {
            let finished = match self.peek_live(run_id).await {
                // The audited status read below reports the failure with the run id.
                None => Some("status-unavailable"),
                Some(false) => Some("ended"),
                Some(true) if self.stop.is_stopped() => Some("stopped"),
                Some(true) if Instant::now() >= deadline => Some("timed-out"),
                Some(true) if session_end.is_some_and(|at| Instant::now() >= at) => {
                    Some("time-limit")
                }
                Some(true) => None,
            };
            if let Some(wait) = finished {
                // One audited `run.status` ends the wait.
                let view = self.run_view(run_id).await?;
                return Ok(view.summary(run_id, wait));
            }
            self.pause(end).await;
        }
    }

    /// Whether the run is live, read without an audit line. `None` when the read fails.
    async fn peek_live(&self, run_id: &str) -> Option<bool> {
        let handle = Arc::clone(&self.handle);
        let id = run_id.to_string();
        let outcome = tokio::task::spawn_blocking(move || handle.run_status_quiet(&id))
            .await
            .ok()?
            .ok()?;
        match outcome {
            ActionOutput::RunStatus { live, .. } => Some(live),
            _ => None,
        }
    }

    /// Sleep until the next poll, or less when the limit comes sooner. A stop
    /// ends the sleep.
    async fn pause(&self, deadline: Instant) {
        let left = deadline.saturating_duration_since(Instant::now());
        let nap: Duration = self.run_poll.min(left);
        tokio::select! {
            () = self.stop.stopped() => {}
            () = tokio::time::sleep(nap) => {}
        }
    }

    async fn run_view(&self, run_id: &str) -> Result<RunView, ToolError> {
        let failed = |err: ToolError| {
            ToolError::new(format!(
                "could not read the status of run {run_id}: {}",
                err.message
            ))
        };
        let outcome = self
            .invoke("run.status", json!({ "run_id": run_id }))
            .await
            .map_err(failed)?;
        match outcome {
            CallOutcome::Completed {
                output: ActionOutput::RunStatus { record, live, .. },
            } => Ok(RunView {
                state: record.state,
                outcome: record.outcome,
                reason: record.reason,
                live,
            }),
            _ => Err(failed(ToolError::new("unexpected reply to run.status"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::Arc;

    use app_core::actions::ActionSession;
    use app_core::audit::{AuditLog, RotationConfig};

    use crate::ApprovalDesk;
    use crate::action_tools::ActionTools;

    #[tokio::test]
    async fn failed_status_check_is_an_error_that_names_the_run() {
        let root =
            std::env::temp_dir().join(format!("agent-run-wait-status-{}", std::process::id()));
        let workspace = root.join("workspace");
        fs::create_dir_all(&workspace).expect("workspace");
        let audit = Arc::new(
            AuditLog::open(root.join("audit.jsonl"), RotationConfig::default()).expect("audit"),
        );
        let session = ActionSession::new(&workspace, audit).expect("session");
        let tools = ActionTools::new(
            session.agent_handle(),
            ApprovalDesk::new(),
            crate::StopHandle::new(),
        );

        // No run has this id, so `run.status` fails.
        let err = tools
            .wait_for_run("run-that-does-not-exist")
            .await
            .expect_err("a failed status check must be an error");
        assert!(
            err.message.contains("run-that-does-not-exist"),
            "{}",
            err.message
        );
        let _ = fs::remove_dir_all(&root);
    }
}
