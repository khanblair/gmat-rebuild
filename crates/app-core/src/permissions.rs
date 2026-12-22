//! Permission modes, risk classes and action decisions.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::audit::Actor;

/// Risk class assigned to an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RiskClass {
    Read,
    Edit,
    External,
    Forbidden,
}

/// Permission mode chosen by the user.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PermissionMode {
    ReadOnly,
    #[default]
    Ask,
    Auto,
}

/// Outcome of checking one action against the permission rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Decision {
    Allow,
    Ask,
    Refuse,
}

/// Errors returned by permission operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PermissionError {
    #[error("session allowance is only valid for edit in ask mode (got {risk:?} in {mode:?})")]
    SessionAllowanceNotAllowed {
        mode: PermissionMode,
        risk: RiskClass,
    },
}

/// Session-scoped permission allowances.
///
/// Only `edit` in `ask` mode can be allowed for the session, and an allowance belongs to the
/// actor whose request the user allowed: the agent's allowance does not cover an MCP client's
/// edits, and the reverse. A mode change drops every allowance.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionAllowances {
    allow_edit_in_ask: Vec<Actor>,
}

impl SessionAllowances {
    pub fn new() -> Self {
        Self::default()
    }

    /// Allows `edit` for the agent for the session. See [`Self::allow_for_session_as`].
    pub fn allow_for_session(
        &mut self,
        mode: PermissionMode,
        risk: RiskClass,
    ) -> Result<(), PermissionError> {
        self.allow_for_session_as(Actor::Agent, mode, risk)
    }

    /// Allows `risk` for `actor` for the session. Only the agent and MCP clients can hold an
    /// allowance, and only `edit` in `ask` mode.
    pub fn allow_for_session_as(
        &mut self,
        actor: Actor,
        mode: PermissionMode,
        risk: RiskClass,
    ) -> Result<(), PermissionError> {
        let actor_may_hold = matches!(actor, Actor::Agent | Actor::Mcp);
        if actor_may_hold && mode == PermissionMode::Ask && risk == RiskClass::Edit {
            if !self.allow_edit_in_ask.contains(&actor) {
                self.allow_edit_in_ask.push(actor);
            }
            Ok(())
        } else {
            Err(PermissionError::SessionAllowanceNotAllowed { mode, risk })
        }
    }

    /// True when the agent's allowance covers this request. See [`Self::allows_as`].
    pub fn allows(&self, mode: PermissionMode, risk: RiskClass) -> bool {
        self.allows_as(Actor::Agent, mode, risk)
    }

    /// True when `actor`'s own allowance covers this request.
    pub fn allows_as(&self, actor: Actor, mode: PermissionMode, risk: RiskClass) -> bool {
        mode == PermissionMode::Ask
            && risk == RiskClass::Edit
            && self.allow_edit_in_ask.contains(&actor)
    }
}

/// One-time user approval covering a single risk class, action and argument digest.
///
/// Intentionally not `Clone` so an unused approval cannot be duplicated.
#[derive(Debug, PartialEq, Eq)]
pub struct ActionApproval {
    risk: RiskClass,
    action: String,
    arg_digest: String,
    used: bool,
}

impl ActionApproval {
    pub(crate) fn new(
        risk: RiskClass,
        action: impl Into<String>,
        arg_digest: impl Into<String>,
    ) -> Self {
        Self {
            risk,
            action: action.into(),
            arg_digest: arg_digest.into(),
            used: false,
        }
    }

    pub fn risk(&self) -> RiskClass {
        self.risk
    }

    pub fn action(&self) -> &str {
        &self.action
    }

    pub fn arg_digest(&self) -> &str {
        &self.arg_digest
    }

    pub fn is_used(&self) -> bool {
        self.used
    }

    fn try_consume(&mut self, risk: RiskClass, action: &str, arg_digest: &str) -> bool {
        if self.used || self.risk != risk || self.action != action || self.arg_digest != arg_digest
        {
            return false;
        }
        self.used = true;
        true
    }
}

/// Inputs for checking whether an action may run.
#[derive(Debug, Clone, Copy)]
pub struct PermissionRequest<'a> {
    pub mode: PermissionMode,
    pub risk: RiskClass,
    pub action: &'a str,
    pub arg_digest: &'a str,
}

/// Decides whether an action is allowed, must ask, or is refused.
///
/// Rules:
/// - `forbidden` is refused in every mode.
/// - `read-only` allows `read` and refuses `edit` and `external`.
/// - `ask` allows `read`, asks for `edit` unless allowed for the session,
///   and asks for `external` every time.
/// - `auto` allows `read` and `edit`, and asks for `external` every time.
/// - A matching, unused `ActionApproval` allows one action when the table
///   returns `ask`. It cannot override a refusal.
pub fn decide(
    request: PermissionRequest<'_>,
    session: &SessionAllowances,
    approval: Option<&mut ActionApproval>,
) -> Decision {
    decide_as(Actor::Agent, request, session, approval)
}

