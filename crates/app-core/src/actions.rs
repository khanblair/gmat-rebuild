//! Action session (app door) and restricted action handle (agent/MCP door).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::Value;

use crate::action_dispatch::{
    AuditCtx, SessionState, audit_action_name, authorize_approval, bounded_json_bytes,
    handle_allow, handle_ask, mode_label, parse_args, validate_call,
};
use crate::action_fs::{
    prepare_mission_new, prepare_script_edit, run_mission_open, run_script_read,
    validate_mission_path,
};
use crate::action_search::run_script_search;
pub use crate::action_types::{
    ActionError, ActionOutput, ActionSpec, CallOutcome, MAX_ARG_BYTES, MAX_FILE_BYTES,
    MAX_PENDING_REQUESTS, MAX_READ_LINES, MAX_SEARCH_BYTES, MAX_SEARCH_FILES,
    MAX_SEARCH_LINE_CHARS, MAX_SEARCH_MATCHES, MINIMAL_MISSION_SCRIPT, MissionNewArgs,
    MissionOpenArgs, PendingRequest, PendingSummary, RESERVED_DIR, ScriptEditArgs, ScriptReadArgs,
    ScriptSearchArgs, SearchMatch, list_actions,
};
use crate::action_types::{ParsedArgs, find_action};
use crate::audit::{Actor, ArgumentDigest, AuditEntry, AuditError, AuditLog, AuditResult};
use crate::permissions::{
    Decision, PermissionMode, PermissionRequest, RiskClass, SessionAllowances, decide,
};
pub use crate::undo::{MAX_UNDO_BYTES, MAX_UNDO_STEPS};
use crate::undo::{UndoStack, UndoStep};
pub use crate::workspace_guard::check_workspace_root;
use crate::workspace_guard::home_folder;

/// App-owned session that controls permission mode, approvals, undo and user actions.
pub struct ActionSession {
    state: Arc<Mutex<SessionState>>,
}

impl ActionSession {
    pub fn new(
        workspace_root: impl Into<PathBuf>,
        audit: Arc<AuditLog>,
    ) -> Result<Self, ActionError> {
        let undo = UndoStack::new(workspace_root)?;
        check_workspace_root(undo.workspace_root(), home_folder().as_deref())?;
        Ok(Self {
            state: Arc::new(Mutex::new(SessionState {
                mode: PermissionMode::default(),
                allowances: SessionAllowances::new(),
                pending: BTreeMap::new(),
                next_request_id: 1,
                undo,
                audit,
            })),
        })
    }

    /// Returns a restricted handle for the AI agent.
    pub fn agent_handle(&self) -> ActionHandle {
        ActionHandle {
            state: Arc::clone(&self.state),
            actor: Actor::Agent,
        }
    }

    /// Returns a restricted handle for an MCP client.
    pub fn mcp_handle(&self) -> ActionHandle {
        ActionHandle {
            state: Arc::clone(&self.state),
            actor: Actor::Mcp,
        }
    }

    pub fn list_actions(&self) -> Vec<ActionSpec> {
        list_actions()
    }

    pub fn mode(&self) -> Result<PermissionMode, ActionError> {
        Ok(self.lock()?.mode)
    }

    /// Changes the permission mode, dropping any session allowance and pending requests.
    ///
    /// Each dropped request gets a `cancelled` audit line. The log is checked
    /// first, so a failed write leaves the mode and the requests unchanged.
    pub fn set_mode(&self, mode: PermissionMode) -> Result<(), ActionError> {
        let mut state = self.lock()?;
        state.audit.ensure_writable()?;
        for stored in state.pending.values() {
            state.record_audit(&stored.audit_ctx(), Decision::Ask, AuditResult::Cancelled)?;
        }
        let digest = ArgumentDigest::of_str(mode_label(mode));
        let ctx = AuditCtx {
            actor: Actor::User,
            action: "permission.mode",
            arg_digest: &digest,
        };
        state.record_audit(&ctx, Decision::Allow, AuditResult::Recorded)?;
        state.mode = mode;
        state.allowances = SessionAllowances::new();
        state.pending.clear();
        Ok(())
    }

