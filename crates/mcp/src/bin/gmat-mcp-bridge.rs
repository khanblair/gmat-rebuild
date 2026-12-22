//! `gmat-mcp-bridge`: passes an MCP client's stdio to the app's local socket.
//!
//! Usage: `gmat-mcp-bridge [MCP_FOLDER]`. Without an argument the folder is
//! `~/Library/Application Support/gmat-rebuild/mcp`. Only protocol bytes go to
//! stdout. Messages for people go to stderr.

#![forbid(unsafe_code)]

use std::fs;
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use mcp::{SOCKET_FILE_NAME, TOKEN_FILE_NAME, default_folder};

const NOT_RUNNING: &str = "the app is not running; start it, then try again";
const REFUSED: &str = "the app closed the connection without a reply; the token or the client limit refused this bridge";

fn main() -> ExitCode {
    let folder = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .or_else(default_folder);
    let Some(folder) = folder else {
        eprintln!("gmat-mcp-bridge: HOME is not set; give the MCP folder as an argument");
        return ExitCode::FAILURE;
    };
    match run(&folder) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("gmat-mcp-bridge: {message}");
            ExitCode::FAILURE
        }
    }
}

/// Connects, sends the token line, then copies both ways until the socket
/// closes. Returning ends the process, which also ends the stdin thread.
///
/// The app closing the socket with no reply, while the client still has
/// stdin open, means the app refused us. That is an error.
fn run(folder: &Path) -> Result<(), String> {
    let token =
        fs::read_to_string(folder.join(TOKEN_FILE_NAME)).map_err(|_| NOT_RUNNING.to_string())?;
    let socket =
        UnixStream::connect(folder.join(SOCKET_FILE_NAME)).map_err(|_| NOT_RUNNING.to_string())?;
    let mut writer = socket
        .try_clone()
        .map_err(|err| format!("cannot copy the socket handle: {err}"))?;
    writer
        .write_all(format!("{}\n", token.trim()).as_bytes())
        .and_then(|()| writer.flush())
        .map_err(|_| "the app closed the connection before the handshake".to_string())?;

    let client_left = Arc::new(AtomicBool::new(false));
    let left = Arc::clone(&client_left);
    let to_app = thread::spawn(move || {
        // A stdin error or end of input means the client has left. The flag is
        // set before the close, so the reader below sees it.
        let _ = pump(io::stdin(), &mut writer);
        left.store(true, Ordering::SeqCst);
        let _ = writer.shutdown(Shutdown::Write);
    });
    let copied = pump(socket, io::stdout())
        .map_err(|err| format!("cannot copy the app's replies to stdout: {err}"))?;
    // The app closed its side. The stdin thread may still block on a read,
    // so the process exits without waiting for it.
    drop(to_app);
    if copied == 0 && !client_left.load(Ordering::SeqCst) {
        return Err(REFUSED.to_string());
    }
    Ok(())
}

/// Copies `from` to `to` in chunks, flushing after each one, until `from`
/// ends or fails. Returns the number of bytes copied.
fn pump(mut from: impl Read, mut to: impl Write) -> io::Result<u64> {
    let mut buffer = [0u8; 8192];
    let mut total = 0u64;
    loop {
        let count = match from.read(&mut buffer) {
            Ok(0) => return Ok(total),
            Ok(count) => count,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        };
        to.write_all(&buffer[..count])?;
        to.flush()?;
        total += u64::try_from(count).unwrap_or(u64::MAX);
    }
}
