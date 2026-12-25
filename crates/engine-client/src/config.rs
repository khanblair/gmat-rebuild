//! Launch settings and macOS sandbox command construction.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{PoisonError, RwLock};
use std::time::Duration;

use crate::error::ClientError;

/// Path to the macOS sandbox launcher.
pub const SANDBOX_EXEC_PATH: &str = "/usr/bin/sandbox-exec";

/// Default wait time after sending `stop` before killing the host.
/// Longer than the host's own 5-second drain deadline.
pub const DEFAULT_STOP_TIMEOUT: Duration = Duration::from_secs(7);

/// Default grace period for a host to exit after its connection closes before killing it.
pub const DEFAULT_EXIT_GRACE_PERIOD: Duration = Duration::from_secs(5);

/// Default write timeout on the control socket so a non-reading host cannot block control sends.
pub const DEFAULT_WRITE_TIMEOUT: Duration = Duration::from_secs(2);

/// Default capacity of the bounded event channel.
pub const DEFAULT_EVENT_CAPACITY: usize = 64;

/// Run host sandbox profile copied from `docs/security.md`.
pub const SANDBOX_PROFILE: &str = "\
(version 1)
(allow default)
(deny network*)
(deny appleevent-send)
(deny mach-lookup)
(deny ipc-posix-shm)
(deny iokit-open)
(deny signal (target others))
(deny file-write*)
(allow file-write* (subpath (param \"RUN\")) (literal \"/dev/null\") (literal \"/dev/dtracehelper\"))
(deny process-fork)
(deny process-exec*)
(allow process-exec* (literal (param \"HOST\")))
(deny file-read-data (subpath \"/Users\") (subpath \"/Volumes\"))
(allow file-read-data (subpath (param \"ENGINE\")) (subpath (param \"MISSION\")) (subpath (param \"RUN\")) (subpath (param \"HOSTDIR\")))
(allow file-read-data (subpath (param \"DATA\")))
(allow file-read-data (subpath (param \"SAMPLES\")))";

/// The variable that names the engine plugins a host leaves out of its startup file.
pub const PLUGINS_OFF_ENV: &str = "GMAT_PLUGINS_OFF";

/// The plugins the user turned off. Every [`LaunchConfig::new`] starts from this list, so run,
/// pre-run check, describe and sequence hosts all follow the same choice.
static PLUGINS_OFF: RwLock<Vec<String>> = RwLock::new(Vec::new());

/// Sets the engine plugins that later launches leave out. Names are the last part of the path on
/// a `PLUGIN` line. Empty names and names with a comma or a control character are dropped.
pub fn set_plugins_off(names: &[String]) {
    let kept = names.iter().filter(|name| valid_plugin_name(name)).cloned();
    *PLUGINS_OFF.write().unwrap_or_else(PoisonError::into_inner) = kept.collect();
}

/// The engine plugins that launches leave out.
#[must_use]
pub fn plugins_off() -> Vec<String> {
    PLUGINS_OFF
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

fn valid_plugin_name(name: &str) -> bool {
    !name.is_empty() && !name.chars().any(|c| c == ',' || c.is_control())
}

/// Settings required to launch a run host process.
#[derive(Debug, Clone)]
pub struct LaunchConfig {
    pub host_binary: PathBuf,
    pub engine_dir: PathBuf,
    pub mission_script: PathBuf,
    pub run_dir: PathBuf,
    pub sandbox: bool,
    pub stop_timeout: Duration,
    pub exit_grace_period: Duration,
    pub write_timeout: Duration,
    pub event_capacity: usize,
    /// When set, the host and its socket stay open after `end` for command summaries,
    /// closing after this much idle time. None (the default) closes them at `end`.
    pub keep_alive_after_end: Option<Duration>,
    /// The GMAT data folder of the user's install (`<gmat>/data`). The sandbox lets the host
    /// read it and never write it. None keeps the engine folder's own data (development).
    pub data_dir: Option<PathBuf>,
    /// Engine plugins the host leaves out, passed in [`PLUGINS_OFF_ENV`]. Empty leaves the
    /// variable unset, and the host's startup file is as it is without the choice.
    pub plugins_off: Vec<String>,
}

impl LaunchConfig {
    /// Creates a configuration with default timeouts and channel capacity.
    #[must_use]
    pub fn new(
        host_binary: PathBuf,
        engine_dir: PathBuf,
        mission_script: PathBuf,
        run_dir: PathBuf,
        sandbox: bool,
    ) -> Self {
        Self {
            host_binary,
            engine_dir,
            mission_script,
            run_dir,
            sandbox,
            stop_timeout: DEFAULT_STOP_TIMEOUT,
            exit_grace_period: DEFAULT_EXIT_GRACE_PERIOD,
            write_timeout: DEFAULT_WRITE_TIMEOUT,
            event_capacity: DEFAULT_EVENT_CAPACITY,
            keep_alive_after_end: None,
            data_dir: None,
            plugins_off: plugins_off(),
        }
    }

    /// Keeps the host open after `end` so command summaries can be asked, closing after `idle`
    /// with no request. Off unless this is called.
    #[must_use]
    pub const fn with_keep_alive_after_end(mut self, idle: Duration) -> Self {
        self.keep_alive_after_end = Some(idle);
        self
    }

    /// Uses the GMAT data folder of the user's install for the host. The folder must exist.
    #[must_use]
    pub fn with_data_dir(mut self, data_dir: PathBuf) -> Self {
        self.data_dir = Some(data_dir);
        self
    }

    /// Sets how long `stop` waits for an `end` frame before killing the host.
    #[must_use]
    pub const fn with_stop_timeout(mut self, timeout: Duration) -> Self {
        self.stop_timeout = timeout;
        self
    }

    /// Sets how long background reaping waits for a clean exit after closing the socket.
    #[must_use]
    pub const fn with_exit_grace_period(mut self, grace: Duration) -> Self {
        self.exit_grace_period = grace;
        self
    }

    /// Sets the control socket write timeout.
    #[must_use]
    pub const fn with_write_timeout(mut self, timeout: Duration) -> Self {
        self.write_timeout = timeout;
        self
    }

    /// Sets the bounded event channel capacity.
    #[must_use]
    pub const fn with_event_capacity(mut self, capacity: usize) -> Self {
        self.event_capacity = capacity;
        self
    }
}

pub(crate) struct ResolvedPaths {
    pub(crate) host_binary: PathBuf,
    pub(crate) host_dir: PathBuf,
    pub(crate) engine_dir: PathBuf,
    pub(crate) mission_script: PathBuf,
    pub(crate) mission_dir: PathBuf,
    pub(crate) run_dir: PathBuf,
    pub(crate) data_dir: Option<PathBuf>,
    pub(crate) samples_dir: Option<PathBuf>,
    pub(crate) plugins_off: Vec<String>,
}

/// Builds the host command line without spawning it or touching output logs.
///
/// All paths are resolved through symbolic links first so sandbox rules match
/// the real target paths. A mission script symlink pointing into a different
/// folder is refused so the sandbox does not expose that folder.
pub fn build_command(config: &LaunchConfig) -> Result<Command, ClientError> {
    let paths = resolve_paths(config)?;
    Ok(command_for_paths(&paths, config.sandbox))
}

pub(crate) fn resolve_paths(config: &LaunchConfig) -> Result<ResolvedPaths, ClientError> {
    let host_binary = canonicalize(&config.host_binary)?;
    let engine_dir = canonicalize(&config.engine_dir)?;
    let run_dir = canonicalize(&config.run_dir)?;

    let given_mission_dir = given_parent_dir(&config.mission_script)?;
    let expected_mission_dir = canonicalize(&given_mission_dir)?;
    let mission_script = canonicalize(&config.mission_script)?;
    let mission_dir = parent_dir(&mission_script)?;
    if mission_dir != expected_mission_dir {
        return Err(ClientError::MissionScriptOutsideFolder {
            script: config.mission_script.clone(),
            resolved: mission_script,
            expected_dir: expected_mission_dir,
        });
    }

    let host_dir = parent_dir(&host_binary)?;
    let data_dir = config
        .data_dir
        .as_deref()
        .map(checked_data_dir)
        .transpose()?;
    let samples_dir = config
        .data_dir
        .as_deref()
        .map(checked_samples_dir)
        .transpose()?
        .flatten();
    Ok(ResolvedPaths {
        host_binary,
        host_dir,
        engine_dir,
        mission_script,
        mission_dir,
        run_dir,
        data_dir,
        samples_dir,
        plugins_off: config.plugins_off.clone(),
    })
}

pub(crate) fn command_for_paths(paths: &ResolvedPaths, sandbox: bool) -> Command {
    let mut command = if sandbox {
        sandbox_command(paths)
    } else {
        Command::new(&paths.host_binary)
    };

    command
        .arg(&paths.engine_dir)
        .arg(&paths.mission_script)
        .arg("0")
        .arg(&paths.run_dir);
    if let Some(data_dir) = &paths.data_dir {
        command.arg(data_dir);
    }
    if let Some(samples_dir) = &paths.samples_dir {
        command.arg(samples_dir);
    }
    command
        .current_dir(&paths.mission_dir)
        .env_clear()
        .env("TMPDIR", &paths.run_dir);
    let off: Vec<&str> = paths
        .plugins_off
        .iter()
        .map(String::as_str)
        .filter(|name| valid_plugin_name(name))
        .collect();
    if !off.is_empty() {
        command.env(PLUGINS_OFF_ENV, off.join(","));
    }
    command
}

fn sandbox_command(paths: &ResolvedPaths) -> Command {
    // Without a GMAT install the DATA rule names the engine folder, which is already readable.
    let data = paths.data_dir.as_ref().unwrap_or(&paths.engine_dir);
    let samples = paths.samples_dir.as_ref().unwrap_or(data);
    let mut command = Command::new(SANDBOX_EXEC_PATH);
    command
        .arg("-p")
        .arg(SANDBOX_PROFILE)
        .arg("-D")
        .arg(define_param("ENGINE", &paths.engine_dir))
        .arg("-D")
        .arg(define_param("MISSION", &paths.mission_dir))
        .arg("-D")
        .arg(define_param("RUN", &paths.run_dir))
        .arg("-D")
        .arg(define_param("HOST", &paths.host_binary))
        .arg("-D")
        .arg(define_param("HOSTDIR", &paths.host_dir))
        .arg("-D")
        .arg(define_param("DATA", data))
        .arg("-D")
        .arg(define_param("SAMPLES", samples))
        .arg(&paths.host_binary);
    command
}

/// The install's `samples` folder, next to its data folder. GMAT opens some files there by
/// relative paths. None when the install has none. The same broad folders are refused.
fn checked_samples_dir(data: &Path) -> Result<Option<PathBuf>, ClientError> {
    let Some(given) = data.parent().map(|install| install.join("samples")) else {
        return Ok(None);
    };
    if !given.is_dir() {
        return Ok(None);
    }
    let samples = canonicalize(&given)?;
    match broad_folder_refusal(&samples, home_folder().as_deref()) {
        Some(reason) => Err(refused(&given, reason)),
        None => Ok(Some(samples)),
    }
}

fn home_folder() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .and_then(|home| fs::canonicalize(home).ok())
}

fn refused(path: &Path, reason: &'static str) -> ClientError {
    ClientError::CanonicalizePath {
        path: path.to_path_buf(),
        source: io::Error::new(io::ErrorKind::InvalidInput, reason),
    }
}

/// Resolves the GMAT data folder and refuses folders the sandbox must not open: system roots,
/// the home folder and its parents, names with control characters, and folders that lack the
/// engine's ephemeris and gravity data.
fn checked_data_dir(given: &Path) -> Result<PathBuf, ClientError> {
    let data = canonicalize(given)?;
    match data_dir_refusal(&data, home_folder().as_deref()) {
        Some(reason) => Err(refused(given, reason)),
        None => Ok(data),
    }
}

/// The reason a resolved data folder is refused, or None when it may be read.
pub(crate) fn data_dir_refusal(data: &Path, home: Option<&Path>) -> Option<&'static str> {
    if let Some(reason) = broad_folder_refusal(data, home) {
        return Some(reason);
    }
    if !data.join("planetary_ephem").is_dir() || !data.join("gravity").is_dir() {
        return Some("the GMAT data folder needs planetary_ephem and gravity inside it");
    }
    None
}

/// Why a resolved folder of the install is too broad to open to the host.
fn broad_folder_refusal(folder: &Path, home: Option<&Path>) -> Option<&'static str> {
    if folder.to_string_lossy().chars().any(char::is_control) {
        return Some("the GMAT data folder name contains a control character");
    }
    if ["/", "/Users", "/Volumes"]
        .iter()
        .any(|root| folder == Path::new(root))
    {
        return Some("the GMAT data folder cannot be a system folder");
    }
    if home.is_some_and(|home| home.ancestors().any(|parent| parent == folder)) {
        return Some("the GMAT data folder cannot be the home folder or one of its parents");
    }
    None
}

fn canonicalize(path: &Path) -> Result<PathBuf, ClientError> {
    fs::canonicalize(path).map_err(|source| ClientError::CanonicalizePath {
        path: path.to_path_buf(),
        source,
    })
}

fn given_parent_dir(path: &Path) -> Result<PathBuf, ClientError> {
    match path.parent() {
        Some(parent) if parent.as_os_str().is_empty() => Ok(PathBuf::from(".")),
        Some(parent) => Ok(parent.to_path_buf()),
        None => Err(ClientError::MissingParentDir(path.to_path_buf())),
    }
}

fn parent_dir(path: &Path) -> Result<PathBuf, ClientError> {
    path.parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| ClientError::MissingParentDir(path.to_path_buf()))
}

fn define_param(name: &str, value: &Path) -> OsString {
    let mut arg = OsString::from(name);
    arg.push("=");
    arg.push(value.as_os_str());
    arg
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
