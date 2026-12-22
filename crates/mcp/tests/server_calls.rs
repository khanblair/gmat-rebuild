//! The MCP server over an in-process client: tool list, approved and refused
//! runs, read-only edits, dotted names, failing approvals, output limits and
//! audit actors.

mod common;

use std::sync::Arc;
use std::sync::atomic::Ordering;

use app_core::actions::{ActionSession, list_actions};
use app_core::audit::Actor;
use app_core::permissions::PermissionMode;
use common::{ApproveAll, ApproveFailing, ApproveWithId, Env, RefuseAll, call, connect, text_of};
use mcp::{Approver, McpServer};
use serde_json::{Value, json};

fn server(session: &Arc<ActionSession>, approver: Arc<dyn Approver>) -> McpServer {
    McpServer::new(Arc::clone(session), approver)
}

#[tokio::test]
async fn tool_list_equals_the_action_registry() {
    let env = Env::new("tools");
    let session = env.session();
    let (client, _running) = connect(server(&session, Arc::new(RefuseAll))).await;

    let tools = client.list_all_tools().await.expect("list tools");
    let specs = list_actions();
    assert_eq!(tools.len(), specs.len());
    for (tool, spec) in tools.iter().zip(&specs) {
        assert_eq!(tool.name, spec.tool_name);
        assert_eq!(tool.description.as_deref(), Some(spec.description));
        let schema = Value::Object(tool.input_schema.as_ref().clone());
        assert_eq!(schema, spec.input_schema, "schema of {}", spec.tool_name);
    }
}

#[tokio::test]
async fn unknown_tool_is_a_tool_error() {
    let env = Env::new("unknown");
    let session = env.session();
    let (client, _running) = connect(server(&session, Arc::new(RefuseAll))).await;

    let result = call(&client, "no_such_tool", json!({})).await;
    assert_eq!(result.is_error, Some(true));
    assert!(text_of(&result).contains("unknown action"));
}

#[tokio::test]
async fn dotted_action_name_is_refused_as_unknown() {
    let env = Env::new("dotted");
    let session = env.session();
    session.set_mode(PermissionMode::Auto).expect("mode");
    let (client, _running) = connect(server(&session, Arc::new(RefuseAll))).await;

    let result = call(&client, "run.start", json!({ "path": "m.script" })).await;
    assert_eq!(result.is_error, Some(true));
    assert!(
        text_of(&result).contains("unknown action"),
        "{}",
        text_of(&result)
    );
    assert_eq!(env.launches.load(Ordering::SeqCst), 0);

    let result = call(&client, "mission.new", json!({ "path": "new.script" })).await;
    assert_eq!(result.is_error, Some(true));
    assert!(!env.workspace.join("new.script").exists());
}

#[tokio::test]
async fn ask_mode_approved_run_starts_and_its_status_is_read() {
    let env = Env::new("approved");
    let session = env.session();
    session.set_mode(PermissionMode::Ask).expect("mode");
    let approver = ApproveAll {
        session: Arc::clone(&session),
    };
    let (client, _running) = connect(server(&session, Arc::new(approver))).await;

    let started = call(&client, "run_start", json!({ "path": "m.script" })).await;
    assert_ne!(started.is_error, Some(true), "{}", text_of(&started));
    let started_json: Value = serde_json::from_str(&text_of(&started)).expect("json");
    let run_id = started_json["run_id"].as_str().expect("run id").to_string();
    assert_eq!(env.launches.load(Ordering::SeqCst), 1);

    let status = call(&client, "run_status", json!({ "run_id": run_id })).await;
    assert_ne!(status.is_error, Some(true), "{}", text_of(&status));
    let status_text = text_of(&status);
    assert!(status_text.contains(&run_id), "{status_text}");
    assert!(status_text.contains("\"live\":true"), "{status_text}");

    let results = call(&client, "results_list", json!({ "run_id": run_id })).await;
    assert_ne!(results.is_error, Some(true), "{}", text_of(&results));

    assert!(session.pending_requests().expect("pending").is_empty());
}

