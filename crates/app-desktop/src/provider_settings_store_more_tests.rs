//! More tests for the provider settings file and key work: a successful connection test
//! that checks the key was sent, and failures in the key store and the settings write.
//! Temp folder, `MemoryKeyStore` and a local listener on 127.0.0.1 only.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use providers::{KeyStore, KeyStoreError, MemoryKeyStore, Secret};
use ui::components::{ProviderKind, ProviderStatus};

use crate::provider_settings_store::{
    ProviderStorage, SaveRequest, TestRequest, run_save, run_test,
};
use crate::provider_settings_store_tests::Fixture;

pub(crate) const FAKE_KEY: &str = "fake-provider-key-for-more-tests-0001";

/// One OpenAI-style streamed reply with a single text chunk, then the end marker.
pub(crate) const STREAM_OK: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {\"id\":\"chatcmpl-1\",\"object\":\"chat.completion.chunk\",\"created\":1,\"model\":\"gpt-test-1\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"OK\"},\"finish_reason\":null}]}\n\ndata: [DONE]\n\n";

/// Answers the first request that is not a model list with `reply` and sends the request
/// text it read. A save with a new key reads the list first; that gets an empty one.
pub(crate) fn capture_listener(reply: &'static [u8]) -> (String, mpsc::Receiver<String>) {
    const NO_MODELS: &[u8] =
        b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"data\":[]}";
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind local listener");
    let addr = listener.local_addr().expect("local address");
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut buf = [0_u8; 8192];
            let n = stream.read(&mut buf).unwrap_or(0);
            if buf[..n].starts_with(b"GET ") {
                let _ = stream.write_all(NO_MODELS);
                continue;
            }
            let _ = tx.send(String::from_utf8_lossy(&buf[..n]).into_owned());
            let _ = stream.write_all(reply);
            break;
        }
    });
    (format!("http://{addr}/v1"), rx)
}

/// Accepts one connection and never answers it.
pub(crate) fn stall_listener() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind local listener");
    let addr = listener.local_addr().expect("local address");
    thread::spawn(move || {
        if let Ok((_stream, _)) = listener.accept() {
            thread::sleep(Duration::from_secs(3));
        }
    });
    format!("http://{addr}/v1")
}

/// A key store whose `set` always fails. Reads and deletes go to the memory store.
pub(crate) struct RefusingSet(pub(crate) Arc<MemoryKeyStore>);

impl KeyStore for RefusingSet {
    fn get(&self, provider_id: &str) -> Result<Option<Secret>, KeyStoreError> {
        self.0.get(provider_id)
    }

    fn set(&self, provider_id: &str, _key: &Secret) -> Result<(), KeyStoreError> {
        Err(KeyStoreError::Backend {
            provider: provider_id.to_owned(),
            reason: "refused by test".to_owned(),
        })
    }

    fn delete(&self, provider_id: &str) -> Result<(), KeyStoreError> {
        self.0.delete(provider_id)
    }
}

/// Makes the settings folder read-only, so the next settings write fails.
pub(crate) fn lock_folder(fixture: &Fixture) {
    fs::set_permissions(&fixture.dir, fs::Permissions::from_mode(0o500)).expect("lock folder");
}

pub(crate) fn unlock_folder(fixture: &Fixture) {
    fs::set_permissions(&fixture.dir, fs::Permissions::from_mode(0o700)).expect("unlock folder");
}

fn save_request(
    provider: ProviderKind,
    api_key: Option<&str>,
    model: &str,
    base_url: Option<&str>,
) -> SaveRequest {
    SaveRequest {
        provider,
        api_key: api_key.map(str::to_owned),
        model: model.to_owned(),
        base_url: base_url.map(str::to_owned),
    }
}

#[test]
fn a_successful_test_sends_the_stored_key_to_the_loopback_listener() {
    let fixture = Fixture::new("more-ok");
    let (url, request_text) = capture_listener(STREAM_OK);
    let saved = run_save(
        &fixture.storage,
        save_request(
            ProviderKind::OpenAi,
            Some(FAKE_KEY),
            "gpt-test-1",
            Some(&url),
        ),
    );
    assert_eq!(saved.result, Ok(()));

    let outcome = run_test(
        &fixture.storage,
        TestRequest {
            provider: ProviderKind::OpenAi,
            model: "gpt-test-1".to_owned(),
            base_url: Some(url.clone()),
            key_typed: false,
        },
        Duration::from_secs(10),
    );
    assert_eq!(outcome.result, Ok(()), "a 200 stream must pass the test");
    assert_eq!(outcome.ok_status, ProviderStatus::Ready);
    assert_eq!(outcome.has_key, Some(true));

    let sent = request_text
        .recv_timeout(Duration::from_secs(5))
        .expect("listener saw a request");
    assert!(sent.starts_with("POST "), "request was: {sent}");
    assert!(
        sent.contains(FAKE_KEY),
        "stored key was not sent to 127.0.0.1"
    );
    assert!(url.starts_with("http://127.0.0.1:"));
}

#[test]
fn a_key_store_that_cannot_set_leaves_the_settings_file_alone() {
    let fixture = Fixture::new("more-set-fails");
    let storage = ProviderStorage {
        settings: fixture.storage.settings.clone(),
        keys: Arc::new(RefusingSet(fixture.memory.clone())),
        test_time_limit: Duration::from_secs(20),
    };
    let outcome = run_save(
        &storage,
        save_request(ProviderKind::Claude, Some(FAKE_KEY), "claude-test-1", None),
    );
    let Err(cause) = outcome.result else {
        panic!("a refused key write must fail the save");
    };
    assert!(cause.contains("refused by test"), "cause was: {cause}");
    assert!(!cause.contains(FAKE_KEY));
    assert_eq!(outcome.has_key, Some(false));
    assert!(!fixture.dir.join("settings.toml").exists());
}

#[test]
fn a_settings_write_that_fails_after_the_key_is_stored_is_reported() {
    let fixture = Fixture::new("more-write-fails");
    let first = run_save(
        &fixture.storage,
        save_request(ProviderKind::Claude, None, "claude-old", None),
    );
    assert_eq!(first.result, Ok(()));

    lock_folder(&fixture);
    let outcome = run_save(
        &fixture.storage,
        save_request(ProviderKind::Claude, Some(FAKE_KEY), "claude-new", None),
    );
    unlock_folder(&fixture);

    let Err(cause) = outcome.result else {
        panic!("a failed settings write must fail the save");
    };
    assert!(!cause.contains(FAKE_KEY), "cause leaked the key: {cause}");
    assert_eq!(
        outcome.has_key,
        Some(true),
        "the key was stored before the write failed"
    );
    assert!(fixture.has_key(ProviderKind::Claude));
    let text = fixture.settings_text();
    assert!(text.contains("claude-old"));
    assert!(!text.contains("claude-new"));
}
