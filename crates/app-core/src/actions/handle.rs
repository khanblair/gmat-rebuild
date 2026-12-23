//! The restricted handle for the agent and MCP clients. Kept apart from `actions.rs` for its size.

use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::Value;

use crate::action_dispatch::{
    AskCall, AuditCtx, SessionState, args_digest, handle_allow, handle_ask, validate_call,
};
use crate::action_help::help_search_audited;
use crate::action_permissions::decide_call;
use crate::action_results::read_action_audited;
use crate::action_run::{RunHandles, check_start, run_direct, run_status};
use crate::action_types::{
    ActionError, ActionOutput, ActionSpec, CallOutcome, ParsedArgs, list_actions,
};
use crate::audit::{Actor, AuditResult};
use crate::help_library::HelpLibrary;
use crate::permissions::Decision;
use crate::run_check::CheckedStart;

/// Restricted handle handed to the AI agent or an MCP client.
///
/// It can only list actions and call one. It cannot approve requests, change
/// the permission mode, grant session allowances, or clear the audit log. Undo
/// is an action (`edit.undo`), so it is subject to the same permission rules.
pub struct ActionHandle {
    pub(crate) state: Arc<Mutex<SessionState>>,
    pub(crate) actor: Actor,
    pub(crate) runs: RunHandles,
}

impl ActionHandle {
    pub fn list_actions(&self) -> Vec<ActionSpec> {
        list_actions()
    }

    /// Reads a run the way `run.status` does, but writes no audit line and
    /// takes no session lock. Only for polling a run to see whether it has
    /// ended; a caller that reports the answer calls `run.status` once.
    pub fn run_status_quiet(&self, run_id: &str) -> Result<ActionOutput, ActionError> {
        run_status(&self.runs, run_id)
    }

    /// The help pages: the install's `docs/help/html` when it exists, else the engine
    /// folder's pages. None when there is neither.
    fn help_library(&self) -> Option<HelpLibrary> {
        let engine = self.runs.engine();
        let engine_dir = engine.as_ref().map(|(_, dir)| dir.as_path());
        let install = self.runs.install();
        crate::gmat_install::help_library(install.as_deref(), engine_dir)
    }

    /// Checks a run start with the session lock released, then takes the lock
    /// back. A failed check is audited as an ask that failed.
    fn checked_start<'a>(
        &'a self,
        state: MutexGuard<'a, SessionState>,
        ctx: &AuditCtx<'_>,
        path: &str,
    ) -> Result<(MutexGuard<'a, SessionState>, CheckedStart), ActionError> {
        let workspace = state.undo.workspace_root().to_path_buf();
        drop(state);
        let outcome = check_start(&self.runs, &workspace, path);
        let state = self.state.lock().map_err(|_| ActionError::LockPoisoned)?;
        match outcome {
            Ok(checked) => Ok((state, checked)),
            Err(err) => {
                state.record_audit(ctx, Decision::Ask, AuditResult::Failed)?;
                Err(err)
            }
        }
    }

    pub fn call(&self, name_or_tool: &str, args: Value) -> Result<CallOutcome, ActionError> {
        let mut state = self.state.lock().map_err(|_| ActionError::LockPoisoned)?;
        let arg_digest = args_digest(&state, self.actor, name_or_tool, &args)?;
        let (def, parsed) = validate_call(&state, self.actor, name_or_tool, args, &arg_digest)?;
        let ctx = AuditCtx {
            actor: self.actor,
            action: def.name,
            arg_digest: &arg_digest,
        };
        // A start is checked outside the session lock. Its risk class decides it.
        let checked = match &parsed {
            ParsedArgs::RunStart(a) if !state.mode.changes_nothing() => {
                let (relocked, checked) = self.checked_start(state, &ctx, &a.path)?;
                state = relocked;
                Some(checked)
            }
            _ => None,
        };
        let risk = checked.as_ref().map_or(def.risk, |checked| checked.risk);
        let decision = decide_call(&state, &ctx, state.mode, risk, None)?;
        match decision {
            Decision::Refuse => {
                state.record_audit(&ctx, Decision::Refuse, AuditResult::Refused)?;
                Err(ActionError::PermissionRefused {
                    action: def.name.to_string(),
                })
            }
            Decision::Ask => {
                let call = AskCall {
                    actor: self.actor,
                    def,
                    arg_digest,
                    checked,
                };
                handle_ask(&mut state, &self.runs, call, parsed)
            }
            Decision::Allow => self.allowed(state, parsed, &ctx, checked),
        }
    }

    /// Runs a call the rules allow. Start, stop, pause and resume release the session lock
    /// before the registry call, and reads run without it.
    fn allowed(
        &self,
        mut state: MutexGuard<'_, SessionState>,
        parsed: ParsedArgs,
        ctx: &AuditCtx<'_>,
        checked: Option<CheckedStart>,
    ) -> Result<CallOutcome, ActionError> {
        let output = match parsed {
            ParsedArgs::RunStart(_)
            | ParsedArgs::RunStop(_)
            | ParsedArgs::RunPause(_)
            | ParsedArgs::RunResume(_) => run_direct(state, &self.runs, parsed, ctx, checked)?,
            ParsedArgs::RunList(_)
            | ParsedArgs::ResultsList(_)
            | ParsedArgs::ResultsRead(_)
            | ParsedArgs::ResultsProgress(_)
            | ParsedArgs::ResultsCommandSummary(_) => {
                read_action_audited(state, &self.runs, parsed, ctx)?
            }
            ParsedArgs::HelpSearch(a) => help_search_audited(state, self.help_library(), &a, ctx)?,
            other => return handle_allow(&mut state, ctx, other, &self.runs),
        };
        Ok(CallOutcome::Completed { output })
    }
}
