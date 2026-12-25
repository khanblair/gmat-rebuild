//! The MCP server: lists the action tools and runs their calls.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use app_core::actions::{ActionHandle, ActionSession, CallOutcome, PendingSummary};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, Implementation, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerConfig,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData as McpError, RoleServer, ServerHandler};
use serde_json::Value;

use crate::approval::{Approver, Verdict};
use crate::output::{error_result, output_result};
use crate::tools::{action_name, tool_list};

/// Longest time a pending request waits for the approver's decision.
pub const DEFAULT_APPROVAL_LIMIT: Duration = Duration::from_secs(300);

/// The action the approver may hold before the session sees it.
const RUN_START: &str = "run.start";
/// The result of a call whose client left while it waited.
const WITHDRAWN: &str = "the client cancelled or disconnected; the request was withdrawn";

/// The app's actions as MCP tools, for one client connection.
#[derive(Clone)]
pub struct McpServer {
    session: Arc<ActionSession>,
    handle: Arc<ActionHandle>,
    approver: Arc<dyn Approver>,
    approval_limit: Duration,
}

impl McpServer {
    /// Serves the session's MCP handle. Pending requests go to `approver`.
    /// The server keeps the session so it can reject a request that ends
    /// without an approval.
    pub fn new(session: Arc<ActionSession>, approver: Arc<dyn Approver>) -> Self {
        let handle = Arc::new(session.mcp_handle());
        Self {
            session,
            handle,
            approver,
            approval_limit: DEFAULT_APPROVAL_LIMIT,
        }
    }

    /// Changes how long a pending request waits for a decision.
    pub fn with_approval_limit(mut self, limit: Duration) -> Self {
        self.approval_limit = limit;
        self
    }

    /// Runs one call and returns its tool result. Every refusal and action
    /// error becomes a tool error. `withdrawn` resolves when the client
    /// cancels or disconnects.
    async fn run_call<W>(&self, tool_name: &str, args: Value, withdrawn: W) -> CallToolResult
    where
        W: Future<Output = ()> + Send,
    {
        // Only the names in `tool_list()` may run. The session is never asked
        // about any other name, so a dotted `group.verb` name is refused here.
        let Some(name) = action_name(tool_name) else {
            return error_result(format!("unknown action: {tool_name}"));
        };
        tokio::pin!(withdrawn);
        if name == RUN_START {
            // A client that has left must not start a run when the wait ends.
            let held = tokio::select! {
                biased;
                () = &mut withdrawn => Err(WITHDRAWN.to_string()),
                held = self.approver.before_run_start() => held,
            };
            if let Err(reason) = held {
                return error_result(reason);
            }
        }
        match self.invoke(name.to_string(), args).await {
            Err(message) => error_result(message),
            Ok(CallOutcome::Completed { output }) => output_result(&output),
            Ok(CallOutcome::Pending { request }) => self.decide_pending(request, withdrawn).await,
        }
    }

    /// Calls the session on a blocking thread, since `ActionHandle::call` is synchronous.
    async fn invoke(&self, name: String, args: Value) -> Result<CallOutcome, String> {
        let handle = Arc::clone(&self.handle);
        match tokio::task::spawn_blocking(move || handle.call(&name, args)).await {
            Ok(Ok(outcome)) => Ok(outcome),
            Ok(Err(err)) => Err(err.to_string()),
            Err(_) => Err("the action thread stopped early".to_string()),
        }
    }

    /// Rejects a request in the session on a blocking thread. A request that
    /// is already gone is not an error here, so the result is ignored.
    async fn reject(&self, id: String) {
        let session = Arc::clone(&self.session);
        let _ = tokio::task::spawn_blocking(move || session.reject(&id)).await;
    }

    /// Waits for the approver under the time limit. A cancel, a time limit or
    /// a refusal rejects the request here, so the session never keeps it.
    /// The approver's future is dropped on a cancel or a time limit.
    async fn decide_pending<W>(&self, request: PendingSummary, withdrawn: W) -> CallToolResult
    where
        W: Future<Output = ()> + Send,
    {
        let limit = self.approval_limit;
        let id = request.id.clone();
        let decision = self.approver.decide(request);
        let verdict = tokio::select! {
            () = withdrawn => {
                self.reject(id).await;
                return error_result(WITHDRAWN.to_string());
            }
            timed = tokio::time::timeout(limit, decision) => match timed {
                Ok(verdict) => verdict,
                Err(_) => {
                    self.reject(id).await;
                    return error_result(
                        "no decision within the time limit; the request was withdrawn".to_string(),
                    );
                }
            },
        };
        match verdict {
            Verdict::Refuse(reason) => {
                self.reject(id).await;
                error_result(reason)
            }
            // Once approved, the run is awaited even if the client has left.
            Verdict::Approve(run) => match run.await {
                Ok(output) => output_result(&output),
                Err(err) => {
                    // The approval failed, so the request may still be pending.
                    self.reject(id).await;
                    error_result(err.to_string())
                }
            },
        }
    }
}

impl ServerHandler for McpServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_server_info(
            Implementation::new("gmat-rebuild", env!("CARGO_PKG_VERSION")),
        )
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        Ok(ListToolsResult::with_all_items(tool_list()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        let args = Value::Object(request.arguments.unwrap_or_default());
        let result = self
            .run_call(&request.name, args, context.ct.cancelled())
            .await;
        Ok(CallToolResponse::Complete(result))
    }
}
