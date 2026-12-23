//! Action session (app door) and restricted action handle (agent/MCP door).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::Value;

use crate::action_dispatch::{
    AskCall, AuditCtx, SessionState, StoredRequest, args_digest, authorize_approval,
    bounded_json_bytes, digest_json, handle_allow, handle_ask, validate_call,
};
use crate::action_fs::{run_mission_open, run_script_read, validate_mission_path};
use crate::action_help::help_search_audited;
use crate::action_permissions::{decide_call, set_mode_locked};
use crate::action_resource::run_user_resource;
use crate::action_results::{read_action, read_action_audited};
pub use crate::action_run::StartedRun;
use crate::action_run::{RunHandles, RunWork, check_start, run_direct, run_status, run_work};
use crate::action_search::run_script_search;
pub use crate::action_types::{
    ActionError, ActionOutput, ActionSpec, CallOutcome, MAX_ARG_BYTES, MAX_FILE_BYTES,
    MAX_PENDING_REQUESTS, MAX_READ_LINES, MAX_SEARCH_BYTES, MAX_SEARCH_FILES,
    MAX_SEARCH_LINE_CHARS, MAX_SEARCH_MATCHES, MINIMAL_MISSION_SCRIPT, MissionNewArgs,
    MissionOpenArgs, PendingRequest, PendingSummary, RESERVED_DIR, ScriptEditArgs, ScriptReadArgs,
    ScriptSearchArgs, SearchMatch, list_actions,
};
use crate::action_types::{ParsedArgs, find_action};
use crate::action_user_write::{
    approve_write, parse_user_args, run_user_mission_new, run_user_script_edit, user_write_failed,
};
use crate::audit::{Actor, ArgumentDigest, AuditEntry, AuditError, AuditLog, AuditResult};
use crate::help_library::HelpLibrary;
use crate::permission_rules::PermissionRules;
use crate::permissions::{Decision, PermissionMode, RiskClass, SessionAllowances};
use crate::run_check::{CheckedStart, EngineRunChecker, RunChecker};
use crate::run_log::RunMessages;
use crate::run_registry::{EngineRunLauncher, RunLauncher, RunRegistry, RunRegistryError};
use crate::run_store::RunStore;
pub use crate::undo::{MAX_UNDO_BYTES, MAX_UNDO_STEPS};
use crate::undo::{UndoStack, UndoStep};
pub use crate::workspace_guard::check_workspace_root;
use crate::workspace_guard::home_folder;

/// App-owned session that controls permission mode, approvals, undo and user actions.
///
/// The run registry sits outside the state lock, so a run start or stop
/// never blocks other actions.
pub struct ActionSession {
    pub(crate) state: Arc<Mutex<SessionState>>,
    pub(crate) runs: RunHandles,
    store: Arc<RunStore>,
    launcher: Arc<dyn RunLauncher>,
    checker: Arc<dyn RunChecker>,
    pub(crate) engine: Option<(PathBuf, PathBuf)>,
    pub(crate) workspace: PathBuf,
    pub(crate) catalog: std::sync::OnceLock<Arc<crate::engine_catalog::EngineCatalog>>,
}

impl ActionSession {
    pub fn new(
        workspace_root: impl Into<PathBuf>,
        audit: Arc<AuditLog>,
    ) -> Result<Self, ActionError> {
        let undo = UndoStack::new(workspace_root)?;
        check_workspace_root(undo.workspace_root(), home_folder().as_deref())?;
        let store = RunStore::open(undo.workspace_root())
            .map(Arc::new)
            .map_err(|err| ActionError::from(RunRegistryError::from(err)))?;
        let launcher: Arc<dyn RunLauncher> = Arc::new(EngineRunLauncher);
        let checker: Arc<dyn RunChecker> = Arc::new(EngineRunChecker);
        let workspace = undo.workspace_root().to_path_buf();
        let mut session = Self {
            workspace,
            catalog: std::sync::OnceLock::new(),
            state: Arc::new(Mutex::new(SessionState {
                mode: PermissionMode::default(),
                allowances: SessionAllowances::new(),
                rules: PermissionRules::none(),
                plan: None,
                pending: BTreeMap::new(),
                next_request_id: 1,
                undo,
                audit,
            })),
            runs: RunHandles::new(
                RunRegistry::with_launcher(Arc::clone(&store), None, None, Arc::clone(&launcher)),
                None,
                Arc::clone(&checker),
            ),
            store,
            launcher,
            checker,
            engine: None,
        };
        session.rebuild_runs();
        Ok(session)
    }

