//! Run list and results actions: run records, and the files a run wrote.
//!
//! The run status is read before any file, so a live or unconverged run is
//! never shown as a success. The results files are untrusted (see `safe_file`).

use std::path::Path;
use std::sync::{Arc, MutexGuard};

use crate::action_dispatch::{AuditCtx, SessionState};
use crate::action_results_types::{
    DEFAULT_RESULT_READ, DEFAULT_RUN_LIST, MAX_RESULT_READ, MAX_RUN_LIST, ResultsListArgs,
    ResultsListOutput, ResultsProgressArgs, ResultsProgressOutput, ResultsReadArgs,
    ResultsReadOutput, RunListArgs, RunListOutput, RunSummary,
};
use crate::action_run::RunHandles;
use crate::action_summary::command_summary;
use crate::action_types::{ActionError, ActionOutput, ParsedArgs};
use crate::audit::{AuditEvent, AuditResult};
use crate::permissions::Decision;
use crate::run_check::is_python_path;
use crate::safe_file::{
    SafeFileError, complete_prefix_len, list_regular_files, open_regular, read_chunk,
    relative_parts,
};

/// Runs `run.list`, `results.list` or `results.read` with no session lock held.
pub(crate) fn read_action(
    handles: &RunHandles,
    parsed: ParsedArgs,
) -> Result<ActionOutput, ActionError> {
    match parsed {
        ParsedArgs::RunList(args) => run_list(handles, &args),
        ParsedArgs::ResultsList(args) => results_list(handles, &args),
        ParsedArgs::ResultsRead(args) => results_read(handles, &args),
        ParsedArgs::ResultsProgress(args) => results_progress(handles, &args),
        ParsedArgs::ResultsCommandSummary(args) => command_summary(handles, &args),
        _ => Err(ActionError::InvalidArguments {
            action: "read".to_string(),
            message: "not a run list or results action".to_string(),
        }),
    }
}

fn results_progress(
    handles: &RunHandles,
    args: &ResultsProgressArgs,
) -> Result<ActionOutput, ActionError> {
    let limit = args.limit.unwrap_or(DEFAULT_RESULT_READ);
    if !(1..=MAX_RESULT_READ).contains(&limit) {
        return Err(ActionError::InvalidArguments {
            action: "results.progress".to_string(),
            message: format!("limit must be from 1 to {MAX_RESULT_READ} bytes"),
        });
    }
    let registry = handles.registry();
    let status = registry.status(&args.run_id)?;
    let progress = registry.run_progress(&args.run_id)?;
    let bytes = serde_json::to_vec(&progress).map_err(|source| {
        ActionError::Run(Box::new(crate::run_registry::RunRegistryError::Store(
            crate::run_store::RunStoreError::Json(source),
        )))
    })?;
    let size_bytes = bytes.len() as u64;
    let offset = args.offset.unwrap_or(0);
    let start = usize::try_from(offset)
        .unwrap_or(usize::MAX)
        .min(bytes.len());
    let end = start.saturating_add(limit).min(bytes.len());
    let mut page = &bytes[start..end];
    if end < bytes.len() {
        let kept = complete_prefix_len(page);
        if kept > 0 {
            page = &page[..kept];
        }
    }
    let next = offset.saturating_add(page.len() as u64);
    Ok(ActionOutput::ResultsProgress(ResultsProgressOutput {
        run_id: args.run_id.clone(),
        outcome: status.record.outcome,
        live: status.live,
        text: String::from_utf8_lossy(page).into_owned(),
        size_bytes,
        offset,
        next_offset: (next < size_bytes).then_some(next),
        truncated: next < size_bytes,
    }))
}

/// Takes the audit log handle under the lock, releases the lock, reads, then
/// writes the audit line. The read itself does not hold the session lock.
pub(crate) fn read_action_audited(
    state: MutexGuard<'_, SessionState>,
    handles: &RunHandles,
    parsed: ParsedArgs,
    ctx: &AuditCtx<'_>,
) -> Result<ActionOutput, ActionError> {
    let audit = Arc::clone(&state.audit);
    drop(state);
    let outcome = read_action(handles, parsed);
    let result = if outcome.is_ok() {
        AuditResult::Succeeded
    } else {
        AuditResult::Failed
    };
    audit.record(AuditEvent {
        actor: ctx.actor,
        action: ctx.action.to_string(),
        arg_digest: ctx.arg_digest.clone(),
        decision: Decision::Allow,
        result,
    })?;
    outcome
}

