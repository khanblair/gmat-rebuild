//! Run actions: start, stop and status through the run registry.
//!
//! The session lock covers the checks and the audit line only. Starting or
//! stopping a run calls the registry after the lock is released.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use engine_client::LaunchConfig;

use crate::action_dispatch::{AuditCtx, SessionState};
use crate::action_types::{ActionError, ActionOutput, ParsedArgs};
use crate::actions::ActionSession;
use crate::audit::{Actor, AuditEvent, AuditLog, AuditResult};
use crate::gmat_install::{data_dir_of, with_data_dir};
use crate::permissions::Decision;
use crate::python_setup::EngineFiles;
use crate::run_check::{
    CHECK_TIME_LIMIT, CheckDir, CheckScope, CheckedStart, RunChecker, classify_checked,
};
use crate::run_registry::{
    CheckedSetup, LaunchPaths, LaunchedRun, RunLaunchError, RunLauncher, RunRegistry,
    RunRegistryError, RunSlot,
};
use crate::run_store::RunInspection;

/// The run registry of a session, with launchers behind trait objects.
pub(crate) type SessionRegistry = RunRegistry<Arc<dyn RunLauncher>>;

/// Engine host binary and engine folder.
pub(crate) type EnginePaths = (PathBuf, PathBuf);

struct RunConfig {
    registry: SessionRegistry,
    engine: Option<EnginePaths>,
    /// The GMAT install folder, for the pre-run check's data folder and the help pages.
    install: Option<PathBuf>,
    checker: Arc<dyn RunChecker>,
}

/// The run registry of one session, the engine paths and the pre-run checker.
///
/// The session and every handle it made share one cell. Replacing the registry
/// changes it for all of them, whatever order the calls were made in.
#[derive(Clone)]
pub(crate) struct RunHandles {
    config: Arc<Mutex<RunConfig>>,
    started: Arc<Mutex<Vec<StartedRun>>>,
}

/// A run that an action of this session started, and who started it. Listed in start order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartedRun {
    pub run_id: String,
    pub actor: Actor,
}

