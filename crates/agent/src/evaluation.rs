//! Scripted agent evaluation tasks and action-backed result checks.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use app_core::actions::ActionSession;
use app_core::permissions::{PermissionMode, RiskClass};
use providers::{Message, Provider};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::evaluation_checks;
use crate::evaluation_run::{ApprovalContext, WindDownGuard, run_with_approvals, wind_down};
use crate::{
    ActionTools, ApprovalDesk, DEFAULT_SYSTEM_PROMPT, EndReason, SessionConfig, StopHandle,
};

#[cfg(test)]
mod tests;

static WORKSPACE_ID: AtomicU64 = AtomicU64::new(0);

/// The folder the app keeps for itself. A task may not write into it, in any
/// part of its path and in any letter case.
const RESERVED_FOLDER: &str = ".gmat-rebuild";
/// Wall-clock limit a task gets when it sets none, in seconds.
const DEFAULT_WALL_SECONDS: u64 = 30 * 60;
/// Largest wall-clock limit a task may set, in seconds.
const MAX_WALL_SECONDS: u64 = 2 * 60 * 60;
/// Largest turn limit a task may set.
const MAX_TURNS: usize = 200;
/// Largest token limit a task may set.
const MAX_TOKENS: u64 = 5_000_000;

/// One file copied into a fresh evaluation workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartingFile {
    pub path: String,
    pub content: String,
}

/// A result check made from action output, never from the model's final text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum CheckDefinition {
    RunCompleted,
    EverySolverConverged,
    NamedValueWithinTolerance {
        output_path: String,
        name: String,
        expected: f64,
        tolerance: f64,
    },
}

fn default_wall_seconds() -> u64 {
    DEFAULT_WALL_SECONDS
}

/// The complete input for one tutorial evaluation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskDefinition {
    pub name: String,
    pub goal: String,
    pub starting_files: Vec<StartingFile>,
    pub permission_mode: PermissionMode,
    pub max_turns: usize,
    pub max_tokens: u64,
    /// Wall-clock limit for the whole evaluation, in seconds. Defaults to 30
    /// minutes and may not exceed 2 hours.
    #[serde(default = "default_wall_seconds")]
    pub max_wall_seconds: u64,
    pub checks: Vec<CheckDefinition>,
}

impl TaskDefinition {
    /// Reads a JSON task definition without running it.
    pub fn from_json(text: &str) -> Result<Self, EvaluationError> {
        serde_json::from_str(text).map_err(|source| EvaluationError::Definition { source })
    }

    /// Loads a JSON task definition from disk.
    pub fn load(path: &Path) -> Result<Self, EvaluationError> {
        let text = fs::read_to_string(path).map_err(|source| EvaluationError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Self::from_json(&text)
    }

    fn validate(&self) -> Result<(), EvaluationError> {
        if self.name.trim().is_empty() || self.goal.trim().is_empty() {
            return Err(invalid("name and goal must not be empty"));
        }
        self.validate_limits()?;
        for file in &self.starting_files {
            validate_relative_path(&file.path)?;
        }
        for check in &self.checks {
            if let CheckDefinition::NamedValueWithinTolerance { tolerance, .. } = check
                && (!tolerance.is_finite() || *tolerance < 0.0)
            {
                return Err(invalid("value tolerance must be finite and non-negative"));
            }
        }
        Ok(())
    }

    fn validate_limits(&self) -> Result<(), EvaluationError> {
        // Ask requests every edit; read-only requests nothing that writes. Auto
        // would run edits without a request, so the report's list would be partial.
        // Plan waits for a user's approval that no evaluation can give.
        if !matches!(
            self.permission_mode,
            PermissionMode::Ask | PermissionMode::ReadOnly
        ) {
            return Err(invalid(
                "permission mode must be ask or read-only; auto runs edits without a request, \
                 and plan waits for a user's approval",
            ));
        }
        if self.max_turns == 0 || self.max_turns > MAX_TURNS {
            return Err(invalid(format!("turn limit must be from 1 to {MAX_TURNS}")));
        }
        if self.max_tokens == 0 || self.max_tokens > MAX_TOKENS {
            return Err(invalid(format!(
                "token limit must be from 1 to {MAX_TOKENS}"
            )));
        }
        if self.max_wall_seconds == 0 || self.max_wall_seconds > MAX_WALL_SECONDS {
            return Err(invalid(format!(
                "time limit must be from 1 to {MAX_WALL_SECONDS} seconds"
            )));
        }
        Ok(())
    }
}

/// A workspace populated by [`prepare_workspace`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluationWorkspace {
    path: PathBuf,
}

