//! Session allowances and saved rules: the decision point for every call, and the user-only
//! actions that change what is allowed or saved.

use std::path::{Path, PathBuf};

use crate::action_dispatch::{AuditCtx, SessionState, mode_label};
use crate::action_types::{ActionError, find_action};
use crate::actions::ActionSession;
use crate::audit::{Actor, ArgumentDigest, AuditResult};
use crate::mode_store;
use crate::permission_rules::{PermissionRule, PermissionRules};
use crate::permissions::{
    ActionApproval, Decision, PermissionMode, PermissionRequest, RiskClass, SessionAllowances,
    decide_with_rule,
};

/// Changes the mode with the session lock held: the change is audited first, then the mode,
/// the session allowances, the pending requests and any plan are dropped or set. Each dropped
/// request gets a `cancelled` line. Nothing changes if the audit log cannot be written. The
/// remembered mode file is written first; if the audit then fails, the old file is put back.
pub(crate) fn set_mode_locked(
    state: &mut SessionState,
    mode: PermissionMode,
) -> Result<(), ActionError> {
    state.audit.ensure_writable()?;
    let previous = save_remembered_mode(state, mode)?;
    if let Err(err) = audit_mode_change(state, mode) {
        if let (Some(path), Some(before)) = (state.mode_file.as_deref(), previous) {
            let _ = mode_store::save(path, before);
        }
        return Err(err);
    }
    state.mode = mode;
    state.allowances = SessionAllowances::new();
    state.pending.clear();
    state.plan = None;
    Ok(())
}

