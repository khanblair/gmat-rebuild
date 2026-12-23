//! Background-driven run controller connecting `MainWindow` to `app-core`.
//!
//! Every call to `app-core` and the filesystem runs on background threads or
//! GPUI's background executor so the interface thread never blocks.

#[path = "run_controller_ops.rs"]
mod ops;
#[path = "run_controller_poll.rs"]
mod poll;
#[path = "run_stop_wait.rs"]
pub(crate) mod stop_wait;

use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use app_core::actions::{ActionOutput, ActionSession};
use app_core::audit::{AuditLog, RotationConfig};
use app_core::run_check::RunChecker;
use app_core::run_log::RunMessages;
use app_core::run_progress::RunProgress;
use app_core::run_registry::RunLauncher;
use app_core::runs::RunRecord;
use gpui_kit::{BackgroundExecutor, Subscription, Task};
use serde_json::json;
use ui::components::{MessageRun, RunStatus};

use crate::run_config::{
    EngineConfig, ResolvedMission, RunAppConfig, join_block_reasons, resolve_mission_path,
    validate_engine_config,
};
use crate::run_log_store::RunLogStore;
use stop_wait::{StartSlot, StopRequest, StopWait, drop_session_detached};

pub(crate) const POLL_INTERVAL: Duration = Duration::from_millis(50);

pub(crate) struct ActiveRun {
    pub(crate) id: String,
    pub(crate) mission_name: String,
    pub(crate) started_instant: Instant,
    pub(crate) started_utc: Option<String>,
    pub(crate) live: bool,
}

pub(crate) struct StartupOutcome {
    pub(crate) audit: Result<Arc<AuditLog>, String>,
    pub(crate) engine: Result<EngineConfig, String>,
    pub(crate) mission: Option<Result<ResolvedMission, String>>,
    pub(crate) session: Option<Result<Arc<ActionSession>, String>>,
}

/// The final state of a run that was stopped by a mission switch or a close.
#[derive(Clone)]
pub(crate) struct StoppedRun {
    pub(crate) record: RunRecord,
    pub(crate) follow_error: Option<String>,
    /// Engine messages kept for the run, or `None` when that read failed.
    pub(crate) log: Option<RunMessages>,
}

pub(crate) struct OpenOutcome {
    pub(crate) stopped_record: Option<StoppedRun>,
    pub(crate) audit: Option<Result<Arc<AuditLog>, String>>,
    pub(crate) engine: Option<Result<EngineConfig, String>>,
    pub(crate) mission: Result<ResolvedMission, String>,
    pub(crate) session: Option<Result<Arc<ActionSession>, String>>,
}

pub(crate) struct PollOutcome {
    pub(crate) record: RunRecord,
    pub(crate) live: bool,
    pub(crate) follow_error: Option<String>,
    /// Engine messages after the last kept sequence number. Empty when not read.
    pub(crate) log: Result<RunMessages, String>,
}

/// Owns the active `ActionSession`, live run polling timer, and bounded messages.
pub struct RunController {
    pub(crate) config: RunAppConfig,
    pub(crate) audit: Option<Arc<AuditLog>>,
    pub(crate) audit_error: Option<String>,
    pub(crate) engine: Option<EngineConfig>,
    pub(crate) engine_error: Option<String>,
    pub(crate) mission: Option<ResolvedMission>,
    pub(crate) mission_error: Option<String>,
    pub(crate) session: Option<Arc<ActionSession>>,
    pub(crate) starting_run: Option<Arc<StartSlot>>,
    pub(crate) active_run: Option<ActiveRun>,
    pub(crate) pending_stop: Option<Arc<StopWait>>,
    pub(crate) engine_version: Option<String>,
    pub(crate) status_message: Option<String>,
    pub(crate) message_runs: Vec<MessageRun>,
    /// Engine log lines per run in `message_runs`, kept apart from the record messages.
    pub(crate) run_logs: Vec<RunLogStore>,
    /// Solver progress of the current run. `None` when it has none to show.
    pub(crate) solver_progress: Option<RunProgress>,
    pub(crate) generation: u64,
    pub(crate) poll_task: Option<Task<()>>,
    pub(crate) op_task: Option<Task<()>>,
    pub(crate) close_in_progress: bool,
    pub(crate) close_ready: bool,
    pub(crate) quit_after_close: bool,
    pub(crate) quit_sub: Option<Subscription>,
}

