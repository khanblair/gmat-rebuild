//! Configuration, validation, status mapping, and bounded message conversion
//! for running GMAT missions from the desktop window.

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use app_core::run_check::RunChecker;
use app_core::run_registry::RunLauncher;
use app_core::runs::{RunOutcome as CoreOutcome, RunRecord, RunState as CoreState};
use ui::components::{
    EngineMessage, MessageLevel, MessageRun, RunOutcome, RunPhase, RunStatus, format_duration,
};

use crate::gmat_wiring::GmatLookup;
use crate::record_sheet::run_duration;
use crate::run_log_store::time_of_day;

/// Maximum number of messages kept per run in the Messages panel.
pub const MAX_MESSAGES_PER_RUN: usize = 200;
/// Maximum number of runs kept in the Messages panel.
pub const MAX_MESSAGE_RUNS: usize = 20;

/// Validated engine host binary and engine folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineConfig {
    pub host: PathBuf,
    pub engine: PathBuf,
}

/// Resolved mission path split into its workspace folder and relative filename.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedMission {
    pub workspace: PathBuf,
    pub relative_path: String,
    pub display_name: String,
}

/// Startup configuration passed to `MainWindow::new_with_config`.
#[derive(Clone)]
pub struct RunAppConfig {
    pub initial_mission: Option<PathBuf>,
    pub host_env: Option<OsString>,
    pub engine_env: Option<OsString>,
    pub audit_path: Result<PathBuf, String>,
    pub launcher: Option<Arc<dyn RunLauncher>>,
    /// Pre-run checker for tests. `None` keeps the engine checker the app uses.
    pub run_checker: Option<Arc<dyn RunChecker>>,
    /// Where the GMAT install is looked for. `None` skips the lookup, as tests do.
    pub gmat_lookup: Option<GmatLookup>,
}

impl RunAppConfig {
    /// Reads CLI mission argument, `GMAT_HOST`, `GMAT_ENGINE`, and default audit path.
    /// Inside an app bundle, an unset `GMAT_HOST` or `GMAT_ENGINE` falls back to the bundled engine.
    pub fn from_env() -> Self {
        let (bundled_host, bundled_engine) = env::current_exe()
            .ok()
            .and_then(|exe| bundled_engine_paths(&exe))
            .map_or((None, None), |(host, engine)| (Some(host), Some(engine)));
        Self {
            initial_mission: env::args_os().nth(1).map(PathBuf::from),
            host_env: engine_setting("GMAT_HOST", bundled_host),
            engine_env: engine_setting("GMAT_ENGINE", bundled_engine),
            audit_path: default_audit_log_path(),
            launcher: None,
            run_checker: None,
            gmat_lookup: Some(GmatLookup::from_env()),
        }
    }
}

/// Default macOS audit log path: `~/Library/Application Support/gmat-rebuild/audit.jsonl`.
pub fn default_audit_log_path() -> Result<PathBuf, String> {
    let home = env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "Could not determine HOME folder for the audit log.".to_owned())?;
    Ok(PathBuf::from(home)
        .join("Library")
        .join("Application Support")
        .join("gmat-rebuild")
        .join("audit.jsonl"))
}

/// Default macOS provider settings path: `~/Library/Application Support/gmat-rebuild/settings.toml`.
pub fn default_settings_path() -> Result<PathBuf, String> {
    let home = env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "Could not determine HOME folder for the provider settings.".to_owned())?;
    Ok(PathBuf::from(home)
        .join("Library")
        .join("Application Support")
        .join("gmat-rebuild")
        .join("settings.toml"))
}

/// Bundled engine paths for the app binary `Periapsis.app/Contents/MacOS/periapsis`: the host at
/// `Contents/Resources/engine-host` and the engine folder at `Contents/Resources/gmat`.
/// Returns `None` when the binary is not inside an app bundle, as in development runs.
pub fn bundled_engine_paths(exe: &Path) -> Option<(PathBuf, PathBuf)> {
    let macos = exe.parent()?;
    if macos.file_name() != Some(OsStr::new("MacOS")) {
        return None;
    }
    let resources = macos.parent()?.join("Resources");
    Some((resources.join("engine-host"), resources.join("gmat")))
}

