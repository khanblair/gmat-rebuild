//! File undo: the user's `ActionSession::undo_last` and the named `edit.undo` action.
//! Kept apart from `actions.rs` for its size.

use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::action_dispatch::{AuditCtx, SessionState};
use crate::action_fs::ensure_size_limit;
use crate::action_types::{ActionError, ActionOutput};
use crate::actions::ActionSession;
use crate::audit::{Actor, ArgumentDigest, AuditResult};
use crate::permissions::Decision;
use crate::undo::{BeforeState, UndoError, UndoStack, UndoStep};

/// Arguments of `edit.undo`: the edit the caller wants undone, named by its file and the digest
/// the file had right after that edit.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditUndoArgs {
    pub path: String,
    pub after_digest: String,
}

pub(crate) fn edit_undo_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "path": { "type": "string", "description": "Workspace-relative path of the edited mission file." },
            "after_digest": { "type": "string", "description": "Digest of the file right after the edit, as the edit returned it." }
        },
        "required": ["path", "after_digest"],
        "additionalProperties": false
    })
}

/// The workspace-relative form of a undo.last().is_some_and(|step| step.actor() != actor)'s path, when it lies inside the workspace.
fn relative_path(workspace: &Path, path: &Path) -> Option<String> {
    path.strip_prefix(workspace)
        .ok()
        .map(|rel| rel.display().to_string())
}

/// The newest step, when it is the edit the caller named.
fn newest_named<'a>(undo: &'a UndoStack, args: &EditUndoArgs) -> Option<&'a UndoStep> {
    let workspace = undo.workspace_root();
    undo.last().filter(|step| {
        relative_path(workspace, step.path()).as_deref() == Some(args.path.as_str())
            && step.after_digest() == Some(args.after_digest.as_str())
    })
}

/// True when `actor` is not the user and did not make the newest step. Such an undo is refused:
/// the user may undo any step, every other caller only its own.
pub(crate) fn blocks_caller(undo: &UndoStack, actor: Actor) -> bool {
    actor != Actor::User && undo.last().is_some_and(|step| step.actor() != actor)
}

/// The text an `edit.undo` approval shows: the file now (`before_text`) and the file once the
/// undo has restored its earlier state (`after_text`). Both follow the mission size limit.
pub(crate) struct UndoPreview {
    pub(crate) before_text: String,
    pub(crate) after_text: String,
}

/// Builds the approval preview for the named newest edit. Refused when that edit is not the
/// newest step, so an approval is never queued for an undo that cannot run.
pub(crate) fn undo_preview(
    undo: &UndoStack,
    args: &EditUndoArgs,
) -> Result<UndoPreview, ActionError> {
    let step = newest_named(undo, args).ok_or_else(|| ActionError::UndoNotNewest {
        path: args.path.clone(),
    })?;
    let current = undo.current_bytes(step.path())?.unwrap_or_default();
    let restored = match step.before() {
        BeforeState::Absent => Vec::new(),
        BeforeState::Present { bytes, .. } => bytes.clone(),
    };
    Ok(UndoPreview {
        before_text: text_of(&args.path, current)?,
        after_text: text_of(&args.path, restored)?,
    })
}

/// File bytes as text for a preview, refused over the size limit or when not UTF-8.
fn text_of(path: &str, bytes: Vec<u8>) -> Result<String, ActionError> {
    ensure_size_limit(bytes.len() as u64, path)?;
    String::from_utf8(bytes).map_err(|_| ActionError::InvalidUtf8 {
        path: path.to_string(),
    })
}

/// Restores the newest step, then writes its audit line. A file changed since the step is refused
/// and audited as refused, as an apply that finds a changed file is. Any other failure is audited
/// as failed. The step stays on failure. If the restore worked but its audit line cannot be
/// written, the error says the file was restored, so the caller does not repeat the undo (the step
/// is gone).
fn restore_newest(state: &mut SessionState, ctx: &AuditCtx<'_>) -> Result<UndoStep, ActionError> {
    let step = match state.undo.undo_last() {
        Ok(step) => step,
        Err(err) => {
            let (decision, result) = match err {
                UndoError::Conflict { .. } => (Decision::Refuse, AuditResult::Refused),
                _ => (Decision::Allow, AuditResult::Failed),
            };
            state.record_audit(ctx, decision, result)?;
            return Err(err.into());
        }
    };
    if let Err(audit_err) = state.record_audit(ctx, Decision::Allow, AuditResult::Succeeded) {
        return Err(ActionError::RestoredNotRecorded {
            path: step.path().display().to_string(),
            cause: audit_err.to_string(),
        });
    }
    Ok(step)
}

/// Runs `edit.undo` for a caller (agent, MCP or approved request). Refuses, with no change to
/// any file, unless the named edit is the newest step and the file still has its digest.
pub(crate) fn undo_named(
    state: &mut SessionState,
    ctx: &AuditCtx<'_>,
    args: &EditUndoArgs,
) -> Result<ActionOutput, ActionError> {
    // Check the log before the undo, so a failed log write leaves the file as it was.
    state.audit.ensure_writable()?;
    if blocks_caller(&state.undo, ctx.actor) {
        state.record_audit(ctx, Decision::Refuse, AuditResult::Refused)?;
        return Err(ActionError::UndoOfOtherCaller);
    }
    if newest_named(&state.undo, args).is_none() {
        state.record_audit(ctx, Decision::Refuse, AuditResult::Refused)?;
        return Err(ActionError::UndoNotNewest {
            path: args.path.clone(),
        });
    }
    let workspace = state.undo.workspace_root().to_path_buf();
    let step = restore_newest(state, ctx)?;
    Ok(ActionOutput::EditUndo {
        path: relative_path(&workspace, step.path()).unwrap_or_default(),
    })
}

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
        restore_newest(&mut state, &ctx)
    }
}
