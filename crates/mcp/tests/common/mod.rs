//! Shared fixtures: a temp workspace, a fake run launcher, approvers, and an
//! in-process MCP client over a duplex stream.

#![allow(dead_code)]

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use app_core::actions::{ActionError, ActionSession, MINIMAL_MISSION_SCRIPT, PendingSummary};
use app_core::audit::{AuditLog, RotationConfig};
use app_core::run_check::CleanChecker;
use app_core::run_registry::{LaunchedRun, RunControl, RunLaunchError, RunLauncher};
use engine_client::{LaunchConfig, RunEvent};
use futures::channel::mpsc::{self, Sender};
use mcp::{Approver, BoxedFuture, McpServer, Verdict, serve};
use rmcp::ServiceExt;
use rmcp::model::{CallToolRequestParams, CallToolResult};
use rmcp::service::{RoleClient, RoleServer, RunningService};
use serde_json::{Map, Value};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A temp folder with a workspace, an audit log and a fake launcher.
pub struct Env {
    pub root: PathBuf,
    pub workspace: PathBuf,
    pub audit: Arc<AuditLog>,
    pub launches: Arc<AtomicUsize>,
}

impl Env {
    pub fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("mcp-{label}-{}-{id}", std::process::id()));
        let workspace = root.join("workspace");
        fs::create_dir_all(&workspace).expect("create workspace");
        fs::write(workspace.join("m.script"), MINIMAL_MISSION_SCRIPT).expect("write mission");
        let audit = AuditLog::open(root.join("audit.jsonl"), RotationConfig::default())
            .expect("open audit log");
        Self {
            root,
            workspace,
            audit: Arc::new(audit),
            launches: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// A session with a fake launcher and a clean pre-run check.
    pub fn session(&self) -> Arc<ActionSession> {
        let launcher = FakeLauncher {
            launches: Arc::clone(&self.launches),
        };
        Arc::new(
            ActionSession::new(&self.workspace, Arc::clone(&self.audit))
                .expect("session")
                .with_engine_paths("host", "engine")
                .with_run_checker(Arc::new(CleanChecker))
                .with_run_launcher(Arc::new(launcher)),
        )
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Counts launches. A launched run's event sender lives in its control, so
/// stopping the run drops it and closes the stream, as a real host exit does.
struct FakeLauncher {
    launches: Arc<AtomicUsize>,
}

#[derive(Default)]
struct FakeControl {
    sender: Mutex<Option<Sender<RunEvent>>>,
}

impl RunControl for FakeControl {
    fn start(&self) -> Result<(), RunLaunchError> {
        Ok(())
    }

    fn stop(&self) -> Result<(), RunLaunchError> {
        self.sender.lock().unwrap().take();
        Ok(())
    }
}

impl RunLauncher for FakeLauncher {
    fn launch(&self, _config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError> {
        self.launches.fetch_add(1, Ordering::SeqCst);
        let (sender, receiver) = mpsc::channel(16);
        Ok(LaunchedRun {
            control: Box::new(FakeControl {
                sender: Mutex::new(Some(sender)),
            }),
            events: receiver,
        })
    }
}

/// Approves every pending request, running it on a blocking thread.
pub struct ApproveAll {
    pub session: Arc<ActionSession>,
}

impl Approver for ApproveAll {
    fn decide(&self, request: PendingSummary) -> BoxedFuture<'_, Verdict> {
        let session = Arc::clone(&self.session);
        let id = request.id;
        let run = Box::pin(async move {
            tokio::task::spawn_blocking(move || session.approve(&id))
                .await
                .expect("approve thread")
        });
        Box::pin(std::future::ready(Verdict::Approve(run)))
    }
}

/// Refuses every pending request. It does not touch the session: the server
/// must reject the request itself.
pub struct RefuseAll;

impl Approver for RefuseAll {
    fn decide(&self, _request: PendingSummary) -> BoxedFuture<'_, Verdict> {
        Box::pin(std::future::ready(Verdict::Refuse(
            "refused by the user".to_string(),
        )))
    }
}

/// Never decides and does nothing by itself. The server must reject the
/// request when the wait ends.
pub struct Silent {
    pub seen: Option<Arc<tokio::sync::Notify>>,
}

impl Approver for Silent {
    fn decide(&self, _request: PendingSummary) -> BoxedFuture<'_, Verdict> {
        if let Some(seen) = &self.seen {
            seen.notify_one();
        }
        Box::pin(std::future::pending::<Verdict>())
    }
}

/// Approves with the given request id instead of the pending one, so the
/// approval fails when the id is stale or unknown.
pub struct ApproveWithId {
    pub session: Arc<ActionSession>,
    pub id: String,
}

impl Approver for ApproveWithId {
    fn decide(&self, _request: PendingSummary) -> BoxedFuture<'_, Verdict> {
        let session = Arc::clone(&self.session);
        let id = self.id.clone();
        let run = Box::pin(async move {
            tokio::task::spawn_blocking(move || session.approve(&id))
                .await
                .expect("approve thread")
        });
        Box::pin(std::future::ready(Verdict::Approve(run)))
    }
}

/// Approves, but the approved run fails.
pub struct ApproveFailing;

impl Approver for ApproveFailing {
    fn decide(&self, _request: PendingSummary) -> BoxedFuture<'_, Verdict> {
        let run = Box::pin(std::future::ready(Err(ActionError::PermissionRefused {
            action: "run.start".to_string(),
        })));
        Box::pin(std::future::ready(Verdict::Approve(run)))
    }
}

/// Starts the server and a client on one in-memory duplex stream.
pub async fn connect(
    server: McpServer,
) -> (
    RunningService<RoleClient, ()>,
    RunningService<RoleServer, McpServer>,
) {
    let (client_end, server_end) = tokio::io::duplex(1 << 16);
    let (client_read, client_write) = tokio::io::split(client_end);
    let (server_read, server_write) = tokio::io::split(server_end);
    let (client, running) = tokio::join!(
        ().serve((client_read, client_write)),
        serve(server, server_read, server_write)
    );
    (
        client.expect("client handshake"),
        running.expect("server handshake"),
    )
}

/// The call as a request, with JSON object arguments.
pub fn request(name: &str, args: Value) -> CallToolRequestParams {
    let map: Map<String, Value> = match args {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    CallToolRequestParams::new(name.to_string()).with_arguments(map)
}

/// Calls a tool and returns its result. Panics on a protocol error.
pub async fn call(
    client: &RunningService<RoleClient, ()>,
    name: &str,
    args: Value,
) -> CallToolResult {
    client
        .call_tool(request(name, args))
        .await
        .expect("tool call should return a result, not a protocol error")
}

/// All text of a tool result, joined by newlines.
pub fn text_of(result: &CallToolResult) -> String {
    result
        .content
        .iter()
        .filter_map(|block| block.as_text())
        .map(|text| text.text.clone())
        .collect::<Vec<_>>()
        .join("\n")
}
