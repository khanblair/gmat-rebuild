//! Who may talk to the socket: the token must come first, in full and on time.
//! A wrong, missing, oversized or late token closes the connection before any
//! MCP traffic, and the number of clients at once is bounded.

mod common;
mod socket_support;

use std::sync::Arc;
use std::time::Duration;

use common::{Env, RefuseAll};
use mcp::{McpServer, McpSocket, Options};
use socket_support::{
    Folder, cancel_within_wait, closed_within_wait, connect, list_within_wait, mcp_client,
    open_for, read_token, send_token,
};
use tokio::io::AsyncWriteExt;

/// Token wait for the tests that check timing. Short, so the tests stay quick.
const SHORT_WAIT: Duration = Duration::from_millis(200);

fn server(env: &Env) -> McpServer {
    McpServer::new(env.session(), Arc::new(RefuseAll))
}

async fn start(env: &Env, folder: &Folder, options: Options) -> McpSocket {
    McpSocket::start_with(folder.path(), server(env), options)
        .await
        .expect("start")
}

#[tokio::test]
async fn the_right_token_then_mcp_works() {
    let env = Env::new("authok");
    let folder = Folder::new("authok");
    let socket = start(&env, &folder, Options::default()).await;
    let token = read_token(folder.path());

    let mut stream = connect(folder.path()).await;
    send_token(&mut stream, &token).await;
    let client = mcp_client(stream).await;
    let tools = list_within_wait(&client).await;
    assert!(!tools.is_empty());
    cancel_within_wait(client).await;
    socket.stop().await;
}

#[tokio::test]
async fn a_wrong_token_is_closed_before_any_mcp_traffic() {
    let env = Env::new("authwrong");
    let folder = Folder::new("authwrong");
    let socket = start(&env, &folder, Options::default()).await;
    let token = read_token(folder.path());
    // The same length as the real token, with the last character changed.
    let mut wrong = token.clone();
    let last = if wrong.ends_with('0') { '1' } else { '0' };
    wrong.pop();
    wrong.push(last);

    let mut stream = connect(folder.path()).await;
    send_token(&mut stream, &wrong).await;

    assert!(closed_within_wait(&mut stream).await);
    socket.stop().await;
}

#[tokio::test]
async fn a_missing_token_is_closed_after_the_wait() {
    let env = Env::new("authmissing");
    let folder = Folder::new("authmissing");
    let options = Options {
        token_wait: SHORT_WAIT,
        ..Options::default()
    };
    let socket = start(&env, &folder, options).await;

    let mut stream = connect(folder.path()).await;

    assert!(closed_within_wait(&mut stream).await);
    socket.stop().await;
}

#[tokio::test]
async fn an_oversized_token_is_closed() {
    let env = Env::new("authlong");
    let folder = Folder::new("authlong");
    let socket = start(&env, &folder, Options::default()).await;
    let token = read_token(folder.path());

    let mut stream = connect(folder.path()).await;
    // The real token, then more text where the newline should be.
    let _ = stream
        .write_all(
            format!(
                "{token}xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\n"
            )
            .as_bytes(),
        )
        .await;

    assert!(closed_within_wait(&mut stream).await);
    socket.stop().await;
}

#[tokio::test]
async fn a_token_with_no_newline_is_closed_after_the_wait() {
    let env = Env::new("authnonl");
    let folder = Folder::new("authnonl");
    let options = Options {
        token_wait: SHORT_WAIT,
        ..Options::default()
    };
    let socket = start(&env, &folder, options).await;
    let token = read_token(folder.path());

    let mut stream = connect(folder.path()).await;
    let _ = stream.write_all(token.as_bytes()).await;

    assert!(closed_within_wait(&mut stream).await);
    socket.stop().await;
}

#[tokio::test]
async fn a_late_token_is_closed() {
    let env = Env::new("authlate");
    let folder = Folder::new("authlate");
    let options = Options {
        token_wait: SHORT_WAIT,
        ..Options::default()
    };
    let socket = start(&env, &folder, options).await;
    let token = read_token(folder.path());

    let mut stream = connect(folder.path()).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    send_token(&mut stream, &token).await;

    assert!(closed_within_wait(&mut stream).await);
    socket.stop().await;
}

#[tokio::test]
async fn mcp_traffic_before_the_token_is_closed() {
    let env = Env::new("authmcp");
    let folder = Folder::new("authmcp");
    let options = Options {
        token_wait: SHORT_WAIT,
        ..Options::default()
    };
    let socket = start(&env, &folder, options).await;

    let mut stream = connect(folder.path()).await;
    let initialize = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#;
    send_token(&mut stream, initialize).await;

    assert!(closed_within_wait(&mut stream).await);
    socket.stop().await;
}

#[tokio::test]
async fn clients_at_once_are_bounded_and_a_slot_frees_when_a_client_leaves() {
    let env = Env::new("authbound");
    let folder = Folder::new("authbound");
    let options = Options {
        max_clients: 2,
        ..Options::default()
    };
    let socket = start(&env, &folder, options).await;
    let token = read_token(folder.path());

    // Two authenticated clients hold both slots. They send no MCP, so they wait.
    let mut first = connect(folder.path()).await;
    send_token(&mut first, &token).await;
    let mut second = connect(folder.path()).await;
    send_token(&mut second, &token).await;
    assert!(open_for(&mut first, SHORT_WAIT).await);
    assert!(open_for(&mut second, SHORT_WAIT).await);

    // A third client is closed at once, even with the right token.
    let mut third = connect(folder.path()).await;
    send_token(&mut third, &token).await;
    assert!(closed_within_wait(&mut third).await);

    // Leaving frees a slot. A new client is then admitted.
    drop(first);
    let mut admitted = false;
    for _ in 0..100 {
        let mut next = connect(folder.path()).await;
        send_token(&mut next, &token).await;
        if open_for(&mut next, SHORT_WAIT).await {
            admitted = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(admitted, "no slot was freed after a client left");
    socket.stop().await;
}
