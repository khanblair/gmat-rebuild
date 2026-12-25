//! Pre-run check: asks the engine host for a report on a mission, then gives
//! the run its risk class. A run is `edit` only when the report is complete and
//! shows nothing outside the workspace or the check's temporary output folder.
//! Anything else is `external`.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use engine_client::{CheckError, LaunchConfig, pre_run_check};
use engine_protocol::{CheckFile, CheckOutput, CheckResultFrame, CheckTruncated};
use serde::{Deserialize, Serialize};

use crate::action_types::RESERVED_DIR;
use crate::permissions::RiskClass;
use crate::python_hint::{PYTHON_HINT, with_python_hint};
use crate::python_setup::EngineFiles;
use crate::run_registry::CheckedSetup;
use crate::run_store::RunInspection;

/// Longest time one pre-run check may take, host start-up included.
pub const CHECK_TIME_LIMIT: Duration = Duration::from_secs(30);
/// Most findings kept on a request. Extra ones are counted in one last entry.
pub const MAX_FINDINGS: usize = 20;
/// Longest text kept in one finding field, in characters.
pub const MAX_FINDING_CHARS: usize = 240;

/// Asks a sandboxed host for the pre-run report of a mission. Tests pass a fake.
pub trait RunChecker: Send + Sync {
    fn check(
        &self,
        config: LaunchConfig,
        time_limit: Duration,
    ) -> Result<CheckResultFrame, CheckError>;
}

/// The production checker, backed by the engine host.
#[derive(Debug, Default, Clone, Copy)]
pub struct EngineRunChecker;

impl RunChecker for EngineRunChecker {
    fn check(
        &self,
        config: LaunchConfig,
        time_limit: Duration,
    ) -> Result<CheckResultFrame, CheckError> {
        pre_run_check(&config, time_limit)
    }
}

/// A checker that reports every mission as clean, so the run is `edit`. For
/// tests that must start a run; the app uses [`EngineRunChecker`].
#[derive(Debug, Default, Clone, Copy)]
pub struct CleanChecker;

impl RunChecker for CleanChecker {
    fn check(
        &self,
        _config: LaunchConfig,
        _time_limit: Duration,
    ) -> Result<CheckResultFrame, CheckError> {
        Ok(CheckResultFrame {
            python_calls: Vec::new(),
            matlab_calls: Vec::new(),
            outputs: Vec::new(),
            files: Vec::new(),
            risks: Vec::new(),
            unknown: Vec::new(),
            truncated: CheckTruncated {
                python_calls: false,
                matlab_calls: false,
                outputs: false,
                files: false,
                risks: false,
                unknown: false,
            },
        })
    }
}

/// One reason a run is `external`: its kind, the name or path, and where it was found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunFinding {
    pub kind: String,
    pub name: String,
    pub location: String,
}

/// A run start after its check: the inspected mission, its risk class and its findings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedStart {
    pub inspection: RunInspection,
    pub risk: RiskClass,
    pub findings: Vec<RunFinding>,
    /// The engine setup the check used.
    pub(crate) setup: CheckedSetup,
}

static NEXT_CHECK_DIR: AtomicU64 = AtomicU64::new(0);

/// A temporary output folder for one check. It is removed when dropped.
pub(crate) struct CheckDir {
    path: PathBuf,
}

