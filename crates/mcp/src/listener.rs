//! The local socket. It opens a Unix socket in the MCP folder, admits only
//! clients that send the token first, and serves the MCP server to them.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::AsyncReadExt;
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};
use tokio::task::{JoinHandle, JoinSet};

use crate::error::SocketError;
use crate::serve::serve;
use crate::server::McpServer;
use crate::socket_files::{
    FILE_MODE, FileId, Made, SOCKET_FILE_NAME, TOKEN_FILE_NAME, check_socket_path_length,
    clear_socket_path, ensure_folder, file_id, io_error, remove_if_same, set_mode,
    write_token_file,
};
use crate::token::{TOKEN_LEN, Token};

/// Authenticated clients served at once.
pub const DEFAULT_MAX_CLIENTS: usize = 4;
/// Connections waiting to send their token, at once.
pub const DEFAULT_MAX_PENDING: usize = 16;
/// Longest time a new client has to send its token.
pub const DEFAULT_TOKEN_WAIT: Duration = Duration::from_secs(5);

/// Longest time `stop` waits for clients to close before it aborts them.
const STOP_WAIT: Duration = Duration::from_secs(5);
/// Pause after a failed accept, so an error does not spin.
const ACCEPT_RETRY: Duration = Duration::from_millis(50);

/// Limits for the socket. The defaults suit the app; tests use shorter waits.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// Most authenticated clients at once. A client that sends the right
    /// token while all slots are taken is closed at once.
    pub max_clients: usize,
    /// Most connections waiting to send a token at once. A connection over
    /// this limit is closed at once. These waits do not use client slots.
    pub max_pending: usize,
    /// Time a new client has to send its token before it is closed.
    pub token_wait: Duration,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            max_clients: DEFAULT_MAX_CLIENTS,
            max_pending: DEFAULT_MAX_PENDING,
            token_wait: DEFAULT_TOKEN_WAIT,
        }
    }
}

/// A running local socket. Stopping it, or dropping it, closes its clients
/// and removes the socket and token files it made.
pub struct McpSocket {
    folder: PathBuf,
    socket_path: PathBuf,
    token_path: PathBuf,
    socket_id: FileId,
    token_id: FileId,
    stop: Option<watch::Sender<bool>>,
    accept: Option<JoinHandle<()>>,
}

impl McpSocket {
    /// Starts the socket in `folder` with the default limits.
    pub async fn start(folder: &Path, server: McpServer) -> Result<Self, SocketError> {
        Self::start_with(folder, server, Options::default()).await
    }

    /// Starts the socket in `folder`. The folder is made if needed. It must
    /// be a real folder, not a link. Must be called inside a Tokio runtime.
    ///
    /// The socket is bound before the token is written. A start that loses
    /// the socket never touches the token file. A start that fails later
    /// removes what it made.
    pub async fn start_with(
        folder: &Path,
        server: McpServer,
        options: Options,
    ) -> Result<Self, SocketError> {
        let socket_path = folder.join(SOCKET_FILE_NAME);
        let token_path = folder.join(TOKEN_FILE_NAME);
        check_socket_path_length(&socket_path)?;
        let token = Token::random()?;
        let folder_made = ensure_folder(folder)?;
        let mut made = Made::new(folder, folder_made);
        clear_socket_path(&socket_path)?;
        let (listener, socket_id) = bind_socket(&socket_path)?;
        made.record_socket(&socket_path, socket_id);
        let token_id = write_token_file(&token_path, &token)?;
        made.record_token(&token_path, token_id);

        let (stop, stop_rx) = watch::channel(false);
        let shared = Shared::new(server, token, options, stop_rx);
        let accept = tokio::spawn(accept_loop(listener, shared));
        made.disarm();
        Ok(Self {
            folder: folder.to_path_buf(),
            socket_path,
            token_path,
            socket_id,
            token_id,
            stop: Some(stop),
            accept: Some(accept),
        })
    }

    /// The folder the socket lives in.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Stops accepting and closes every client. Returns once the client tasks
    /// have ended, so their connections are closed. Then removes the socket
    /// and token files this socket made.
    pub async fn stop(mut self) {
        self.signal_stop();
        if let Some(mut handle) = self.accept.take() {
            let abort = handle.abort_handle();
            if tokio::time::timeout(STOP_WAIT, &mut handle).await.is_err() {
                abort.abort();
            }
        }
        self.remove_files();
    }

    fn signal_stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(true);
        }
    }

    fn remove_files(&self) {
        remove_if_same(&self.socket_path, Some(self.socket_id));
        remove_if_same(&self.token_path, Some(self.token_id));
    }
}