#[tokio::test]
async fn refused_run_starts_nothing_and_leaves_nothing_pending() {
    let env = Env::new("refused");
    let session = env.session();
    session.set_mode(PermissionMode::Ask).expect("mode");
    let (client, _running) = connect(server(&session, Arc::new(RefuseAll))).await;

    let result = call(&client, "run_start", json!({ "path": "m.script" })).await;
    assert_eq!(result.is_error, Some(true));
    assert!(text_of(&result).contains("refused by the user"));
    assert_eq!(env.launches.load(Ordering::SeqCst), 0);
    assert!(session.pending_requests().expect("pending").is_empty());
}

#[tokio::test]
async fn approved_run_that_fails_is_a_tool_error() {
    let env = Env::new("approved-error");
    let session = env.session();
    session.set_mode(PermissionMode::Ask).expect("mode");
    let (client, _running) = connect(server(&session, Arc::new(ApproveFailing))).await;

    let result = call(&client, "run_start", json!({ "path": "m.script" })).await;
    assert_eq!(result.is_error, Some(true));
    assert!(text_of(&result).contains("refused by permission policy"));
    assert_eq!(env.launches.load(Ordering::SeqCst), 0);
    assert!(session.pending_requests().expect("pending").is_empty());
}

#[tokio::test]
async fn stale_request_id_at_approval_is_a_tool_error() {
    let env = Env::new("stale");
    let session = env.session();
    session.set_mode(PermissionMode::Ask).expect("mode");
    let approver = ApproveWithId {
        session: Arc::clone(&session),
        id: "req-missing".to_string(),
    };
    let (client, _running) = connect(server(&session, Arc::new(approver))).await;

    let result = call(&client, "run_start", json!({ "path": "m.script" })).await;
    assert_eq!(result.is_error, Some(true));
    assert!(
        text_of(&result).contains("unknown or already used pending request"),
        "{}",
        text_of(&result)
    );
    assert_eq!(env.launches.load(Ordering::SeqCst), 0);
    assert!(session.pending_requests().expect("pending").is_empty());
}

#[tokio::test]
async fn large_result_arrives_cut() {
    let env = Env::new("cut");
    let session = env.session();
    let line = "x".repeat(120);
    let text: String = (0..2000).map(|_| format!("{line}\n")).collect();
    std::fs::write(env.workspace.join("big.script"), text).expect("write big file");
    let (client, _running) = connect(server(&session, Arc::new(RefuseAll))).await;

    let result = call(&client, "script_read", json!({ "path": "big.script" })).await;
    assert_ne!(result.is_error, Some(true), "{}", text_of(&result));
    let body = text_of(&result);
    assert!(body.contains("[cut:"), "result was not cut");
    assert!(
        body.len() <= 40 * 1024,
        "cut result is {} bytes",
        body.len()
    );
}

#[tokio::test]
async fn read_only_refuses_an_edit() {
    let env = Env::new("read-only");
    let session = env.session();
    session.set_mode(PermissionMode::ReadOnly).expect("mode");
    let (client, _running) = connect(server(&session, Arc::new(RefuseAll))).await;

    let result = call(&client, "mission_new", json!({ "path": "new.script" })).await;
    assert_eq!(result.is_error, Some(true));
    assert!(text_of(&result).contains("refused by permission policy"));
    assert!(!env.workspace.join("new.script").exists());
}

#[tokio::test]
async fn calls_are_audited_with_the_mcp_actor() {
    let env = Env::new("audit");
    let session = env.session();
    session.set_mode(PermissionMode::ReadOnly).expect("mode");
    let (client, _running) = connect(server(&session, Arc::new(RefuseAll))).await;

    let _ = call(&client, "mission_new", json!({ "path": "new.script" })).await;
    let entries = env.audit.read_all().expect("read audit").entries;
    assert!(
        entries
            .iter()
            .any(|entry| entry.actor == Actor::Mcp && entry.action == "mission.new"),
        "no MCP audit entry for mission.new: {entries:?}"
    );
}