/// Writes the remembered mode for `mode`. Returns the mode that was remembered before, so the
/// caller can put it back. `None` when no mode file is set.
fn save_remembered_mode(
    state: &SessionState,
    mode: PermissionMode,
) -> Result<Option<PermissionMode>, ActionError> {
    let Some(path) = state.mode_file.as_deref() else {
        return Ok(None);
    };
    let before = mode_store::load(path);
    mode_store::save(path, mode).map_err(|source| ActionError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(Some(before))
}

/// Writes a `cancelled` line for each pending request, then the `permission.mode` line.
fn audit_mode_change(state: &SessionState, mode: PermissionMode) -> Result<(), ActionError> {
    for stored in state.pending.values() {
        state.record_audit(&stored.audit_ctx(), Decision::Ask, AuditResult::Cancelled)?;
    }
    let digest = ArgumentDigest::of_str(mode_label(mode));
    let ctx = AuditCtx {
        actor: Actor::User,
        action: "permission.mode",
        arg_digest: &digest,
    };
    state.record_audit(&ctx, Decision::Allow, AuditResult::Recorded)
}

/// The one permission decision for a call by `ctx.actor`, with the saved rule for its action.
///
/// The agent and MCP both reach this through the same handle, so both get the same answer. When
/// a rule changed the answer, one `permission.rule_applied` line is written.
///
/// In a mode that changes nothing (`read-only` and `plan`), anything but a `read` action is
/// refused before any rule or allowance is read, so no rule, session allowance or approval can
/// lift it. The caller writes the refusal line, as it does for every refusal.
pub(crate) fn decide_call(
    state: &SessionState,
    ctx: &AuditCtx<'_>,
    mode: PermissionMode,
    risk: RiskClass,
    approval: Option<&mut ActionApproval>,
) -> Result<Decision, ActionError> {
    if mode.changes_nothing() && risk != RiskClass::Read {
        return Ok(Decision::Refuse);
    }
    let rule = state.rules.rule_for(ctx.action);
    let request = PermissionRequest {
        mode,
        risk,
        action: ctx.action,
        arg_digest: ctx.arg_digest.as_str(),
    };
    let outcome = decide_with_rule(ctx.actor, request, &state.allowances, rule, approval);
    if outcome.by_rule {
        let label = format!(
            "{} {}",
            ctx.action,
            rule.map_or("none", PermissionRule::label)
        );
        let digest = ArgumentDigest::of_str(&label);
        let rule_ctx = AuditCtx {
            actor: ctx.actor,
            action: "permission.rule_applied",
            arg_digest: &digest,
        };
        state.record_audit(&rule_ctx, outcome.decision, AuditResult::Recorded)?;
    }
    Ok(outcome.decision)
}

impl ActionSession {
    /// Sets the file the remembered mode is kept in and starts the session in the mode it holds.
    /// A missing or unusable file gives `ask`. Only the user's own clicks change the file.
    /// A file that resolves into the open workspace is ignored, so a mission cannot set the mode.
    pub fn with_mode_file(self, path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        if !self.inside_workspace(&path)
            && let Ok(mut state) = self.state.lock()
        {
            state.mode = mode_store::load(&path);
            state.mode_file = Some(path);
        }
        self
    }

    /// Loads the saved rules from `path`. A missing file gives no rules; a broken one gives no
    /// rules and a problem text (see `PermissionRules::problem`). Never loosens anything.
    pub fn with_permission_rules(self, path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let loaded = if self.inside_workspace(&path) {
            PermissionRules::rejected(
                "The permission rules file is inside the open workspace, so no rules are used.",
            )
        } else {
            PermissionRules::load(path)
        };
        if let Ok(mut state) = self.state.lock() {
            state.rules = loaded;
        }
        self
    }

    fn inside_workspace(&self, path: &Path) -> bool {
        path.starts_with(&self.workspace)
            || path
                .canonicalize()
                .is_ok_and(|resolved| resolved.starts_with(&self.workspace))
            || path
                .parent()
                .and_then(|parent| parent.canonicalize().ok())
                .is_some_and(|resolved| resolved.starts_with(&self.workspace))
    }

    /// The saved rules, the file they live in, and any problem with that file.
    pub fn permission_rules(&self) -> Result<PermissionRules, ActionError> {
        let state = self.state.lock().map_err(|_| ActionError::LockPoisoned)?;
        Ok(state.rules.clone())
    }

    /// Sets the saved rule for `action` (its `group.verb` name), or clears it when `rule` is
    /// `None`. Only the user calls this. The file is written first, then the change is audited;
    /// if the audit fails, the old file is restored. Ask and allow apply to edit actions only.
    pub fn set_permission_rule(
        &self,
        action: &str,
        rule: Option<PermissionRule>,
    ) -> Result<(), ActionError> {
        let mut state = self.state.lock().map_err(|_| ActionError::LockPoisoned)?;
        let invalid = |message: &str| ActionError::InvalidArguments {
            action: "permission.rule".to_string(),
            message: message.to_string(),
        };
        let def = find_action(action)
            .filter(|def| def.name == action)
            .ok_or_else(|| invalid("unknown action name"))?;
        if let Some(rule) = rule
            && !rule.applies_to(def.risk)
        {
            return Err(invalid("ask and allow apply to edit actions only"));
        }
        if state.rules.path().is_none() {
            return Err(invalid("no permission rules file is set"));
        }
        let mut next = state.rules.clone();
        next.set(action, rule);
        let bytes = next.encode().map_err(|message| invalid(&message))?;
        let previous = state.rules.encode().map_err(|message| invalid(&message))?;

        state.audit.ensure_writable()?;
        let path = state.rules.path().map(PathBuf::from).unwrap_or_default();
        next.save_to(&bytes).map_err(|source| ActionError::Io {
            path: path.clone(),
            source,
        })?;
        let label = format!("{action} {}", rule.map_or("clear", PermissionRule::label));
        let digest = ArgumentDigest::of_str(&label);
        let ctx = AuditCtx {
            actor: Actor::User,
            action: "permission.rule_set",
            arg_digest: &digest,
        };
        if let Err(err) = state.record_audit(&ctx, Decision::Allow, AuditResult::Recorded) {
            // The change was not audited, so put the old file back.
            let _ = state.rules.save_to(&previous);
            return Err(err);
        }
        state.rules = next;
        Ok(())
    }

    /// The actors that hold a session allowance for edits, in the order allowed.
    pub fn session_allowances(&self) -> Result<Vec<Actor>, ActionError> {
        let state = self.state.lock().map_err(|_| ActionError::LockPoisoned)?;
        Ok(state.allowances.actors())
    }

    /// Removes `actor`'s session allowance, so its edits ask again at once. Only the user calls
    /// this. Nothing is written when no allowance was held.
    pub fn revoke_session_allowance(&self, actor: Actor) -> Result<(), ActionError> {
        let mut state = self.state.lock().map_err(|_| ActionError::LockPoisoned)?;
        if !state.allowances.actors().contains(&actor) {
            return Ok(());
        }
        state.audit.ensure_writable()?;
        let digest = ArgumentDigest::of_str(&format!("edit {actor:?}"));
        let ctx = AuditCtx {
            actor: Actor::User,
            action: "permission.session_revoke",
            arg_digest: &digest,
        };
        state.record_audit(&ctx, Decision::Ask, AuditResult::Recorded)?;
        state.allowances.revoke_as(actor);
        Ok(())
    }
}
