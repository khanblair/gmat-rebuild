//! Internal dispatch, validation and approval helpers for actions.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde_json::Value;

pub(crate) use crate::action_bounded::bounded_json_bytes;
use crate::action_fs::{
    PlannedWrite, prepare_mission_new, prepare_script_edit, run_mission_open, run_script_read,
    validate_mission_path,
};
pub(crate) use crate::action_pending::StoredRequest;
use crate::action_permissions::decide_call;
use crate::action_resource::{parse_resource_args, prepare_resource_write, run_resource_read};
use crate::action_run::{RunHandles, prepare_start, prepare_stop, run_files, run_status};
use crate::action_search::run_script_search;
use crate::action_types::{
    ActionDef, ActionError, ActionKind, ActionOutput, CallOutcome, MAX_ARG_BYTES,
    MAX_AUDIT_NAME_CHARS, MAX_PENDING_REQUESTS, ParsedArgs, PendingRequest, PendingSummary,
    find_action,
};
use crate::actions::undo_action::{blocks_caller, undo_named, undo_preview};
use crate::arg_digest::streamed_json_digest;
use crate::audit::{Actor, ArgumentDigest, AuditEvent, AuditLog, AuditResult};
use crate::permission_rules::PermissionRules;
use crate::permissions::{ActionApproval, Decision, PermissionMode, RiskClass, SessionAllowances};
use crate::run_check::{CheckedStart, RunFinding};
use crate::undo::{UndoStack, UndoStep};

pub(crate) struct AuditCtx<'a> {
    pub(crate) actor: Actor,
    pub(crate) action: &'a str,
    pub(crate) arg_digest: &'a ArgumentDigest,
}

pub(crate) struct StoredPending {
    pub(crate) actor: Actor,
    pub(crate) risk: RiskClass,
    pub(crate) action: String,
    pub(crate) arg_digest: ArgumentDigest,
    pub(crate) request: StoredRequest,
}

impl StoredPending {
    pub(crate) fn view(&self, id: &str) -> PendingRequest {
        self.request.view(id, &self.action, self.risk)
    }

    pub(crate) fn summary(&self, id: &str) -> PendingSummary {
        PendingSummary {
            id: id.to_string(),
            action: self.action.clone(),
            path: self.request.path(),
        }
    }

    pub(crate) fn audit_ctx(&self) -> AuditCtx<'_> {
        AuditCtx {
            actor: self.actor,
            action: &self.action,
            arg_digest: &self.arg_digest,
        }
    }
}

pub(crate) struct SessionState {
    pub(crate) mode: PermissionMode,
    pub(crate) allowances: SessionAllowances,
    pub(crate) rules: PermissionRules,
    /// The file the remembered mode is kept in. `None` when none was set, so nothing is saved.
    pub(crate) mode_file: Option<std::path::PathBuf>,
    /// The plan the agent proposed in plan mode, waiting for the user. It grants nothing.
    pub(crate) plan: Option<String>,
    pub(crate) pending: BTreeMap<String, StoredPending>,
    pub(crate) next_request_id: u64,
    pub(crate) undo: UndoStack,
    pub(crate) audit: Arc<AuditLog>,
}

impl SessionState {
    pub(crate) fn record_audit(
        &self,
        ctx: &AuditCtx<'_>,
        decision: Decision,
        result: AuditResult,
    ) -> Result<(), ActionError> {
        self.audit.record(AuditEvent {
            actor: ctx.actor,
            action: ctx.action.to_string(),
            arg_digest: ctx.arg_digest.clone(),
            decision,
            result,
        })?;
        Ok(())
    }

    pub(crate) fn apply_planned_write(
        &mut self,
        actor: Actor,
        planned: &PlannedWrite,
    ) -> Result<UndoStep, ActionError> {
        let pending = self.undo.record_before(&planned.path.resolved)?;
        if pending.before().digest() != planned.before_digest.as_deref() {
            return Err(ActionError::FileChanged {
                path: planned.path.relative.clone(),
            });
        }
        let step = self
            .undo
            .apply_pending_write(actor, pending, planned.after_text.as_bytes())?;
        Ok(step)
    }

    pub(crate) fn apply_audited_write(
        &mut self,
        ctx: &AuditCtx<'_>,
        planned: &PlannedWrite,
    ) -> Result<ActionOutput, ActionError> {
        self.audit.ensure_writable()?;
        if let Err(err) = self.apply_planned_write(ctx.actor, planned) {
            // A write that did not happen is still audited: a changed file is a refusal.
            let (decision, result) = match err {
                ActionError::FileChanged { .. } => (Decision::Refuse, AuditResult::Refused),
                _ => (Decision::Allow, AuditResult::Failed),
            };
            self.record_audit(ctx, decision, result)?;
            return Err(err);
        }
        if let Err(err) = self.record_audit(ctx, Decision::Allow, AuditResult::Succeeded) {
            let _ = self.undo.undo_last();
            return Err(err);
        }
        Ok(planned.to_output())
    }
}

