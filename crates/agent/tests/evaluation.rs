//! Evaluation harness tests. The model is a scripted fake provider and no engine
//! runs: the run launcher is a fake that the test ends by hand.

mod scripted;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agent::{EvaluationError, TaskDefinition, TaskReport, evaluate_task, prepare_workspace};
use app_core::actions::ActionSession;
use app_core::audit::{AuditLog, RotationConfig};
use app_core::run_check::RunChecker;
use app_core::run_registry::{LaunchedRun, RunControl, RunLaunchError, RunLauncher};
use engine_client::{CheckError, LaunchConfig, RunEnd, RunEvent};
use engine_protocol::{CheckCall, CheckResultFrame, CheckTruncated, EndStatus};
use futures::SinkExt;
use futures::channel::mpsc::{self, Sender};
use providers::{Reply, ToolCall};
use scripted::{Script, Scripted, text_reply};
use serde_json::{Value, json};

static ROOT_ID: AtomicU64 = AtomicU64::new(0);

/// A fresh folder for one test, removed when the test ends.
struct TestRoot {
    path: PathBuf,
}

impl TestRoot {
    fn new(label: &str) -> Self {
        let id = ROOT_ID.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!(
            "gmat-eval-test-{label}-{}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create test root");
        Self { path }
    }
}

impl Drop for TestRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Keeps the event sender of each launched run, so a test can end it.
#[derive(Default)]
struct FakeLauncher {
    senders: Arc<Mutex<Vec<Sender<RunEvent>>>>,
    /// Counts the stop requests the launched runs receive.
    stops: Arc<AtomicUsize>,
}

/// Stopping the fake run ends its event stream, as killing the engine does, so
/// the app's follower for the run finishes.
struct FakeControl {
    stops: Arc<AtomicUsize>,
    events: Sender<RunEvent>,
}

impl RunControl for FakeControl {
    fn start(&self) -> Result<(), RunLaunchError> {
        Ok(())
    }

    fn stop(&self) -> Result<(), RunLaunchError> {
        self.stops.fetch_add(1, Ordering::SeqCst);
        let mut events = self.events.clone();
        let _ = events.try_send(RunEvent::Ended(RunEnd {
            status: EndStatus::Stopped,
            engine_status: None,
            plot_points_dropped: 0,
            reason: None,
        }));
        Ok(())
    }
}