/// The engine setting from the environment when it is set and not empty, else the bundled path.
fn engine_setting(name: &str, bundled: Option<PathBuf>) -> Option<OsString> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .or_else(|| bundled.map(PathBuf::into_os_string))
}

/// Validates `GMAT_HOST` and `GMAT_ENGINE` environment values against the filesystem.
///
/// Always run this on the background executor, never on the interface thread.
pub fn validate_engine_config(
    host_env: Option<&OsString>,
    engine_env: Option<&OsString>,
) -> Result<EngineConfig, String> {
    let host = match host_env.filter(|value| !value.is_empty()) {
        Some(value) => PathBuf::from(value),
        None => return Err("GMAT_HOST is not set.".to_owned()),
    };
    let engine = match engine_env.filter(|value| !value.is_empty()) {
        Some(value) => PathBuf::from(value),
        None => return Err("GMAT_ENGINE is not set.".to_owned()),
    };
    let host_meta = fs::metadata(&host)
        .map_err(|err| format!("GMAT_HOST path cannot be read ({}): {err}.", host.display()))?;
    if !host_meta.is_file() {
        return Err(format!("GMAT_HOST is not a file: {}.", host.display()));
    }
    let engine_meta = fs::metadata(&engine).map_err(|err| {
        format!(
            "GMAT_ENGINE path cannot be read ({}): {err}.",
            engine.display()
        )
    })?;
    if !engine_meta.is_dir() {
        return Err(format!(
            "GMAT_ENGINE is not a folder: {}.",
            engine.display()
        ));
    }
    Ok(EngineConfig { host, engine })
}

/// Resolves a mission file path into its workspace folder and relative name.
///
/// Always run this on the background executor, never on the interface thread.
pub fn resolve_mission_path(path: &Path) -> Result<ResolvedMission, String> {
    let canonical = fs::canonicalize(path)
        .map_err(|err| format!("Could not open mission ({}): {err}.", path.display()))?;
    let meta = fs::metadata(&canonical)
        .map_err(|err| format!("Could not read mission ({}): {err}.", canonical.display()))?;
    if !meta.is_file() {
        return Err(format!(
            "Mission path is not a file: {}.",
            canonical.display()
        ));
    }
    let has_allowed_ext = canonical.extension().is_some_and(|ext| {
        let ext = ext.to_string_lossy();
        ext.eq_ignore_ascii_case("script") || ext.eq_ignore_ascii_case("gmf")
    });
    if !has_allowed_ext {
        return Err(format!(
            "Unsupported mission file extension (use .script or .gmf): {}.",
            canonical.display()
        ));
    }
    let workspace = canonical
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| format!("Mission has no parent folder: {}.", canonical.display()))?;
    let file_name = canonical
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| {
            format!(
                "Mission file name is not valid UTF-8: {}.",
                canonical.display()
            )
        })?;
    Ok(ResolvedMission {
        workspace,
        relative_path: file_name.to_owned(),
        display_name: file_name.to_owned(),
    })
}

/// Joins active setup errors into one concise detail message for the toolbar.
pub fn join_block_reasons(reasons: &[Option<String>]) -> Option<String> {
    let parts: Vec<&str> = reasons
        .iter()
        .filter_map(Option::as_deref)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}

/// Maps `app-core` run outcome to UI outcome. `None` never maps to `Completed`.
pub fn map_outcome(outcome: Option<CoreOutcome>) -> RunOutcome {
    match outcome {
        Some(CoreOutcome::Completed) => RunOutcome::Completed,
        Some(CoreOutcome::Unverified) => RunOutcome::Unverified,
        Some(CoreOutcome::NotConverged) => RunOutcome::NotConverged,
        Some(CoreOutcome::LoadError) => RunOutcome::LoadError,
        Some(CoreOutcome::RunError) | None => RunOutcome::RunError,
        Some(CoreOutcome::Stopped) => RunOutcome::Stopped,
    }
}

/// Returns the names of solvers whose status is `not-converged`.
fn unconverged_solver_names(record: &RunRecord) -> Vec<String> {
    let Ok(value) = serde_json::to_value(record) else {
        return Vec::new();
    };
    let Some(items) = value.get("solver_results").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    items
        .iter()
        .filter(|item| item.get("status").and_then(|v| v.as_str()) == Some("not-converged"))
        .filter_map(|item| item.get("name").and_then(|v| v.as_str()).map(str::to_owned))
        .collect()
}

