//! The one entry point: serve the MCP server over any async read and write pair.

use rmcp::service::{RunningService, ServerInitializeError};
use rmcp::{RoleServer, ServiceExt};
use tokio::io::{AsyncRead, AsyncWrite};

use crate::server::McpServer;

/// Starts `server` on `read` and `write`, and returns once the MCP handshake
/// is done. Await the returned service's `waiting()` to run until the client
/// disconnects. Stdio, a socket and an in-memory duplex all work the same way.
/// The error is boxed, because the handshake error is large.
pub async fn serve<R, W>(
    server: McpServer,
    read: R,
    write: W,
) -> Result<RunningService<RoleServer, McpServer>, Box<ServerInitializeError>>
where
    R: AsyncRead + Send + Unpin + 'static,
    W: AsyncWrite + Send + Unpin + 'static,
{
    server.serve((read, write)).await.map_err(Box::new)
}
