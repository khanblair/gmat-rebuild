//! Run actions through the action session, with a fake launcher (no engine).

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use app_core::actions::{
    ActionError, ActionHandle, ActionOutput, ActionSession, CallOutcome, MINIMAL_MISSION_SCRIPT,
};
use app_core::audit::{AuditLog, RotationConfig};
use app_core::permissions::PermissionMode;
use app_core::run_registry::{
    LaunchedRun, RunControl, RunLaunchError, RunLauncher, RunRegistryError,
};
use app_core::run_store::{RunStore, RunStoreError};
use app_core::runs::RunState;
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
            "gmat-rebuild-run-actions-{label}-{}-{id}",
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

    fn audit(&self) -> Arc<AuditLog> {
        Arc::new(AuditLog::open(&self.audit_path, RotationConfig::default()).expect("audit"))
    }

    fn write_file(&self, rel: &str, text: &str) {
        fs::write(self.workspace.join(rel), text).expect("write file");
    }

    fn run_folders(&self) -> usize {
        let store = RunStore::open(&self.workspace).expect("open store");
        store.list().expect("list runs").len()
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Counts launches and keeps the event sender of each live run. Stop sends an
/// `Ended` event, as the engine host does.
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

fn session_with_engine(env: &TestEnv, launcher: &FakeLauncher) -> ActionSession {
    ActionSession::new(&env.workspace, env.audit())
        .expect("session")
        .with_engine_paths("host", "engine")
        .with_run_checker(Arc::new(app_core::run_check::CleanChecker))
        .with_run_launcher(Arc::new(FakeLauncher {
            launches: Arc::clone(&launcher.launches),
            senders: Arc::clone(&launcher.senders),
        }))
}

fn expect_pending(handle: &ActionHandle, name: &str, args: Value) -> String {
    match handle.call(name, args).expect("expected pending call") {
        CallOutcome::Pending { request } => request.id,
        other => panic!("expected pending, got {other:?}"),
    }
}

fn start_args() -> Value {
    json!({ "path": "m.script" })
}

/// Requests a run start, approves it, and returns the run id.
fn start_run(session: &ActionSession, agent: &ActionHandle) -> String {
    let id = expect_pending(agent, "run.start", start_args());
    match session.approve(&id).expect("approve start") {
        ActionOutput::RunStart { run_id } => run_id,
        other => panic!("expected run start, got {other:?}"),
    }
}

fn status_live(agent: &ActionHandle, run_id: &str) -> bool {
    match agent
        .call("run.status", json!({ "run_id": run_id }))
        .expect("status")
    {
        CallOutcome::Completed {
            output: ActionOutput::RunStatus { live, .. },
        } => live,
        other => panic!("expected status, got {other:?}"),
    }
}

fn wait_until_ended(agent: &ActionHandle, run_id: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while status_live(agent, run_id) {
        assert!(Instant::now() < deadline, "run {run_id} did not end");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn read_only_refuses_start_and_stop_and_allows_status() {
    let env = TestEnv::new("read-only");
    env.write_file("m.script", MINIMAL_MISSION_SCRIPT);
    let launcher = FakeLauncher::default();
    let session = session_with_engine(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    session
        .set_mode(PermissionMode::ReadOnly)
        .expect("read-only");
    assert!(matches!(
        agent.call("run.start", start_args()),
        Err(ActionError::PermissionRefused { .. })
    ));
    assert!(matches!(
        agent.call("run.stop", json!({ "run_id": run_id })),
        Err(ActionError::PermissionRefused { .. })
    ));
    assert!(status_live(&agent, &run_id));
    assert_eq!(*launcher.launches.lock().unwrap(), 1);

    session.set_mode(PermissionMode::Ask).expect("ask");
    let stop_id = expect_pending(&agent, "run.stop", json!({ "run_id": run_id }));
    session.approve(&stop_id).expect("approve stop");
    wait_until_ended(&agent, &run_id);
}

#[test]
fn pending_start_lists_mission_and_a_clean_check_note() {
    let env = TestEnv::new("preview");
    env.write_file("m.script", MINIMAL_MISSION_SCRIPT);
    let launcher = FakeLauncher::default();
    let session = session_with_engine(&env, &launcher);
    let agent = session.agent_handle();

    let id = expect_pending(&agent, "run.start", start_args());
    let shown = session
        .pending_requests()
        .expect("pending")
        .into_iter()
        .find(|p| p.id == id)
        .expect("shown");
    assert!(!shown.changes_files);
    assert_eq!(shown.files, vec!["m.script".to_string()]);
    assert!(shown.before.is_empty() && shown.after.is_empty());
    // The start is checked: its report is clean, so the request lists no findings.
    assert!(shown.findings.is_empty());
    assert!(shown.note.unwrap_or_default().contains("pre-run check"));
}

#[test]
fn editing_script_after_request_fails_with_no_run_folder() {
    let env = TestEnv::new("script-changed");
    env.write_file("m.script", MINIMAL_MISSION_SCRIPT);
    let launcher = FakeLauncher::default();
    let session = session_with_engine(&env, &launcher);
    let agent = session.agent_handle();
    let id = expect_pending(&agent, "run.start", start_args());

    env.write_file("m.script", "Create Spacecraft Changed;\n");
    let err = session.approve(&id).expect_err("changed script must fail");
    assert!(matches!(
        err,
        ActionError::Run(ref inner)
            if matches!(**inner, RunRegistryError::Store(RunStoreError::FileChanged { .. }))
    ));
    assert_eq!(env.run_folders(), 0);
    assert_eq!(*launcher.launches.lock().unwrap(), 0);
}

#[test]
fn editing_an_include_after_request_fails_with_no_run_folder() {
    let env = TestEnv::new("include-changed");
    env.write_file("body.script", "Create Spacecraft Sat;\n");
    env.write_file(
        "m.script",
        "#Include 'body.script'\nBeginMissionSequence;\n",
    );
    let launcher = FakeLauncher::default();
    let session = session_with_engine(&env, &launcher);
    let agent = session.agent_handle();
    let id = expect_pending(&agent, "run.start", start_args());

    env.write_file("body.script", "Create Spacecraft Other;\n");
    assert!(session.approve(&id).is_err());
    assert_eq!(env.run_folders(), 0);
    assert_eq!(*launcher.launches.lock().unwrap(), 0);
}

#[test]
fn audit_write_failure_launches_nothing() {
    let env = TestEnv::new("audit-fail");
    env.write_file("m.script", MINIMAL_MISSION_SCRIPT);
    let launcher = FakeLauncher::default();
    let session = session_with_engine(&env, &launcher);
    let agent = session.agent_handle();
    let id = expect_pending(&agent, "run.start", start_args());

    fs::remove_file(&env.audit_path).expect("remove audit");
    fs::create_dir_all(&env.audit_path).expect("replace audit with dir");
    assert!(matches!(session.approve(&id), Err(ActionError::Audit(_))));
    assert_eq!(*launcher.launches.lock().unwrap(), 0);
    assert_eq!(env.run_folders(), 0);
}

#[test]
fn mode_change_cancels_pending_run() {
    let env = TestEnv::new("mode-cancel");
    env.write_file("m.script", MINIMAL_MISSION_SCRIPT);
    let launcher = FakeLauncher::default();
    let session = session_with_engine(&env, &launcher);
    let agent = session.agent_handle();
    let id = expect_pending(&agent, "run.start", start_args());

    session.set_mode(PermissionMode::Ask).expect("mode");
    assert!(matches!(
        session.approve(&id),
        Err(ActionError::UnknownPendingRequest { .. })
    ));
    assert_eq!(*launcher.launches.lock().unwrap(), 0);
}

#[test]
fn approval_starts_a_run_only_once() {
    let env = TestEnv::new("once");
    env.write_file("m.script", MINIMAL_MISSION_SCRIPT);
    let launcher = FakeLauncher::default();
    let session = session_with_engine(&env, &launcher);
    let agent = session.agent_handle();
    let id = expect_pending(&agent, "run.start", start_args());

    assert!(session.approve(&id).is_ok());
    assert!(matches!(
        session.approve(&id),
        Err(ActionError::UnknownPendingRequest { .. })
    ));
    assert_eq!(*launcher.launches.lock().unwrap(), 1);
}

#[test]
fn start_without_engine_paths_fails_cleanly() {
    let env = TestEnv::new("no-engine");
    env.write_file("m.script", MINIMAL_MISSION_SCRIPT);
    let session = ActionSession::new(&env.workspace, env.audit()).expect("session");
    let agent = session.agent_handle();

    let err = agent
        .call("run.start", start_args())
        .expect_err("no engine paths");
    assert!(matches!(
        err,
        ActionError::Run(ref inner) if matches!(**inner, RunRegistryError::MissingEnginePaths)
    ));
    assert_eq!(env.run_folders(), 0);
}

#[test]
fn other_actions_work_while_run_is_live() {
    let env = TestEnv::new("live");
    env.write_file("m.script", MINIMAL_MISSION_SCRIPT);
    let launcher = FakeLauncher::default();
    let session = session_with_engine(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    assert!(matches!(
        agent.call("script.read", json!({ "path": "m.script" })),
        Ok(CallOutcome::Completed { .. })
    ));
    assert!(matches!(
        agent.call("script.search", json!({ "query": "Spacecraft" })),
        Ok(CallOutcome::Completed { .. })
    ));
    assert!(status_live(&agent, &run_id));

    let stop_id = expect_pending(&agent, "run.stop", json!({ "run_id": run_id }));
    session.approve(&stop_id).expect("approve stop");
    wait_until_ended(&agent, &run_id);
}

#[test]
fn stop_asks_in_ask_mode_and_stops_the_run() {
    let env = TestEnv::new("stop");
    env.write_file("m.script", MINIMAL_MISSION_SCRIPT);
    let launcher = FakeLauncher::default();
    let session = session_with_engine(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    session.set_mode(PermissionMode::Ask).expect("ask");
    let stop_id = expect_pending(&agent, "run.stop", json!({ "run_id": run_id }));
    session.approve(&stop_id).expect("approve stop");
    wait_until_ended(&agent, &run_id);

    match agent
        .call("run.status", json!({ "run_id": run_id }))
        .expect("status")
    {
        CallOutcome::Completed {
            output: ActionOutput::RunStatus { record, live, .. },
        } => {
            assert!(!live);
            assert_eq!(record.state, RunState::Ended);
        }
        other => panic!("expected status, got {other:?}"),
    }
}

#[test]
fn stop_refuses_a_run_that_is_not_live() {
    let env = TestEnv::new("stop-not-live");
    let launcher = FakeLauncher::default();
    let session = session_with_engine(&env, &launcher);
    let agent = session.agent_handle();

    let err = agent
        .call("run.stop", json!({ "run_id": "20261222-000000-000000" }))
        .expect_err("unknown run");
    assert!(matches!(err, ActionError::Run(_)));
    assert!(matches!(
        agent.call("run.status", json!({ "run_id": "not-an-id" })),
        Err(ActionError::Run(_))
    ));
}

#[test]
fn run_as_user_starts_and_reads_a_run() {
    let env = TestEnv::new("as-user");
    env.write_file("m.script", MINIMAL_MISSION_SCRIPT);
    let launcher = FakeLauncher::default();
    let session = session_with_engine(&env, &launcher);

    let run_id = match session
        .run_as_user("run.start", start_args())
        .expect("start")
    {
        ActionOutput::RunStart { run_id } => run_id,
        other => panic!("expected run start, got {other:?}"),
    };
    assert!(matches!(
        session.run_as_user("run.status", json!({ "run_id": run_id })),
        Ok(ActionOutput::RunStatus { live: true, .. })
    ));
    session
        .run_as_user("run.stop", json!({ "run_id": run_id }))
        .expect("stop");
    let agent = session.agent_handle();
    wait_until_ended(&agent, &run_id);
}

#[test]
fn handle_made_before_builder_calls_sees_the_registry() {
    let env = TestEnv::new("handle-order");
    env.write_file("m.script", MINIMAL_MISSION_SCRIPT);
    let launcher = FakeLauncher::default();
    let session = ActionSession::new(&env.workspace, env.audit()).expect("session");
    let agent = session.agent_handle();
    let session = session
        .with_run_checker(Arc::new(app_core::run_check::CleanChecker))
        .with_run_launcher(Arc::new(FakeLauncher {
            launches: Arc::clone(&launcher.launches),
            senders: Arc::clone(&launcher.senders),
        }))
        .with_engine_paths("host", "engine");

    let run_id = start_run(&session, &agent);
    assert!(status_live(&agent, &run_id));
    assert_eq!(*launcher.launches.lock().unwrap(), 1);
    let stop_id = expect_pending(&agent, "run.stop", json!({ "run_id": run_id }));
    session.approve(&stop_id).expect("approve stop");
    wait_until_ended(&agent, &run_id);
}

#[test]
fn auto_mode_stops_a_run_without_asking() {
    let env = TestEnv::new("auto-stop");
    env.write_file("m.script", MINIMAL_MISSION_SCRIPT);
    let launcher = FakeLauncher::default();
    let session = session_with_engine(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    session.set_mode(PermissionMode::Auto).expect("auto");
    assert!(matches!(
        agent.call("run.stop", json!({ "run_id": run_id })),
        Ok(CallOutcome::Completed {
            output: ActionOutput::RunStop { .. }
        })
    ));
    wait_until_ended(&agent, &run_id);
}

#[test]
fn pending_start_creates_no_run_folder_and_no_launch() {
    let env = TestEnv::new("pending-no-folder");
    env.write_file("m.script", MINIMAL_MISSION_SCRIPT);
    let launcher = FakeLauncher::default();
    let session = session_with_engine(&env, &launcher);
    let agent = session.agent_handle();

    let _id = expect_pending(&agent, "run.start", start_args());
    assert_eq!(env.run_folders(), 0);
    assert_eq!(*launcher.launches.lock().unwrap(), 0);
}
