//! A pending request is withdrawn when its time limit passes or the client
//! disconnects. The approver does nothing by itself, so the server must
//! reject the request. Either way no run starts and nothing stays pending.

mod common;

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use app_core::audit::{Actor, AuditResult};
use app_core::permissions::PermissionMode;
use common::{Env, Silent, call, connect, request, text_of};
use mcp::McpServer;
use serde_json::json;
use tokio::sync::Notify;

#[tokio::test]
async fn time_limit_withdraws_the_request_and_starts_nothing() {
    let env = Env::new("timeout");
    let session = env.session();
    session.set_mode(PermissionMode::Ask).expect("mode");
    let server = McpServer::new(Arc::clone(&session), Arc::new(Silent { seen: None }))
        .with_approval_limit(Duration::from_millis(100));
    let (client, _running) = connect(server).await;

    let result = call(&client, "run_start", json!({ "path": "m.script" })).await;
    assert_eq!(result.is_error, Some(true));
    assert!(
        text_of(&result).contains("time limit"),
        "{}",
        text_of(&result)
    );
    assert_eq!(env.launches.load(Ordering::SeqCst), 0);
    assert!(session.pending_requests().expect("pending").is_empty());

    let entries = env.audit.read_all().expect("read audit").entries;
    assert!(
        entries.iter().any(|entry| {
            entry.actor == Actor::Mcp
                && entry.action == "run.start"
                && entry.result == AuditResult::Refused
        }),
        "no MCP refusal audit entry for run.start: {entries:?}"
    );
}

#[tokio::test]
async fn disconnect_withdraws_a_pending_request() {
    let env = Env::new("disconnect");
    let session = env.session();
    session.set_mode(PermissionMode::Ask).expect("mode");
    let seen = Arc::new(Notify::new());
    let server = McpServer::new(
        Arc::clone(&session),
        Arc::new(Silent {
            seen: Some(Arc::clone(&seen)),
        }),
    );
    let (client, _running) = connect(server).await;

    let mut pending_call =
        Box::pin(client.call_tool(request("run_start", json!({ "path": "m.script" }))));
    tokio::select! {
        _ = &mut pending_call => panic!("the call finished before any decision"),
        () = seen.notified() => {}
        () = tokio::time::sleep(Duration::from_secs(10)) => {
            panic!("the approver never saw the request")
        }
    }
    drop(pending_call);
    let _ = client.cancel().await;

    // The server stops the call when the connection ends, which can take a
    // few seconds while it drains responses. Then it rejects the request.
    let started = Instant::now();
    while !session.pending_requests().expect("pending").is_empty() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the pending request was not withdrawn after the disconnect"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(env.launches.load(Ordering::SeqCst), 0);
}
