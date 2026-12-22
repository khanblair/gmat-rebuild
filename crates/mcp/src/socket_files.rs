//! File handling for the local socket: the folder, the socket path and the
//! token file. Every check uses `symlink_metadata`, so a link is never followed.

use std::fs::{self, DirBuilder, OpenOptions, Permissions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::UnixStream as StdUnixStream;
use std::path::{Path, PathBuf};

use crate::error::SocketError;
use crate::token::Token;

/// File name of the socket inside the MCP folder.
pub const SOCKET_FILE_NAME: &str = "app.sock";
/// File name of the token inside the MCP folder.
pub const TOKEN_FILE_NAME: &str = "token";
/// Longest socket path in bytes. macOS `sun_path` holds 104 bytes with the NUL.
pub const MAX_SOCKET_PATH_BYTES: usize = 103;

/// The MCP folder when none is given: `~/Library/Application Support/gmat-rebuild/mcp`.
/// `None` when `HOME` is not set.
pub fn default_folder() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(
        Path::new(&home)
            .join("Library")
            .join("Application Support")
            .join("gmat-rebuild")
            .join("mcp"),
    )
}

/// Mode of the MCP folder.
pub const FOLDER_MODE: u32 = 0o700;
/// Mode of the socket and the token file.
pub const FILE_MODE: u32 = 0o600;

/// Identity of a file we created: device and inode. Used so that stop removes
/// only the files this app made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileId {
    dev: u64,
    ino: u64,
}

/// Makes the MCP folder, or checks it is a real folder, and sets mode 0700.
/// Returns true when this call made the folder.
pub fn ensure_folder(folder: &Path) -> Result<bool, SocketError> {
    let mut made = false;
    match fs::symlink_metadata(folder) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
            return Err(SocketError::BadFolder(folder.to_path_buf()));
        }
        Ok(_) => {}
        Err(source) if source.kind() == io::ErrorKind::NotFound => {
            DirBuilder::new()
                .recursive(true)
                .mode(FOLDER_MODE)
                .create(folder)
                .map_err(|source| io_error(folder, source))?;
            made = true;
        }
        Err(source) => return Err(io_error(folder, source)),
    }
    set_mode(folder, FOLDER_MODE)?;
    Ok(made)
}

/// What a start has made so far. Dropping it before `disarm` removes those
/// files and the folder, so a failed start leaves nothing it created.
pub struct Made {
    folder: PathBuf,
    folder_made: bool,
    socket: Option<(PathBuf, FileId)>,
    token: Option<(PathBuf, FileId)>,
}

impl Made {
    pub fn new(folder: &Path, folder_made: bool) -> Self {
        Self {
            folder: folder.to_path_buf(),
            folder_made,
            socket: None,
            token: None,
        }
    }

    pub fn record_socket(&mut self, path: &Path, id: FileId) {
        self.socket = Some((path.to_path_buf(), id));
    }

    pub fn record_token(&mut self, path: &Path, id: FileId) {
        self.token = Some((path.to_path_buf(), id));
    }

    /// Keeps everything made. Call once the start has fully succeeded.
    pub fn disarm(mut self) {
        self.socket = None;
        self.token = None;
        self.folder_made = false;
    }
}

impl Drop for Made {
    fn drop(&mut self) {
        if let Some((path, id)) = self.token.take() {
            remove_if_same(&path, Some(id));
        }
        if let Some((path, id)) = self.socket.take() {
            remove_if_same(&path, Some(id));
        }
        if self.folder_made {
            // Only removes the folder when it is empty, so nothing else is lost.
            let _ = fs::remove_dir(&self.folder);
        }
    }
}

/// Refuses a socket path that is longer than macOS allows.
pub fn check_socket_path_length(path: &Path) -> Result<(), SocketError> {
    let length = path.as_os_str().as_encoded_bytes().len();
    if length > MAX_SOCKET_PATH_BYTES {
        return Err(SocketError::PathTooLong {
            path: path.to_path_buf(),
            length,
            limit: MAX_SOCKET_PATH_BYTES,
        });
    }
    Ok(())
}

/// Clears the socket path for a new socket. A stale socket from a crashed app
/// is removed. A link, another kind of file, or a socket that answers is left
/// alone and refused.
pub fn clear_socket_path(path: &Path) -> Result<(), SocketError> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(source) if source.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(source) => return Err(io_error(path, source)),
    };
    if meta.file_type().is_symlink() || !meta.file_type().is_socket() {
        return Err(SocketError::NotASocket(path.to_path_buf()));
    }
    match StdUnixStream::connect(path) {
        // Something is listening: another running app owns this socket.
        Ok(_probe) => Err(SocketError::InUse(path.to_path_buf())),
        Err(source) if source.kind() == io::ErrorKind::ConnectionRefused => {
            fs::remove_file(path).map_err(|source| io_error(path, source))
        }
        Err(source) => Err(io_error(path, source)),
    }
}

/// Writes the token to a new file with mode 0600. A plain file left by a
/// crashed app is replaced; a link or other kind of file is refused.
pub fn write_token_file(path: &Path, token: &Token) -> Result<FileId, SocketError> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_file() => {
            fs::remove_file(path).map_err(|source| io_error(path, source))?;
        }
        Ok(_) => return Err(SocketError::NotAPlainFile(path.to_path_buf())),
        Err(source) if source.kind() == io::ErrorKind::NotFound => {}
        Err(source) => return Err(io_error(path, source)),
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(FILE_MODE)
        .open(path)
        .map_err(|source| io_error(path, source))?;
    // The file is new, so this call made it: a failure after this point
    // removes it.
    let written = file
        .write_all(token.as_str().as_bytes())
        .map_err(|source| io_error(path, source))
        .and_then(|()| {
            drop(file);
            set_mode(path, FILE_MODE)
        })
        .and_then(|()| file_id(path));
    if written.is_err() {
        let _ = fs::remove_file(path);
    }
    written
}

/// Sets a mode, then checks it took effect.
pub fn set_mode(path: &Path, expected: u32) -> Result<(), SocketError> {
    fs::set_permissions(path, Permissions::from_mode(expected))
        .map_err(|source| io_error(path, source))?;
    let found = fs::symlink_metadata(path)
        .map_err(|source| io_error(path, source))?
        .permissions()
        .mode()
        & 0o777;
    if found != expected {
        return Err(SocketError::BadMode {
            path: path.to_path_buf(),
            found,
            expected,
        });
    }
    Ok(())
}

/// The device and inode of a path, without following a link.
pub fn file_id(path: &Path) -> Result<FileId, SocketError> {
    let meta = fs::symlink_metadata(path).map_err(|source| io_error(path, source))?;
    Ok(FileId {
        dev: meta.dev(),
        ino: meta.ino(),
    })
}

/// Removes a file only when it is still the one this app made.
/// Errors are ignored: the files may already be gone.
pub fn remove_if_same(path: &Path, id: Option<FileId>) {
    let Some(id) = id else { return };
    if file_id(path).is_ok_and(|now| now == id) {
        let _ = fs::remove_file(path);
    }
}

/// Wraps a file system error with the path it came from.
pub fn io_error(path: &Path, source: io::Error) -> SocketError {
    SocketError::Io {
        path: path.to_path_buf(),
        source,
    }
}
