//! The local socket's files: folder and socket modes, token files, stop and
//! drop cleanup, and refusals of links, other files, live sockets and long paths.

mod common;
mod socket_support;

use std::fs;
use std::os::unix::fs::FileTypeExt;
use std::os::unix::net::UnixListener as StdUnixListener;
use std::sync::Arc;

use common::{Env, RefuseAll};
use mcp::{McpServer, McpSocket, SocketError};
use socket_support::{
    Folder, cancel_within_wait, closed_within_wait, connect, mcp_client, mode_of, read_token,
    send_token, socket_path,
};

fn server(env: &Env) -> McpServer {
    McpServer::new(env.session(), Arc::new(RefuseAll))
}

fn is_hex_token(text: &str) -> bool {
    text.len() == mcp::TOKEN_LEN && text.bytes().all(|b| b.is_ascii_hexdigit())
}

#[tokio::test]
async fn start_makes_folder_socket_and_token_with_the_set_modes() {
    let env = Env::new("modes");
    let folder = Folder::new("modes");
    let socket = McpSocket::start(folder.path(), server(&env))
        .await
        .expect("start");

    assert_eq!(mode_of(folder.path()), 0o700);
    assert_eq!(mode_of(&socket_path(folder.path())), 0o600);
    assert!(
        fs::symlink_metadata(socket_path(folder.path()))
            .expect("socket")
            .file_type()
            .is_socket()
    );
    assert_eq!(mode_of(&folder.child("token")), 0o600);
    assert!(is_hex_token(&read_token(folder.path())));
    socket.stop().await;
}

#[tokio::test]
async fn each_start_makes_a_new_token() {
    let env = Env::new("newtoken");
    let folder = Folder::new("newtoken");
    let first = McpSocket::start(folder.path(), server(&env))
        .await
        .expect("first start");
    let first_token = read_token(folder.path());
    first.stop().await;

    let second = McpSocket::start(folder.path(), server(&env))
        .await
        .expect("second start");
    let second_token = read_token(folder.path());
    second.stop().await;

    assert_ne!(first_token, second_token);
}

#[tokio::test]
async fn stop_closes_clients_and_removes_the_socket_and_token() {
    let env = Env::new("stop");
    let folder = Folder::new("stop");
    let socket = McpSocket::start(folder.path(), server(&env))
        .await
        .expect("start");
    let token = read_token(folder.path());
    let mut client = connect(folder.path()).await;
    send_token(&mut client, &token).await;

    socket.stop().await;

    assert!(closed_within_wait(&mut client).await, "client stayed open");
    assert!(!socket_path(folder.path()).exists());
    assert!(!folder.child("token").exists());
}

#[tokio::test]
async fn drop_also_removes_the_socket_and_token() {
    let env = Env::new("drop");
    let folder = Folder::new("drop");
    let socket = McpSocket::start(folder.path(), server(&env))
        .await
        .expect("start");
    drop(socket);

    assert!(!socket_path(folder.path()).exists());
    assert!(!folder.child("token").exists());
}

