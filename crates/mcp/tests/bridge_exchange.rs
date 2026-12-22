//! The `gmat-mcp-bridge` binary: a full MCP exchange from an rmcp client
//! through the bridge to the app's socket, the bridge's exit when the app is
//! not running, and its exit when the client closes stdin.

mod common;
mod socket_support;

use std::fs;
use std::io::{Read, Write};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use common::{Env, RefuseAll, call, text_of};
use mcp::{McpServer, McpSocket, Options, default_folder, tool_list};
use rmcp::ServiceExt;
use serde_json::json;
use socket_support::{
    Folder, WAIT, cancel_within_wait, connect, list_within_wait, open_for, read_token, send_token,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::runtime::Handle;

const BRIDGE: &str = env!("CARGO_BIN_EXE_gmat-mcp-bridge");

fn server(env: &Env) -> McpServer {
    McpServer::new(env.session(), Arc::new(RefuseAll))
}

fn spawn_bridge(folder: &Folder) -> Child {
    Command::new(BRIDGE)
        .arg(folder.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn the bridge binary")
}

/// Waits for the child to exit, within the time limit. Kills it on timeout.
fn wait_with_limit(child: &mut Child) -> Option<ExitStatus> {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if let Some(status) = child.try_wait().expect("try_wait") {
            return Some(status);
        }
        thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
    None
}

/// Joins a child's stdio to an in-memory duplex, so an rmcp client can run
/// over the child process. Two blocking threads copy the bytes.
fn pipe_to_child(
    child: &mut Child,
) -> (
    ReadHalf<tokio::io::DuplexStream>,
    WriteHalf<tokio::io::DuplexStream>,
) {
    let mut child_in = child.stdin.take().expect("child stdin");
    let mut child_out = child.stdout.take().expect("child stdout");
    let (client_end, bridge_end) = tokio::io::duplex(1 << 16);
    let (mut from_client, mut to_client) = tokio::io::split(bridge_end);
    let runtime = Handle::current();
    let to_child_runtime = runtime.clone();
    thread::spawn(move || {
        let mut buffer = [0u8; 4096];
        loop {
            let count = match to_child_runtime.block_on(from_client.read(&mut buffer)) {
                Ok(0) | Err(_) => break,
                Ok(count) => count,
            };
            if child_in.write_all(&buffer[..count]).is_err() {
                break;
            }
        }
    });
    thread::spawn(move || {
        let mut buffer = [0u8; 4096];
        loop {
            let count = match child_out.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(count) => count,
            };
            if runtime
                .block_on(to_client.write_all(&buffer[..count]))
                .is_err()
            {
                break;
            }
        }
    });
    tokio::io::split(client_end)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_full_mcp_exchange_runs_through_the_bridge_binary() {
    let env = Env::new("bridge");
    let folder = Folder::new("bridge");
    let socket = McpSocket::start(folder.path(), server(&env))
        .await
        .expect("start the socket");
    let mut child = spawn_bridge(&folder);

    let (read, write) = pipe_to_child(&mut child);
    let client = tokio::time::timeout(WAIT, ().serve((read, write)))
        .await
        .expect("handshake within the time limit")
        .expect("MCP handshake through the bridge");
    let tools = list_within_wait(&client).await;
    assert_eq!(tools.len(), tool_list().len());

    let result = tokio::time::timeout(WAIT, call(&client, "no_such_tool", json!({})))
        .await
        .expect("call within the time limit");
    assert_eq!(result.is_error, Some(true));
    assert!(text_of(&result).contains("unknown action"));

    cancel_within_wait(client).await;
    socket.stop().await;
    let _ = child.kill();
    let _ = child.wait();
}

/// Waits for the child, within the time limit, and reads its stderr.
fn finish(mut child: Child) -> (Option<ExitStatus>, String) {
    let status = wait_with_limit(&mut child);
    let mut stderr = String::new();
    if let Some(mut pipe) = child.stderr.take() {
        let _ = pipe.read_to_string(&mut stderr);
    }
    (status, stderr)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_bridge_exits_non_zero_when_the_app_refuses_a_wrong_token() {
    let env = Env::new("bridge-wrong");
    let folder = Folder::new("bridge-wrong");
    let socket = McpSocket::start(folder.path(), server(&env))
        .await
        .expect("start the socket");
    // The bridge reads this token and sends it. It is the right length but
    // not the app's token, so the app closes the connection with no reply.
    fs::write(folder.child("token"), "f".repeat(mcp::TOKEN_LEN)).expect("overwrite token");
    // The bridge's stdin stays open, so the client has not left.
    let child = spawn_bridge(&folder);

    let (status, stderr) = tokio::task::spawn_blocking(move || finish(child))
        .await
        .expect("wait thread");

    assert!(status.is_some_and(|status| !status.success()));
    assert!(stderr.contains("without a reply"), "{stderr}");
    socket.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_bridge_exits_non_zero_when_the_client_limit_is_full() {
    let env = Env::new("bridge-full");
    let folder = Folder::new("bridge-full");
    let options = Options {
        max_clients: 1,
        ..Options::default()
    };
    let socket = McpSocket::start_with(folder.path(), server(&env), options)
        .await
        .expect("start the socket");
    // A held client takes the only slot and sends no MCP, so it stays open.
    let token = read_token(folder.path());
    let mut held = connect(folder.path()).await;
    send_token(&mut held, &token).await;
    assert!(open_for(&mut held, Duration::from_millis(200)).await);
    let child = spawn_bridge(&folder);

    let (status, stderr) = tokio::task::spawn_blocking(move || finish(child))
        .await
        .expect("wait thread");

    assert!(status.is_some_and(|status| !status.success()));
    assert!(stderr.contains("without a reply"), "{stderr}");
    drop(held);
    socket.stop().await;
}

#[test]
fn the_bridge_exits_with_a_message_when_the_app_is_not_running() {
    let folder = Folder::new("bridge-off");
    let mut child = spawn_bridge(&folder);

    let status = wait_with_limit(&mut child).expect("bridge exits on its own");
    let mut stdout = Vec::new();
    child
        .stdout
        .take()
        .expect("stdout")
        .read_to_end(&mut stdout)
        .expect("read stdout");
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .expect("stderr")
        .read_to_string(&mut stderr)
        .expect("read stderr");

    assert!(!status.success());
    assert!(stdout.is_empty(), "stdout must carry only protocol bytes");
    assert!(stderr.contains("the app is not running"), "{stderr}");
}

#[test]
fn a_stale_token_with_no_socket_is_reported_as_not_running() {
    let folder = Folder::new("bridge-stale");
    fs::write(folder.child("token"), "0123abcd").expect("write token");
    let mut child = spawn_bridge(&folder);

    let status = wait_with_limit(&mut child).expect("bridge exits on its own");

    assert!(!status.success());
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .expect("stderr")
        .read_to_string(&mut stderr)
        .expect("read stderr");
    assert!(stderr.contains("the app is not running"), "{stderr}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_bridge_exits_when_the_client_closes_stdin() {
    let env = Env::new("bridge-eof");
    let folder = Folder::new("bridge-eof");
    let socket = McpSocket::start(folder.path(), server(&env))
        .await
        .expect("start the socket");
    let mut child = spawn_bridge(&folder);
    // The bridge sends the token itself. Closing stdin ends the app's input,
    // so the app closes the connection and the bridge exits.
    drop(child.stdin.take());

    let status = tokio::task::spawn_blocking(move || wait_with_limit(&mut child))
        .await
        .expect("wait thread");

    assert!(status.is_some_and(|status| status.success()));
    socket.stop().await;
}

#[test]
fn the_default_folder_is_under_application_support() {
    let folder = default_folder().expect("HOME is set in the test environment");
    assert!(folder.ends_with("Library/Application Support/gmat-rebuild/mcp"));
}
