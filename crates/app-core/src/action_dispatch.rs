//! Internal dispatch, validation and approval helpers for actions.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::action_fs::{
    PlannedWrite, prepare_mission_new, prepare_script_edit, run_mission_open, run_script_read,
    validate_mission_path,
};
use crate::action_search::run_script_search;
use crate::action_types::{
    ActionDef, ActionError, ActionKind, ActionOutput, CallOutcome, MAX_AUDIT_NAME_CHARS,
    MAX_PENDING_REQUESTS, ParsedArgs, PendingRequest, PendingSummary, find_action,
};
use crate::audit::{Actor, ArgumentDigest, AuditEvent, AuditLog, AuditResult};
use crate::permissions::{
    ActionApproval, Decision, PermissionMode, PermissionRequest, RiskClass, SessionAllowances,
    decide,
};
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
    pub(crate) planned: PlannedWrite,
}

impl StoredPending {
    pub(crate) fn view(&self, id: &str) -> PendingRequest {
        PendingRequest {
            id: id.to_string(),
            action: self.action.clone(),
            path: self.planned.path.relative.clone(),
            before: self.planned.before_text.clone(),
            after: self.planned.after_text.clone(),
        }
    }

    pub(crate) fn summary(&self, id: &str) -> PendingSummary {
        PendingSummary {
            id: id.to_string(),
            action: self.action.clone(),
            path: self.planned.path.relative.clone(),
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
            .apply_pending_write(pending, planned.after_text.as_bytes())?;
        Ok(step)
    }

    pub(crate) fn apply_audited_write(
        &mut self,
        ctx: &AuditCtx<'_>,
        planned: &PlannedWrite,
    ) -> Result<ActionOutput, ActionError> {
        self.audit.ensure_writable()?;
        let _step = self.apply_planned_write(planned)?;
        if let Err(err) = self.record_audit(ctx, Decision::Allow, AuditResult::Succeeded) {
            let _ = self.undo.undo_last();
            return Err(err);
        }
        Ok(planned.to_output())
    }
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
    let decision = decide(
        PermissionRequest {
            mode: state.mode,
            risk: stored.risk,
            action: &stored.action,
            arg_digest: provided_digest.as_str(),
        },
        &state.allowances,
        Some(&mut approval),
    );
    if decision != Decision::Allow {
        state.record_audit(&ctx, decision, AuditResult::Refused)?;
        return Err(ActionError::ApprovalNotAllowed {
            id: request_id.to_string(),
            decision,
        });
    }
    Ok(())
}

pub(crate) fn handle_ask(
    state: &mut SessionState,
    actor: Actor,
    def: &'static ActionDef,
    parsed: ParsedArgs,
    arg_digest: ArgumentDigest,
) -> Result<CallOutcome, ActionError> {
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
    let planned = match prepare_write(&workspace, parsed) {
        Ok(planned) => planned,
        Err(err) => {
            state.record_audit(&ctx, Decision::Ask, AuditResult::Failed)?;
            return Err(err);
        }
    };
    state.record_audit(&ctx, Decision::Ask, AuditResult::PendingApproval)?;
    let id = format!("req-{}", state.next_request_id);
    state.next_request_id += 1;
    let stored = StoredPending {
        actor,
        risk: def.risk,
        action: def.name.to_string(),
        arg_digest,
        planned,
    };
    let request = stored.summary(&id);
    state.pending.insert(id, stored);
    Ok(CallOutcome::Pending { request })
}

pub(crate) fn handle_allow(
    state: &mut SessionState,
    ctx: &AuditCtx<'_>,
    parsed: ParsedArgs,
) -> Result<CallOutcome, ActionError> {
    state.audit.ensure_writable()?;
    let workspace = state.undo.workspace_root().to_path_buf();
    let output = match parsed {
        ParsedArgs::MissionNew(_) | ParsedArgs::ScriptEdit(_) => {
            match prepare_write(&workspace, parsed) {
                Ok(planned) => state.apply_audited_write(ctx, &planned),
                Err(err) => {
                    state.record_audit(ctx, Decision::Allow, AuditResult::Failed)?;
                    Err(err)
                }
            }
        }
        ParsedArgs::MissionOpen(a) => {
            run_audited_read(state, ctx, || run_mission_open(&workspace, &a))
        }
        ParsedArgs::ScriptRead(a) => {
            run_audited_read(state, ctx, || run_script_read(&workspace, &a))
        }
        ParsedArgs::ScriptSearch(a) => {
            run_audited_read(state, ctx, || run_script_search(&workspace, &a))
        }
    }?;
    Ok(CallOutcome::Completed { output })
}

pub(crate) fn prepare_write(
    workspace: &Path,
    parsed: ParsedArgs,
) -> Result<PlannedWrite, ActionError> {
    match parsed {
        ParsedArgs::MissionNew(a) => prepare_mission_new(workspace, &a),
        ParsedArgs::ScriptEdit(a) => prepare_script_edit(workspace, &a),
        _ => Err(ActionError::InvalidArguments {
            action: "write".to_string(),
            message: "expected a write action".to_string(),
        }),
    }
}

pub(crate) fn parse_args(def: &'static ActionDef, args: Value) -> Result<ParsedArgs, ActionError> {
    match def.kind {
        ActionKind::MissionNew => decode_args(def.name, args).map(ParsedArgs::MissionNew),
        ActionKind::MissionOpen => decode_args(def.name, args).map(ParsedArgs::MissionOpen),
        ActionKind::ScriptRead => decode_args(def.name, args).map(ParsedArgs::ScriptRead),
        ActionKind::ScriptEdit => decode_args(def.name, args).map(ParsedArgs::ScriptEdit),
        ActionKind::ScriptSearch => decode_args(def.name, args).map(ParsedArgs::ScriptSearch),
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

/// Serializes `value` to JSON bytes, or returns `None` once the output would
/// pass `limit` bytes. Memory use is bounded by `limit`.
pub(crate) fn bounded_json_bytes(value: &serde_json::Value, limit: usize) -> Option<Vec<u8>> {
    let mut sink = BoundedBuf {
        bytes: Vec::new(),
        limit,
    };
    serde_json::to_writer(&mut sink, value)
        .ok()
        .map(|()| sink.bytes)
}

struct BoundedBuf {
    bytes: Vec<u8>,
    limit: usize,
}

impl io::Write for BoundedBuf {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.bytes.len() + buf.len() > self.limit {
            return Err(io::Error::other("argument limit exceeded"));
        }
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(crate) fn mode_label(mode: PermissionMode) -> &'static str {
    match mode {
        PermissionMode::ReadOnly => "read-only",
        PermissionMode::Ask => "ask",
        PermissionMode::Auto => "auto",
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
