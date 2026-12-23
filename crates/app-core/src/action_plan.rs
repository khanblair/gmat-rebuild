//! The plan the agent proposes in `plan` mode, and the user's answer to it.
//!
//! A plan is text. It grants nothing. Approving it moves the session to `ask`, and every later
//! action is checked as usual. Only the agent proposes a plan, and only the user approves or
//! keeps planning.

use crate::action_dispatch::AuditCtx;
use crate::action_permissions::set_mode_locked;
use crate::action_types::ActionError;
use crate::actions::{ActionHandle, ActionSession};
use crate::audit::{Actor, ArgumentDigest, AuditResult};
use crate::permissions::{Decision, PermissionMode};

/// Longest plan text, in characters.
pub const MAX_PLAN_CHARS: usize = 8_000;

const PROPOSE: &str = "plan.propose";
const APPROVE: &str = "plan.approve";
const KEEP_PLANNING: &str = "plan.keep_planning";

/// Checks plan text and returns it trimmed. Empty text, text over the limit and control
/// characters (other than line breaks and tabs) are refused.
pub(crate) fn check_plan_text(text: &str) -> Result<String, ActionError> {
    let invalid = |message: &str| ActionError::InvalidArguments {
        action: PROPOSE.to_string(),
        message: message.to_string(),
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(invalid("the plan is empty"));
    }
    if trimmed.chars().count() > MAX_PLAN_CHARS {
        return Err(invalid("the plan is too long"));
    }
    if trimmed
        .chars()
        .any(|c| c.is_control() && c != '\n' && c != '\t')
    {
        return Err(invalid("the plan has control characters"));
    }
    Ok(trimmed.to_string())
}

impl ActionHandle {
    /// Stores the agent's plan for the user to answer. Only the agent may propose, and only in
    /// plan mode; each other case is refused and audited. A new plan replaces an older one.
    pub fn propose_plan(&self, text: &str) -> Result<(), ActionError> {
        let mut state = self.state.lock().map_err(|_| ActionError::LockPoisoned)?;
        state.audit.ensure_writable()?;
        let digest = ArgumentDigest::of_str(text);
        let ctx = AuditCtx {
            actor: self.actor,
            action: PROPOSE,
            arg_digest: &digest,
        };
        let permitted = self.actor == Actor::Agent && state.mode == PermissionMode::Plan;
        if !permitted {
            state.record_audit(&ctx, Decision::Refuse, AuditResult::Refused)?;
            return Err(ActionError::PermissionRefused {
                action: PROPOSE.to_string(),
            });
        }
        match check_plan_text(text) {
            Ok(plan) => {
                state.record_audit(&ctx, Decision::Allow, AuditResult::Recorded)?;
                state.plan = Some(plan);
                Ok(())
            }
            Err(err) => {
                state.record_audit(&ctx, Decision::Refuse, AuditResult::Failed)?;
                Err(err)
            }
        }
    }
}

impl ActionSession {
    /// The plan waiting for the user's answer, if the agent proposed one in plan mode.
    pub fn pending_plan(&self) -> Result<Option<String>, ActionError> {
        let state = self.state.lock().map_err(|_| ActionError::LockPoisoned)?;
        Ok(state.plan.clone())
    }

    /// Approves the waiting plan: the mode moves to `ask`. Only the user calls this. It fails
    /// unless the mode is `plan` and a plan is waiting, so a stale card cannot switch another
    /// mode to `ask`. The plan itself grants nothing.
    pub fn approve_plan(&self, expected_digest: &str) -> Result<(), ActionError> {
        let mut state = self.state.lock().map_err(|_| ActionError::LockPoisoned)?;
        require_plan_waiting(&state.mode, state.plan.is_some())?;
        if state
            .plan
            .as_ref()
            .is_none_or(|plan| ArgumentDigest::of_str(plan).as_str() != expected_digest)
        {
            return Err(ActionError::InvalidArguments {
                action: APPROVE.to_string(),
                message: "the plan has changed; review the current plan".to_string(),
            });
        }
        state.audit.ensure_writable()?;
        let digest = ArgumentDigest::of_str("ask");
        let ctx = AuditCtx {
            actor: Actor::User,
            action: APPROVE,
            arg_digest: &digest,
        };
        state.record_audit(&ctx, Decision::Allow, AuditResult::Recorded)?;
        set_mode_locked(&mut state, PermissionMode::Ask)
    }

    /// Drops the waiting plan and stays in plan mode. Only the user calls this.
    pub fn keep_planning(&self) -> Result<(), ActionError> {
        let mut state = self.state.lock().map_err(|_| ActionError::LockPoisoned)?;
        require_plan_waiting(&state.mode, state.plan.is_some())?;
        state.audit.ensure_writable()?;
        let digest = ArgumentDigest::of_str("plan");
        let ctx = AuditCtx {
            actor: Actor::User,
            action: KEEP_PLANNING,
            arg_digest: &digest,
        };
        state.record_audit(&ctx, Decision::Allow, AuditResult::Recorded)?;
        state.plan = None;
        Ok(())
    }
}

fn require_plan_waiting(mode: &PermissionMode, plan_waiting: bool) -> Result<(), ActionError> {
    if *mode != PermissionMode::Plan || !plan_waiting {
        return Err(ActionError::InvalidArguments {
            action: APPROVE.to_string(),
            message: "no plan is waiting in plan mode".to_string(),
        });
    }
    Ok(())
}
