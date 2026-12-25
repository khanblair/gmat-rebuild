//! What happens when the user answers an approval card.

use std::sync::Arc;

use gpui_kit::Context;
use ui::components::ApprovalDecision;

use super::background_then;
use crate::{agent_jobs::approve_on_session, agent_relay::reject_in_session, shell::MainWindow};

/// The action of the card that starts a run.
const RUN_ACTION: &str = "run.start";

impl MainWindow {
    pub(super) fn agent_answer(
        &mut self,
        id: &str,
        decision: ApprovalDecision,
        cx: &mut Context<Self>,
    ) {
        // A run waits while an Apply is in progress. The card stays open, to be allowed later.
        if decision != ApprovalDecision::Refuse
            && self.agent.approval_action(id) == Some(RUN_ACTION)
            && self.apply_holds("Allow the run again when it ends", cx)
        {
            return;
        }
        if self.mcp_card_is(id) {
            self.mcp_answer(id, decision, cx);
            self.agent_refresh_rows(cx);
            return;
        }
        if !self.agent.answer(id, decision) {
            return;
        }
        self.agent_answer_routed(id, decision, cx);
        // Whatever the answer did, the slot is free now: show the next queued request.
        self.mcp_advance(cx);
    }

    /// Sends the agent's answer to the live session, or does nothing when no session is live.
    fn agent_answer_routed(
        &mut self,
        id: &str,
        decision: ApprovalDecision,
        cx: &mut Context<Self>,
    ) {
        let Some(live) = self.agent_live.as_ref() else {
            return;
        };
        let session = Arc::clone(&live.session);
        let desk = live.desk.clone();
        let request_id = id.to_owned();
        match decision {
            ApprovalDecision::Allow | ApprovalDecision::AllowEditsForSession => {
                let grant = decision == ApprovalDecision::AllowEditsForSession;
                // The approval runs on the session thread, never on the interface thread.
                let reject_session = Arc::clone(&session);
                let reject_id = request_id.clone();
                let rows_session = Arc::clone(&session);
                let (done_tx, done_rx) = futures::channel::oneshot::channel();
                let accepted = desk.approve(
                    id,
                    Box::pin(async move {
                        let outcome = approve_on_session(&session, &request_id, grant);
                        // Tells the window that the approval ran, so it can read the lists again.
                        let _ = done_tx.send(());
                        outcome
                    }),
                );
                if !accepted {
                    // The desk no longer holds this request: the session must not wait for it.
                    reject_in_session(cx, reject_session, reject_id);
                }
                self.agent_refresh_rows_after(done_rx, rows_session, cx);
            }
            ApprovalDecision::Refuse => {
                desk.reject(id);
                background_then(cx, move || session.reject(&request_id), |_, _, _| {}).detach();
            }
        }
        self.agent_render(cx);
    }
}