/// Returns `(name, not_converged)` pairs of the solver results worth showing.
fn solver_entries(record: &RunRecord) -> Vec<(String, bool)> {
    crate::solver_shown::shown_results(record)
        .map(|result| {
            let failed = result.status == engine_protocol::SolverStatus::NotConverged;
            (result.name.clone(), failed)
        })
        .collect()
}

/// Maps a `RunRecord` snapshot into the `RunStatus` displayed by `RunToolbar`.
pub fn map_run_status(
    record: &RunRecord,
    live: bool,
    elapsed: Option<Duration>,
    follow_error: Option<&str>,
    run_blocked_reason: Option<&str>,
) -> RunStatus {
    let abnormal_exit = !live && record.state != CoreState::Ended;
    let phase = if abnormal_exit {
        RunPhase::Ended(RunOutcome::RunError)
    } else {
        match record.state {
            CoreState::Queued => RunPhase::Queued,
            CoreState::Loading => RunPhase::Loading,
            CoreState::Running => RunPhase::Running,
            CoreState::Paused => RunPhase::Paused,
            CoreState::Stopping => RunPhase::Stopping,
            CoreState::Ended if live => RunPhase::Stopping,
            CoreState::Ended => RunPhase::Ended(map_outcome(record.outcome)),
        }
    };
    let mut status = RunStatus::new(phase);
    if let Some(duration) = elapsed {
        status = status.with_duration(duration);
    }
    let detail = status_detail(
        record,
        follow_error,
        run_blocked_reason,
        !phase.is_active(),
        abnormal_exit,
    );
    if let Some(detail) = detail {
        status = status.with_detail(detail);
    }
    if let Some(blocked) = run_blocked_reason {
        status = status.with_run_blocked(blocked);
    }
    status
}

fn status_detail(
    record: &RunRecord,
    follow_error: Option<&str>,
    run_blocked_reason: Option<&str>,
    ended: bool,
    abnormal_exit: bool,
) -> Option<String> {
    if ended && let Some(blocked) = run_blocked_reason {
        return Some(blocked.to_owned());
    }
    if let Some(err) = follow_error.map(str::trim).filter(|t| !t.is_empty()) {
        return Some(err.to_owned());
    }
    if let Some(reason) = record
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        return Some(reason.to_owned());
    }
    if abnormal_exit {
        return Some("Run stopped unexpectedly before reaching a final state.".to_owned());
    }
    match record.outcome {
        Some(CoreOutcome::NotConverged) => unconverged_summary(record),
        // A load error's text is long engine output. Messages shows it, the header does not.
        _ => None,
    }
}

fn unconverged_summary(record: &RunRecord) -> Option<String> {
    let names = unconverged_solver_names(record);
    if names.is_empty() {
        Some("One or more solvers did not converge.".to_owned())
    } else {
        Some(format!("Did not converge: {}.", names.join(", ")))
    }
}

/// Converts a run record and optional follow error into bounded plain messages.
///
/// Errors are added first so load errors with line numbers are never evicted by
/// lower-severity solver messages when the list hits `MAX_MESSAGES_PER_RUN`. The panel uses
/// [`run_rows`], which adds the rows that open and close a run.
#[cfg(test)]
pub fn messages_from_record(
    record: &RunRecord,
    live: bool,
    follow_error: Option<&str>,
) -> Vec<EngineMessage> {
    bound_messages(
        record_messages(record, live, follow_error),
        MAX_MESSAGES_PER_RUN,
    )
}

fn record_messages(
    record: &RunRecord,
    live: bool,
    follow_error: Option<&str>,
) -> Vec<EngineMessage> {
    let mut all = Vec::new();
    crate::load_rows::push_load_errors(&mut all, record);
    if let Some(err) = follow_error.map(str::trim).filter(|t| !t.is_empty()) {
        all.push(EngineMessage {
            level: MessageLevel::Error,
            text: crate::load_rows::without_banner(err),
            line: None,
            time: None,
        });
    }
    if let Some(reason) = record
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        all.push(EngineMessage {
            level: reason_level(record, live),
            text: crate::load_rows::without_banner(reason),
            line: None,
            time: None,
        });
    }
    push_solver_messages(&mut all, record, end_time(record, live));
    all
}