    /// Sets the engine host binary and engine folder used by `run.start`.
    ///
    /// Call this while building the session. Handles made earlier share the
    /// change, so they see the same registry whatever the call order.
    pub fn with_engine_paths(
        mut self,
        host_binary: impl Into<PathBuf>,
        engine_dir: impl Into<PathBuf>,
    ) -> Self {
        self.engine = Some((host_binary.into(), engine_dir.into()));
        self.catalog = std::sync::OnceLock::new();
        self.rebuild_runs();
        self
    }

    /// Replaces the run launcher. The engine host is used by default; tests
    /// pass a fake. Same timing rule as `with_engine_paths`.
    pub fn with_run_launcher(mut self, launcher: Arc<dyn RunLauncher>) -> Self {
        self.launcher = launcher;
        self.rebuild_runs();
        self
    }

    /// Replaces the pre-run checker. The engine host is used by default; tests
    /// pass a fake. Same timing rule as `with_engine_paths`.
    pub fn with_run_checker(mut self, checker: Arc<dyn RunChecker>) -> Self {
        self.checker = checker;
        self.rebuild_runs();
        self
    }

    /// Swaps the registry inside the shared run cell, so every handle sees it.
    fn rebuild_runs(&mut self) {
        let (host, dir) = match &self.engine {
            Some((host, dir)) => (Some(host.clone()), Some(dir.clone())),
            None => (None, None),
        };
        self.runs.replace(
            RunRegistry::with_launcher(
                Arc::clone(&self.store),
                host,
                dir,
                Arc::clone(&self.launcher),
            ),
            self.engine.clone(),
            Arc::clone(&self.checker),
        );
    }

    /// Returns a restricted handle for the AI agent.
    pub fn agent_handle(&self) -> ActionHandle {
        ActionHandle {
            state: Arc::clone(&self.state),
            actor: Actor::Agent,
            runs: self.runs.clone(),
        }
    }

    /// Returns a restricted handle for an MCP client.
    pub fn mcp_handle(&self) -> ActionHandle {
        ActionHandle {
            state: Arc::clone(&self.state),
            actor: Actor::Mcp,
            runs: self.runs.clone(),
        }
    }

    pub fn list_actions(&self) -> Vec<ActionSpec> {
        list_actions()
    }

    /// The engine messages of a run after sequence `after_seq` (0 for all kept),
    /// for the Messages panel to poll. No audit line: it is the user's own view.
    /// A run no longer held answers with no messages. An unknown run id is an error.
    pub fn run_messages(&self, run_id: &str, after_seq: u64) -> Result<RunMessages, ActionError> {
        Ok(self.runs.registry().run_messages(run_id, after_seq)?)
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
        set_mode_locked(&mut state, mode)
    }

    /// Allows `edit` actions for the rest of the session when in `ask` mode, for the agent.
    pub fn allow_edit_for_session(&self) -> Result<(), ActionError> {
        self.allow_edit_for_session_as(Actor::Agent)
    }

