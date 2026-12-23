//! An MCP client starts a run in ask mode, the user approves it, and the
//! client reads the run's status, results list, a report and solver progress.
//! The run uses the fake launcher from `common`, so no engine runs.

mod common;

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use app_core::actions::{ActionError, ActionOutput, ActionSession, PendingSummary, RESERVED_DIR};
use app_core::permissions::PermissionMode;
use common::{Env, call, connect, text_of};
use mcp::{Approver, BoxedFuture, McpServer, Verdict};
use rmcp::service::{RoleClient, RunningService};
use serde_json::{Value, json};

/// Records the action of each pending request it sees, then approves it.
struct RecordingApprover {
    session: Arc<ActionSession>,
    seen: Arc<Mutex<Vec<String>>>,
}

impl Approver for RecordingApprover {
    fn decide(&self, request: PendingSummary) -> BoxedFuture<'_, Verdict> {
        self.seen
            .lock()
            .expect("seen actions")
            .push(request.action.clone());
        let session = Arc::clone(&self.session);
        let id = request.id;
        let run: BoxedFuture<'static, Result<ActionOutput, ActionError>> = Box::pin(async move {
            tokio::task::spawn_blocking(move || session.approve(&id))
                .await
                .expect("approve thread")
        });
        Box::pin(std::future::ready(Verdict::Approve(run)))
    }
}

#[tokio::test]
async fn ask_mode_run_is_approved_then_its_results_are_read() {
    let env = Env::new("run-results");
    let session = env.session();
    session.set_mode(PermissionMode::Ask).expect("mode");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let approver = RecordingApprover {
        session: Arc::clone(&session),
        seen: Arc::clone(&seen),
    };
    let server = McpServer::new(Arc::clone(&session), Arc::new(approver));
    let (client, _running) = connect(server).await;

    check_progress_schema(&client).await;
    let run_id = start_approved_run(&env, &session, &client, &seen).await;
    write_report(&env, &run_id);
    check_status_and_results(&client, &run_id).await;
    check_progress(&client, &run_id).await;
}

/// The tool list carries results.progress with its argument schema.
async fn check_progress_schema(client: &RunningService<RoleClient, ()>) {
    let tools = client.list_all_tools().await.expect("list tools");
    let progress_tool = tools
        .iter()
        .find(|tool| tool.name == "results_progress")
        .expect("results_progress is in the tool list");
    let schema = Value::Object(progress_tool.input_schema.as_ref().clone());
    assert_eq!(schema["required"], json!(["run_id"]));
    assert!(schema["properties"]["run_id"].is_object(), "{schema}");
}

/// The client asks to start a run; the user approves the pending request.
/// Returns the id of the started run.
async fn start_approved_run(
    env: &Env,
    session: &ActionSession,
    client: &RunningService<RoleClient, ()>,
    seen: &Mutex<Vec<String>>,
) -> String {
    let started = call(client, "run_start", json!({ "path": "m.script" })).await;
    assert_ne!(started.is_error, Some(true), "{}", text_of(&started));
    let started_json: Value = serde_json::from_str(&text_of(&started)).expect("json");
    let run_id = started_json["run_id"].as_str().expect("run id").to_string();
    assert_eq!(env.launches.load(Ordering::SeqCst), 1);
    assert_eq!(*seen.lock().expect("seen actions"), vec!["run.start"]);
    assert!(session.pending_requests().expect("pending").is_empty());
    run_id
}

/// The run writes a report into its output folder.
fn write_report(env: &Env, run_id: &str) {
    let output = env
        .workspace
        .join(RESERVED_DIR)
        .join("runs")
        .join(run_id)
        .join("output");
    std::fs::create_dir_all(&output).expect("output folder");
    std::fs::write(output.join("report.txt"), "Report line\n").expect("write report");
}

/// The status shows the run as live, the results list names the report,
/// and results.read returns the report's text.
async fn check_status_and_results(client: &RunningService<RoleClient, ()>, run_id: &str) {
    let status = call(client, "run_status", json!({ "run_id": run_id })).await;
    assert_ne!(status.is_error, Some(true), "{}", text_of(&status));
    assert!(
        text_of(&status).contains("\"live\":true"),
        "{}",
        text_of(&status)
    );

    let listed = call(client, "results_list", json!({ "run_id": run_id })).await;
    assert_ne!(listed.is_error, Some(true), "{}", text_of(&listed));
    assert!(
        text_of(&listed).contains("report.txt"),
        "{}",
        text_of(&listed)
    );

    let report = call(
        client,
        "results_read",
        json!({ "run_id": run_id, "path": "report.txt" }),
    )
    .await;
    assert_ne!(report.is_error, Some(true), "{}", text_of(&report));
    assert!(
        text_of(&report).contains("Report line"),
        "{}",
        text_of(&report)
    );
}

/// Solver progress is read with results.progress, with the run's outcome.
async fn check_progress(client: &RunningService<RoleClient, ()>, run_id: &str) {
    let progress = call(client, "results_progress", json!({ "run_id": run_id })).await;
    assert_ne!(progress.is_error, Some(true), "{}", text_of(&progress));
    let progress_json: Value = serde_json::from_str(&text_of(&progress)).expect("json");
    assert_eq!(progress_json["run_id"].as_str(), Some(run_id));
    assert_eq!(progress_json["live"], json!(true));
    assert_eq!(progress_json["truncated"], json!(false));
}