impl RunController {
    /// Creates a controller in the initial checking state.
    pub fn new(config: RunAppConfig) -> Self {
        Self {
            config,
            audit: None,
            audit_error: None,
            engine: None,
            engine_error: None,
            mission: None,
            mission_error: None,
            session: None,
            starting_run: None,
            active_run: None,
            pending_stop: None,
            engine_version: None,
            status_message: Some("Checking configuration".to_owned()),
            message_runs: Vec::new(),
            run_logs: Vec::new(),
            solver_progress: None,
            generation: 0,
            poll_task: None,
            op_task: None,
            close_in_progress: false,
            close_ready: false,
            quit_after_close: false,
            quit_sub: None,
        }
    }

    pub fn mission_name(&self) -> Option<&str> {
        self.mission.as_ref().map(|m| m.display_name.as_str())
    }

    /// The open mission's file on disk: its workspace joined with its relative path.
    pub fn mission_file_path(&self) -> Option<std::path::PathBuf> {
        self.mission
            .as_ref()
            .map(|m| m.workspace.join(&m.relative_path))
    }

    /// Mission path relative to the workspace, as the script actions take it.
    pub fn mission_relative_path(&self) -> Option<&str> {
        self.mission.as_ref().map(|m| m.relative_path.as_str())
    }

    pub fn engine_version(&self) -> Option<&str> {
        self.engine_version.as_deref()
    }

    pub fn status_message(&self) -> Option<&str> {
        self.status_message.as_deref()
    }

    #[cfg(test)]
    pub fn is_polling(&self) -> bool {
        self.poll_task.is_some()
    }

    pub fn is_run_live(&self) -> bool {
        self.active_run.as_ref().is_some_and(|run| run.live)
    }

    pub fn is_starting(&self) -> bool {
        self.starting_run.is_some()
    }

    pub fn has_pending_stop(&self) -> bool {
        self.pending_stop
            .as_ref()
            .is_some_and(|wait| !wait.is_done())
    }

    pub fn has_busy_run(&self) -> bool {
        self.is_run_live() || self.is_starting() || self.has_pending_stop()
    }

    pub fn is_closing(&self) -> bool {
        self.close_in_progress || self.close_ready
    }

    pub fn can_close_immediately(&self) -> bool {
        self.close_ready || !self.has_busy_run()
    }

    pub fn active_session(&self) -> Option<Arc<ActionSession>> {
        self.session.clone()
    }

    pub(crate) fn blocked_reason(&self) -> Option<String> {
        let no_mission = (self.mission.is_none() && self.mission_error.is_none())
            .then(|| "Open a mission first.".to_owned());
        join_block_reasons(&[
            self.audit_error.clone(),
            self.engine_error.clone(),
            self.mission_error.clone(),
            no_mission.or_else(|| self.non_runnable_reason()),
        ])
    }

    pub(crate) fn idle_status(&self) -> RunStatus {
        match self.blocked_reason() {
            Some(reason) => RunStatus::idle()
                .with_detail(reason.clone())
                .with_run_blocked(reason),
            None => RunStatus::idle(),
        }
    }

    pub(crate) fn set_session(&mut self, next: Option<Arc<ActionSession>>) {
        if let Some(old) = std::mem::replace(&mut self.session, next) {
            drop_session_detached(old);
        }
    }

    pub(crate) fn cancel_poll(&mut self) {
        self.poll_task = None;
    }

    /// Keeps the progress a poll read. Returns true when the shown value changed.
    pub(crate) fn apply_solver_progress(&mut self, progress: RunProgress) -> bool {
        let next = (!progress.solvers.is_empty()).then_some(progress);
        let changed = self.solver_progress != next;
        if changed {
            self.solver_progress = next;
        }
        changed
    }