    /// Allows `edit` actions for the rest of the session when in `ask` mode.
    pub fn allow_edit_for_session(&self) -> Result<(), ActionError> {
        let mut state = self.lock()?;
        let mode = state.mode;
        let mut updated = state.allowances.clone();
        updated.allow_for_session(mode, RiskClass::Edit)?;
        let digest = ArgumentDigest::of_str("edit");
        let ctx = AuditCtx {
            actor: Actor::User,
            action: "permission.session_allow",
            arg_digest: &digest,
        };
        state.record_audit(&ctx, Decision::Allow, AuditResult::Recorded)?;
        state.allowances = updated;
        Ok(())
    }

    pub fn pending_requests(&self) -> Result<Vec<PendingRequest>, ActionError> {
        let state = self.lock()?;
        Ok(state
            .pending
            .iter()
            .map(|(id, item)| item.view(id))
            .collect())
    }

    /// Approves and runs a pending request once.
    pub fn approve(&self, request_id: &str) -> Result<ActionOutput, ActionError> {
        self.approve_inner(request_id, None)
    }

    /// Approves a pending request only if `args` matches the request's bound arguments.
    pub fn approve_with_args(
        &self,
        request_id: &str,
        args: &Value,
    ) -> Result<ActionOutput, ActionError> {
        self.approve_inner(request_id, Some(args))
    }

    /// Rejects and removes a pending request.
    pub fn reject(&self, request_id: &str) -> Result<(), ActionError> {
        let mut state = self.lock()?;
        let Some(stored) = state.pending.remove(request_id) else {
            return Err(ActionError::UnknownPendingRequest {
                id: request_id.to_string(),
            });
        };
        state.record_audit(&stored.audit_ctx(), Decision::Refuse, AuditResult::Refused)
    }

    pub fn undo_last(&self) -> Result<UndoStep, ActionError> {
        let mut state = self.lock()?;
        Ok(state.undo.undo_last()?)
    }

    /// Runs an action as the user (not permission-gated, same path rules).
    pub fn run_as_user(
        &self,
        name_or_tool: &str,
        args: Value,
    ) -> Result<ActionOutput, ActionError> {
        if bounded_json_bytes(&args, MAX_ARG_BYTES).is_none() {
            return Err(ActionError::ArgumentsTooLarge {
                limit: MAX_ARG_BYTES,
            });
        }
        let def = find_action(name_or_tool).ok_or_else(|| ActionError::UnknownAction {
            name: name_or_tool.to_string(),
        })?;
        let parsed = parse_args(def, args)?;
        let mut state = self.lock()?;
        let workspace = state.undo.workspace_root().to_path_buf();
        if let Some(path) = parsed.path() {
            validate_mission_path(&workspace, path)?;
        }
        match parsed {
            ParsedArgs::MissionNew(a) => {
                let planned = prepare_mission_new(&workspace, &a)?;
                state.apply_planned_write(&planned)?;
                Ok(planned.to_output())
            }
            ParsedArgs::MissionOpen(a) => run_mission_open(&workspace, &a),
            ParsedArgs::ScriptRead(a) => run_script_read(&workspace, &a),
            ParsedArgs::ScriptEdit(a) => {
                let planned = prepare_script_edit(&workspace, &a)?;
                state.apply_planned_write(&planned)?;
                Ok(planned.to_output())
            }
            ParsedArgs::ScriptSearch(a) => run_script_search(&workspace, &a),
        }
    }

    /// Clears the audit log as the user.
    pub fn clear_audit_log(&self) -> Result<AuditEntry, AuditError> {
        let state = self.state.lock().map_err(|_| AuditError::LockPoisoned)?;
        state.audit.clear(Actor::User)
    }