impl RunLauncher for FakeLauncher {
    fn launch(&self, _config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError> {
        let (sender, receiver) = mpsc::channel(16);
        let control = FakeControl {
            stops: Arc::clone(&self.stops),
            events: sender.clone(),
        };
        self.senders.lock().unwrap().push(sender);
        Ok(LaunchedRun {
            control: Box::new(control),
            events: receiver,
        })
    }
}

/// Waits for the first launch, then ends it as a completed run.
async fn end_first_run(senders: Arc<Mutex<Vec<Sender<RunEvent>>>>) {
    for _ in 0..2000 {
        let first = senders.lock().unwrap().first().cloned();
        if let Some(mut sender) = first {
            sender
                .send(RunEvent::Ended(RunEnd {
                    status: EndStatus::Completed,
                    engine_status: Some(1),
                    plot_points_dropped: 0,
                    reason: None,
                }))
                .await
                .expect("send end");
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("the mission run was never launched");
}

/// A checker that reports one Python call, which makes a run start `external`.
struct ExternalChecker;

impl RunChecker for ExternalChecker {
    fn check(
        &self,
        _config: LaunchConfig,
        _time_limit: Duration,
    ) -> Result<CheckResultFrame, CheckError> {
        Ok(CheckResultFrame {
            python_calls: vec![CheckCall {
                kind: "python".to_string(),
                name: "os.system".to_string(),
                location: "mission.script:1".to_string(),
            }],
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

fn call_reply(name: &str, arguments: Value) -> Reply {
    Reply {
        text: String::new(),
        tool_calls: vec![ToolCall {
            id: format!("call-{name}"),
            name: name.to_string(),
            arguments,
        }],
        stop_reason: Some("tool_use".to_string()),
        provider_data: None,
        usage: None,
    }
}

fn make_task(checks: Value, max_turns: usize) -> TaskDefinition {
    TaskDefinition::from_json(
        &json!({
            "name": "test-mission",
            "goal": "Run the test mission and report its result.",
            "starting_files": [
                { "path": "mission.script", "content": "Create Spacecraft Sat;\nBeginMissionSequence;\n" }
            ],
            "permission_mode": "ask",
            "max_turns": max_turns,
            "max_tokens": 60000,
            "checks": checks
        })
        .to_string(),
    )
    .expect("test task parses")
}

/// Builds the workspace and the action session the way the app does.
fn session_for(
    root: &TestRoot,
    task: &TaskDefinition,
    launcher: &FakeLauncher,
    checker: Arc<dyn RunChecker>,
) -> Arc<ActionSession> {
    let workspace = prepare_workspace(&root.path.join("work"), task).expect("workspace");
    let audit = Arc::new(
        AuditLog::open(root.path.join("audit.jsonl"), RotationConfig::default()).expect("audit"),
    );
    let session = ActionSession::new(workspace.path(), audit)
        .expect("session")
        .with_engine_paths("host", "engine")
        .with_run_checker(checker)
        .with_run_launcher(Arc::new(FakeLauncher {
            senders: Arc::clone(&launcher.senders),
            stops: Arc::clone(&launcher.stops),
        }));
    Arc::new(session)
}

fn failed(report: &TaskReport, check: &str) -> bool {
    report
        .checks
        .iter()
        .any(|item| item.check == check && !item.passed)
}

#[tokio::test]
async fn completed_run_passes_run_completed_check() {
    let root = TestRoot::new("pass");
    let task = make_task(json!([{ "type": "run-completed" }]), 6);
    let launcher = FakeLauncher::default();
    let session = session_for(
        &root,
        &task,
        &launcher,
        Arc::new(app_core::run_check::CleanChecker),
    );
    let provider = Scripted::new(vec![
        Script::reply(
            &[],
            call_reply("run_start", json!({ "path": "mission.script" })),
        ),
        Script::reply(&[], text_reply("The run finished.")),
    ]);

    let ender = tokio::spawn(end_first_run(Arc::clone(&launcher.senders)));
    let report = evaluate_task(&provider, session, &task, "scripted-model")
        .await
        .expect("evaluation runs");
    ender.await.expect("ender joins");

    assert!(report.passed, "summary:\n{}", report_summary(&report));
    assert_eq!(report.turns, 2);
    assert_eq!(report.approvals.len(), 1);
    assert_eq!(report.approvals[0].decision, "approved");
}

#[tokio::test]
async fn unmet_solver_check_fails_with_its_name() {
    let root = TestRoot::new("fail");
    let task = make_task(
        json!([{ "type": "run-completed" }, { "type": "every-solver-converged" }]),
        6,
    );
    let launcher = FakeLauncher::default();
    let session = session_for(
        &root,
        &task,
        &launcher,
        Arc::new(app_core::run_check::CleanChecker),
    );
    let provider = Scripted::new(vec![
        Script::reply(
            &[],
            call_reply("run_start", json!({ "path": "mission.script" })),
        ),
        Script::reply(&[], text_reply("The solver converged.")),
    ]);

    let ender = tokio::spawn(end_first_run(Arc::clone(&launcher.senders)));
    let report = evaluate_task(&provider, session, &task, "scripted-model")
        .await
        .expect("evaluation runs");
    ender.await.expect("ender joins");

    assert!(!report.passed);
    assert!(failed(&report, "every-solver-converged"));
    let check = report.failed_check().expect("a failed check");
    assert_eq!(check.check, "every-solver-converged");
    assert!(
        check
            .failure
            .as_deref()
            .unwrap_or("")
            .contains("no solver results"),
        "failure: {:?}",
        check.failure
    );
}

#[tokio::test]
async fn turn_limit_ends_the_session_and_fails_the_task() {
    let root = TestRoot::new("turns");
    let task = make_task(json!([{ "type": "run-completed" }]), 2);
    let launcher = FakeLauncher::default();
    let session = session_for(
        &root,
        &task,
        &launcher,
        Arc::new(app_core::run_check::CleanChecker),
    );
    let provider = Scripted::new(vec![
        Script::reply(&[], call_reply("run_list", json!({}))),
        Script::reply(&[], call_reply("run_list", json!({}))),
    ]);

    let report = evaluate_task(&provider, session, &task, "scripted-model")
        .await
        .expect("evaluation runs");

    assert!(!report.passed);
    assert_eq!(report.turns, 2);
    let first = &report.checks[0];
    assert_eq!(first.check, "session-completed");
    assert!(!first.passed);
    assert!(
        first
            .failure
            .as_deref()
            .unwrap_or("")
            .contains("turn limit reached (2)"),
        "failure: {:?}",
        first.failure
    );
}

#[tokio::test]
async fn external_request_is_refused_and_no_run_starts() {
    let root = TestRoot::new("refuse");
    let task = make_task(json!([{ "type": "run-completed" }]), 6);
    let launcher = FakeLauncher::default();
    let session = session_for(&root, &task, &launcher, Arc::new(ExternalChecker));
    let provider = Scripted::new(vec![
        Script::reply(
            &[],
            call_reply("run_start", json!({ "path": "mission.script" })),
        ),
        Script::reply(&[], text_reply("I could not start the run.")),
    ]);

    let report = evaluate_task(&provider, session, &task, "scripted-model")
        .await
        .expect("evaluation runs");

    assert!(!report.passed);
    assert_eq!(report.approvals.len(), 1);
    assert_eq!(
        report.approvals[0].risk,
        Some(app_core::permissions::RiskClass::External)
    );
    assert_eq!(report.approvals[0].decision, "refused");
    assert!(
        launcher.senders.lock().unwrap().is_empty(),
        "no run may launch"
    );
    assert!(failed(&report, "run-completed"));
}

#[tokio::test]
async fn time_limit_ends_the_session_and_stops_the_run_the_agent_started() {
    let root = TestRoot::new("time");
    let mut task = make_task(json!([{ "type": "run-completed" }]), 6);
    task.max_wall_seconds = 1;
    let launcher = FakeLauncher::default();
    let session = session_for(
        &root,
        &task,
        &launcher,
        Arc::new(app_core::run_check::CleanChecker),
    );
    // The run is never ended, so the agent's start waits until the time limit.
    let provider = Scripted::new(vec![Script::reply(
        &[],
        call_reply("run_start", json!({ "path": "mission.script" })),
    )]);

    let report = evaluate_task(&provider, session, &task, "scripted-model")
        .await
        .expect("evaluation runs");

    assert!(!report.passed);
    let first = &report.checks[0];
    assert_eq!(first.check, "session-completed");
    let failure = first.failure.as_deref().unwrap_or("");
    assert!(failure.contains("time limit reached"), "failure: {failure}");
    assert!(
        launcher.stops.load(Ordering::SeqCst) >= 1,
        "the run the agent started must be stopped when the evaluation ends"
    );
}

#[test]
fn unsafe_starting_file_path_is_rejected() {
    let root = TestRoot::new("path");
    let mut task = make_task(json!([]), 2);
    task.starting_files[0].path = "../escape.script".to_string();
    let err = prepare_workspace(&root.path.join("work"), &task).expect_err("path must be refused");
    assert!(matches!(err, EvaluationError::InvalidTask { .. }));
}

#[test]
fn example_task_definitions_parse() {
    for name in ["hohmann-transfer.json", "simple-orbit-transfer.json"] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/eval")
            .join(name);
        let task = TaskDefinition::load(&path).expect("example task loads");
        assert!(!task.checks.is_empty(), "{name} has checks");
    }
}

fn report_summary(report: &TaskReport) -> String {
    let mut text = String::new();
    for check in &report.checks {
        text.push_str(&format!(
            "{} passed={} {:?}\n",
            check.check, check.passed, check.failure
        ));
    }
    text
}