    /// Drops the progress of the previous run when a run or mission starts.
    pub(crate) fn clear_solver_progress(&mut self) {
        self.solver_progress = None;
    }

    /// Initiates or chains onto a bounded stop+drop of any in-flight start,
    /// live run, or prior stop wait. Never drops a session on the UI thread.
    pub(crate) fn begin_stop_current(&mut self, bg: &BackgroundExecutor) -> Option<Arc<StopWait>> {
        self.cancel_poll();
        self.op_task = None;
        let prev_stop = self.pending_stop.take().filter(|wait| !wait.is_done());
        let starting = self.starting_run.take();
        if let Some(slot) = &starting {
            slot.request_stop();
        }
        let session = self.session.take();
        let live_run_id = self
            .active_run
            .take()
            .filter(|run| run.live)
            .map(|run| run.id);

        if starting.is_none() && session.is_none() && live_run_id.is_none() {
            if let Some(prev) = prev_stop {
                self.pending_stop = Some(Arc::clone(&prev));
                return Some(prev);
            }
            return None;
        }
        let wait = StopWait::spawn(
            StopRequest {
                prev_stop,
                starting,
                session,
                live_run_id,
            },
            bg,
        );
        self.pending_stop = Some(Arc::clone(&wait));
        Some(wait)
    }

    pub(crate) fn apply_config_results(
        &mut self,
        audit: Option<Result<Arc<AuditLog>, String>>,
        engine: Option<Result<EngineConfig, String>>,
    ) {
        if let Some(result) = audit {
            self.audit = result.as_ref().ok().cloned();
            self.audit_error = result.err();
        }
        if let Some(result) = engine {
            self.engine = result.as_ref().ok().cloned();
            self.engine_error = result.err();
        }
    }

    pub(crate) fn apply_mission_and_session(
        &mut self,
        mission: Option<Result<ResolvedMission, String>>,
        session: Option<Result<Arc<ActionSession>, String>>,
    ) {
        match mission {
            Some(Ok(resolved)) => {
                self.mission = Some(resolved);
                self.mission_error = None;
            }
            Some(Err(err)) => {
                self.mission = None;
                self.mission_error = Some(err);
                self.status_message = Some("Could not open mission".to_owned());
                self.set_session(None);
                return;
            }
            None => {
                self.mission = None;
                self.mission_error = None;
                self.status_message = Some("No mission".to_owned());
                self.set_session(None);
                return;
            }
        }
        match session {
            Some(Ok(s)) => {
                if let Some(resolved) = &self.mission {
                    self.status_message = Some(format!("Opened {}", resolved.display_name));
                }
                self.set_session(Some(s));
            }
            Some(Err(err)) => {
                self.mission = None;
                self.mission_error = Some(err);
                self.status_message = Some("Could not open mission".to_owned());
                self.set_session(None);
            }
            None => {
                self.mission = None;
                self.status_message = Some(if self.audit_error.is_some() {
                    "Could not open audit log".to_owned()
                } else {
                    "Could not open mission".to_owned()
                });
                self.set_session(None);
            }
        }
    }
}

impl Drop for RunController {
    fn drop(&mut self) {
        if let Some(session) = self.session.take() {
            drop_session_detached(session);
        }
    }
}

pub(crate) fn open_audit_log(
    path_result: &Result<PathBuf, String>,
) -> Result<Arc<AuditLog>, String> {
    let path = path_result.as_ref().map_err(Clone::clone)?;
    let log = AuditLog::open(path, RotationConfig::default())
        .map_err(|err| format!("Could not open audit log ({}): {err}.", path.display()))?;
    // `AuditLog::open` only creates the parent folder; verify the file itself can be appended.
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|err| format!("Could not open audit log ({}): {err}.", path.display()))?;
    Ok(Arc::new(log))
}