impl EvaluationWorkspace {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Makes a unique workspace and writes the task's starting files into it.
pub fn prepare_workspace(
    parent: &Path,
    task: &TaskDefinition,
) -> Result<EvaluationWorkspace, EvaluationError> {
    task.validate()?;
    fs::create_dir_all(parent).map_err(|source| EvaluationError::Io {
        path: parent.to_path_buf(),
        source,
    })?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let id = WORKSPACE_ID.fetch_add(1, Ordering::Relaxed);
    let path = parent.join(format!("gmat-eval-{}-{now}-{id}", std::process::id()));
    fs::create_dir(&path).map_err(|source| EvaluationError::Io {
        path: path.clone(),
        source,
    })?;
    for file in &task.starting_files {
        let target = path.join(&file.path);
        if let Some(folder) = target.parent() {
            fs::create_dir_all(folder).map_err(|source| EvaluationError::Io {
                path: folder.to_path_buf(),
                source,
            })?;
        }
        fs::write(&target, &file.content).map_err(|source| EvaluationError::Io {
            path: target,
            source,
        })?;
    }
    Ok(EvaluationWorkspace { path })
}

/// One approval observed while the fixed evaluation policy ran.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalRecord {
    pub request_id: String,
    pub action: String,
    /// The risk class of the request. `None` when the id was not a pending
    /// request, so there was no risk to read.
    pub risk: Option<RiskClass>,
    pub decision: String,
}

/// The result of one check.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckReport {
    pub check: String,
    pub passed: bool,
    pub failure: Option<String>,
}

/// The result of one task run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskReport {
    pub model: String,
    pub name: String,
    pub passed: bool,
    pub checks: Vec<CheckReport>,
    pub turns: usize,
    pub tokens: u64,
    pub approvals: Vec<ApprovalRecord>,
}

impl TaskReport {
    pub fn failed_check(&self) -> Option<&CheckReport> {
        self.checks.iter().find(|check| !check.passed)
    }
}

/// A report suitable for the evaluation summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvaluationReport {
    pub model: String,
    pub tasks: Vec<TaskReport>,
}

impl EvaluationReport {
    pub fn single(model: impl Into<String>, task: TaskReport) -> Self {
        Self {
            model: model.into(),
            tasks: vec![task],
        }
    }

    pub fn passed(&self) -> bool {
        self.tasks.iter().all(|task| task.passed)
    }

    pub fn summary(&self) -> String {
        let mut text = format!("model: {}\n", self.model);
        for task in &self.tasks {
            text.push_str(&format!(
                "task: {} {} turns={} tokens={}\n",
                task.name,
                if task.passed { "pass" } else { "fail" },
                task.turns,
                task.tokens
            ));
            if let Some(check) = task.failed_check() {
                push_failed_check(&mut text, check);
            }
        }
        text
    }
}

fn push_failed_check(text: &mut String, check: &CheckReport) {
    text.push_str(&format!("failed check: {}\n", check.check));
    if let Some(failure) = &check.failure {
        text.push_str(&format!("reason: {failure}\n"));
    }
}

#[derive(Debug, Error)]
pub enum EvaluationError {
    #[error("invalid task definition: {message}")]
    InvalidTask { message: String },
    #[error("could not read task definition: {source}")]
    Definition { source: serde_json::Error },
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("action check failed: {message}")]
    Action { message: String },
    #[error("approval handling failed: {message}")]
    Approval { message: String },
}

pub(crate) fn invalid(message: impl Into<String>) -> EvaluationError {
    EvaluationError::InvalidTask {
        message: message.into(),
    }
}

