//! Permission modes, risk classes and action decisions.

use serde::{Deserialize, Serialize};
use thiserror::Error;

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
/// Only `edit` in `ask` mode can be allowed for the session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionAllowances {
    allow_edit_in_ask: bool,
}

impl SessionAllowances {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn allow_for_session(
        &mut self,
        mode: PermissionMode,
        risk: RiskClass,
    ) -> Result<(), PermissionError> {
        if mode == PermissionMode::Ask && risk == RiskClass::Edit {
            self.allow_edit_in_ask = true;
            Ok(())
        } else {
            Err(PermissionError::SessionAllowanceNotAllowed { mode, risk })
        }
    }

    pub fn allows(&self, mode: PermissionMode, risk: RiskClass) -> bool {
        self.allow_edit_in_ask && mode == PermissionMode::Ask && risk == RiskClass::Edit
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
    let base = base_decision(request.mode, request.risk, session);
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

fn base_decision(mode: PermissionMode, risk: RiskClass, session: &SessionAllowances) -> Decision {
    match (mode, risk) {
        (_, RiskClass::Forbidden) => Decision::Refuse,
        (PermissionMode::ReadOnly, RiskClass::Read) => Decision::Allow,
        (PermissionMode::ReadOnly, RiskClass::Edit | RiskClass::External) => Decision::Refuse,
        (PermissionMode::Ask, RiskClass::Read) => Decision::Allow,
        (PermissionMode::Ask, RiskClass::Edit) if session.allows(mode, risk) => Decision::Allow,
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
