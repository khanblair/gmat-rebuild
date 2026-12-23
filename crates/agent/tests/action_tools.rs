//! The agent's tools over a real `ActionSession` on a temporary workspace.
//! The provider is scripted; no engine runs.

mod scripted;

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use agent::{ActionTools, ApprovalDesk, EndReason, SessionEvent, SessionOutcome, run_session};
use app_core::actions::ActionSession;
use app_core::audit::{AuditLog, RotationConfig};
use app_core::permissions::PermissionMode;
use providers::{Message, Reply, ToolCall, ToolResult};
use scripted::{Script, Scripted, drain, fast_config, link, text_reply, wait_for};
use serde_json::{Value, json};

const MISSION: &str = "Create Spacecraft Sat;\nBeginMissionSequence;\n";

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TestEnv {
    root: PathBuf,
    workspace: PathBuf,
}

impl TestEnv {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "agent-action-tools-{label}-{}-{id}",
            std::process::id()
        ));
        let workspace = root.join("workspace");
        fs::create_dir_all(&workspace).expect("create workspace");
        fs::write(workspace.join("mission.script"), MISSION).expect("write mission");
        Self { root, workspace }
    }

    fn session(&self) -> Arc<ActionSession> {
        let audit = Arc::new(
            AuditLog::open(self.root.join("audit.jsonl"), RotationConfig::default())
                .expect("audit"),
        );
        Arc::new(ActionSession::new(&self.workspace, audit).expect("session"))
    }

    fn mission(&self) -> String {
        fs::read_to_string(self.workspace.join("mission.script")).expect("read mission")
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// A reply that asks for one tool call.
fn call_reply(id: &str, name: &str, arguments: Value) -> Reply {
    Reply {
        text: String::new(),
        tool_calls: vec![ToolCall {
            id: id.to_string(),
            name: name.to_string(),
            arguments,
        }],
        stop_reason: Some("tool_use".to_string()),
        provider_data: None,
        usage: None,
    }
}

fn edit_args() -> Value {
    json!({
        "path": "mission.script",
        "old_text": "Spacecraft Sat;",
        "new_text": "Spacecraft Probe;",
    })
}

/// The one result of a turn that made one call.
fn only_result(outcome: &SessionOutcome) -> &ToolResult {
    let results: Vec<&ToolResult> = outcome
        .messages
        .iter()
        .filter_map(|message| match message {
            Message::ToolResults(results) => Some(results.iter()),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(results.len(), 1, "expected one tool result: {results:?}");
    results[0]
}

/// Wait for the approval request of the turn and return its id.
async fn next_request(
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<SessionEvent>,
    seen: &mut Vec<SessionEvent>,
) -> String {
    wait_for(rx, seen, |event| {
        matches!(event, SessionEvent::ApprovalNeeded { .. })
    })
    .await;
    match seen.last() {
        Some(SessionEvent::ApprovalNeeded { request_id, .. }) => request_id.clone(),
        other => panic!("expected an approval request, got {other:?}"),
    }
}

#[tokio::test]
async fn read_runs_without_approval_in_read_only_mode() {
    let env = TestEnv::new("read");
    let session = env.session();
    session
        .set_mode(PermissionMode::ReadOnly)
        .expect("set mode");
    let desk = ApprovalDesk::new();
    let (link, mut rx) = link();
    let provider = Scripted::new(vec![
        Script::reply(
            &[],
            call_reply("c1", "script_read", json!({ "path": "mission.script" })),
        ),
        Script::reply(&[], text_reply("read")),
    ]);
    let tools = ActionTools::new(session.agent_handle(), desk, link.stop.clone());

    let outcome = run_session(
        &provider,
        &tools,
        vec![Message::User("read it".into())],
        &fast_config(),
        &link,
    )
    .await;

    assert_eq!(outcome.reason, EndReason::Done);
    let result = only_result(&outcome);
    assert!(!result.is_error, "read failed: {}", result.content);
    assert!(result.content.contains("Create Spacecraft Sat"));
    assert!(tools.started_runs().is_empty());
    let events = drain(&mut rx);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, SessionEvent::ApprovalNeeded { .. })),
        "a read must not ask"
    );
}

#[tokio::test]
async fn edit_asks_and_runs_once_approved() {
    let env = TestEnv::new("edit-approved");
    let session = env.session();
    let desk = ApprovalDesk::new();
    let (link, mut rx) = link();
    let provider = Scripted::new(vec![
        Script::reply(&[], call_reply("c1", "script_edit", edit_args())),
        Script::reply(&[], text_reply("edited")),
    ]);
    let tools = ActionTools::new(session.agent_handle(), desk.clone(), link.stop.clone());
    let config = fast_config();
    let messages = vec![Message::User("edit it".into())];

    let mut seen = Vec::new();
    let driver = async {
        let request_id = next_request(&mut rx, &mut seen).await;
        let decider = Arc::clone(&session);
        let id = request_id.clone();
        let action = Box::pin(async move {
            tokio::task::spawn_blocking(move || decider.approve(&id))
                .await
                .expect("approve thread")
        });
        assert!(
            desk.approve(&request_id, action),
            "the agent was not waiting"
        );
    };
    let (outcome, ()) = tokio::join!(
        run_session(&provider, &tools, messages, &config, &link),
        driver
    );

    assert_eq!(outcome.reason, EndReason::Done);
    let result = only_result(&outcome);
    assert!(!result.is_error, "edit failed: {}", result.content);
    assert!(result.content.contains("script_edit"));
    assert_eq!(
        env.mission(),
        MISSION.replace("Spacecraft Sat;", "Spacecraft Probe;")
    );
    assert!(session.pending_requests().expect("pending").is_empty());
    assert!(tools.started_runs().is_empty());
}

