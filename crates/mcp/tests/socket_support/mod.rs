//! Shared helpers for the local socket tests: folders in temp, raw clients,
//! and waits that always have a time limit.

#![allow(dead_code)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use mcp::{SOCKET_FILE_NAME, TOKEN_FILE_NAME};
use rmcp::ServiceExt;
use rmcp::service::{RoleClient, RunningService};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;

/// Limit for every wait in these tests. A fault fails instead of hanging.
pub const WAIT: Duration = Duration::from_secs(5);

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A short folder in temp, removed on drop. The socket path must stay under
/// 104 bytes, so the label is kept short.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("mcps-{label}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create folder");
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// A child path inside this folder.
    pub fn child(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The socket path inside `folder`.
pub fn socket_path(folder: &Path) -> PathBuf {
    folder.join(SOCKET_FILE_NAME)
}

/// The token text the app wrote for this start.
pub fn read_token(folder: &Path) -> String {
    fs::read_to_string(folder.join(TOKEN_FILE_NAME))
        .expect("token file")
        .trim()
        .to_string()
}

/// The permission bits of a path, without following links.
pub fn mode_of(path: &Path) -> u32 {
    fs::symlink_metadata(path)
        .expect("metadata")
        .permissions()
        .mode()
        & 0o777
}

/// Opens a raw connection to the socket, within the time limit.
pub async fn connect(folder: &Path) -> UnixStream {
    tokio::time::timeout(WAIT, UnixStream::connect(socket_path(folder)))
        .await
        .expect("connect within the time limit")
        .expect("connect to the socket")
}

/// Sends the token line, as the bridge does. Write errors are ignored, since
/// the app may already have closed the connection.
pub async fn send_token(stream: &mut UnixStream, token: &str) {
    let _ = stream.write_all(format!("{token}\n").as_bytes()).await;
}

/// True when the app closes the connection within the time limit. A read
/// that returns data means the connection is still open.
pub async fn closed_within_wait(stream: &mut UnixStream) -> bool {
    let mut buffer = [0u8; 256];
    matches!(
        tokio::time::timeout(WAIT, stream.read(&mut buffer)).await,
        Ok(Ok(0)) | Ok(Err(_))
    )
}

/// True when the connection stays open for `hold`, with no data from the app.
pub async fn open_for(stream: &mut UnixStream, hold: Duration) -> bool {
    let mut buffer = [0u8; 256];
    tokio::time::timeout(hold, stream.read(&mut buffer))
        .await
        .is_err()
}

/// Lists the tools, within the time limit.
pub async fn list_within_wait(client: &RunningService<RoleClient, ()>) -> Vec<rmcp::model::Tool> {
    tokio::time::timeout(WAIT, client.list_all_tools())
        .await
        .expect("list within the time limit")
        .expect("list tools")
}

/// Cancels an MCP client, within the time limit.
pub async fn cancel_within_wait(client: RunningService<RoleClient, ()>) {
    tokio::time::timeout(WAIT, client.cancel())
        .await
        .expect("cancel within the time limit")
        .expect("cancel");
}

/// Runs an MCP client over an authenticated socket connection, within the
/// time limit for the handshake.
pub async fn mcp_client(stream: UnixStream) -> RunningService<RoleClient, ()> {
    let (read, write) = tokio::io::split(stream);
    tokio::time::timeout(WAIT, ().serve((read, write)))
        .await
        .expect("MCP handshake within the time limit")
        .expect("MCP handshake")
}