/// Digest of a call's arguments. Size is checked first, and an oversized call
/// gets one audit line that hashes the whole value.
pub(crate) fn args_digest(
    state: &SessionState,
    actor: Actor,
    name_or_tool: &str,
    args: &Value,
) -> Result<ArgumentDigest, ActionError> {
    let Some(bytes) = bounded_json_bytes(args, MAX_ARG_BYTES) else {
        let name = audit_action_name(name_or_tool);
        // Hashed in full, so two different oversized values get different digests.
        let digest = streamed_json_digest(args);
        let ctx = AuditCtx {
            actor,
            action: &name,
            arg_digest: &digest,
        };
        state.record_audit(&ctx, Decision::Refuse, AuditResult::Refused)?;
        return Err(ActionError::ArgumentsTooLarge {
            limit: MAX_ARG_BYTES,
        });
    };
    Ok(ArgumentDigest::of_bytes(&bytes))
}

pub(crate) fn validate_call(
    state: &SessionState,
    actor: Actor,
    name_or_tool: &str,
    args: Value,
    arg_digest: &ArgumentDigest,
) -> Result<(&'static ActionDef, ParsedArgs), ActionError> {
    let Some(def) = find_action(name_or_tool) else {
        let name = audit_action_name(name_or_tool);
        let ctx = AuditCtx {
            actor,
            action: &name,
            arg_digest,
        };
        state.record_audit(&ctx, Decision::Refuse, AuditResult::Failed)?;
        return Err(ActionError::UnknownAction {
            name: name_or_tool.to_string(),
        });
    };
    let ctx = AuditCtx {
        actor,
        action: def.name,
        arg_digest,
    };
    let parsed = match parse_args(def, args) {
        Ok(parsed) => parsed,
        Err(err) => {
            state.record_audit(&ctx, Decision::Refuse, AuditResult::Failed)?;
            return Err(err);
        }
    };
    let workspace = state.undo.workspace_root();
    if let Some(path) = parsed.path()
        && let Err(err) = validate_mission_path(workspace, path)
    {
        state.record_audit(&ctx, Decision::Refuse, AuditResult::Refused)?;
        return Err(err);
    }
    // The agent and MCP cannot undo the user's newest edit, in any mode.
    if let ParsedArgs::EditUndo(_) = &parsed
        && blocks_caller(&state.undo, actor)
    {
        state.record_audit(&ctx, Decision::Refuse, AuditResult::Refused)?;
        return Err(ActionError::UndoOfOtherCaller);
    }
    Ok((def, parsed))
}

pub(crate) fn authorize_approval(
    state: &SessionState,
    request_id: &str,
    stored: &StoredPending,
    override_args: Option<&Value>,
) -> Result<(), ActionError> {
    let provided_digest = match override_args {
        Some(args) => digest_json(args),
        None => stored.arg_digest.clone(),
    };
    let ctx = AuditCtx {
        actor: stored.actor,
        action: &stored.action,
        arg_digest: &provided_digest,
    };
    if override_args.is_some() && provided_digest != stored.arg_digest {
        state.record_audit(&ctx, Decision::Refuse, AuditResult::Refused)?;
        return Err(ActionError::ApprovalArgumentMismatch {
            id: request_id.to_string(),
        });
    }
    let mut approval = ActionApproval::new(
        stored.risk,
        stored.action.clone(),
        stored.arg_digest.as_str(),
    );
    let decision = decide_call(state, &ctx, state.mode, stored.risk, Some(&mut approval))?;
    if decision != Decision::Allow {
        state.record_audit(&ctx, decision, AuditResult::Refused)?;
        return Err(ActionError::ApprovalNotAllowed {
            id: request_id.to_string(),
            decision,
        });
    }
    Ok(())
}

/// The caller's identity and the action it asked for, as `handle_ask` needs them.
pub(crate) struct AskCall {
    pub(crate) actor: Actor,
    pub(crate) def: &'static ActionDef,
    pub(crate) arg_digest: ArgumentDigest,
    /// The pre-run check of a run start. Its risk class is the request's.
    pub(crate) checked: Option<CheckedStart>,
}

