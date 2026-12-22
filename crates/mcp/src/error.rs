//! Errors from starting the local MCP socket. No variant carries the token.

use std::io;
use std::path::PathBuf;

/// Why the local socket could not be started, or a file it needs was refused.
#[derive(Debug, thiserror::Error)]
pub enum SocketError {
    /// The folder is a symlink or not a folder. It is left alone.
    #[error("the MCP folder {} is a symlink or not a folder; refused", .0.display())]
    BadFolder(PathBuf),
    /// The socket path is longer than macOS allows for a Unix socket.
    #[error(
        "the MCP socket path {} is {length} bytes; macOS allows at most {limit}. Use a shorter folder",
        .path.display()
    )]
    PathTooLong {
        path: PathBuf,
        length: usize,
        limit: usize,
    },
    /// Something other than a socket is at the socket path. It is left alone.
    #[error("{} exists and is not a socket; refused and left alone", .0.display())]
    NotASocket(PathBuf),
    /// A file the app must create is in the way and is not a plain file.
    #[error("{} exists and is not a plain file; refused and left alone", .0.display())]
    NotAPlainFile(PathBuf),
    /// Another running app is serving the socket.
    #[error("another app is serving {}; this app did not take it over", .0.display())]
    InUse(PathBuf),
    /// A file or folder does not have the mode the app set on it.
    #[error("{} has mode {found:o}, expected {expected:o}", .path.display())]
    BadMode {
        path: PathBuf,
        found: u32,
        expected: u32,
    },
    /// A file system call failed.
    #[error("{}: {source}", .path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}