#[tokio::test]
async fn a_symlinked_folder_is_refused_and_its_target_untouched() {
    let env = Env::new("linkdir");
    let target = Folder::new("linkdir-target");
    fs::write(target.child("keep.txt"), "keep").expect("write");
    let link = Folder::new("linkdir-link");
    let link_path = link.child("mcp");
    std::os::unix::fs::symlink(target.path(), &link_path).expect("symlink");

    let err = McpSocket::start(&link_path, server(&env))
        .await
        .expect_err("a symlinked folder must be refused");

    assert!(matches!(err, SocketError::BadFolder(_)), "{err}");
    assert_eq!(
        fs::read_to_string(target.child("keep.txt")).unwrap(),
        "keep"
    );
    assert!(!target.child("app.sock").exists());
    assert!(!target.child("token").exists());
    assert!(
        fs::symlink_metadata(&link_path)
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

#[tokio::test]
async fn a_symlink_at_the_socket_path_is_refused_and_left_alone() {
    let env = Env::new("linksock");
    let folder = Folder::new("linksock");
    fs::write(folder.child("target.txt"), "keep").expect("write");
    std::os::unix::fs::symlink(folder.child("target.txt"), socket_path(folder.path()))
        .expect("symlink");

    let err = McpSocket::start(folder.path(), server(&env))
        .await
        .expect_err("a symlink at the socket path must be refused");

    assert!(matches!(err, SocketError::NotASocket(_)), "{err}");
    assert_eq!(
        fs::read_to_string(folder.child("target.txt")).unwrap(),
        "keep"
    );
    assert!(
        fs::symlink_metadata(socket_path(folder.path()))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(!folder.child("token").exists());
}

#[tokio::test]
async fn a_plain_file_at_the_socket_path_is_refused_and_left_alone() {
    let env = Env::new("plainsock");
    let folder = Folder::new("plainsock");
    fs::write(socket_path(folder.path()), "keep").expect("write");

    let err = McpSocket::start(folder.path(), server(&env))
        .await
        .expect_err("a plain file at the socket path must be refused");

    assert!(matches!(err, SocketError::NotASocket(_)), "{err}");
    assert_eq!(
        fs::read_to_string(socket_path(folder.path())).unwrap(),
        "keep"
    );
}

#[tokio::test]
async fn a_stale_socket_from_a_crashed_app_is_replaced() {
    let env = Env::new("stale");
    let folder = Folder::new("stale");
    // Binding and dropping the listener leaves a socket file with no server.
    drop(StdUnixListener::bind(socket_path(folder.path())).expect("bind"));
    assert!(socket_path(folder.path()).exists());

    let socket = McpSocket::start(folder.path(), server(&env))
        .await
        .expect("a stale socket is replaced");
    let token = read_token(folder.path());
    let mut client = connect(folder.path()).await;
    send_token(&mut client, &token).await;
    let running = mcp_client(client).await;
    cancel_within_wait(running).await;
    socket.stop().await;
}

#[tokio::test]
async fn a_socket_another_app_is_serving_is_not_taken_over() {
    let env = Env::new("inuse");
    let folder = Folder::new("inuse");
    let running_app = McpSocket::start(folder.path(), server(&env))
        .await
        .expect("first app");
    let token_before = read_token(folder.path());

    let err = McpSocket::start(folder.path(), server(&env))
        .await
        .expect_err("a second app must not take the socket");

    assert!(matches!(err, SocketError::InUse(_)), "{err}");
    assert!(!err.to_string().contains(&token_before));
    assert_eq!(read_token(folder.path()), token_before);
    let mut client = connect(folder.path()).await;
    send_token(&mut client, &token_before).await;
    cancel_within_wait(mcp_client(client).await).await;
    running_app.stop().await;
}

#[tokio::test]
async fn a_socket_path_too_long_for_macos_gives_a_clear_error() {
    let env = Env::new("long");
    let root = Folder::new("long");
    let long_folder = root.child(&"x".repeat(90));

    let err = McpSocket::start(&long_folder, server(&env))
        .await
        .expect_err("a long path must be refused");

    assert!(matches!(err, SocketError::PathTooLong { .. }), "{err}");
    assert!(
        err.to_string().contains("macOS allows at most 103"),
        "{err}"
    );
    assert!(
        !long_folder.exists(),
        "no folder is made for a refused path"
    );
}

#[tokio::test]
async fn a_symlink_at_the_token_path_is_refused_and_left_alone() {
    let env = Env::new("linktoken");
    let folder = Folder::new("linktoken");
    fs::write(folder.child("target.txt"), "keep").expect("write");
    std::os::unix::fs::symlink(folder.child("target.txt"), folder.child("token")).expect("symlink");

    let err = McpSocket::start(folder.path(), server(&env))
        .await
        .expect_err("a symlink at the token path must be refused");

    assert!(matches!(err, SocketError::NotAPlainFile(_)), "{err}");
    assert_eq!(
        fs::read_to_string(folder.child("target.txt")).unwrap(),
        "keep"
    );
    assert!(
        fs::symlink_metadata(folder.child("token"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    // The socket was bound first, so the failed start must have removed it.
    assert!(!socket_path(folder.path()).exists());
}

#[tokio::test]
async fn a_directory_at_the_token_path_is_refused_and_leaves_no_socket() {
    let env = Env::new("dirtoken");
    let folder = Folder::new("dirtoken");
    fs::create_dir(folder.child("token")).expect("mkdir");

    let err = McpSocket::start(folder.path(), server(&env))
        .await
        .expect_err("a directory at the token path must be refused");

    assert!(matches!(err, SocketError::NotAPlainFile(_)), "{err}");
    assert!(folder.child("token").is_dir());
    assert!(
        !socket_path(folder.path()).exists(),
        "a failed start must remove the socket it bound"
    );
}

#[tokio::test]
async fn the_debug_output_and_errors_never_show_the_token() {
    let env = Env::new("debug");
    let folder = Folder::new("debug");
    let socket = McpSocket::start(folder.path(), server(&env))
        .await
        .expect("start");
    let token = read_token(folder.path());

    assert!(!format!("{socket:?}").contains(&token));
    let err = McpSocket::start(folder.path(), server(&env))
        .await
        .expect_err("second start refused");
    assert!(!format!("{err:?}").contains(&token));
    assert!(!err.to_string().contains(&token));
    socket.stop().await;
}