pub(crate) fn handle_ask(
    state: &mut SessionState,
    runs: &RunHandles,
    call: AskCall,
    parsed: ParsedArgs,
) -> Result<CallOutcome, ActionError> {
    let AskCall {
        actor,
        def,
        arg_digest,
        checked,
    } = call;
    let ctx = AuditCtx {
        actor,
        action: def.name,
        arg_digest: &arg_digest,
    };
    if state.pending.len() >= MAX_PENDING_REQUESTS {
        state.record_audit(&ctx, Decision::Refuse, AuditResult::Refused)?;
        return Err(ActionError::TooManyPending {
            limit: MAX_PENDING_REQUESTS,
        });
    }
    let workspace = state.undo.workspace_root().to_path_buf();
    let (risk, request) = match checked {
        Some(checked) => {
            let files = run_files(&workspace, &checked.inspection);
            (
                checked.risk,
                StoredRequest::RunStart {
                    inspection: checked.inspection,
                    files,
                    findings: checked.findings,
                    setup: Some(checked.setup),
                },
            )
        }
        None => match prepare_request(&workspace, runs, parsed, &state.undo) {
            Ok(request) => (def.risk, request),
            Err(err) => {
                state.record_audit(&ctx, Decision::Ask, AuditResult::Failed)?;
                return Err(err);
            }
        },
    };
    state.record_audit(&ctx, Decision::Ask, AuditResult::PendingApproval)?;
    let id = format!("req-{}", state.next_request_id);
    state.next_request_id += 1;
    let stored = StoredPending {
        actor,
        risk,
        action: def.name.to_string(),
        arg_digest,
        request,
    };
    let request = stored.summary(&id);
    state.pending.insert(id, stored);
    Ok(CallOutcome::Pending { request })
}

pub(crate) fn handle_allow(
    state: &mut SessionState,
    ctx: &AuditCtx<'_>,
    parsed: ParsedArgs,
    runs: &RunHandles,
) -> Result<CallOutcome, ActionError> {
    state.audit.ensure_writable()?;
    let workspace = state.undo.workspace_root().to_path_buf();
    let output = match parsed {
        ParsedArgs::MissionNew(_)
        | ParsedArgs::ScriptEdit(_)
        | ParsedArgs::ResourceAdd(_)
        | ParsedArgs::ResourceSet(_)
        | ParsedArgs::ResourceRename(_)
        | ParsedArgs::ResourceRemove(_)
        | ParsedArgs::SequenceInsert(_)
        | ParsedArgs::SequenceSet(_)
        | ParsedArgs::SequenceMove(_)
        | ParsedArgs::SequenceRemove(_) => match prepare_write(&workspace, parsed) {
            Ok(planned) => state.apply_audited_write(ctx, &planned),
            Err(err) => {
                state.record_audit(ctx, Decision::Allow, AuditResult::Failed)?;
                Err(err)
            }
        },
        ParsedArgs::MissionOpen(a) => {
            run_audited_read(state, ctx, || run_mission_open(&workspace, &a))
        }
        ParsedArgs::ScriptRead(a) => {
            run_audited_read(state, ctx, || run_script_read(&workspace, &a, false))
        }
        ParsedArgs::ScriptSearch(a) => {
            run_audited_read(state, ctx, || run_script_search(&workspace, &a))
        }
        ParsedArgs::RunStatus(a) => run_audited_read(state, ctx, || run_status(runs, &a.run_id)),
        ParsedArgs::ResourceList(_) | ParsedArgs::ResourceGet(_) | ParsedArgs::SequenceList(_) => {
            run_audited_read(state, ctx, || run_resource_read(&workspace, parsed))
        }
        // The caller sends run start and stop through `run_direct`, which
        // releases the session lock before the registry call.
        ParsedArgs::EditUndo(a) => undo_named(state, ctx, &a),
        ParsedArgs::RunStart(_)
        | ParsedArgs::RunStop(_)
        | ParsedArgs::RunPause(_)
        | ParsedArgs::RunResume(_)
        | ParsedArgs::RunList(_)
        | ParsedArgs::ResultsList(_)
        | ParsedArgs::ResultsRead(_)
        | ParsedArgs::ResultsProgress(_)
        | ParsedArgs::ResultsCommandSummary(_)
        | ParsedArgs::HelpSearch(_) => Err(ActionError::InvalidArguments {
            action: ctx.action.to_string(),
            message: "this action is not handled here".to_string(),
        }),
    }?;
    Ok(CallOutcome::Completed { output })
}

/// Turns a call that needs approval into the request stored until approval.
fn prepare_request(
    workspace: &Path,
    runs: &RunHandles,
    parsed: ParsedArgs,
    undo: &UndoStack,
) -> Result<StoredRequest, ActionError> {
    match parsed {
        ParsedArgs::RunStart(a) => {
            // Not reached for a start that went through the pre-run check. Kept
            // as a fallback that asks, with a finding, rather than trusting it.
            let inspection = prepare_start(runs, &a.path)?;
            let files = run_files(workspace, &inspection);
            let findings = vec![RunFinding {
                kind: "not-checked".to_string(),
                name: a.path,
                location: String::new(),
            }];
            Ok(StoredRequest::RunStart {
                inspection,
                files,
                findings,
                setup: None,
            })
        }
        ParsedArgs::RunStop(a) => {
            prepare_stop(runs, &a.run_id)?;
            Ok(StoredRequest::RunStop { run_id: a.run_id })
        }
        ParsedArgs::RunPause(a) => {
            prepare_stop(runs, &a.run_id)?;
            Ok(StoredRequest::RunPause { run_id: a.run_id })
        }
        ParsedArgs::RunResume(a) => {
            prepare_stop(runs, &a.run_id)?;
            Ok(StoredRequest::RunResume { run_id: a.run_id })
        }
        ParsedArgs::EditUndo(a) => {
            let preview = undo_preview(undo, &a)?;
            Ok(StoredRequest::EditUndo { args: a, preview })
        }
        other => prepare_write(workspace, other).map(StoredRequest::Write),
    }
}

