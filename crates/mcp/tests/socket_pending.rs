//! Connections that have not sent a token must not hold client slots. They
//! have their own limit, and each one is closed when its token wait ends.

mod common;
mod socket_support;

use std::sync::Arc;
use std::time::Duration;

use common::{Env, RefuseAll};
use mcp::{McpServer, McpSocket, Options};
use socket_support::{
    Folder, cancel_within_wait, closed_within_wait, connect, list_within_wait, mcp_client,
    read_token, send_token,
};

/// Token wait for the test that checks the close time. Short, so it stays quick.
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
async fn silent_connections_do_not_block_a_client_with_the_token() {
    let env = Env::new("pendsilent");
    let folder = Folder::new("pendsilent");
    // Two client slots, and four silent connections: more than the slots.
    // The default token wait is kept, so the silent ones are still open below.
    let options = Options {
        max_clients: 2,
        ..Options::default()
    };
    let socket = start(&env, &folder, options).await;
    let token = read_token(folder.path());

    let mut silent = Vec::new();
    for _ in 0..4 {
        silent.push(connect(folder.path()).await);
    }

    let mut client = connect(folder.path()).await;
    send_token(&mut client, &token).await;
    let mcp = mcp_client(client).await;
    let tools = list_within_wait(&mcp).await;
    assert!(!tools.is_empty());
    cancel_within_wait(mcp).await;

    drop(silent);
    socket.stop().await;
}

#[tokio::test]
async fn silent_connections_are_closed_after_the_limit_and_free_their_places() {
    let env = Env::new("pendclose");
    let folder = Folder::new("pendclose");
    let options = Options {
        max_clients: 1,
        max_pending: 2,
        token_wait: SHORT_WAIT,
    };
    let socket = start(&env, &folder, options).await;
    let token = read_token(folder.path());

    // Two places are waiting for a token. The third connection is over the
    // pending limit, so it is closed at once.
    let mut first = connect(folder.path()).await;
    let mut second = connect(folder.path()).await;
    let mut third = connect(folder.path()).await;
    assert!(closed_within_wait(&mut third).await);

    // The two silent connections are closed when their token wait ends.
    assert!(closed_within_wait(&mut first).await);
    assert!(closed_within_wait(&mut second).await);

    // Their places are free again, so a client with the token is admitted.
    let mut client = connect(folder.path()).await;
    send_token(&mut client, &token).await;
    let mcp = mcp_client(client).await;
    let tools = list_within_wait(&mcp).await;
    assert!(!tools.is_empty());
    cancel_within_wait(mcp).await;

    socket.stop().await;
}