    /// Allows `edit` actions for `actor` for the rest of the session when in `ask` mode. The
    /// allowance covers that actor only. A mode change drops it.
    pub fn allow_edit_for_session_as(&self, actor: Actor) -> Result<(), ActionError> {
        let mut state = self.lock()?;
        let mode = state.mode;
        let mut updated = state.allowances.clone();
        updated.allow_for_session_as(actor, mode, RiskClass::Edit)?;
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

    /// Refuses arguments over the size limit. `args_digest` writes the refusal's audit line.
    fn oversized_refusal(&self, name_or_tool: &str, args: &Value) -> ActionError {
        let digest = self
            .lock()
            .and_then(|state| args_digest(&state, Actor::User, name_or_tool, args));
        match digest {
            Err(err) => err,
            Ok(_) => ActionError::ArgumentsTooLarge {
                limit: MAX_ARG_BYTES,
            },
        }
    }

    /// Runs an action as the user (not permission-gated, same path rules).
    ///
    /// Run start and stop are audited under the user's actor, as the other
    /// session actions are. Run status is not audited.
    pub fn run_as_user(
        &self,
        name_or_tool: &str,
        args: Value,
    ) -> Result<ActionOutput, ActionError> {
        if bounded_json_bytes(&args, MAX_ARG_BYTES).is_none() {
            return Err(self.oversized_refusal(name_or_tool, &args));
        }
        let def = find_action(name_or_tool).ok_or_else(|| ActionError::UnknownAction {
            name: name_or_tool.to_string(),
        })?;
        let arg_digest = digest_json(&args);
        let mut state = self.lock()?;
        let parsed = parse_user_args(&state, def, &arg_digest, args)?;
        let workspace = state.undo.workspace_root().to_path_buf();
        let refused = parsed
            .path()
            .and_then(|path| validate_mission_path(&workspace, path).err());
        if let Some(err) = refused {
            return Err(user_write_failed(
                &state,
                def.name,
                &arg_digest,
                (Decision::Refuse, AuditResult::Refused),
                err,
            ));
        }
        match parsed {
            ParsedArgs::MissionNew(a) => {
                run_user_mission_new(&mut state, &workspace, def.name, &arg_digest, &a)
            }
            ParsedArgs::MissionOpen(a) => run_mission_open(&workspace, &a),
            ParsedArgs::ScriptRead(a) => run_script_read(&workspace, &a),
            ParsedArgs::ScriptEdit(a) => {
                run_user_script_edit(&mut state, &workspace, def.name, &arg_digest, &a)
            }
            ParsedArgs::ScriptSearch(a) => run_script_search(&workspace, &a),
            ParsedArgs::HelpSearch(a) => {
                let ctx = AuditCtx {
                    actor: Actor::User,
                    action: def.name,
                    arg_digest: &arg_digest,
                };
                help_search_audited(state, self.help_library(), &a, &ctx)
            }
            ParsedArgs::RunStart(_) | ParsedArgs::RunStop(_) | ParsedArgs::RunStatus(_) => {
                let ctx = AuditCtx {
                    actor: Actor::User,
                    action: def.name,
                    arg_digest: &arg_digest,
                };
                run_direct(state, &self.runs, parsed, &ctx, None)
            }
            ParsedArgs::RunList(_)
            | ParsedArgs::ResultsList(_)
            | ParsedArgs::ResultsRead(_)
            | ParsedArgs::ResultsProgress(_)
            | ParsedArgs::ResultsCommandSummary(_) => {
                drop(state);
                read_action(&self.runs, parsed)
            }
            other => run_user_resource(&mut state, &workspace, def.name, &arg_digest, other),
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

        // Borrow only the audit fields, so the request can be moved out below.
        let ctx = AuditCtx {
            actor: stored.actor,
            action: &stored.action,
            arg_digest: &stored.arg_digest,
        };
        match stored.request {
            StoredRequest::Write(planned) => approve_write(&mut state, &ctx, &planned),
            StoredRequest::RunStart { inspection, .. } => {
                run_work(state, &self.runs, &ctx, RunWork::Start { inspection })
            }
            StoredRequest::RunStop { run_id } => {
                run_work(state, &self.runs, &ctx, RunWork::Stop { run_id })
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
    pub(crate) state: Arc<Mutex<SessionState>>,
    pub(crate) actor: Actor,
    runs: RunHandles,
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

    /// The help pages of the engine folder, or None when no engine paths are set.
    fn help_library(&self) -> Option<HelpLibrary> {
        self.runs
            .engine()
            .map(|(_, engine_dir)| HelpLibrary::from_engine_dir(&engine_dir))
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
            Decision::Allow => match parsed {
                // Start and stop release the session lock before the registry call.
                ParsedArgs::RunStart(_) | ParsedArgs::RunStop(_) => {
                    let output = run_direct(state, &self.runs, parsed, &ctx, checked)?;
                    Ok(CallOutcome::Completed { output })
                }
                // Reads run without the session lock, so a slow read does not block other actions.
                ParsedArgs::RunList(_)
                | ParsedArgs::ResultsList(_)
                | ParsedArgs::ResultsRead(_)
                | ParsedArgs::ResultsProgress(_)
                | ParsedArgs::ResultsCommandSummary(_) => {
                    let output = read_action_audited(state, &self.runs, parsed, &ctx)?;
                    Ok(CallOutcome::Completed { output })
                }
                ParsedArgs::HelpSearch(a) => {
                    let output = help_search_audited(state, self.help_library(), &a, &ctx)?;
                    Ok(CallOutcome::Completed { output })
                }
                other => handle_allow(&mut state, &ctx, other, &self.runs),
            },
        }
    }
}