    fn approve_inner(
        &self,
        request_id: &str,
        override_args: Option<&Value>,
    ) -> Result<ActionOutput, ActionError> {
        let mut state = self.lock()?;
        if !state.pending.contains_key(request_id) {
            return Err(ActionError::UnknownPendingRequest {
                id: request_id.to_string(),
            });
        }
        // Check the log before the request leaves the queue, so a failed write keeps it.
        state.audit.ensure_writable()?;
        let stored =
            state
                .pending
                .remove(request_id)
                .ok_or_else(|| ActionError::UnknownPendingRequest {
                    id: request_id.to_string(),
                })?;
        authorize_approval(&state, request_id, &stored, override_args)?;

        let workspace = state.undo.workspace_root().to_path_buf();
        let ctx = stored.audit_ctx();
        let fresh = match validate_mission_path(&workspace, &stored.planned.path.relative) {
            Ok(fresh) => fresh,
            Err(err) => {
                state.record_audit(&ctx, Decision::Refuse, AuditResult::Refused)?;
                return Err(err);
            }
        };
        // A link may have changed since the request. Write only to the file that was shown.
        if fresh.resolved != stored.planned.path.resolved {
            state.record_audit(&ctx, Decision::Refuse, AuditResult::Refused)?;
            return Err(ActionError::FileChanged {
                path: stored.planned.path.relative.clone(),
            });
        }
        match state.apply_audited_write(&ctx, &stored.planned) {
            Ok(output) => Ok(output),
            Err(err @ ActionError::Audit(_)) => Err(err),
            Err(err) => {
                state.record_audit(&ctx, Decision::Allow, AuditResult::Failed)?;
                Err(err)
            }
        }
    }

    fn lock(&self) -> Result<MutexGuard<'_, SessionState>, ActionError> {
        self.state.lock().map_err(|_| ActionError::LockPoisoned)
    }
}

/// Restricted handle handed to the AI agent or an MCP client.
///
/// It can only list actions and call one. It cannot approve requests, change
/// the permission mode, grant session allowances, undo or clear the audit log.
pub struct ActionHandle {
    state: Arc<Mutex<SessionState>>,
    actor: Actor,
}

impl ActionHandle {
    pub fn list_actions(&self) -> Vec<ActionSpec> {
        list_actions()
    }

    pub fn call(&self, name_or_tool: &str, args: Value) -> Result<CallOutcome, ActionError> {
        let mut state = self.state.lock().map_err(|_| ActionError::LockPoisoned)?;
        // Size is checked before anything else, and the refusal gets one audit line.
        let Some(bytes) = bounded_json_bytes(&args, MAX_ARG_BYTES) else {
            let name = audit_action_name(name_or_tool);
            let digest = ArgumentDigest::of_bytes(b"");
            let ctx = AuditCtx {
                actor: self.actor,
                action: &name,
                arg_digest: &digest,
            };
            state.record_audit(&ctx, Decision::Refuse, AuditResult::Refused)?;
            return Err(ActionError::ArgumentsTooLarge {
                limit: MAX_ARG_BYTES,
            });
        };
        let arg_digest = ArgumentDigest::of_bytes(&bytes);
        let (def, parsed) = validate_call(&state, self.actor, name_or_tool, args, &arg_digest)?;
        let ctx = AuditCtx {
            actor: self.actor,
            action: def.name,
            arg_digest: &arg_digest,
        };
        let decision = decide(
            PermissionRequest {
                mode: state.mode,
                risk: def.risk,
                action: def.name,
                arg_digest: arg_digest.as_str(),
            },
            &state.allowances,
            None,
        );
        match decision {
            Decision::Refuse => {
                state.record_audit(&ctx, Decision::Refuse, AuditResult::Refused)?;
                Err(ActionError::PermissionRefused {
                    action: def.name.to_string(),
                })
            }
            Decision::Ask => handle_ask(&mut state, self.actor, def, parsed, arg_digest),
            Decision::Allow => handle_allow(&mut state, &ctx, parsed),
        }
    }
}
