//! The socket job: starts and stops the MCP listener for the open mission, one job at a time.
//! A job that is no longer the newest does nothing, so it never replaces a newer socket.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::agent_wiring::permissions::apply_desired_mode;
use app_core::actions::ActionSession;
use mcp::{McpServer, McpSocket};
use tokio::sync::mpsc;
use ui::components::PermissionMode;

use crate::mcp_approval::{McpEvent, window_approver};

/// The socket the window holds, with the generation that started it.
pub(crate) type SocketSlot = Arc<Mutex<Option<(u64, McpSocket)>>>;

pub(crate) fn lock_slot(slot: &SocketSlot) -> MutexGuard<'_, Option<(u64, McpSocket)>> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a socket start needs, gathered on the interface thread.
pub(crate) struct SocketStart {
    pub(crate) folder: PathBuf,
    pub(crate) session: Arc<ActionSession>,
    pub(crate) desired: Arc<Mutex<PermissionMode>>,
    pub(crate) events: mpsc::UnboundedSender<McpEvent>,
    pub(crate) limit: Option<Duration>,
}

/// Builds the socket on the calling (background) thread: sets the session mode, then starts the
/// listener on the runtime.
pub(crate) fn start_socket(
    start: SocketStart,
    runtime: &tokio::runtime::Runtime,
) -> Result<McpSocket, String> {
    apply_desired_mode(Arc::clone(&start.session), Arc::clone(&start.desired))?;
    let approver = window_approver(Arc::clone(&start.session), start.events);
    let mut server = McpServer::new(start.session, approver);
    if let Some(limit) = start.limit {
        server = server.with_approval_limit(limit);
    }
    runtime
        .block_on(McpSocket::start(&start.folder, server))
        .map_err(|err| err.to_string())
}

/// One socket start, run on a background thread under the slot lock.
pub(crate) struct SocketJob {
    pub(crate) generation: u64,
    pub(crate) current: Arc<AtomicU64>,
    pub(crate) slot: SocketSlot,
    pub(crate) runtime: Arc<tokio::runtime::Runtime>,
    pub(crate) start: SocketStart,
}

/// What a socket job ended with.
pub(crate) enum SocketOutcome {
    Live,
    /// The socket could not start. The text is the error's own message.
    Failed(String),
    /// A newer start or stop came first, so nothing was kept.
    Stale,
}

impl SocketJob {
    /// Stops the socket it replaces to completion, then starts the new one. A job that is no
    /// longer the newest does nothing, so it never replaces or deletes a newer socket.
    pub(crate) fn run(self) -> SocketOutcome {
        let mut slot = lock_slot(&self.slot);
        if self.current.load(Ordering::SeqCst) != self.generation {
            return SocketOutcome::Stale;
        }
        if let Some((_, older)) = slot.take() {
            self.runtime.block_on(older.stop());
        }
        let socket = match start_socket(self.start, &self.runtime) {
            Ok(socket) => socket,
            Err(err) => return SocketOutcome::Failed(err),
        };
        if self.current.load(Ordering::SeqCst) == self.generation {
            *slot = Some((self.generation, socket));
            SocketOutcome::Live
        } else {
            // A stop arrived while the socket was starting: it is not kept.
            self.runtime.block_on(socket.stop());
            SocketOutcome::Stale
        }
    }
}

/// Stops the sockets of generations before `before`, to completion. A socket of this or a newer
/// generation is left alone.
pub(crate) fn stop_older_sockets(
    slot: &SocketSlot,
    runtime: &tokio::runtime::Runtime,
    before: u64,
) {
    let mut guard = lock_slot(slot);
    let older = matches!(guard.as_ref(), Some((generation, _)) if *generation < before);
    if older && let Some((_, socket)) = guard.take() {
        runtime.block_on(socket.stop());
    }
}
