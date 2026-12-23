//! `run.start` through the agent's tools: waiting for a run to end, the time
//! limit, a stop during the wait, and the ids of the runs started in a turn.
//! The launcher is a fake, so no engine runs.

mod scripted;
#[path = "action_runs/time_limit.rs"]
mod time_limit;

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agent::{
    ActionTools, ApprovalDesk, ApprovedAction, EndReason, SessionEvent, SessionOutcome, run_session,
};
use app_core::actions::{ActionSession, MINIMAL_MISSION_SCRIPT};
use app_core::audit::{AuditLog, RotationConfig};
use app_core::permissions::PermissionMode;
use app_core::run_registry::{LaunchedRun, RunControl, RunLaunchError, RunLauncher};
use engine_client::{LaunchConfig, RunEnd, RunEvent};
use engine_protocol::EndStatus;
use futures::SinkExt;
use futures::channel::mpsc::{self, Sender};
use providers::{Message, Reply, ToolCall, ToolResult};
use scripted::{Script, Scripted, fast_config, link, text_reply, wait_for};
use serde_json::{Value, json};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TestEnv {
    root: PathBuf,
    workspace: PathBuf,
}

impl TestEnv {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "agent-action-runs-{label}-{}-{id}",
            std::process::id()
        ));
        let workspace = root.join("workspace");
        fs::create_dir_all(&workspace).expect("create workspace");
        fs::write(workspace.join("m.script"), MINIMAL_MISSION_SCRIPT).expect("write mission");
        Self { root, workspace }
    }

    fn session(&self, launcher: &FakeLauncher) -> Arc<ActionSession> {
        let audit = Arc::new(
            AuditLog::open(self.root.join("audit.jsonl"), RotationConfig::default())
                .expect("audit"),
        );
        Arc::new(
            ActionSession::new(&self.workspace, audit)
                .expect("session")
                .with_engine_paths("host", "engine")
                .with_run_checker(Arc::new(app_core::run_check::CleanChecker))
                .with_run_launcher(Arc::new(FakeLauncher {
                    senders: Arc::clone(&launcher.senders),
                })),
        )
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Keeps the event sender of each launched run, so a test can end it the way
/// the engine host does. Stop is a no-op: no test asks the registry to stop.
#[derive(Default)]
struct FakeLauncher {
    senders: Arc<Mutex<Vec<Sender<RunEvent>>>>,
}

struct FakeControl;

impl RunControl for FakeControl {
    fn start(&self) -> Result<(), RunLaunchError> {
        Ok(())
    }

    fn stop(&self) -> Result<(), RunLaunchError> {
        Ok(())
    }
}

impl RunLauncher for FakeLauncher {
    fn launch(&self, _config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError> {
        let (sender, receiver) = mpsc::channel(16);
        self.senders.lock().unwrap().push(sender);
        Ok(LaunchedRun {
            control: Box::new(FakeControl),
            events: receiver,
        })
    }
}

/// Wait until `count` runs have been launched.
async fn wait_for_launches(launcher: &FakeLauncher, count: usize) {
    for _ in 0..1000 {
        if launcher.senders.lock().unwrap().len() >= count {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("run {count} was never launched");
}

/// Send the end of the n-th launched run.
async fn end_run(launcher: &FakeLauncher, index: usize) {
    let mut sender = launcher.senders.lock().unwrap()[index].clone();
    sender
        .send(RunEvent::Ended(RunEnd {
            status: EndStatus::Completed,
            engine_status: Some(0),
            plot_points_dropped: 0,
            reason: None,
        }))
        .await
        .expect("send end");
}

fn call_reply(calls: &[(&str, Value)]) -> Reply {
    Reply {
        text: String::new(),
        tool_calls: calls
            .iter()
            .enumerate()
            .map(|(i, (name, arguments))| ToolCall {
                id: format!("c{}", i + 1),
                name: (*name).to_string(),
                arguments: arguments.clone(),
            })
            .collect(),
        stop_reason: Some("tool_use".to_string()),
        provider_data: None,
        usage: None,
    }
}

fn start_args() -> Value {
    json!({ "path": "m.script" })
}

fn results(outcome: &SessionOutcome) -> Vec<&ToolResult> {
    outcome
        .messages
        .iter()
        .filter_map(|message| match message {
            Message::ToolResults(results) => Some(results.iter()),
            _ => None,
        })
        .flatten()
        .collect()
}

/// Wait for the next approval request of the turn, approve it, and return its id.
async fn approve_next(
    desk: &ApprovalDesk,
    session: &Arc<ActionSession>,
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<SessionEvent>,
    seen: &mut Vec<SessionEvent>,
) {
    wait_for(rx, seen, |event| {
        matches!(event, SessionEvent::ApprovalNeeded { .. })
    })
    .await;
    let id = match seen.last() {
        Some(SessionEvent::ApprovalNeeded { request_id, .. }) => request_id.clone(),
        other => panic!("expected an approval request, got {other:?}"),
    };
    let decider = Arc::clone(session);
    let owned = id.clone();
    let action: ApprovedAction = Box::pin(async move {
        tokio::task::spawn_blocking(move || decider.approve(&owned))
            .await
            .expect("approve thread")
    });
    assert!(desk.approve(&id, action), "the agent was not waiting");
}

#[tokio::test]
async fn run_start_waits_until_the_run_ends() {
    let env = TestEnv::new("wait-end");
    let launcher = FakeLauncher::default();
    let session = env.session(&launcher);
    let desk = ApprovalDesk::new();
    let (link, mut rx) = link();
    let provider = Scripted::new(vec![
        Script::reply(&[], call_reply(&[("run_start", start_args())])),
        Script::reply(&[], text_reply("started")),
    ]);
    let tools = ActionTools::new(session.agent_handle(), desk.clone(), link.stop.clone())
        .with_run_timing(Duration::from_secs(20), Duration::from_millis(10));

    let mut seen = Vec::new();
    let driver = async {
        approve_next(&desk, &session, &mut rx, &mut seen).await;
        wait_for_launches(&launcher, 1).await;
        end_run(&launcher, 0).await;
    };
    let config = fast_config();
    let (outcome, ()) = tokio::join!(
        run_session(
            &provider,
            &tools,
            vec![Message::User("start".into())],
            &config,
            &link,
        ),
        driver
    );

    assert_eq!(outcome.reason, EndReason::Done);
    let started = tools.started_runs();
    assert_eq!(started.len(), 1);
    let result = results(&outcome)[0];
    assert!(!result.is_error, "start failed: {}", result.content);
    assert!(
        result
            .content
            .contains(&format!("\"run_id\":\"{}\"", started[0])),
        "{}",
        result.content
    );
    assert!(
        result.content.contains("\"wait\":\"ended\""),
        "{}",
        result.content
    );
    assert!(
        result.content.contains("\"live\":false"),
        "{}",
        result.content
    );
}

#[tokio::test]
async fn a_waited_run_writes_one_run_status_audit_line() {
    let env = TestEnv::new("audit-wait");
    let launcher = FakeLauncher::default();
    let audit = Arc::new(
        AuditLog::open(env.root.join("audit.jsonl"), RotationConfig::default()).expect("audit"),
    );
    let session = Arc::new(
        ActionSession::new(&env.workspace, Arc::clone(&audit))
            .expect("session")
            .with_engine_paths("host", "engine")
            .with_run_checker(Arc::new(app_core::run_check::CleanChecker))
            .with_run_launcher(Arc::new(FakeLauncher {
                senders: Arc::clone(&launcher.senders),
            })),
    );
    session.set_mode(PermissionMode::Auto).expect("auto");
    let desk = ApprovalDesk::new();
    let (link, _events) = link();
    let provider = Scripted::new(vec![
        Script::reply(&[], call_reply(&[("run_start", start_args())])),
        Script::reply(&[], text_reply("started")),
    ]);
    let tools = ActionTools::new(session.agent_handle(), desk.clone(), link.stop.clone())
        .with_run_timing(Duration::from_secs(20), Duration::from_millis(10));

    let driver = async {
        wait_for_launches(&launcher, 1).await;
        // Let the wait poll a few times before the run ends.
        tokio::time::sleep(Duration::from_millis(50)).await;
        end_run(&launcher, 0).await;
    };
    let config = fast_config();
    let (outcome, ()) = tokio::join!(
        run_session(
            &provider,
            &tools,
            vec![Message::User("start".into())],
            &config,
            &link,
        ),
        driver
    );

    assert_eq!(outcome.reason, EndReason::Done);
    let result = results(&outcome)[0];
    assert!(!result.is_error, "start failed: {}", result.content);
    assert!(
        result.content.contains("\"wait\":\"ended\""),
        "{}",
        result.content
    );
    let entries = audit.read_all().expect("read audit").entries;
    let status_lines = entries
        .iter()
        .filter(|entry| entry.action == "run.status")
        .count();
    assert_eq!(status_lines, 1, "audit log: {entries:?}");
}

#[tokio::test]
async fn run_start_times_out_and_returns_the_live_run() {
    let env = TestEnv::new("timeout");
    let launcher = FakeLauncher::default();
    let session = env.session(&launcher);
    let desk = ApprovalDesk::new();
    let (link, mut rx) = link();
    let provider = Scripted::new(vec![
        Script::reply(&[], call_reply(&[("run_start", start_args())])),
        Script::reply(&[], text_reply("still running")),
    ]);
    let tools = ActionTools::new(session.agent_handle(), desk.clone(), link.stop.clone())
        .with_run_timing(Duration::from_millis(200), Duration::from_millis(10));

    let mut seen = Vec::new();
    let driver = async {
        approve_next(&desk, &session, &mut rx, &mut seen).await;
        wait_for_launches(&launcher, 1).await;
    };
    let config = fast_config();
    let (outcome, ()) = tokio::join!(
        run_session(
            &provider,
            &tools,
            vec![Message::User("start".into())],
            &config,
            &link,
        ),
        driver
    );

    assert_eq!(outcome.reason, EndReason::Done);
    let started = tools.started_runs();
    assert_eq!(started.len(), 1);
    let result = results(&outcome)[0];
    assert!(!result.is_error, "start failed: {}", result.content);
    assert!(
        result.content.contains("\"wait\":\"timed-out\""),
        "{}",
        result.content
    );
    assert!(
        result.content.contains("\"live\":true"),
        "{}",
        result.content
    );
    assert!(
        result
            .content
            .contains(&format!("\"run_id\":\"{}\"", started[0])),
        "{}",
        result.content
    );
    // The run is still live; end it so the fake launcher is left clean.
    end_run(&launcher, 0).await;
}

#[tokio::test]
async fn stop_during_the_wait_ends_it_and_keeps_the_run_id() {
    let env = TestEnv::new("stop-wait");
    let launcher = FakeLauncher::default();
    let session = env.session(&launcher);
    let desk = ApprovalDesk::new();
    let (link, mut rx) = link();
    let provider = Scripted::new(vec![
        Script::reply(&[], call_reply(&[("run_start", start_args())])),
        Script::reply(&[], text_reply("unused")),
    ]);
    let tools = ActionTools::new(session.agent_handle(), desk.clone(), link.stop.clone())
        .with_run_timing(Duration::from_secs(20), Duration::from_millis(10));

    let mut seen = Vec::new();
    let driver = async {
        approve_next(&desk, &session, &mut rx, &mut seen).await;
        wait_for_launches(&launcher, 1).await;
        link.stop.stop();
    };
    let config = fast_config();
    let (outcome, ()) = tokio::join!(
        run_session(
            &provider,
            &tools,
            vec![Message::User("start".into())],
            &config,
            &link,
        ),
        driver
    );

    assert_eq!(outcome.reason, EndReason::Stopped);
    let started = tools.started_runs();
    assert_eq!(started.len(), 1);
    let result = results(&outcome)[0];
    assert!(
        result.content.contains("\"wait\":\"stopped\""),
        "{}",
        result.content
    );
    assert!(
        result
            .content
            .contains(&format!("\"run_id\":\"{}\"", started[0])),
        "{}",
        result.content
    );
    end_run(&launcher, 0).await;
}

#[tokio::test]
async fn started_run_ids_are_kept_in_order() {
    let env = TestEnv::new("ids");
    let launcher = FakeLauncher::default();
    let session = env.session(&launcher);
    let desk = ApprovalDesk::new();
    let (link, mut rx) = link();
    let provider = Scripted::new(vec![
        Script::reply(
            &[],
            call_reply(&[("run_start", start_args()), ("run_start", start_args())]),
        ),
        Script::reply(&[], text_reply("both ran")),
    ]);
    let tools = ActionTools::new(session.agent_handle(), desk.clone(), link.stop.clone())
        .with_run_timing(Duration::from_secs(20), Duration::from_millis(10));

    let mut seen = Vec::new();
    let driver = async {
        for index in 0..2 {
            approve_next(&desk, &session, &mut rx, &mut seen).await;
            wait_for_launches(&launcher, index + 1).await;
            end_run(&launcher, index).await;
        }
    };
    let config = fast_config();
    let (outcome, ()) = tokio::join!(
        run_session(
            &provider,
            &tools,
            vec![Message::User("start two".into())],
            &config,
            &link,
        ),
        driver
    );

    assert_eq!(outcome.reason, EndReason::Done);
    let started = tools.started_runs();
    assert_eq!(started.len(), 2);
    assert_ne!(started[0], started[1]);
    let all = results(&outcome);
    assert_eq!(all.len(), 2);
    for (result, run_id) in all.iter().zip(&started) {
        assert!(!result.is_error, "start failed: {}", result.content);
        assert!(result.content.contains(&format!("\"run_id\":\"{run_id}\"")));
        assert!(result.content.contains("\"wait\":\"ended\""));
    }
}
