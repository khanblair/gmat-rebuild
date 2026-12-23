//! A fake run host that answers command summary requests, and helpers to drive it through the
//! action session.
//!
//! Each test binary uses only some of these helpers, so unused ones are allowed.
#![allow(dead_code)]

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use app_core::actions::{
    ActionError, ActionHandle, ActionOutput, ActionSession, CallOutcome, MINIMAL_MISSION_SCRIPT,
};
use app_core::audit::{AuditLog, RotationConfig};
use app_core::run_registry::{LaunchedRun, RunControl, RunLaunchError, RunLauncher};
use engine_client::{CommandSummaries, LaunchConfig, RunEnd, RunEvent, SummaryError};
use engine_protocol::{CommandSummaryFrame, CommandSummaryRequest, EndStatus};
use futures::SinkExt;
use futures::channel::mpsc::{self, Sender};
use serde_json::{Value, json};

static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

pub struct TestEnv {
    root: PathBuf,
    pub workspace: PathBuf,
    audit_path: PathBuf,
}

impl TestEnv {
    pub fn new(label: &str) -> Self {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "gmat-rebuild-command-summary-{label}-{}-{id}",
            std::process::id()
        ));
        let workspace = root.join("workspace");
        fs::create_dir_all(&workspace).expect("create workspace");
        fs::write(workspace.join("m.script"), MINIMAL_MISSION_SCRIPT).expect("write mission");
        let audit_path = root.join("audit.jsonl");
        Self {
            root,
            workspace,
            audit_path,
        }
    }

    fn audit(&self) -> Arc<AuditLog> {
        Arc::new(AuditLog::open(&self.audit_path, RotationConfig::default()).expect("audit"))
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// What the fake host answers to a summary request.
#[derive(Clone)]
pub enum Answer {
    Commands(Vec<CommandSummaryFrame>),
    Refused(String),
    /// The host closed the socket during the request, as the engine client reports it.
    Closed,
}

/// The test's handles on one launched fake host.
#[derive(Clone)]
pub struct HostRecord {
    sender: Sender<RunEvent>,
    pub answer: Arc<Mutex<Answer>>,
    /// The coordinate system of each request the host received.
    pub requests: Arc<Mutex<Vec<String>>>,
    /// Set when the host handle is dropped, which closes the host.
    pub dropped: Arc<AtomicBool>,
}

#[derive(Clone, Default)]
pub struct FakeLauncher {
    hosts: Arc<Mutex<Vec<HostRecord>>>,
}

pub struct FakeControl {
    answer: Arc<Mutex<Answer>>,
    requests: Arc<Mutex<Vec<String>>>,
    dropped: Arc<AtomicBool>,
}

impl Drop for FakeControl {
    fn drop(&mut self) {
        self.dropped.store(true, Ordering::SeqCst);
    }
}

impl RunControl for FakeControl {
    fn start(&self) -> Result<(), RunLaunchError> {
        Ok(())
    }

    fn stop(&self) -> Result<(), RunLaunchError> {
        Ok(())
    }

    fn command_summaries(
        &self,
        request: &CommandSummaryRequest,
        _timeout: Duration,
    ) -> Result<CommandSummaries, SummaryError> {
        self.requests
            .lock()
            .unwrap()
            .push(request.coordinate_system.clone());
        match self.answer.lock().unwrap().clone() {
            Answer::Refused(message) => Err(SummaryError::Refused { message }),
            Answer::Closed => Err(SummaryError::HostFailed {
                reason: "host closed the socket before sending end".to_owned(),
            }),
            Answer::Commands(commands) => Ok(CommandSummaries {
                command_count: commands.len(),
                commands,
                commands_truncated: false,
            }),
        }
    }
}

impl RunLauncher for FakeLauncher {
    fn launch(&self, _config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError> {
        let (sender, receiver) = mpsc::channel(16);
        let record = HostRecord {
            sender,
            answer: Arc::new(Mutex::new(Answer::Commands(sample_commands()))),
            requests: Arc::new(Mutex::new(Vec::new())),
            dropped: Arc::new(AtomicBool::new(false)),
        };
        let control = FakeControl {
            answer: Arc::clone(&record.answer),
            requests: Arc::clone(&record.requests),
            dropped: Arc::clone(&record.dropped),
        };
        self.hosts.lock().unwrap().push(record);
        Ok(LaunchedRun {
            control: Box::new(control),
            events: receiver,
        })
    }
}

pub fn sample_commands() -> Vec<CommandSummaryFrame> {
    vec![
        command(0, "NoOp", "NoOp summary"),
        command(1, "Propagate", "Sat.EarthMJ2000Eq.X = 7000 km"),
        command(2, "Propagate", "Sat.EarthMJ2000Eq.X = 7100 km"),
    ]
}

pub fn command(index: usize, command_type: &str, summary: &str) -> CommandSummaryFrame {
    CommandSummaryFrame {
        index,
        command_type: command_type.to_owned(),
        summary: summary.to_owned(),
        summary_truncated: false,
    }
}

pub fn session(env: &TestEnv, launcher: &FakeLauncher) -> ActionSession {
    ActionSession::new(&env.workspace, env.audit())
        .expect("session")
        .with_engine_paths("host", "engine")
        .with_run_checker(Arc::new(app_core::run_check::CleanChecker))
        .with_run_launcher(Arc::new(launcher.clone()))
}

/// Requests a run start, approves it, and returns the run id.
pub fn start_run(session: &ActionSession, agent: &ActionHandle) -> String {
    let request = match agent
        .call("run.start", json!({ "path": "m.script" }))
        .expect("start call")
    {
        CallOutcome::Pending { request } => request.id,
        other => panic!("expected pending, got {other:?}"),
    };
    match session.approve(&request).expect("approve start") {
        ActionOutput::RunStart { run_id } => run_id,
        other => panic!("expected run start, got {other:?}"),
    }
}

/// Ends the host's run with a completed status, then waits until the run is not live.
pub fn end_run(launcher: &FakeLauncher, host: usize, agent: &ActionHandle, run_id: &str) {
    let mut sender = launcher.hosts.lock().unwrap()[host].sender.clone();
    futures::executor::block_on(sender.send(RunEvent::Ended(RunEnd {
        status: EndStatus::Completed,
        engine_status: Some(1),
        plot_points_dropped: 0,
        reason: None,
    })))
    .expect("send end");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !matches!(
        agent.run_status_quiet(run_id),
        Ok(ActionOutput::RunStatus { live: false, .. })
    ) {
        assert!(Instant::now() < deadline, "run stayed live");
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub fn host(launcher: &FakeLauncher, index: usize) -> HostRecord {
    launcher.hosts.lock().unwrap()[index].clone()
}

/// Waits until the fake host reports it was closed. Closing can happen on the follow thread.
pub fn wait_for_close(flag: &AtomicBool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !flag.load(Ordering::SeqCst) {
        assert!(Instant::now() < deadline, "host was not closed");
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub fn summary_call(agent: &ActionHandle, args: Value) -> Result<ActionOutput, ActionError> {
    match agent.call("results.command_summary", args)? {
        CallOutcome::Completed { output } => Ok(output),
        other => panic!("expected a completed call, got {other:?}"),
    }
}