/// Same as [`decide`], for a request made by `actor`. Only that actor's session allowance
/// applies.
pub fn decide_as(
    actor: Actor,
    request: PermissionRequest<'_>,
    session: &SessionAllowances,
    approval: Option<&mut ActionApproval>,
) -> Decision {
    let base = base_decision(actor, request.mode, request.risk, session);
    if base != Decision::Ask {
        return base;
    }

    if let Some(ticket) = approval
        && ticket.try_consume(request.risk, request.action, request.arg_digest)
    {
        return Decision::Allow;
    }

    Decision::Ask
}

fn base_decision(
    actor: Actor,
    mode: PermissionMode,
    risk: RiskClass,
    session: &SessionAllowances,
) -> Decision {
    match (mode, risk) {
        (_, RiskClass::Forbidden) => Decision::Refuse,
        (PermissionMode::ReadOnly, RiskClass::Read) => Decision::Allow,
        (PermissionMode::ReadOnly, RiskClass::Edit | RiskClass::External) => Decision::Refuse,
        (PermissionMode::Ask, RiskClass::Read) => Decision::Allow,
        (PermissionMode::Ask, RiskClass::Edit) if session.allows_as(actor, mode, risk) => {
            Decision::Allow
        }
        (PermissionMode::Ask, RiskClass::Edit | RiskClass::External) => Decision::Ask,
        (PermissionMode::Auto, RiskClass::Read | RiskClass::Edit) => Decision::Allow,
        (PermissionMode::Auto, RiskClass::External) => Decision::Ask,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_covers_exactly_one_matching_action() {
        let session = SessionAllowances::new();
        let mut approval = ActionApproval::new(RiskClass::External, "run.start", "digest-1");

        let wrong_action = PermissionRequest {
            mode: PermissionMode::Ask,
            risk: RiskClass::External,
            action: "script.edit",
            arg_digest: "digest-1",
        };
        assert_eq!(
            decide(wrong_action, &session, Some(&mut approval)),
            Decision::Ask
        );
        assert!(!approval.is_used());

        let wrong_digest = PermissionRequest {
            mode: PermissionMode::Ask,
            risk: RiskClass::External,
            action: "run.start",
            arg_digest: "digest-2",
        };
        assert_eq!(
            decide(wrong_digest, &session, Some(&mut approval)),
            Decision::Ask
        );
        assert!(!approval.is_used());

        let matching = PermissionRequest {
            mode: PermissionMode::Ask,
            risk: RiskClass::External,
            action: "run.start",
            arg_digest: "digest-1",
        };
        assert_eq!(
            decide(matching, &session, Some(&mut approval)),
            Decision::Allow
        );
        assert!(approval.is_used());

        // Reusing the same approval for a second call must ask again.
        assert_eq!(
            decide(matching, &session, Some(&mut approval)),
            Decision::Ask
        );
    }

    #[test]
    fn approval_requires_exact_risk_class_match() {
        let session = SessionAllowances::new();
        let mut edit_approval = ActionApproval::new(RiskClass::Edit, "run.start", "digest-1");
        assert_eq!(edit_approval.risk(), RiskClass::Edit);

        let external_req = PermissionRequest {
            mode: PermissionMode::Ask,
            risk: RiskClass::External,
            action: "run.start",
            arg_digest: "digest-1",
        };
        assert_eq!(
            decide(external_req, &session, Some(&mut edit_approval)),
            Decision::Ask
        );
        assert!(!edit_approval.is_used());

        let edit_req = PermissionRequest {
            mode: PermissionMode::Ask,
            risk: RiskClass::Edit,
            action: "run.start",
            arg_digest: "digest-1",
        };
        assert_eq!(
            decide(edit_req, &session, Some(&mut edit_approval)),
            Decision::Allow
        );
        assert!(edit_approval.is_used());

        let mut external_approval =
            ActionApproval::new(RiskClass::External, "run.start", "digest-1");
        assert_eq!(
            decide(edit_req, &session, Some(&mut external_approval)),
            Decision::Ask
        );
        assert!(!external_approval.is_used());
    }

    #[test]
    fn approval_never_overrides_refusals() {
        let session = SessionAllowances::new();
        let refused_cases = [
            (PermissionMode::ReadOnly, RiskClass::Edit),
            (PermissionMode::ReadOnly, RiskClass::External),
            (PermissionMode::ReadOnly, RiskClass::Forbidden),
            (PermissionMode::Ask, RiskClass::Forbidden),
            (PermissionMode::Auto, RiskClass::Forbidden),
        ];

        for (mode, risk) in refused_cases {
            let mut approval = ActionApproval::new(risk, "script.edit", "digest-1");
            let request = PermissionRequest {
                mode,
                risk,
                action: "script.edit",
                arg_digest: "digest-1",
            };
            assert_eq!(
                decide(request, &session, Some(&mut approval)),
                Decision::Refuse,
                "mode={mode:?} risk={risk:?}"
            );
            assert!(!approval.is_used());
        }
    }
}
