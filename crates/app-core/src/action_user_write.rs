//! Script edits the user makes from the window. They pass the same checks as the
//! other writes, are undone the same way, and leave an audit line under the user's actor.

use std::path::Path;

use crate::action_dispatch::{AuditCtx, SessionState};
use crate::action_fs::prepare_script_edit;
use crate::action_types::{ActionError, ActionOutput, ScriptEditArgs};
use crate::audit::{Actor, ArgumentDigest, AuditResult};
use crate::permissions::Decision;

/// Applies one `script.edit` as the user, with an audit line for the result.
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
    match prepare_script_edit(workspace, args) {
        Ok(planned) => state.apply_audited_write(&ctx, &planned),
        Err(err) => {
            state.record_audit(&ctx, Decision::Allow, AuditResult::Failed)?;
            Err(err)
        }
    }
}
