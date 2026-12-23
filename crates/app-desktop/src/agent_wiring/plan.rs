//! The user's answer to a plan card: approve it or keep planning.
//!
//! The card is answered in the chat first, so a second click cannot send a second answer. The
//! session then checks the answer. A refused answer gives a notice, and the mode stays as it was.
//! Only the user's click changes the mode, and the plan text grants nothing.

use app_core::actions::ActionError;
use app_core::audit::ArgumentDigest;
use gpui_kit::Context;
use ui::components::{PermissionMode, PlanStatus};

use crate::{agent_wiring::background_then, shell::MainWindow};

/// Sent to the agent after an approval. It is the app's own words, not the plan text, so the
/// plan itself grants nothing. The actions that follow are checked under the ask rules.
pub const APPROVED_MESSAGE: &str =
    "The user approved your plan. Carry it out now, under the ask rules.";

impl MainWindow {
    /// Approves the plan (`approve`) or keeps planning. The session runs off the interface
    /// thread. On approval the mode moves to `ask` and the agent is told to carry the plan out.
    pub(crate) fn agent_plan_answer(&mut self, id: &str, approve: bool, cx: &mut Context<Self>) {
        let Some(plan) = self.agent.plan_text(id) else {
            return;
        };
        let digest = ArgumentDigest::of_str(plan);
        let card_id = id.to_owned();
        let status = if approve {
            PlanStatus::Approved
        } else {
            PlanStatus::KeptPlanning
        };
        if !self.agent.answer_plan(id, status) {
            self.agent_render(cx);
            return;
        }
        let Some(session) = self.open_mission_session() else {
            self.agent.notice(super::NO_MISSION_MESSAGE);
            self.agent_render(cx);
            return;
        };
        background_then(
            cx,
            move || {
                if approve {
                    session.approve_plan(digest.as_str())
                } else {
                    session.keep_planning()
                }
            },
            move |this, result: Result<(), ActionError>, cx| {
                match result {
                    Ok(()) if approve => {
                        this.agent_finish_plan_approval(cx);
                    }
                    Ok(()) => {}
                    Err(err) => {
                        this.agent.expire_plan_answer(&card_id);
                        this.agent
                            .notice(&format!("The plan was not changed: {err}"));
                    }
                }
                this.agent_render(cx);
            },
        )
        .detach();
        self.agent_render(cx);
    }

    fn agent_finish_plan_approval(&mut self, cx: &mut Context<Self>) {
        self.agent.set_mode(PermissionMode::Ask);
        if let Ok(mut desired) = self.desired_agent_mode.lock() {
            *desired = PermissionMode::Ask;
        }
        if let Some(live) = self.agent_live.as_ref() {
            live.desk.cancel_all();
        }
        self.mcp_drop_asks();
        self.agent.withdraw_pending();
        self.agent_render(cx);
        self.agent_send(APPROVED_MESSAGE.to_owned(), cx);
    }
}
