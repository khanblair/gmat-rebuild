//! The wait before `run.start`: the server asks the approver before the session sees the call,
//! so the permission check comes after it. A client that leaves during the wait starts nothing.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use app_core::actions::{ActionSession, PendingSummary};
use app_core::permissions::PermissionMode;
use common::{Env, call, connect, request, text_of};
use mcp::{Approver, BoxedFuture, McpServer, Verdict};
use rmcp::model::{CallToolRequest, ClientRequest};
use rmcp::service::PeerRequestOptions;
use serde_json::json;
use tokio::sync::{Notify, oneshot};

/// How long a test waits for the server. A disconnect is noticed after the transport drains.
const WAIT: Duration = Duration::from_secs(30);

type Release = oneshot::Sender<Result<(), String>>;

/// Holds the first `run.start` until the test releases it, and refuses every card.
struct Gate {
    held: Mutex<Option<oneshot::Receiver<Result<(), String>>>>,
    asked: Arc<Notify>,
    /// Told when the server drops the wait, whether or not it ended.
    ended: Arc<Notify>,
    cards: Arc<AtomicUsize>,
}

/// Tells the test when the server drops the wait.
struct Ended(Arc<Notify>);

impl Drop for Ended {
    fn drop(&mut self) {
        self.0.notify_one();
    }
}

impl Approver for Gate {
    fn decide(&self, _request: PendingSummary) -> BoxedFuture<'_, Verdict> {
        self.cards.fetch_add(1, Ordering::SeqCst);
        Box::pin(std::future::ready(Verdict::Refuse("card refused".into())))
    }

    fn before_run_start(&self) -> BoxedFuture<'_, Result<(), String>> {
        let held = self.held.lock().expect("held").take().expect("one wait");
        let ended = Ended(Arc::clone(&self.ended));
        self.asked.notify_one();
        Box::pin(async move {
            let _ended = ended;
            held.await.unwrap_or_else(|_| Err("gate closed".into()))
        })
    }
}

struct Held {
    env: Env,
    session: Arc<ActionSession>,
    server: McpServer,
    release: Release,
    asked: Arc<Notify>,
    ended: Arc<Notify>,
    cards: Arc<AtomicUsize>,
}

fn held(label: &str, mode: PermissionMode) -> Held {
    let env = Env::new(label);
    let session = env.session();
    session.set_mode(mode).expect("mode");
    let (release, receiver) = oneshot::channel();
    let (asked, ended) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    let cards = Arc::new(AtomicUsize::new(0));
    let gate = Gate {
        held: Mutex::new(Some(receiver)),
        asked: Arc::clone(&asked),
        ended: Arc::clone(&ended),
        cards: Arc::clone(&cards),
    };
    let server = McpServer::new(Arc::clone(&session), Arc::new(gate));
    Held {
        env,
        session,
        server,
        release,
        asked,
        ended,
        cards,
    }
}

async fn wait_for(notify: &Notify, what: &str) {
    tokio::time::timeout(WAIT, notify.notified())
        .await
        .unwrap_or_else(|_| panic!("timed out: {what}"));
}

fn run_args() -> serde_json::Value {
    json!({ "path": "m.script" })
}

#[tokio::test]
async fn a_run_with_no_card_starts_only_after_the_wait() {
    let held = held("hold-auto", PermissionMode::Auto);
    let (client, _running) = connect(held.server).await;
    let mut pending = Box::pin(client.call_tool(request("run_start", run_args())));
    tokio::select! {
        _ = &mut pending => panic!("the call finished during the wait"),
        () = wait_for(&held.asked, "the wait") => {}
    }
    assert_eq!(held.env.launches.load(Ordering::SeqCst), 0);

    held.release.send(Ok(())).expect("the server waits");
    let result = pending.await.expect("result");
    assert_ne!(result.is_error, Some(true), "{}", text_of(&result));
    assert_eq!(held.env.launches.load(Ordering::SeqCst), 1);
    assert_eq!(held.cards.load(Ordering::SeqCst), 0);
}

/// The wait never takes the place of the permission check: a mode that changed during the wait
/// is the one that counts, and a run that needs a card still gets one.
#[tokio::test]
async fn the_permission_check_comes_after_the_wait() {
    let held = held("hold-check", PermissionMode::Auto);
    let (client, _running) = connect(held.server).await;
    let mut pending = Box::pin(client.call_tool(request("run_start", run_args())));
    tokio::select! {
        _ = &mut pending => panic!("the call finished during the wait"),
        () = wait_for(&held.asked, "the wait") => {}
    }
    assert_eq!(held.cards.load(Ordering::SeqCst), 0, "no card yet");
    assert!(held.session.pending_requests().expect("pending").is_empty());
    held.session.set_mode(PermissionMode::Ask).expect("mode");

    held.release.send(Ok(())).expect("the server waits");
    let result = pending.await.expect("result");
    assert!(
        text_of(&result).contains("card refused"),
        "{}",
        text_of(&result)
    );
    assert_eq!(held.cards.load(Ordering::SeqCst), 1);
    assert_eq!(held.env.launches.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_cancelled_call_starts_nothing() {
    let held = held("hold-cancel", PermissionMode::Auto);
    let (client, _running) = connect(held.server).await;
    let call_request = CallToolRequest::new(request("run_start", run_args()));
    let pending = client
        .send_cancellable_request(
            ClientRequest::CallToolRequest(call_request),
            PeerRequestOptions::no_options(),
        )
        .await
        .expect("sent");
    wait_for(&held.asked, "the wait").await;

    pending.cancel(None).await.expect("cancel");
    wait_for(&held.ended, "the wait to end").await;
    assert!(held.release.send(Ok(())).is_err(), "nothing waits");
    assert_eq!(held.env.launches.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_disconnected_client_starts_nothing() {
    let held = held("hold-disconnect", PermissionMode::Auto);
    let (client, _running) = connect(held.server).await;
    let mut pending = Box::pin(client.call_tool(request("run_start", run_args())));
    tokio::select! {
        _ = &mut pending => panic!("the call finished during the wait"),
        () = wait_for(&held.asked, "the wait") => {}
    }
    drop(pending);
    let _ = client.cancel().await;

    wait_for(&held.ended, "the wait to end").await;
    assert!(held.release.send(Ok(())).is_err(), "nothing waits");
    assert_eq!(held.env.launches.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_wait_that_ends_in_an_error_refuses_the_call() {
    let held = held("hold-refused", PermissionMode::Auto);
    let (client, _running) = connect(held.server).await;
    held.release
        .send(Err("the app closed".to_string()))
        .expect("held");
    let result = call(&client, "run_start", run_args()).await;
    assert_eq!(result.is_error, Some(true));
    assert!(text_of(&result).contains("the app closed"));
    assert_eq!(held.env.launches.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn other_actions_do_not_wait() {
    let held = held("hold-other", PermissionMode::Auto);
    let (client, _running) = connect(held.server).await;
    let result = call(&client, "run_list", json!({})).await;
    assert_ne!(result.is_error, Some(true), "{}", text_of(&result));
    assert!(!held.release.is_closed(), "the wait was never asked for");
}