/// Runs one task with the app action layer and the fixed evaluation policy.
/// Clean `edit` requests are approved. `external` and `forbidden` requests are
/// refused, including a run whose pre-run check found an external effect.
/// Whatever the outcome, the session is stopped and every run the agent started
/// is stopped before this returns.
pub async fn evaluate_task<P: Provider>(
    provider: &P,
    session: Arc<ActionSession>,
    task: &TaskDefinition,
    model: &str,
) -> Result<TaskReport, EvaluationError> {
    task.validate()?;
    set_task_mode(&session, task)?;

    let desk = ApprovalDesk::new();
    let stop = StopHandle::new();
    let tools = Arc::new(ActionTools::new(
        session.agent_handle(),
        desk.clone(),
        stop.clone(),
    ));
    let mut guard = WindDownGuard::new(
        Arc::clone(&session),
        desk.clone(),
        stop.clone(),
        Arc::clone(&tools),
    );
    let messages = vec![
        Message::System(DEFAULT_SYSTEM_PROMPT.to_string()),
        Message::User(task.goal.clone()),
    ];
    let config = task_session_config(task);
    let context = ApprovalContext {
        tools: &tools,
        session: Arc::clone(&session),
        desk: desk.clone(),
        stop: stop.clone(),
    };
    let mut approvals = Vec::new();
    let outcome =
        match run_with_approvals(provider, context, messages, &config, &mut approvals).await {
            Ok(outcome) => outcome,
            Err(error) => {
                guard.disarm();
                wind_down(Arc::clone(&session), desk, stop, tools.started_runs()).await;
                return Err(error);
            }
        };

    // The last run the action layer started, not a run id from the model's text.
    let run_ids = tools.started_runs();
    let checks = run_checks(task, &tools, &run_ids, &outcome.reason).await;
    guard.disarm();
    wind_down(Arc::clone(&session), desk, stop, run_ids).await;
    let passed = checks.iter().all(|check| check.passed);
    Ok(TaskReport {
        model: model.to_string(),
        name: task.name.clone(),
        passed,
        checks,
        turns: outcome.turns,
        tokens: outcome.tokens,
        approvals,
    })
}

/// Sets the permission mode the task asks for.
fn set_task_mode(session: &ActionSession, task: &TaskDefinition) -> Result<(), EvaluationError> {
    session
        .set_mode(task.permission_mode)
        .map_err(|error| EvaluationError::Approval {
            message: error.to_string(),
        })
}

/// The session limits a task sets: turns, tokens, wall time and tool calls.
fn task_session_config(task: &TaskDefinition) -> SessionConfig {
    SessionConfig {
        max_turns: task.max_turns,
        max_total_tokens: Some(task.max_tokens),
        max_wall_time: Some(Duration::from_secs(task.max_wall_seconds)),
        max_tool_calls: task.max_turns.saturating_mul(10).max(1),
        ..SessionConfig::default()
    }
}

/// The session check first, then one report per task check.
async fn run_checks(
    task: &TaskDefinition,
    tools: &ActionTools,
    run_ids: &[String],
    reason: &EndReason,
) -> Vec<CheckReport> {
    let mut checks = vec![session_check(reason)];
    for check in &task.checks {
        let run_id = run_ids.last().map(String::as_str);
        checks.push(evaluation_checks::run_check(check, tools, run_id).await);
    }
    checks
}

/// The session must end by the model's own reply, not by a limit or a stop.
fn session_check(reason: &EndReason) -> CheckReport {
    let passed = *reason == EndReason::Done;
    CheckReport {
        check: "session-completed".to_string(),
        passed,
        failure: (!passed).then(|| reason.to_string()),
    }
}

/// A starting path must be a plain relative path. Every part is checked, not
/// only the first, so `a/./b`, `./x` and a reserved folder anywhere are refused.
pub(crate) fn validate_relative_path(path: &str) -> Result<(), EvaluationError> {
    let refused = || {
        invalid(format!(
            "starting file path is not a safe relative path: {path}"
        ))
    };
    if path.trim().is_empty() {
        return Err(refused());
    }
    let rooted = Path::new(path)
        .components()
        .any(|component| matches!(component, Component::Prefix(_) | Component::RootDir));
    let unsafe_part = path
        .split(['/', '\\'])
        .any(|part| part == "." || part == ".." || part.eq_ignore_ascii_case(RESERVED_FOLDER));
    if rooted || unsafe_part {
        return Err(refused());
    }
    Ok(())
}
