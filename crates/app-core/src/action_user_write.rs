//! Script edits the user makes from the window. They pass the same checks as the
//! other writes, are undone the same way, and leave an audit line under the user's actor.

use std::path::Path;

use crate::action_dispatch::{AuditCtx, SessionState, parse_args};
use crate::action_fs::{PlannedWrite, prepare_mission_new, prepare_script_edit, validate_path};
use crate::action_types::{
    ActionDef, ActionError, ActionOutput, MissionNewArgs, ParsedArgs, ScriptEditArgs,
};
use crate::audit::{Actor, ArgumentDigest, AuditResult};
use crate::permissions::Decision;
use serde_json::Value;

/// Creates a mission as the user through the audited write path.
pub(crate) fn run_user_mission_new(
    state: &mut SessionState,
    workspace: &Path,
    action: &str,
    arg_digest: &ArgumentDigest,
    args: &MissionNewArgs,
) -> Result<ActionOutput, ActionError> {
    let failed = (Decision::Allow, AuditResult::Failed);
    let planned = match prepare_mission_new(workspace, args) {
        Ok(planned) => planned,
        Err(err) => return Err(user_write_failed(state, action, arg_digest, failed, err)),
    };
    let ctx = AuditCtx {
        actor: Actor::User,
        action,
        arg_digest,
    };
    state.apply_audited_write(&ctx, &planned)
}

/// Writes the file that was shown in the request, after checking that the
/// path still resolves to the same file.
pub(crate) fn approve_write(
    state: &mut SessionState,
    ctx: &AuditCtx<'_>,
    planned: &PlannedWrite,
) -> Result<ActionOutput, ActionError> {
    let workspace = state.undo.workspace_root().to_path_buf();
    // Only the user may write a `.py` file. The check is repeated here, on the same rules.
    let allow_py = ctx.actor == Actor::User;
    let fresh = match validate_path(&workspace, &planned.path.relative, allow_py) {
        Ok(fresh) => fresh,
        Err(err) => {
            state.record_audit(ctx, Decision::Refuse, AuditResult::Refused)?;
            return Err(err);
        }
    };
    // A link may have changed since the request. Write only to the file that was shown.
    if fresh.resolved != planned.path.resolved {
        state.record_audit(ctx, Decision::Refuse, AuditResult::Refused)?;
        return Err(ActionError::FileChanged {
            path: planned.path.relative.clone(),
        });
    }
    // `apply_audited_write` audits its own failures, so the caller adds no second line.
    state.apply_audited_write(ctx, planned)
}

/// Actions the user can write to a mission from the window. Their refusals and failures are
/// always audited, including the ones before the write starts.
pub(crate) fn is_user_write(action: &str) -> bool {
    matches!(
        action,
        "mission.new"
            | "script.edit"
            | "resource.add"
            | "resource.set"
            | "resource.rename"
            | "resource.remove"
            | "edit.undo"
    )
}

/// Records a refused or failed user write (`outcome` is its decision and result) and returns
/// the error to hand back. If the audit line itself cannot be written, that error is returned.
pub(crate) fn user_write_failed(
    state: &SessionState,
    action: &str,
    arg_digest: &ArgumentDigest,
    outcome: (Decision, AuditResult),
    err: ActionError,
) -> ActionError {
    let ctx = AuditCtx {
        actor: Actor::User,
        action,
        arg_digest,
    };
    match state.record_audit(&ctx, outcome.0, outcome.1) {
        Ok(()) => err,
        Err(audit_err) => audit_err,
    }
}

/// Applies one `script.edit` as the user, with an audit line for the result. The user may
/// edit `.py` files as well as mission files.
pub(crate) fn run_user_script_edit(
    state: &mut SessionState,
    workspace: &Path,
    action: &str,
    arg_digest: &ArgumentDigest,
    args: &ScriptEditArgs,
) -> Result<ActionOutput, ActionError> {
    let ctx = AuditCtx {
        actor: Actor::User,
        action,
        arg_digest,
    };
    match prepare_script_edit(workspace, args, true) {
        Ok(planned) => state.apply_audited_write(&ctx, &planned),
        Err(err) => {
            state.record_audit(&ctx, Decision::Allow, AuditResult::Failed)?;
            Err(err)
        }
    }
}

/// Parses a user's action arguments. A failed user write is audited as refused.
pub(crate) fn parse_user_args(
    state: &SessionState,
    def: &'static ActionDef,
    arg_digest: &ArgumentDigest,
    args: Value,
) -> Result<ParsedArgs, ActionError> {
    match parse_args(def, args) {
        Ok(parsed) => Ok(parsed),
        Err(err) if is_user_write(def.name) => Err(user_write_failed(
            state,
            def.name,
            arg_digest,
            (Decision::Refuse, AuditResult::Refused),
            err,
        )),
        Err(err) => Err(err),
    }
}
