//! The user's undo of the newest file step. Kept apart from `actions.rs` for its size.

use crate::action_dispatch::AuditCtx;
use crate::action_types::ActionError;
use crate::actions::ActionSession;
use crate::audit::{Actor, ArgumentDigest, AuditResult};
use crate::permissions::Decision;
use crate::undo::UndoStep;

impl ActionSession {
    /// Undoes the newest file step, as the user. Refuses without changing the file when it
    /// changed after that step. Each attempt leaves an audit line under the user's actor.
    pub fn undo_last(&self) -> Result<UndoStep, ActionError> {
        let mut state = self.lock()?;
        // Check the log before the undo, so a failed log write leaves the file as it was.
        state.audit.ensure_writable()?;
        let digest = ArgumentDigest::of_str("undo");
        let ctx = AuditCtx {
            actor: Actor::User,
            action: "undo",
            arg_digest: &digest,
        };
        match state.undo.undo_last() {
            Ok(step) => {
                state.record_audit(&ctx, Decision::Allow, AuditResult::Succeeded)?;
                Ok(step)
            }
            Err(err) => {
                state.record_audit(&ctx, Decision::Allow, AuditResult::Failed)?;
                Err(err.into())
            }
        }
    }
}
