//! Startup and open work for the run controller: the audit log, the engine and GMAT install
//! checks, and the session each one runs with. Every function here runs on the background
//! executor, never on the interface thread.

use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use app_core::actions::ActionSession;
use app_core::audit::{AuditLog, RotationConfig};
use app_core::run_check::RunChecker;
use app_core::run_registry::RunLauncher;

use crate::agent_permissions::with_saved_permissions;
use crate::gmat_install::GmatInstall;
use crate::gmat_wiring::{GmatLookup, install_path};
use crate::run_config::{EngineConfig, RunAppConfig, resolve_mission_path, validate_engine_config};
use crate::run_controller::{OpenOutcome, StartupOutcome, StoppedRun};

/// The engine and the GMAT install a session is built with, when they are known.
#[derive(Debug, Clone, Default)]
pub(crate) struct LaunchSetup {
    pub(crate) engine: Option<EngineConfig>,
    pub(crate) install: Option<GmatInstall>,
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

/// Builds the session for `workspace`. A found GMAT install is passed to the session, so every
/// engine launch and the help pages use it.
pub(crate) fn build_session(
    workspace: &Path,
    audit: Arc<AuditLog>,
    setup: &LaunchSetup,
    launcher: Option<&Arc<dyn RunLauncher>>,
    checker: Option<&Arc<dyn RunChecker>>,
) -> Result<Arc<ActionSession>, String> {
    let mut session = ActionSession::new(workspace, audit)
        .map_err(|err| format!("Could not open workspace ({}): {err}.", workspace.display()))?;
    session = with_saved_permissions(session);
    if let Some(engine) = &setup.engine {
        session = session.with_engine_paths(&engine.host, &engine.engine);
    }
    if let Some(install) = install_path(setup.install.as_ref()) {
        session = session.with_gmat_install(install);
    }
    if let Some(launcher) = launcher {
        session = session.with_run_launcher(Arc::clone(launcher));
    }
    if let Some(checker) = checker {
        session = session.with_run_checker(Arc::clone(checker));
    }
    Ok(Arc::new(session))
}

/// Points the open session at the engine and install in `setup`, and at the plugins turned off
/// now. A mission with no session gets one from `build`, which is then returned. Blocking.
pub(crate) fn reconfigure_or_build(
    current: Option<Arc<ActionSession>>,
    setup: &LaunchSetup,
    build: impl FnOnce() -> Result<Arc<ActionSession>, String>,
) -> Result<Option<Arc<ActionSession>>, String> {
    let Some(session) = current else {
        return build().map(Some);
    };
    let engine = setup
        .engine
        .as_ref()
        .map(|engine| (engine.host.clone(), engine.engine.clone()));
    let install = install_path(setup.install.as_ref()).map(Path::to_path_buf);
    session.reconfigure_engine(engine, install);
    Ok(None)
}

pub(crate) fn run_startup_work(config: &RunAppConfig) -> StartupOutcome {
    let audit = open_audit_log(&config.audit_path);
    let engine = validate_engine_config(config.host_env.as_ref(), config.engine_env.as_ref());
    let install = config.gmat_lookup.as_ref().map(GmatLookup::find);
    let mission = config.initial_mission.as_deref().map(resolve_mission_path);
    let setup = LaunchSetup {
        engine: engine.as_ref().ok().cloned(),
        install: install.clone(),
    };
    let session = match (&mission, &audit) {
        (Some(Ok(resolved)), Ok(audit_log)) => Some(build_session(
            &resolved.workspace,
            Arc::clone(audit_log),
            &setup,
            config.launcher.as_ref(),
            config.run_checker.as_ref(),
        )),
        _ => None,
    };
    StartupOutcome {
        audit,
        engine,
        install,
        mission,
        session,
    }
}

/// Opens a mission. The engine and install come from `cached` when the window has them; a value
/// it does not have is checked now.
pub(crate) fn run_open_work(
    target: &crate::workspace_files::OpenTarget,
    config: &RunAppConfig,
    cached_audit: Option<Arc<AuditLog>>,
    cached: LaunchSetup,
    stopped_record: Option<StoppedRun>,
) -> OpenOutcome {
    let audit = cached_audit.map_or_else(|| open_audit_log(&config.audit_path), Ok);
    let LaunchSetup {
        engine: cached_engine,
        install: cached_install,
    } = cached;
    let engine = cached_engine.map_or_else(
        || validate_engine_config(config.host_env.as_ref(), config.engine_env.as_ref()),
        Ok,
    );
    let install = cached_install.or_else(|| config.gmat_lookup.as_ref().map(GmatLookup::find));
    let mission = crate::workspace_files::resolve_open_target(target);
    let setup = LaunchSetup {
        engine: engine.as_ref().ok().cloned(),
        install: install.clone(),
    };
    let session = match (&mission, &audit) {
        (Ok(resolved), Ok(audit_log)) => Some(build_session(
            &resolved.workspace,
            Arc::clone(audit_log),
            &setup,
            config.launcher.as_ref(),
            config.run_checker.as_ref(),
        )),
        _ => None,
    };
    OpenOutcome {
        stopped_record,
        audit: Some(audit),
        engine: Some(engine),
        install,
        mission,
        session,
    }
}
