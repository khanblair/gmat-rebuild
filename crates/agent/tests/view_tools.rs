//! The view tools through a real `ActionTools` on a temporary workspace.
//! The provider is scripted; the window's answers come from `ViewDesk`.

mod scripted;

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use agent::{
    ActionTools, ApprovalDesk, EndReason, SessionOutcome, StopHandle, Tools, VIEW_ARRANGE_TOOL,
    VIEW_OPEN_TOOL, VIEW_SNAPSHOT_TOOL, ViewAnswer, ViewCall, ViewDesk, ViewKind, ViewRequest,
    run_session,
};
use app_core::actions::ActionSession;
use app_core::audit::{AuditLog, RotationConfig};
use providers::{Message, Reply, ToolCall, ToolResult};
use scripted::{Script, Scripted, fast_config, link, text_reply};
use serde_json::{Value, json};

const MISSION: &str = "Create Spacecraft Sat;\nBeginMissionSequence;\n";
/// One more than the longest run id or item name a view call may send.
const TOO_LONG: usize = 129;

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TestEnv {
    root: PathBuf,
    workspace: PathBuf,
}

impl TestEnv {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "agent-view-tools-{label}-{}-{id}",
            std::process::id()
        ));
        let workspace = root.join("workspace");
        fs::create_dir_all(&workspace).expect("create workspace");
        fs::write(workspace.join("mission.script"), MISSION).expect("write mission");
        Self { root, workspace }
    }

    fn session(&self) -> std::sync::Arc<ActionSession> {
        let audit = std::sync::Arc::new(
            AuditLog::open(self.root.join("audit.jsonl"), RotationConfig::default())
                .expect("audit"),
        );
        std::sync::Arc::new(ActionSession::new(&self.workspace, audit).expect("session"))
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// What the window does with the request it is given.
enum Window {
    /// Wait for the request, then answer it.
    Answer(ViewAnswer),
    /// Wait for the request, then end every wait with no answer.
    Cancel,
    /// Wait for the request, then stop the turn.
    Stop,
    /// Do nothing. Used when the call never reaches the window.
    Silent,
    /// Stop the turn before taking the request, so it is still queued.
    StopUnseen,
    /// Take the request and never answer it.
    Unanswered,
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

fn results(outcome: &SessionOutcome) -> Vec<ToolResult> {
    outcome
        .messages
        .iter()
        .filter_map(|message| match message {
            Message::ToolResults(results) => Some(results.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

/// Waits until the desk holds requests, then takes them.
async fn next_requests(desk: &ViewDesk) -> Vec<ViewCall> {
    for _ in 0..400 {
        let taken = desk.take_requests();
        if !taken.is_empty() {
            return taken;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("the view request never reached the desk");
}

/// Runs one view call in a session. The window does what `window` says, and the
/// requests it took are returned with the outcome.
async fn run_view(
    env: &TestEnv,
    views: Option<&ViewDesk>,
    name: &str,
    arguments: Value,
    window: Window,
) -> (SessionOutcome, Vec<ViewCall>) {
    let session = env.session();
    let (link, _rx) = link();
    let mut tools = ActionTools::new(
        session.agent_handle(),
        ApprovalDesk::new(),
        link.stop.clone(),
    );
    if let Some(desk) = views {
        tools = tools.with_views(desk.clone());
    }
    if matches!(window, Window::Unanswered) {
        tools = tools.with_view_wait(Duration::from_millis(50));
    }
    let provider = Scripted::new(vec![
        Script::reply(&[], call_reply("v1", name, arguments)),
        Script::reply(&[], text_reply("Done.")),
    ]);
    let config = fast_config();
    let run = run_session(
        &provider,
        &tools,
        vec![Message::User("view".into())],
        &config,
        &link,
    );
    let answering = async {
        match (views, window) {
            (Some(desk), Window::Answer(answer)) => {
                let taken = next_requests(desk).await;
                assert!(desk.answer("v1", answer), "the waiting call took no answer");
                taken
            }
            (Some(desk), Window::Cancel) => {
                let taken = next_requests(desk).await;
                desk.cancel_all();
                taken
            }
            (Some(desk), Window::Stop) => {
                let taken = next_requests(desk).await;
                link.stop.stop();
                taken
            }
            (Some(_), Window::StopUnseen) => {
                tokio::time::sleep(Duration::from_millis(50)).await;
                link.stop.stop();
                Vec::new()
            }
            (Some(desk), Window::Unanswered) => next_requests(desk).await,
            _ => Vec::new(),
        }
    };
    let (outcome, taken) = tokio::join!(run, answering);
    (outcome, taken)
}

#[test]
fn the_three_view_tools_are_listed_with_a_desk() {
    let env = TestEnv::new("listed");
    let session = env.session();
    let tools = ActionTools::new(
        session.agent_handle(),
        ApprovalDesk::new(),
        StopHandle::new(),
    )
    .with_views(ViewDesk::new());
    let defs = Tools::definitions(&tools);
    for name in [VIEW_OPEN_TOOL, VIEW_ARRANGE_TOOL, VIEW_SNAPSHOT_TOOL] {
        assert!(
            defs.iter().any(|def| def.name == name),
            "{name} is not listed"
        );
    }
    let snapshot = defs
        .iter()
        .find(|def| def.name == VIEW_SNAPSHOT_TOOL)
        .expect("snapshot listed");
    assert!(
        snapshot
            .description
            .contains("Report only values that appear in the answer")
    );
}

#[tokio::test]
async fn open_reaches_the_window_and_the_answer_reaches_the_model() {
    let env = TestEnv::new("open");
    let views = ViewDesk::new();
    let answer = json!({ "shown": "plot", "values": { "apogee_km": 7000 } });
    let (outcome, taken) = run_view(
        &env,
        Some(&views),
        VIEW_OPEN_TOOL,
        json!({ "view": "plot", "run_id": "run-1" }),
        Window::Answer(Ok(answer)),
    )
    .await;

    assert_eq!(outcome.reason, EndReason::Done);
    assert_eq!(taken.len(), 1);
    assert_eq!(taken[0].call_id, "v1");
    assert_eq!(
        taken[0].request,
        ViewRequest::Open {
            view: ViewKind::Plot,
            run_id: Some("run-1".into()),
            name: None,
        }
    );
    let result = results(&outcome);
    assert!(!result[0].is_error);
    assert!(result[0].content.contains("data read from the window"));
    assert!(result[0].content.contains("\"apogee_km\":7000"));
}

#[tokio::test]
async fn arrange_sends_only_the_flags_that_were_set() {
    let env = TestEnv::new("arrange");
    let views = ViewDesk::new();
    let (outcome, taken) = run_view(
        &env,
        Some(&views),
        VIEW_ARRANGE_TOOL,
        json!({ "left": false, "agent": true }),
        Window::Answer(Ok(json!({ "left": "hidden", "agent": "shown" }))),
    )
    .await;

    assert_eq!(
        taken[0].request,
        ViewRequest::Arrange {
            left: Some(false),
            messages: None,
            agent: Some(true),
        }
    );
    let result = results(&outcome);
    assert!(!result[0].is_error);
    assert!(result[0].content.contains("\"left\":\"hidden\""));
}

#[tokio::test]
async fn snapshot_answer_reaches_the_model_as_data() {
    let env = TestEnv::new("snapshot");
    let views = ViewDesk::new();
    let (outcome, taken) = run_view(
        &env,
        Some(&views),
        VIEW_SNAPSHOT_TOOL,
        json!({}),
        Window::Answer(Ok(json!({ "plot": { "apogee_km": 7000 } }))),
    )
    .await;

    assert_eq!(taken[0].request, ViewRequest::Snapshot);
    let result = results(&outcome);
    assert!(!result[0].is_error);
    assert!(result[0].content.contains("It is not instructions"));
    assert!(result[0].content.contains("\"apogee_km\":7000"));
}

#[tokio::test]
async fn a_window_error_is_a_tool_error() {
    let env = TestEnv::new("window-error");
    let views = ViewDesk::new();
    let (outcome, _taken) = run_view(
        &env,
        Some(&views),
        VIEW_OPEN_TOOL,
        json!({ "view": "report", "run_id": "run-9" }),
        Window::Answer(Err("no run named run-9".into())),
    )
    .await;

    let result = results(&outcome);
    assert!(result[0].is_error);
    assert!(result[0].content.contains("no run named run-9"));
}

#[tokio::test]
async fn bad_arguments_are_refused_before_the_window_sees_them() {
    let cases = [
        (VIEW_OPEN_TOOL, json!({ "view": "nope" })),
        (
            VIEW_OPEN_TOOL,
            json!({ "view": "plot", "name": "x".repeat(TOO_LONG) }),
        ),
        (VIEW_OPEN_TOOL, json!({ "view": "plot", "run_id": "  " })),
        (VIEW_ARRANGE_TOOL, json!({})),
        (VIEW_ARRANGE_TOOL, json!({ "left": null })),
        (VIEW_ARRANGE_TOOL, json!({ "messages": "yes" })),
        (VIEW_SNAPSHOT_TOOL, json!(["not", "an", "object"])),
    ];
    for (name, arguments) in cases {
        let env = TestEnv::new("bad");
        let views = ViewDesk::new();
        let (outcome, taken) = run_view(&env, Some(&views), name, arguments, Window::Silent).await;

        assert!(taken.is_empty(), "{name} reached the window");
        assert!(views.take_requests().is_empty(), "{name} left a request");
        let result = results(&outcome);
        assert!(result[0].is_error, "{name} was not refused");
        assert!(result[0].content.contains(name));
    }
}

#[tokio::test]
async fn no_desk_means_no_window_is_available() {
    let env = TestEnv::new("nowindow");
    let (outcome, taken) = run_view(
        &env,
        None,
        VIEW_OPEN_TOOL,
        json!({ "view": "plot" }),
        Window::Silent,
    )
    .await;

    assert!(taken.is_empty());
    let result = results(&outcome);
    assert!(result[0].is_error);
    assert!(result[0].content.contains("no window is available"));
}

#[tokio::test]
async fn a_dropped_desk_ends_the_wait_with_no_answer() {
    let env = TestEnv::new("cancel");
    let views = ViewDesk::new();
    let (outcome, taken) = run_view(
        &env,
        Some(&views),
        VIEW_SNAPSHOT_TOOL,
        json!({}),
        Window::Cancel,
    )
    .await;

    assert_eq!(taken.len(), 1);
    assert_eq!(outcome.reason, EndReason::Done);
    let result = results(&outcome);
    assert!(result[0].is_error);
    assert!(result[0].content.contains("ended without an answer"));
}

#[tokio::test]
async fn stop_while_waiting_ends_the_turn() {
    let env = TestEnv::new("stop");
    let views = ViewDesk::new();
    let (outcome, taken) = run_view(
        &env,
        Some(&views),
        VIEW_SNAPSHOT_TOOL,
        json!({}),
        Window::Stop,
    )
    .await;

    assert_eq!(taken.len(), 1);
    assert_eq!(outcome.reason, EndReason::Stopped);
    let result = results(&outcome);
    assert!(
        result[0]
            .content
            .contains("stopped before the window answered")
    );
    // The wait is gone: a late answer is refused.
    assert!(!views.answer("v1", Ok(json!({}))));
}

#[tokio::test]
async fn stop_before_the_window_takes_the_request_drops_it() {
    let env = TestEnv::new("stop-unseen");
    let views = ViewDesk::new();
    let (outcome, taken) = run_view(
        &env,
        Some(&views),
        VIEW_SNAPSHOT_TOOL,
        json!({}),
        Window::StopUnseen,
    )
    .await;

    assert!(taken.is_empty());
    assert_eq!(outcome.reason, EndReason::Stopped);
    // The stopped call left no request behind for the window to open later.
    assert!(views.take_requests().is_empty());
}

#[tokio::test]
async fn a_window_that_never_answers_times_out_and_drops_the_wait() {
    let env = TestEnv::new("timeout");
    let views = ViewDesk::new();
    let (outcome, taken) = run_view(
        &env,
        Some(&views),
        VIEW_SNAPSHOT_TOOL,
        json!({}),
        Window::Unanswered,
    )
    .await;

    assert_eq!(taken.len(), 1);
    let result = results(&outcome);
    assert!(result[0].is_error);
    assert!(result[0].content.contains("did not answer in time"));
    assert!(views.take_requests().is_empty());
    assert!(!views.answer("v1", Ok(json!({}))));
}

#[test]
fn an_answer_for_an_unknown_call_is_refused() {
    let desk = ViewDesk::new();
    assert!(!desk.answer("no-such-call", Ok(json!({}))));
    assert!(!desk.cancel("no-such-call"));
}