pub(crate) fn build_session(
    workspace: &Path,
    audit: Arc<AuditLog>,
    engine: Option<&EngineConfig>,
    launcher: Option<&Arc<dyn RunLauncher>>,
    checker: Option<&Arc<dyn RunChecker>>,
) -> Result<Arc<ActionSession>, String> {
    let mut session = ActionSession::new(workspace, audit)
        .map_err(|err| format!("Could not open workspace ({}): {err}.", workspace.display()))?;
    if let Ok(path) = crate::agent_permissions::default_permission_rules_path() {
        session = session.with_permission_rules(path);
    }
    if let Some(engine) = engine {
        session = session.with_engine_paths(&engine.host, &engine.engine);
    }
    if let Some(launcher) = launcher {
        session = session.with_run_launcher(Arc::clone(launcher));
    }
    if let Some(checker) = checker {
        session = session.with_run_checker(Arc::clone(checker));
    }
    Ok(Arc::new(session))
}

pub(crate) fn run_startup_work(config: &RunAppConfig) -> StartupOutcome {
    let audit = open_audit_log(&config.audit_path);
    let engine = validate_engine_config(config.host_env.as_ref(), config.engine_env.as_ref());
    let mission = config.initial_mission.as_deref().map(resolve_mission_path);
    let session = match (&mission, &audit) {
        (Some(Ok(resolved)), Ok(audit_log)) => Some(build_session(
            &resolved.workspace,
            Arc::clone(audit_log),
            engine.as_ref().ok(),
            config.launcher.as_ref(),
            config.run_checker.as_ref(),
        )),
        _ => None,
    };
    StartupOutcome {
        audit,
        engine,
        mission,
        session,
    }
}

pub(crate) fn run_open_work(
    target: &crate::workspace_files::OpenTarget,
    config: &RunAppConfig,
    cached_audit: Option<Arc<AuditLog>>,
    cached_engine: Option<EngineConfig>,
    stopped_record: Option<StoppedRun>,
) -> OpenOutcome {
    let audit = cached_audit.map_or_else(|| open_audit_log(&config.audit_path), Ok);
    let engine = cached_engine.map_or_else(
        || validate_engine_config(config.host_env.as_ref(), config.engine_env.as_ref()),
        Ok,
    );
    let mission = crate::workspace_files::resolve_open_target(target);
    let session = match (&mission, &audit) {
        (Ok(resolved), Ok(audit_log)) => Some(build_session(
            &resolved.workspace,
            Arc::clone(audit_log),
            engine.as_ref().ok(),
            config.launcher.as_ref(),
            config.run_checker.as_ref(),
        )),
        _ => None,
    };
    OpenOutcome {
        stopped_record,
        audit: Some(audit),
        engine: Some(engine),
        mission,
        session,
    }
}

pub(crate) fn read_status_once(
    session: &ActionSession,
    run_id: &str,
) -> Result<PollOutcome, String> {
    match session.run_as_user("run.status", json!({ "run_id": run_id })) {
        Ok(ActionOutput::RunStatus {
            record,
            live,
            follow_error,
        }) => Ok(PollOutcome {
            record: *record,
            live,
            follow_error,
            log: Ok(RunMessages::default()),
        }),
        Ok(other) => Err(format!("Unexpected run status output: {other:?}")),
        Err(err) => Err(format!("Could not read run status: {err}")),
    }
}

/// One poll: the run status, then the engine messages after `after_seq`.
///
/// The status is read first. A run that reports not live has moved its messages
/// to the kept set, so the messages read after it include every line sent before
/// the end.
pub(crate) fn read_poll_once(
    session: &ActionSession,
    run_id: &str,
    after_seq: u64,
) -> Result<PollOutcome, String> {
    let mut outcome = read_status_once(session, run_id)?;
    outcome.log = read_log_once(session, run_id, after_seq);
    Ok(outcome)
}

/// The bounded solver progress of a run. Runs on a background thread.
pub(crate) fn read_progress_once(
    session: &ActionSession,
    run_id: &str,
) -> Result<RunProgress, String> {
    session
        .run_progress(run_id)
        .map_err(|err| format!("Could not read solver progress: {err}"))
}

/// The engine messages of a run after `after_seq`.
pub(crate) fn read_log_once(
    session: &ActionSession,
    run_id: &str,
    after_seq: u64,
) -> Result<RunMessages, String> {
    session
        .run_messages(run_id, after_seq)
        .map_err(|err| format!("Could not read engine messages: {err}"))
}