pub(crate) fn prepare_write(
    workspace: &Path,
    parsed: ParsedArgs,
) -> Result<PlannedWrite, ActionError> {
    match parsed {
        ParsedArgs::MissionNew(a) => prepare_mission_new(workspace, &a),
        ParsedArgs::ScriptEdit(a) => prepare_script_edit(workspace, &a, false),
        _ => prepare_resource_write(workspace, parsed),
    }
}

pub(crate) fn parse_args(def: &'static ActionDef, args: Value) -> Result<ParsedArgs, ActionError> {
    match def.kind {
        ActionKind::MissionNew => decode_args(def.name, args).map(ParsedArgs::MissionNew),
        ActionKind::MissionOpen => decode_args(def.name, args).map(ParsedArgs::MissionOpen),
        ActionKind::ScriptRead => decode_args(def.name, args).map(ParsedArgs::ScriptRead),
        ActionKind::ScriptEdit => decode_args(def.name, args).map(ParsedArgs::ScriptEdit),
        ActionKind::ScriptSearch => decode_args(def.name, args).map(ParsedArgs::ScriptSearch),
        ActionKind::RunStart => decode_args(def.name, args).map(ParsedArgs::RunStart),
        ActionKind::RunStop => decode_args(def.name, args).map(ParsedArgs::RunStop),
        ActionKind::RunPause => decode_args(def.name, args).map(ParsedArgs::RunPause),
        ActionKind::RunResume => decode_args(def.name, args).map(ParsedArgs::RunResume),
        ActionKind::EditUndo => decode_args(def.name, args).map(ParsedArgs::EditUndo),
        ActionKind::RunStatus => decode_args(def.name, args).map(ParsedArgs::RunStatus),
        ActionKind::RunList => decode_args(def.name, args).map(ParsedArgs::RunList),
        ActionKind::ResultsList => decode_args(def.name, args).map(ParsedArgs::ResultsList),
        ActionKind::ResultsRead => decode_args(def.name, args).map(ParsedArgs::ResultsRead),
        ActionKind::ResultsProgress => decode_args(def.name, args).map(ParsedArgs::ResultsProgress),
        ActionKind::ResultsCommandSummary => {
            decode_args(def.name, args).map(ParsedArgs::ResultsCommandSummary)
        }
        ActionKind::HelpSearch => decode_args(def.name, args).map(ParsedArgs::HelpSearch),
        _ => parse_resource_args(def, args),
    }
}

pub(crate) fn digest_json(value: &Value) -> ArgumentDigest {
    ArgumentDigest::of_json(value).unwrap_or_else(|_| ArgumentDigest::of_bytes(b""))
}

/// Returns the action name as written to the audit log: at most
/// `MAX_AUDIT_NAME_CHARS` characters, so a long unknown name cannot fill the log.
pub(crate) fn audit_action_name(name: &str) -> String {
    name.chars().take(MAX_AUDIT_NAME_CHARS).collect()
}

pub(crate) fn mode_label(mode: PermissionMode) -> &'static str {
    match mode {
        PermissionMode::ReadOnly => "read-only",
        PermissionMode::Ask => "ask",
        PermissionMode::Auto => "auto",
        PermissionMode::Plan => "plan",
        PermissionMode::Bypass => "bypass",
    }
}

fn run_audited_read(
    state: &SessionState,
    ctx: &AuditCtx<'_>,
    op: impl FnOnce() -> Result<ActionOutput, ActionError>,
) -> Result<ActionOutput, ActionError> {
    match op() {
        Ok(output) => {
            state.record_audit(ctx, Decision::Allow, AuditResult::Succeeded)?;
            Ok(output)
        }
        Err(err) => {
            state.record_audit(ctx, Decision::Allow, AuditResult::Failed)?;
            Err(err)
        }
    }
}

fn decode_args<T: DeserializeOwned>(action: &str, args: Value) -> Result<T, ActionError> {
    serde_json::from_value(args).map_err(|err| ActionError::InvalidArguments {
        action: action.to_string(),
        message: err.to_string(),
    })
}
