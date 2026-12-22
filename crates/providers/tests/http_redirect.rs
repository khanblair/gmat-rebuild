//! A provider must not follow a redirect, so the key never reaches the second address.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::Duration;

use futures::StreamExt;
use providers::{GenAiProvider, Message, Provider, ProviderConfig, ProviderKind};

#[test]
fn redirect_answer_is_not_followed() {
    // The second address must get no request. It is non-blocking so a stray
    // connection shows up as an accepted socket instead of a hang.
    let second = TcpListener::bind("127.0.0.1:0").expect("bind second listener");
    second.set_nonblocking(true).expect("non-blocking listener");
    let second_addr = second.local_addr().expect("second addr");

    let first = TcpListener::bind("127.0.0.1:0").expect("bind first listener");
    let first_addr = first.local_addr().expect("first addr");
    let redirect = format!(
        "HTTP/1.1 302 Found\r\nLocation: http://{second_addr}/moved\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    thread::spawn(move || {
        if let Ok((mut stream, _)) = first.accept() {
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let _ = stream.write_all(redirect.as_bytes());
        }
    });

    let provider = GenAiProvider::new(ProviderConfig {
        kind: ProviderKind::Anthropic,
        model: "claude-test-model".to_string(),
        api_key: "sk-redirect-test".to_string(),
        base_url: Some(format!("http://{first_addr}")),
    })
    .expect("provider");

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    let messages = [Message::User("hello".to_string())];
    // A followed redirect would wait on the silent second listener, so bound the wait.
    let outcome = runtime.block_on(async {
        let call = async {
            match provider.stream(&messages, &[]).await {
                Ok(mut events) => events.next().await.map(|event| event.is_err()),
                Err(_) => Some(true),
            }
        };
        tokio::time::timeout(Duration::from_secs(10), call)
            .await
            .unwrap_or(None)
    });

    assert_eq!(outcome, Some(true), "the 302 answer must end in an error");
    assert!(
        second.accept().is_err(),
        "the redirect target must receive no connection"
    );
}
