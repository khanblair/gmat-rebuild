//! Scripted agent evaluation tasks and action-backed result checks.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use app_core::actions::{ActionError, ActionSession};
use app_core::permissions::{PermissionMode, RiskClass};
use providers::{Message, Provider};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::mpsc;

use crate::evaluation_checks;
use crate::{
    ApprovalDesk, DEFAULT_SYSTEM_PROMPT, EndReason, SessionConfig, SessionEvent, SessionLink,
    StopHandle, run_session,
};

static WORKSPACE_ID: AtomicU64 = AtomicU64::new(0);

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

/// The complete input for one tutorial evaluation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskDefinition {
    pub name: String,
    pub goal: String,
    pub starting_files: Vec<StartingFile>,
    pub permission_mode: PermissionMode,
    pub max_turns: usize,
    pub max_tokens: u64,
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
            return Err(EvaluationError::InvalidTask {
                message: "name and goal must not be empty".to_string(),
            });
        }
        if self.max_turns == 0 || self.max_tokens == 0 {
            return Err(EvaluationError::InvalidTask {
                message: "turn and token limits must be greater than zero".to_string(),
            });
        }
        for file in &self.starting_files {
            validate_relative_path(&file.path)?;
        }
        for check in &self.checks {
            if let CheckDefinition::NamedValueWithinTolerance { tolerance, .. } = check
                && (!tolerance.is_finite() || *tolerance < 0.0)
            {
                return Err(EvaluationError::InvalidTask {
                    message: "value tolerance must be finite and non-negative".to_string(),
                });
            }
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
    pub risk: RiskClass,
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

/// Runs one task with the app action layer and the fixed evaluation policy.
/// Clean `edit` requests are approved. `external` and `forbidden` requests are
/// refused, including a run whose pre-run check found an external effect.
pub async fn evaluate_task<P: Provider>(
    provider: &P,
    session: Arc<ActionSession>,
    task: &TaskDefinition,
    model: &str,
) -> Result<TaskReport, EvaluationError> {
    task.validate()?;
    session
        .set_mode(task.permission_mode)
        .map_err(|error| EvaluationError::Approval {
            message: error.to_string(),
        })?;

    let desk = ApprovalDesk::new();
    let stop = StopHandle::new();
    let tools = crate::ActionTools::new(session.agent_handle(), desk.clone(), stop.clone());
    let messages = vec![
        Message::System(DEFAULT_SYSTEM_PROMPT.to_string()),
        Message::User(task.goal.clone()),
    ];
    let config = SessionConfig {
        max_turns: task.max_turns,
        max_total_tokens: Some(task.max_tokens),
        max_wall_time: None,
        max_tool_calls: task.max_turns.saturating_mul(10).max(1),
        ..SessionConfig::default()
    };
    let context = ApprovalContext {
        tools: &tools,
        session,
        desk,
        stop,
    };
    let (outcome, approvals) = run_with_approvals(provider, context, messages, &config).await?;

    // The last run the action layer started, not a run id from the model's text.
    let run_id = tools.started_runs().last().cloned();
    let mut checks = vec![session_check(&outcome.reason)];
    for check in &task.checks {
        checks.push(evaluation_checks::run_check(check, &tools, run_id.as_deref()).await);
    }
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

/// The session must end by the model's own reply, not by a limit or a stop.
fn session_check(reason: &EndReason) -> CheckReport {
    let passed = *reason == EndReason::Done;
    CheckReport {
        check: "session-completed".to_string(),
        passed,
        failure: (!passed).then(|| reason.to_string()),
    }
}

/// What the approval loop needs besides the provider, the messages and the config.
struct ApprovalContext<'a> {
    tools: &'a crate::ActionTools,
    session: Arc<ActionSession>,
    desk: ApprovalDesk,
    stop: StopHandle,
}

async fn run_with_approvals<P: Provider>(
    provider: &P,
    context: ApprovalContext<'_>,
    messages: Vec<Message>,
    config: &SessionConfig,
) -> Result<(crate::SessionOutcome, Vec<ApprovalRecord>), EvaluationError> {
    let ApprovalContext {
        tools,
        session,
        desk,
        stop,
    } = context;
    let (events, mut receiver) = mpsc::unbounded_channel();
    let link = SessionLink { events, stop };
    let run = run_session(provider, tools, messages, config, &link);
    tokio::pin!(run);
    let mut approvals = Vec::new();
    loop {
        tokio::select! {
            outcome = &mut run => return Ok((outcome, approvals)),
            event = receiver.recv() => match event {
                Some(SessionEvent::ApprovalNeeded { request_id, .. }) => {
                    handle_approval(&session, &desk, &request_id, &mut approvals).await?;
                }
                Some(_) => {}
                None => return Err(EvaluationError::Approval {
                    message: "agent event channel closed before the session ended".to_string(),
                }),
            },
        }
    }
}

async fn handle_approval(
    session: &Arc<ActionSession>,
    desk: &ApprovalDesk,
    request_id: &str,
    records: &mut Vec<ApprovalRecord>,
) -> Result<(), EvaluationError> {
    let request = session
        .pending_requests()
        .map_err(|error| EvaluationError::Approval {
            message: error.to_string(),
        })?
        .into_iter()
        .find(|request| request.id == request_id)
        .ok_or_else(|| EvaluationError::Approval {
            message: format!("pending request {request_id} was not found"),
        })?;
    let allowed = matches!(request.risk, RiskClass::Read | RiskClass::Edit);
    records.push(ApprovalRecord {
        request_id: request.id.clone(),
        action: request.action.clone(),
        risk: request.risk,
        decision: if allowed { "approved" } else { "refused" }.to_string(),
    });
    if !allowed {
        session
            .reject(request_id)
            .map_err(|error| EvaluationError::Approval {
                message: error.to_string(),
            })?;
        let _ = desk.reject(request_id);
        return Ok(());
    }
    let decider = Arc::clone(session);
    let id = request_id.to_string();
    let action: crate::ApprovedAction = Box::pin(async move {
        tokio::task::spawn_blocking(move || decider.approve(&id))
            .await
            .map_err(|_| ActionError::LockPoisoned)
            .and_then(|result| result)
    });
    if !desk.approve(request_id, action) {
        return Err(EvaluationError::Approval {
            message: format!("approval request {request_id} was no longer waiting"),
        });
    }
    Ok(())
}

fn validate_relative_path(path: &str) -> Result<(), EvaluationError> {
    let path_ref = Path::new(path);
    if path.trim().is_empty()
        || path_ref.components().any(|component| {
            matches!(
                component,
                Component::Prefix(_) | Component::RootDir | Component::ParentDir
            )
        })
        || path_ref.components().next().is_some_and(
            |component| matches!(component, Component::Normal(name) if name == ".gmat-rebuild"),
        )
    {
        return Err(EvaluationError::InvalidTask {
            message: format!("starting file path is not a safe relative path: {path}"),
        });
    }
    Ok(())
}