fn run_list(handles: &RunHandles, args: &RunListArgs) -> Result<ActionOutput, ActionError> {
    let limit = args.limit.unwrap_or(DEFAULT_RUN_LIST);
    if !(1..=MAX_RUN_LIST).contains(&limit) {
        return Err(ActionError::InvalidArguments {
            action: "run.list".to_string(),
            message: format!("limit must be from 1 to {MAX_RUN_LIST}"),
        });
    }
    let (statuses, truncated) = handles.registry().list_runs(limit)?;
    let runs = statuses
        .into_iter()
        .map(|status| RunSummary {
            id: status.record.id,
            mission: status.record.mission,
            state: status.record.state,
            outcome: status.record.outcome,
            started: status.record.started,
            ended: status.record.ended,
            live: status.live,
            solver_progress: status.record.solver_progress.summaries(),
        })
        .collect();
    Ok(ActionOutput::RunList(RunListOutput { runs, truncated }))
}

fn results_list(handles: &RunHandles, args: &ResultsListArgs) -> Result<ActionOutput, ActionError> {
    let registry = handles.registry();
    let status = registry.status(&args.run_id)?;
    let (mut files, truncated) = match registry.output_dir(&args.run_id)? {
        Some(output) => {
            let listing = list_regular_files(&output)?;
            (listing.files, listing.truncated)
        }
        None => (Vec::new(), false),
    };
    files.retain(|file| !is_python_path(Path::new(&file.path)));
    Ok(ActionOutput::ResultsList(ResultsListOutput {
        run_id: args.run_id.clone(),
        outcome: status.record.outcome,
        live: status.live,
        files,
        truncated,
    }))
}

fn results_read(handles: &RunHandles, args: &ResultsReadArgs) -> Result<ActionOutput, ActionError> {
    let limit = args.limit.unwrap_or(DEFAULT_RESULT_READ);
    if !(1..=MAX_RESULT_READ).contains(&limit) {
        return Err(ActionError::InvalidArguments {
            action: "results.read".to_string(),
            message: format!("limit must be from 1 to {MAX_RESULT_READ} bytes"),
        });
    }
    if is_python_path(Path::new(&args.path)) {
        return Err(ActionError::UnsupportedExtension {
            path: args.path.clone(),
        });
    }
    let registry = handles.registry();
    let status = registry.status(&args.run_id)?;
    let relative = relative_parts(&args.path)?;
    let output = registry
        .output_dir(&args.run_id)?
        .ok_or_else(|| SafeFileError::NotFound {
            path: args.path.clone(),
        })?;
    let (mut file, size_bytes) = open_regular(&output, &relative, &args.path)?;
    let offset = args.offset.unwrap_or(0);
    let mut bytes = if offset < size_bytes {
        read_chunk(&mut file, &args.path, offset, limit)?
    } else {
        Vec::new()
    };
    let read_end = offset + bytes.len() as u64;
    let more_remains = read_end < size_bytes;
    if more_remains {
        // Keep a split character for the next page. If nothing would remain, keep the raw
        // bytes so that every page makes progress.
        let kept = complete_prefix_len(&bytes);
        if kept > 0 {
            bytes.truncate(kept);
        }
    }
    let next = offset + bytes.len() as u64;
    // A page that moved nothing (the file shrank) reports no next page.
    let truncated = next < size_bytes && next > offset;
    let replaced_invalid_utf8 = std::str::from_utf8(&bytes).is_err();
    Ok(ActionOutput::ResultsRead(ResultsReadOutput {
        run_id: args.run_id.clone(),
        outcome: status.record.outcome,
        live: status.live,
        path: args.path.clone(),
        text: String::from_utf8_lossy(&bytes).into_owned(),
        size_bytes,
        offset,
        next_offset: truncated.then_some(next),
        truncated,
        replaced_invalid_utf8,
    }))
}