impl Drop for McpSocket {
    fn drop(&mut self) {
        // Drop cannot wait, so clients are aborted here rather than closed
        // one by one. Use `stop` to wait for them.
        self.signal_stop();
        if let Some(handle) = self.accept.take() {
            handle.abort();
        }
        self.remove_files();
    }
}

impl fmt::Debug for McpSocket {
    // The token is left out on purpose.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("McpSocket")
            .field("folder", &self.folder)
            .finish_non_exhaustive()
    }
}

/// Binds the socket and sets its mode. If the mode cannot be set, the socket
/// is removed, since this call made it.
fn bind_socket(path: &Path) -> Result<(UnixListener, FileId), SocketError> {
    let listener = UnixListener::bind(path).map_err(|source| io_error(path, source))?;
    match set_mode(path, FILE_MODE).and_then(|()| file_id(path)) {
        Ok(id) => Ok((listener, id)),
        Err(err) => {
            let _ = fs::remove_file(path);
            Err(err)
        }
    }
}

/// What each client task needs. Cloned per client; the semaphores are shared.
#[derive(Clone)]
struct Shared {
    server: McpServer,
    token: Token,
    token_wait: Duration,
    /// Connections that have not sent a token yet.
    pending: Arc<Semaphore>,
    /// Authenticated clients being served.
    slots: Arc<Semaphore>,
    stop: watch::Receiver<bool>,
}

impl Shared {
    fn new(server: McpServer, token: Token, options: Options, stop: watch::Receiver<bool>) -> Self {
        Self {
            server,
            token,
            token_wait: options.token_wait,
            pending: Arc::new(Semaphore::new(options.max_pending)),
            slots: Arc::new(Semaphore::new(options.max_clients)),
            stop,
        }
    }
}

/// Accepts clients until the stop signal. Then waits for the client tasks to
/// end on their own. Any still running after the limit are aborted.
async fn accept_loop(listener: UnixListener, shared: Shared) {
    let mut clients = JoinSet::new();
    let mut stop = shared.stop.clone();
    loop {
        tokio::select! {
            _ = stop.changed() => break,
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => admit(&mut clients, &shared, stream),
                Err(_) => tokio::time::sleep(ACCEPT_RETRY).await,
            },
            Some(_) = clients.join_next(), if !clients.is_empty() => {}
        }
    }
    let drained = tokio::time::timeout(STOP_WAIT, async {
        while clients.join_next().await.is_some() {}
    })
    .await;
    if drained.is_err() {
        clients.shutdown().await;
    }
}

/// Starts a task for a new connection if a pending place is free. Otherwise
/// the stream is dropped, which closes it.
fn admit(clients: &mut JoinSet<()>, shared: &Shared, stream: UnixStream) {
    let Ok(pending) = Arc::clone(&shared.pending).try_acquire_owned() else {
        return;
    };
    clients.spawn(serve_client(stream, shared.clone(), pending));
}

/// Checks the token, then serves MCP on the stream until the client leaves
/// or the socket stops. A connection holds a pending place only until it
/// authenticates, so silent connections never use a client slot. The slot is
/// held for the whole time the client is served, so it bounds the clients.
/// On stop, the MCP service is cancelled and awaited, so its transport is
/// closed before this task ends.
async fn serve_client(mut stream: UnixStream, shared: Shared, pending: OwnedSemaphorePermit) {
    let mut stop = shared.stop.clone();
    if !authenticate(&mut stream, &shared.token, shared.token_wait, &mut stop).await {
        return;
    }
    drop(pending);
    let Ok(_slot) = Arc::clone(&shared.slots).try_acquire_owned() else {
        return;
    };
    let (read, write) = tokio::io::split(stream);
    // A client that fails the MCP handshake is simply disconnected.
    let Ok(running) = serve(shared.server.clone(), read, write).await else {
        return;
    };
    let cancel = running.cancellation_token();
    let waiting = running.waiting();
    tokio::pin!(waiting);
    tokio::select! {
        _ = &mut waiting => {}
        _ = stop.changed() => {
            cancel.cancel();
            let _ = waiting.await;
        }
    }
}

/// Reads exactly the token and one newline, within the time limit. Reading
/// exactly this many bytes means no MCP byte is read ahead and lost. Returns
/// false at once when the socket stops.
async fn authenticate(
    stream: &mut UnixStream,
    token: &Token,
    token_wait: Duration,
    stop: &mut watch::Receiver<bool>,
) -> bool {
    let mut line = [0u8; TOKEN_LEN + 1];
    let read = tokio::select! {
        _ = stop.changed() => return false,
        timed = tokio::time::timeout(token_wait, stream.read_exact(&mut line)) => timed,
    };
    matches!(read, Ok(Ok(_))) && line[TOKEN_LEN] == b'\n' && token.matches(&line[..TOKEN_LEN])
}