impl CheckDir {
    pub(crate) fn create() -> io::Result<Self> {
        let n = NEXT_CHECK_DIR.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let path =
            std::env::temp_dir().join(format!("gmat-check-{}-{n}-{nanos}", std::process::id()));
        fs::create_dir(&path)?;
        // The guard exists before canonicalizing, so a failure still removes the folder.
        let mut guard = Self { path };
        guard.path = fs::canonicalize(&guard.path)?;
        Ok(guard)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for CheckDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// The folders and files a check report is compared with.
pub(crate) struct CheckScope {
    workspace: PathBuf,
    out_dir: PathBuf,
    /// The reserved folder inside the workspace, which agent file actions refuse.
    reserved: PathBuf,
    /// The mission and its include files, resolved as the file system does.
    inputs: Vec<PathBuf>,
}

impl CheckScope {
    pub(crate) fn new(workspace: &Path, out_dir: &Path, inspection: &RunInspection) -> Self {
        let canon = |path: &Path| resolve(path).unwrap_or_else(|| path.to_path_buf());
        let mut inputs: Vec<PathBuf> = inspection
            .include_hashes()
            .iter()
            .map(|(path, _)| canon(path))
            .collect();
        inputs.push(canon(inspection.resolved_mission()));
        Self {
            workspace: canon(workspace),
            out_dir: canon(out_dir),
            reserved: canon(&workspace.join(RESERVED_DIR)),
            inputs,
        }
    }
}

/// Turns a check outcome into the run's risk class and findings. Any outcome
/// other than a complete clean report gives `external`. When the mission has a
/// Python call that the engine install cannot run, the first finding is the setup
/// sentence with kind `python-setup`. `None` skips that comparison.
pub(crate) fn classify_checked(
    outcome: Result<CheckResultFrame, CheckError>,
    scope: &CheckScope,
    engine: Option<&EngineFiles>,
) -> (RiskClass, Vec<RunFinding>) {
    let frame = match outcome {
        Ok(frame) => frame,
        Err(CheckError::LoadError { message, lines }) => {
            let found = finding(
                "check-failed",
                with_python_hint(&message),
                lines_text(&lines),
            );
            return (RiskClass::External, vec![found]);
        }
        Err(err) => {
            let finding = finding("check-failed", err.to_string(), "");
            return (RiskClass::External, vec![finding]);
        }
    };
    let CheckResultFrame {
        python_calls,
        matlab_calls,
        outputs,
        files,
        risks,
        unknown,
        truncated,
    } = frame;
    let uses_python = !python_calls.is_empty() || truncated.python_calls;
    let mut findings = setup_findings(uses_python, engine);
    findings.extend(truncated_findings(truncated));
    for call in python_calls {
        findings.push(finding("python", call.name, call.location));
    }
    for call in matlab_calls {
        findings.push(finding("matlab", call.name, call.location));
    }
    for call in risks {
        findings.push(finding(&call.kind, call.name, call.location));
    }
    for item in unknown {
        findings.push(finding("unknown", item.reason, item.location));
    }
    findings.extend(path_findings(outputs, files, scope));
    if findings.is_empty() {
        return (RiskClass::Edit, findings);
    }
    (RiskClass::External, cap(findings))
}

/// The setup sentence when a Python call is found and the install cannot run one.
fn setup_findings(uses_python: bool, engine: Option<&EngineFiles>) -> Vec<RunFinding> {
    match engine {
        Some(files) if uses_python && !files.python_ready() => {
            vec![finding("python-setup", PYTHON_HINT, "")]
        }
        _ => Vec::new(),
    }
}

/// One finding for each list the engine cut at its entry limit.
fn truncated_findings(truncated: CheckTruncated) -> Vec<RunFinding> {
    let CheckTruncated {
        python_calls,
        matlab_calls,
        outputs,
        files,
        risks,
        unknown,
    } = truncated;
    [
        (python_calls, "python_calls"),
        (matlab_calls, "matlab_calls"),
        (outputs, "outputs"),
        (files, "files"),
        (risks, "risks"),
        (unknown, "unknown"),
    ]
    .into_iter()
    .filter(|(cut, _)| *cut)
    .map(|(_, list)| finding("truncated", list, ""))
    .collect()
}

/// Output paths that are not inside the workspace or the check folder, and
/// listed input files that are neither the mission nor one of its includes.
fn path_findings(
    outputs: Vec<CheckOutput>,
    files: Vec<CheckFile>,
    scope: &CheckScope,
) -> Vec<RunFinding> {
    let mut found = Vec::new();
    for output in outputs {
        if !output_is_clean(&output.path, scope) {
            found.push(finding("output", output.path, output.location));
        }
    }
    for file in files {
        let listed =
            resolve(Path::new(&file.path)).is_some_and(|resolved| scope.inputs.contains(&resolved));
        if !listed {
            found.push(finding(&file.kind, file.path, file.location));
        }
    }
    found
}

/// Resolves a path the way the file system does: existing parts through their
/// links, the rest by name. `None` for a relative path, a `..` part, or a link
/// that cannot be followed.
pub(crate) fn resolve(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
        return None;
    }
    let mut existing = path.to_path_buf();
    let mut rest: Vec<OsString> = Vec::new();
    while fs::symlink_metadata(&existing).is_err() {
        rest.push(existing.file_name()?.to_os_string());
        existing.pop();
    }
    let mut resolved = fs::canonicalize(&existing).ok()?;
    for name in rest.iter().rev() {
        resolved.push(name);
    }
    Some(resolved)
}

/// True when `path` resolves to a place under one of `roots`. Compares by path
/// component, so `/a/bc` is not under `/a/b`.
fn inside(path: &str, roots: &[&Path]) -> bool {
    resolve(Path::new(path))
        .is_some_and(|resolved| roots.iter().any(|root| resolved.starts_with(root)))
}

/// Where a load error is: the source lines the engine named, or nothing.
fn lines_text(lines: &[u32]) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let numbers: Vec<String> = lines.iter().map(u32::to_string).collect();
    format!("lines {}", numbers.join(", "))
}

/// True when the name ends in `.py` in any case. Only the user's Script tab reads or
/// writes such files, so a run must not read, write or include one.
pub(crate) fn is_python_path(path: &Path) -> bool {
    path.to_string_lossy()
        .trim_end_matches(std::path::MAIN_SEPARATOR)
        .to_ascii_lowercase()
        .ends_with(".py")
}

/// An output is clean inside the check folder, or inside the workspace but not
/// under the reserved folder that agent file actions refuse. A `.py` output is
/// never clean, in any folder.
fn output_is_clean(path: &str, scope: &CheckScope) -> bool {
    if is_python_path(Path::new(path)) {
        return false;
    }
    inside(path, &[&scope.out_dir])
        || (inside(path, &[&scope.workspace]) && !inside(path, &[&scope.reserved]))
}

#[cfg(test)]
impl CheckScope {
    /// A scope with no folders or inputs, for tests of outcomes that list no files.
    pub(crate) fn empty() -> Self {
        Self {
            workspace: PathBuf::new(),
            out_dir: PathBuf::new(),
            reserved: PathBuf::new(),
            inputs: Vec::new(),
        }
    }
}

fn finding(kind: &str, name: impl Into<String>, location: impl Into<String>) -> RunFinding {
    RunFinding {
        kind: clip(kind),
        name: clip(&name.into()),
        location: clip(&location.into()),
    }
}

fn cap(findings: Vec<RunFinding>) -> Vec<RunFinding> {
    let total = findings.len();
    let mut kept: Vec<RunFinding> = findings.into_iter().take(MAX_FINDINGS).collect();
    if total > MAX_FINDINGS {
        kept.push(finding(
            "more",
            format!("{} more findings", total - MAX_FINDINGS),
            "",
        ));
    }
    kept
}

fn clip(text: &str) -> String {
    text.chars().take(MAX_FINDING_CHARS).collect()
}