#[tokio::test]
async fn edit_asks_and_leaves_file_when_rejected() {
    let env = TestEnv::new("edit-rejected");
    let session = env.session();
    let desk = ApprovalDesk::new();
    let (link, mut rx) = link();
    let provider = Scripted::new(vec![
        Script::reply(&[], call_reply("c1", "script_edit", edit_args())),
        Script::reply(&[], text_reply("not edited")),
    ]);
    let tools = ActionTools::new(session.agent_handle(), desk.clone(), link.stop.clone());
    let config = fast_config();
    let messages = vec![Message::User("edit it".into())];

    let mut seen = Vec::new();
    let driver = async {
        let request_id = next_request(&mut rx, &mut seen).await;
        // The app rejects in its session, then tells the waiting agent.
        session.reject(&request_id).expect("app reject");
        assert!(desk.reject(&request_id), "the agent was not waiting");
    };
    let (outcome, ()) = tokio::join!(
        run_session(&provider, &tools, messages, &config, &link),
        driver
    );

    assert_eq!(outcome.reason, EndReason::Done);
    let result = only_result(&outcome);
    assert!(result.is_error);
    assert!(result.content.contains("not run"), "{}", result.content);
    assert_eq!(env.mission(), MISSION);
}

#[tokio::test]
async fn refused_action_in_read_only_mode_does_not_ask_or_run() {
    let env = TestEnv::new("refused");
    let session = env.session();
    session
        .set_mode(PermissionMode::ReadOnly)
        .expect("set mode");
    let desk = ApprovalDesk::new();
    let (link, mut rx) = link();
    let provider = Scripted::new(vec![
        Script::reply(&[], call_reply("c1", "script_edit", edit_args())),
        Script::reply(&[], text_reply("refused")),
    ]);
    let tools = ActionTools::new(session.agent_handle(), desk, link.stop.clone());

    let outcome = run_session(
        &provider,
        &tools,
        vec![Message::User("edit it".into())],
        &fast_config(),
        &link,
    )
    .await;

    assert_eq!(outcome.reason, EndReason::Done);
    let result = only_result(&outcome);
    assert!(result.is_error);
    assert!(
        result.content.starts_with("error:") && result.content.contains("refused"),
        "{}",
        result.content
    );
    assert_eq!(env.mission(), MISSION);
    let events = drain(&mut rx);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, SessionEvent::ApprovalNeeded { .. })),
        "a refused call must not ask"
    );
}

#[tokio::test]
async fn mode_change_while_pending_cancels_the_edit() {
    let env = TestEnv::new("mode-change");
    let session = env.session();
    let desk = ApprovalDesk::new();
    let (link, mut rx) = link();
    let provider = Scripted::new(vec![
        Script::reply(&[], call_reply("c1", "script_edit", edit_args())),
        Script::reply(&[], text_reply("cancelled")),
    ]);
    let tools = ActionTools::new(session.agent_handle(), desk.clone(), link.stop.clone());
    let config = fast_config();
    let messages = vec![Message::User("edit it".into())];

    let mut seen = Vec::new();
    let driver = async {
        let _request_id = next_request(&mut rx, &mut seen).await;
        session
            .set_mode(PermissionMode::ReadOnly)
            .expect("set mode");
        desk.cancel_all();
    };
    // A time limit turns a missing cancel into a failure instead of a hang.
    let joined = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        tokio::join!(
            run_session(&provider, &tools, messages, &config, &link),
            driver
        )
    })
    .await;
    let (outcome, ()) = joined.expect("the pending edit was never cancelled");

    assert_eq!(outcome.reason, EndReason::Done);
    let result = only_result(&outcome);
    assert!(result.is_error);
    assert!(result.content.contains("not run"), "{}", result.content);
    assert!(result.content.contains("cancelled"), "{}", result.content);
    assert_eq!(env.mission(), MISSION);
    assert!(session.pending_requests().expect("pending").is_empty());
}

#[test]
fn definitions_come_from_the_action_table() {
    let env = TestEnv::new("definitions");
    let session = env.session();
    let tools = ActionTools::new(
        session.agent_handle(),
        ApprovalDesk::new(),
        agent::StopHandle::new(),
    );
    let names: Vec<String> = agent::Tools::definitions(&tools)
        .into_iter()
        .map(|def| def.name)
        .collect();
    let mut expected: Vec<String> = app_core::actions::list_actions()
        .into_iter()
        .map(|spec| spec.tool_name.to_string())
        .collect();
    // The ask tool, the plan tool and the view tools are not actions. ActionTools adds them after
    // the action table. Without a view desk the view tools answer that there is no window.
    expected.push(agent::ASK_USER_TOOL.to_string());
    expected.push(agent::PROPOSE_PLAN_TOOL.to_string());
    expected.push(agent::VIEW_OPEN_TOOL.to_string());
    expected.push(agent::VIEW_ARRANGE_TOOL.to_string());
    expected.push(agent::VIEW_SNAPSHOT_TOOL.to_string());
    assert_eq!(names, expected);
    assert!(names.iter().any(|name| name == "run_start"));
}