impl RunHandles {
    pub(crate) fn new(
        registry: SessionRegistry,
        engine: Option<EnginePaths>,
        install: Option<PathBuf>,
        checker: Arc<dyn RunChecker>,
    ) -> Self {
        Self {
            config: Arc::new(Mutex::new(RunConfig {
                registry,
                engine,
                install,
                checker,
            })),
            started: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Records a run start that succeeded. Kept for the life of the session.
    pub(crate) fn record_start(&self, run_id: &str, actor: Actor) {
        let mut started = self.started.lock().unwrap_or_else(PoisonError::into_inner);
        started.push(StartedRun {
            run_id: run_id.to_owned(),
            actor,
        });
    }

    /// The runs started so far, in start order.
    pub(crate) fn started(&self) -> Vec<StartedRun> {
        self.started
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Swaps in a new registry and settings for every handle of the session. The
    /// old registry is dropped after the lock is released.
    pub(crate) fn replace(
        &self,
        registry: SessionRegistry,
        engine: Option<EnginePaths>,
        install: Option<PathBuf>,
        checker: Arc<dyn RunChecker>,
    ) {
        let old = {
            let mut config = lock_config(&self.config);
            config.engine = engine;
            config.install = install;
            config.checker = checker;
            std::mem::replace(&mut config.registry, registry)
        };
        drop(old);
    }

    /// Points later launches at another engine and install. The registry stays, with its live
    /// runs and messages.
    pub(crate) fn set_engine(&self, engine: Option<EnginePaths>, install: Option<PathBuf>) {
        let data_dir = data_dir_of(install.as_deref());
        let (host_binary, engine_dir) = engine.clone().unzip();
        let registry = {
            let mut config = lock_config(&self.config);
            config.engine = engine;
            config.install = install;
            config.registry.clone()
        };
        // Outside the lock: closing a kept host can wait on its process.
        registry.set_launch_paths(LaunchPaths::new(host_binary, engine_dir, data_dir));
    }

    /// The registry as it is now. A call takes one snapshot and uses it throughout.
    pub(crate) fn registry(&self) -> SessionRegistry {
        lock_config(&self.config).registry.clone()
    }

    pub(crate) fn engine(&self) -> Option<EnginePaths> {
        lock_config(&self.config).engine.clone()
    }

    pub(crate) fn install(&self) -> Option<PathBuf> {
        lock_config(&self.config).install.clone()
    }

    pub(crate) fn checker(&self) -> Arc<dyn RunChecker> {
        Arc::clone(&lock_config(&self.config).checker)
    }

    pub(crate) fn engine_ready(&self) -> bool {
        lock_config(&self.config).engine.is_some()
    }
}

fn lock_config(config: &Mutex<RunConfig>) -> MutexGuard<'_, RunConfig> {
    config.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a run action does once the session lock is released.
pub(crate) enum RunWork {
    Start {
        inspection: RunInspection,
        /// The setup of the pre-run check, when one ran.
        setup: Option<CheckedSetup>,
    },
    Stop {
        run_id: String,
    },
    Pause {
        run_id: String,
    },
    Resume {
        run_id: String,
    },
}

impl RunLauncher for Arc<dyn RunLauncher> {
    fn launch(&self, config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError> {
        (**self).launch(config)
    }
}

/// Checks a `run.start` at ask time or direct call: engine paths, then the mission.
pub(crate) fn prepare_start(runs: &RunHandles, path: &str) -> Result<RunInspection, ActionError> {
    if !runs.engine_ready() {
        return Err(RunRegistryError::MissingEnginePaths.into());
    }
    Ok(runs.registry().inspect(path)?)
}

/// Inspects a `run.start` mission and runs the pre-run check on it, outside the
/// session lock. The check writes to a temporary folder that is removed here.
pub(crate) fn check_start(
    runs: &RunHandles,
    workspace: &Path,
    path: &str,
) -> Result<CheckedStart, ActionError> {
    let inspection = prepare_start(runs, path)?;
    // One reading of the engine, the install and the plugins, used for the whole check.
    let paths = runs.registry().launch_paths();
    let plugins_off = engine_client::plugins_off();
    let (Some(host_binary), Some(engine_dir)) = (paths.host_binary, paths.engine_dir) else {
        return Err(RunRegistryError::MissingEnginePaths.into());
    };
    let out = CheckDir::create().map_err(|source| ActionError::Io {
        path: std::env::temp_dir(),
        source,
    })?;
    let mut engine = EngineFiles::new(&engine_dir);
    engine.plugins_off.clone_from(&plugins_off);
    let mut config = LaunchConfig::new(
        host_binary,
        engine_dir,
        inspection.resolved_mission().to_path_buf(),
        out.path().to_path_buf(),
        true,
    );
    config.plugins_off.clone_from(&plugins_off);
    let config = with_data_dir(config, paths.data_dir.as_deref());
    let outcome = runs.checker().check(config, CHECK_TIME_LIMIT);
    let scope = CheckScope::new(workspace, out.path(), &inspection);
    let (risk, findings) = classify_checked(outcome, &scope, Some(&engine));
    drop(out);
    Ok(CheckedStart {
        inspection,
        risk,
        findings,
        setup: CheckedSetup {
            number: paths.number,
            plugins_off,
        },
    })
}

/// Checks a `run.stop` at ask time: the run must be live.
pub(crate) fn prepare_stop(runs: &RunHandles, run_id: &str) -> Result<(), ActionError> {
    Ok(check_live(&runs.registry(), run_id)?)
}

/// Lists the mission and its includes, as the approval preview shows them.
pub(crate) fn run_files(workspace: &Path, inspection: &RunInspection) -> Vec<String> {
    let mut files = vec![inspection.mission().to_string()];
    for (path, _) in inspection.include_hashes() {
        let shown = path.strip_prefix(workspace).unwrap_or(path.as_path());
        files.push(shown.display().to_string());
    }
    files
}

/// Runs an approved or directly called run start or stop. Takes the session
/// lock, checks and audits under it, then releases it before the registry call.
pub(crate) fn run_work(
    state: MutexGuard<'_, SessionState>,
    runs: &RunHandles,
    ctx: &AuditCtx<'_>,
    work: RunWork,
) -> Result<ActionOutput, ActionError> {
    let audit = Arc::clone(&state.audit);
    let registry = runs.registry();
    match work {
        RunWork::Start { inspection, setup } => {
            let slot = reserve_start(&state, &registry, ctx)?;
            drop(state);
            let start = (inspection, setup);
            let run_id = start_reserved_run(&audit, &registry, ctx, slot, start)?;
            runs.record_start(&run_id, ctx.actor);
            Ok(ActionOutput::RunStart { run_id })
        }
        RunWork::Stop { run_id } => {
            reserve_stop(&state, &registry, ctx, &run_id)?;
            drop(state);
            stop_run(&audit, &registry, ctx, &run_id)?;
            Ok(ActionOutput::RunStop { run_id })
        }
        RunWork::Pause { run_id } => {
            reserve_stop(&state, &registry, ctx, &run_id)?;
            drop(state);
            host_control(&audit, &registry, ctx, &run_id, RegistryControl::Pause)?;
            Ok(ActionOutput::RunPause { run_id })
        }
        RunWork::Resume { run_id } => {
            reserve_stop(&state, &registry, ctx, &run_id)?;
            drop(state);
            host_control(&audit, &registry, ctx, &run_id, RegistryControl::Resume)?;
            Ok(ActionOutput::RunResume { run_id })
        }
    }
}

/// Which host control a pause or resume request sends.
#[derive(Debug, Clone, Copy)]
pub(crate) enum RegistryControl {
    Pause,
    Resume,
}

/// Outside the lock: pauses or resumes a live run. A failure writes a `Failed` audit line.
fn host_control(
    audit: &AuditLog,
    registry: &SessionRegistry,
    ctx: &AuditCtx<'_>,
    run_id: &str,
    control: RegistryControl,
) -> Result<(), ActionError> {
    let outcome = match control {
        RegistryControl::Pause => registry.pause(run_id),
        RegistryControl::Resume => registry.resume(run_id),
    };
    match outcome {
        Ok(()) => Ok(()),
        Err(err) => {
            record(audit, ctx, Decision::Allow, AuditResult::Failed)?;
            Err(err.into())
        }
    }
}

/// Runs a run action that needs no approval (the user's own call, or an
/// allowed call). Start and stop go through `run_work`; status is a read.
/// A start passes the inspection its pre-run check used, so a change since
/// then is refused by `create_from_inspection`.
pub(crate) fn run_direct(
    state: MutexGuard<'_, SessionState>,
    runs: &RunHandles,
    parsed: ParsedArgs,
    ctx: &AuditCtx<'_>,
    checked: Option<CheckedStart>,
) -> Result<ActionOutput, ActionError> {
    match parsed {
        ParsedArgs::RunStart(a) => {
            let (inspection, setup) = match checked {
                Some(checked) => (checked.inspection, Some(checked.setup)),
                None => match prepare_start(runs, &a.path) {
                    Ok(inspection) => (inspection, None),
                    Err(err) => {
                        // A start refused by its checks is audited, as the ask path audits it.
                        state.record_audit(ctx, Decision::Allow, AuditResult::Failed)?;
                        return Err(err);
                    }
                },
            };
            run_work(state, runs, ctx, RunWork::Start { inspection, setup })
        }
        ParsedArgs::RunStop(a) => run_work(state, runs, ctx, RunWork::Stop { run_id: a.run_id }),
        ParsedArgs::RunPause(a) => run_work(state, runs, ctx, RunWork::Pause { run_id: a.run_id }),
        ParsedArgs::RunResume(a) => {
            run_work(state, runs, ctx, RunWork::Resume { run_id: a.run_id })
        }
        ParsedArgs::RunStatus(a) => {
            drop(state);
            run_status(runs, &a.run_id)
        }
        _ => Err(ActionError::InvalidArguments {
            action: ctx.action.to_string(),
            message: "not a run action".to_string(),
        }),
    }
}

/// Reads a run record: the stored one, or the live one with its follow error.
pub(crate) fn run_status(runs: &RunHandles, run_id: &str) -> Result<ActionOutput, ActionError> {
    let status = runs.registry().status(run_id)?;
    let mut record = status.record;
    record.solver_progress_summary = record.solver_progress.summaries();
    record.solver_progress = crate::run_progress::RunProgress::new();
    Ok(ActionOutput::RunStatus {
        record: Box::new(record),
        live: status.live,
        follow_error: status.follow_error,
    })
}

fn check_live(registry: &SessionRegistry, run_id: &str) -> Result<(), RunRegistryError> {
    if registry.status(run_id)?.live {
        Ok(())
    } else {
        Err(RunRegistryError::NotLive {
            id: run_id.to_string(),
        })
    }
}

/// Under the lock: reserves a run slot, then writes the audit line. If the
/// write fails, the slot is released and nothing starts.
fn reserve_start(
    state: &SessionState,
    registry: &SessionRegistry,
    ctx: &AuditCtx<'_>,
) -> Result<RunSlot<Arc<dyn RunLauncher>>, ActionError> {
    let slot = match registry.reserve() {
        Ok(slot) => slot,
        Err(err) => {
            state.record_audit(ctx, Decision::Allow, AuditResult::Refused)?;
            return Err(err.into());
        }
    };
    state.record_audit(ctx, Decision::Allow, AuditResult::Recorded)?;
    Ok(slot)
}

/// Under the lock: refuses a stop of a run that is not live, else writes the audit line.
fn reserve_stop(
    state: &SessionState,
    registry: &SessionRegistry,
    ctx: &AuditCtx<'_>,
    run_id: &str,
) -> Result<(), ActionError> {
    if let Err(err) = check_live(registry, run_id) {
        state.record_audit(ctx, Decision::Refuse, AuditResult::Refused)?;
        return Err(err.into());
    }
    state.record_audit(ctx, Decision::Allow, AuditResult::Recorded)
}

/// Outside the lock: starts the run in its reserved slot. A failure writes a
/// `Failed` audit line.
fn start_reserved_run(
    audit: &AuditLog,
    registry: &SessionRegistry,
    ctx: &AuditCtx<'_>,
    slot: RunSlot<Arc<dyn RunLauncher>>,
    (inspection, setup): (RunInspection, Option<CheckedSetup>),
) -> Result<String, ActionError> {
    match registry.start_checked(slot, inspection, setup.as_ref()) {
        Ok(run_id) => Ok(run_id),
        Err(err) => {
            record(audit, ctx, Decision::Allow, AuditResult::Failed)?;
            Err(err.into())
        }
    }
}

/// Outside the lock: stops a live run. A failure writes a `Failed` audit line.
fn stop_run(
    audit: &AuditLog,
    registry: &SessionRegistry,
    ctx: &AuditCtx<'_>,
    run_id: &str,
) -> Result<(), ActionError> {
    match registry.stop(run_id) {
        Ok(()) => Ok(()),
        Err(err) => {
            record(audit, ctx, Decision::Allow, AuditResult::Failed)?;
            Err(err.into())
        }
    }
}

fn record(
    audit: &AuditLog,
    ctx: &AuditCtx<'_>,
    decision: Decision,
    result: AuditResult,
) -> Result<(), ActionError> {
    audit.record(AuditEvent {
        actor: ctx.actor,
        action: ctx.action.to_string(),
        arg_digest: ctx.arg_digest.clone(),
        decision,
        result,
    })?;
    Ok(())
}

impl ActionSession {
    /// The runs this session started, with who started each, in start order. Runs that
    /// failed to start are not listed. A run stays listed after it ends.
    pub fn started_runs(&self) -> Vec<StartedRun> {
        self.runs.started()
    }
}
