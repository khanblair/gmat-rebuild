//! Audit lines and checks of run actions, with fake launchers (no engine).

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use app_core::actions::{
    ActionError, ActionOutput, ActionSession, CallOutcome, MINIMAL_MISSION_SCRIPT, RESERVED_DIR,
};
use app_core::audit::{AuditEntry, AuditLog, AuditResult, RotationConfig};
use app_core::permissions::{Decision, PermissionMode};
use app_core::run_registry::{
    LaunchedRun, RunControl, RunLaunchError, RunLauncher, RunRegistryError,
};
use app_core::run_store::RunStore;
use engine_client::{LaunchConfig, RunEnd, RunEvent};
use engine_protocol::EndStatus;
use futures::SinkExt;
use futures::channel::mpsc::{self, Sender};
use serde_json::{Value, json};

static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TestEnv {
    root: PathBuf,
    workspace: PathBuf,
    audit_path: PathBuf,
}

impl TestEnv {
    fn new(label: &str) -> Self {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "gmat-rebuild-run-audit-{label}-{}-{id}",
            std::process::id()
        ));
        let workspace = root.join("workspace");
        fs::create_dir_all(&workspace).expect("create workspace");
        let audit_path = root.join("audit.jsonl");
        Self {
            root,
            workspace,
            audit_path,
        }
    }

    fn audit(&self, rotation: RotationConfig) -> Arc<AuditLog> {
        Arc::new(AuditLog::open(&self.audit_path, rotation).expect("audit"))
    }

    fn write_file(&self, rel: &str, text: &str) {
        fs::write(self.workspace.join(rel), text).expect("write file");
    }

    fn run_folders(&self) -> usize {
        let store = RunStore::open(&self.workspace).expect("open store");
        store.list().expect("list runs").len()
    }

    /// Every valid audit entry, oldest first, read through a fresh log handle.
    fn entries(&self) -> Vec<AuditEntry> {
        let log = AuditLog::open(&self.audit_path, RotationConfig::default()).expect("audit");
        log.read_all().expect("read audit").entries
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn has_entry(env: &TestEnv, action: &str, decision: Decision, result: AuditResult) -> bool {
    env.entries()
        .iter()
        .any(|e| e.action == action && e.decision == decision && e.result == result)
}

/// Counts launches and keeps each event sender. Stop sends `Ended`, as the host does.
#[derive(Default)]
struct FakeLauncher {
    launches: Arc<Mutex<usize>>,
    senders: Arc<Mutex<Vec<Sender<RunEvent>>>>,
}

struct FakeControl {
    sender: Mutex<Option<Sender<RunEvent>>>,
}

impl RunControl for FakeControl {
    fn start(&self) -> Result<(), RunLaunchError> {
        Ok(())
    }

    fn stop(&self) -> Result<(), RunLaunchError> {
        let Some(mut sender) = self.sender.lock().unwrap().take() else {
            return Ok(());
        };
        futures::executor::block_on(sender.send(RunEvent::Ended(RunEnd {
            status: EndStatus::Stopped,
            engine_status: None,
            plot_points_dropped: 0,
            reason: Some("fake stop".to_string()),
        })))
        .map_err(|_| RunLaunchError::Message("fake receiver closed".to_string()))
    }
}

impl RunLauncher for FakeLauncher {
    fn launch(&self, _config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError> {
        *self.launches.lock().unwrap() += 1;
        let (sender, receiver) = mpsc::channel(16);
        self.senders.lock().unwrap().push(sender.clone());
        Ok(LaunchedRun {
            control: Box::new(FakeControl {
                sender: Mutex::new(Some(sender)),
            }),
            events: receiver,
        })
    }
}

/// Launches runs whose stop always fails. Its senders stay alive, so the run
/// stays live until the test clears them.
#[derive(Default)]
struct StubbornLauncher {
    senders: Arc<Mutex<Vec<Sender<RunEvent>>>>,
}

struct StubbornControl;

impl RunControl for StubbornControl {
    fn start(&self) -> Result<(), RunLaunchError> {
        Ok(())
    }

    fn stop(&self) -> Result<(), RunLaunchError> {
        Err(RunLaunchError::Message("host refused stop".to_string()))
    }
}

impl RunLauncher for StubbornLauncher {
    fn launch(&self, _config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError> {
        let (sender, receiver) = mpsc::channel(16);
        self.senders.lock().unwrap().push(sender);
        Ok(LaunchedRun {
            control: Box::new(StubbornControl),
            events: receiver,
        })
    }
}

fn start_args() -> Value {
    json!({ "path": "m.script" })
}

fn expect_pending(agent: &app_core::actions::ActionHandle, args: Value) -> String {
    match agent
        .call("run.start", args)
        .expect("expected pending call")
    {
        CallOutcome::Pending { request } => request.id,
        other => panic!("expected pending, got {other:?}"),
    }
}

fn wait_until_ended(session: &ActionSession, run_id: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match session.run_as_user("run.status", json!({ "run_id": run_id })) {
            Ok(ActionOutput::RunStatus { live: false, .. }) => return,
            Ok(_) => {}
            Err(err) => panic!("status failed: {err:?}"),
        }
        assert!(Instant::now() < deadline, "run {run_id} did not end");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn failed_start_without_engine_paths_is_audited() {
    let env = TestEnv::new("failed-start");
    env.write_file("m.script", MINIMAL_MISSION_SCRIPT);
    let session =
        ActionSession::new(&env.workspace, env.audit(RotationConfig::default())).expect("session");

    assert!(matches!(
        session.run_as_user("run.start", start_args()),
        Err(ActionError::Run(ref inner)) if matches!(**inner, RunRegistryError::MissingEnginePaths)
    ));
    assert!(has_entry(
        &env,
        "run.start",
        Decision::Allow,
        AuditResult::Failed
    ));
    assert_eq!(env.run_folders(), 0);
}

#[test]
fn failed_start_on_missing_mission_is_audited() {
    let env = TestEnv::new("failed-inspect");
    let launcher = FakeLauncher::default();
    let session = ActionSession::new(&env.workspace, env.audit(RotationConfig::default()))
        .expect("session")
        .with_engine_paths("host", "engine")
        .with_run_checker(Arc::new(app_core::run_check::CleanChecker))
        .with_run_launcher(Arc::new(FakeLauncher {
            launches: Arc::clone(&launcher.launches),
            senders: Arc::clone(&launcher.senders),
        }));

    assert!(session.run_as_user("run.start", start_args()).is_err());
    assert!(has_entry(
        &env,
        "run.start",
        Decision::Allow,
        AuditResult::Failed
    ));
    assert_eq!(*launcher.launches.lock().unwrap(), 0);
    assert_eq!(env.run_folders(), 0);
}

#[test]
fn failed_stop_is_audited_and_the_run_stays_live() {
    let env = TestEnv::new("failed-stop");
    env.write_file("m.script", MINIMAL_MISSION_SCRIPT);
    let launcher = Arc::new(StubbornLauncher::default());
    let session = ActionSession::new(&env.workspace, env.audit(RotationConfig::default()))
        .expect("session")
        .with_engine_paths("host", "engine")
        .with_run_checker(Arc::new(app_core::run_check::CleanChecker))
        .with_run_launcher(Arc::clone(&launcher) as Arc<dyn RunLauncher>);

    let run_id = match session
        .run_as_user("run.start", start_args())
        .expect("start")
    {
        ActionOutput::RunStart { run_id } => run_id,
        other => panic!("expected run start, got {other:?}"),
    };
    assert!(
        session
            .run_as_user("run.stop", json!({ "run_id": run_id }))
            .is_err()
    );
    assert!(has_entry(
        &env,
        "run.stop",
        Decision::Allow,
        AuditResult::Failed
    ));
    assert!(matches!(
        session.run_as_user("run.status", json!({ "run_id": run_id })),
        Ok(ActionOutput::RunStatus { live: true, .. })
    ));

    // Closing the channels ends the follow thread, so the session can drop.
    launcher.senders.lock().unwrap().clear();
    wait_until_ended(&session, &run_id);
}

#[test]
fn mode_change_cancelling_a_pending_run_is_audited() {
    let env = TestEnv::new("mode-cancel-audit");
    env.write_file("m.script", MINIMAL_MISSION_SCRIPT);
    let launcher = FakeLauncher::default();
    let session = ActionSession::new(&env.workspace, env.audit(RotationConfig::default()))
        .expect("session")
        .with_engine_paths("host", "engine")
        .with_run_checker(Arc::new(app_core::run_check::CleanChecker))
        .with_run_launcher(Arc::new(FakeLauncher {
            launches: Arc::clone(&launcher.launches),
            senders: Arc::clone(&launcher.senders),
        }));
    let agent = session.agent_handle();

    let _id = expect_pending(&agent, start_args());
    session.set_mode(PermissionMode::Auto).expect("auto");
    assert!(has_entry(
        &env,
        "run.start",
        Decision::Ask,
        AuditResult::Cancelled
    ));
    assert_eq!(*launcher.launches.lock().unwrap(), 0);
    assert_eq!(env.run_folders(), 0);
}

#[test]
fn failed_audit_write_while_reserving_launches_nothing_and_frees_the_slot() {
    let env = TestEnv::new("reserve-audit");
    env.write_file("m.script", MINIMAL_MISSION_SCRIPT);
    let launcher = FakeLauncher::default();
    // One byte per file: any non-empty log rotates on the next write. A
    // directory at the rotated name makes that write fail. `ensure_writable`
    // only opens the active file, so the failure happens while reserving.
    let tight = RotationConfig {
        max_file_bytes: 1,
        max_rotated_files: 1,
    };
    let session = ActionSession::new(&env.workspace, env.audit(tight))
        .expect("session")
        .with_engine_paths("host", "engine")
        .with_run_checker(Arc::new(app_core::run_check::CleanChecker))
        .with_run_launcher(Arc::new(FakeLauncher {
            launches: Arc::clone(&launcher.launches),
            senders: Arc::clone(&launcher.senders),
        }));
    let agent = session.agent_handle();

    let id = expect_pending(&agent, start_args());
    let blocker = env.root.join("audit.jsonl.1");
    fs::create_dir_all(&blocker).expect("block rotation");
    fs::write(blocker.join("keep"), "x").expect("fill blocker");
    assert!(matches!(session.approve(&id), Err(ActionError::Audit(_))));
    assert_eq!(*launcher.launches.lock().unwrap(), 0);
    assert_eq!(env.run_folders(), 0);

    fs::remove_dir_all(&blocker).expect("unblock rotation");
    for _ in 0..4 {
        let id = expect_pending(&agent, start_args());
        assert!(session.approve(&id).is_ok());
    }
    assert_eq!(*launcher.launches.lock().unwrap(), 4);
}

#[test]
fn engine_paths_passed_as_arguments_are_refused_and_audited() {
    let env = TestEnv::new("args-refused");
    env.write_file("m.script", MINIMAL_MISSION_SCRIPT);
    let launcher = FakeLauncher::default();
    let session = ActionSession::new(&env.workspace, env.audit(RotationConfig::default()))
        .expect("session")
        .with_engine_paths("host", "engine")
        .with_run_checker(Arc::new(app_core::run_check::CleanChecker))
        .with_run_launcher(Arc::new(FakeLauncher {
            launches: Arc::clone(&launcher.launches),
            senders: Arc::clone(&launcher.senders),
        }));
    let agent = session.agent_handle();
    let args = json!({ "path": "m.script", "host": "other-host", "engine_dir": "other" });

    assert!(matches!(
        agent.call("run.start", args.clone()),
        Err(ActionError::InvalidArguments { .. })
    ));
    assert!(matches!(
        session.run_as_user("run.start", args),
        Err(ActionError::InvalidArguments { .. })
    ));
    assert!(has_entry(
        &env,
        "run.start",
        Decision::Refuse,
        AuditResult::Failed
    ));
    assert_eq!(*launcher.launches.lock().unwrap(), 0);
    assert_eq!(env.run_folders(), 0);
}

/// Restores write access to a run folder, so the temp directory can be removed.
struct WritableAgain(PathBuf);

impl Drop for WritableAgain {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
    }
}

#[test]
fn status_carries_a_follow_error_when_the_record_cannot_be_saved() {
    let env = TestEnv::new("follow-error");
    env.write_file("m.script", MINIMAL_MISSION_SCRIPT);
    let launcher = FakeLauncher::default();
    let session = ActionSession::new(&env.workspace, env.audit(RotationConfig::default()))
        .expect("session")
        .with_engine_paths("host", "engine")
        .with_run_checker(Arc::new(app_core::run_check::CleanChecker))
        .with_run_launcher(Arc::new(FakeLauncher {
            launches: Arc::clone(&launcher.launches),
            senders: Arc::clone(&launcher.senders),
        }));
    let agent = session.agent_handle();
    let id = expect_pending(&agent, start_args());
    let run_id = match session.approve(&id).expect("approve start") {
        ActionOutput::RunStart { run_id } => run_id,
        other => panic!("expected run start, got {other:?}"),
    };

    // The run folder cannot take the final save, but its record stays readable.
    let run_dir = env.workspace.join(RESERVED_DIR).join("runs").join(&run_id);
    fs::set_permissions(&run_dir, fs::Permissions::from_mode(0o555)).expect("lock folder");
    let _restore = WritableAgain(run_dir);
    session
        .run_as_user("run.stop", json!({ "run_id": run_id }))
        .expect("stop");
    wait_until_ended(&session, &run_id);

    match agent
        .call("run.status", json!({ "run_id": run_id }))
        .expect("status")
    {
        CallOutcome::Completed {
            output: ActionOutput::RunStatus {
                live, follow_error, ..
            },
        } => {
            assert!(!live);
            assert!(follow_error.is_some(), "expected a follow error");
        }
        other => panic!("expected status, got {other:?}"),
    }
}