/// The first row of every run.
pub(crate) const RUN_STARTED: &str = "Run started.";

/// The time the rows that close an ended run carry. A run that is still live has none.
fn end_time(record: &RunRecord, live: bool) -> Option<String> {
    let ended = record.ended.as_deref().filter(|_| !live);
    ended.and_then(time_of_day)
}

/// The rows the Messages list holds for a run: when it started, its record's messages, and, once
/// it ended, when it finished.
pub(crate) fn run_rows(
    record: &RunRecord,
    live: bool,
    follow_error: Option<&str>,
) -> Vec<EngineMessage> {
    let mut rows = vec![EngineMessage {
        level: MessageLevel::Info,
        text: RUN_STARTED.to_owned(),
        line: None,
        time: time_of_day(&record.started),
    }];
    // Two places are kept for the rows that open and close the run.
    let record_rows = record_messages(record, live, follow_error);
    rows.extend(bound_messages(record_rows, MAX_MESSAGES_PER_RUN - 2));
    if let (Some(ended), Some(duration)) = (end_time(record, live), run_duration(record)) {
        let outcome = map_outcome(record.outcome).label().to_lowercase();
        rows.push(EngineMessage {
            level: MessageLevel::Info,
            text: format!("Run finished: {outcome}, {}.", format_duration(duration)),
            line: None,
            time: Some(ended),
        });
    }
    rows
}

fn push_solver_messages(out: &mut Vec<EngineMessage>, record: &RunRecord, ended: Option<String>) {
    for (name, not_converged) in solver_entries(record) {
        let (level, state_text) = if not_converged {
            (MessageLevel::Warning, "did not converge")
        } else {
            (MessageLevel::Info, "converged")
        };
        out.push(EngineMessage {
            level,
            text: format!("Solver {name}: {state_text}"),
            line: None,
            time: ended.clone(),
        });
    }
    if record.solver_results_dropped > 0 {
        out.push(EngineMessage {
            level: MessageLevel::Warning,
            text: format!(
                "{} additional solver results were omitted.",
                record.solver_results_dropped
            ),
            line: None,
            time: ended.clone(),
        });
    }
}

fn reason_level(record: &RunRecord, live: bool) -> MessageLevel {
    match record.outcome {
        Some(CoreOutcome::LoadError | CoreOutcome::RunError) => MessageLevel::Error,
        Some(CoreOutcome::NotConverged | CoreOutcome::Unverified) => MessageLevel::Warning,
        Some(CoreOutcome::Completed | CoreOutcome::Stopped) => MessageLevel::Info,
        None if !live || record.state == CoreState::Ended => MessageLevel::Error,
        None => MessageLevel::Info,
    }
}

/// Bounds a message list to at most `max_items`, keeping a summary line if trimmed.
pub fn bound_messages(mut messages: Vec<EngineMessage>, max_items: usize) -> Vec<EngineMessage> {
    if messages.len() <= max_items || max_items == 0 {
        messages.truncate(max_items);
        return messages;
    }
    let total = messages.len();
    let kept = max_items - 1;
    messages.truncate(kept);
    messages.push(EngineMessage {
        level: MessageLevel::Warning,
        text: format!(
            "Showing {kept} of {total} messages (omitted {} messages).",
            total - kept
        ),
        line: None,
        time: None,
    });
    messages
}

/// Inserts or replaces a run's messages and enforces `MAX_MESSAGE_RUNS`.
pub fn upsert_message_run(runs: &mut Vec<MessageRun>, updated: MessageRun) {
    if let Some(existing) = runs.iter_mut().find(|run| run.id == updated.id) {
        *existing = updated;
    } else {
        runs.push(updated);
    }
    if runs.len() > MAX_MESSAGE_RUNS {
        runs.sort_by(|a, b| {
            b.started_at
                .cmp(&a.started_at)
                .then_with(|| b.id.cmp(&a.id))
        });
        runs.truncate(MAX_MESSAGE_RUNS);
    }
}

#[cfg(test)]
#[path = "run_config_tests.rs"]
mod tests;
