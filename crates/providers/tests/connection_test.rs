//! Connection test against a loopback mock server. No real network or Keychain.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use providers::{
    KeyStore, KeyStoreError, MemoryKeyStore, ProviderKind, ProviderSettings, Secret,
    test_connection,
};

const SSE_OK_BODY: &str = concat!(
    "data: {\"id\":\"c1\",\"object\":\"chat.completion.chunk\",\"created\":0,\"model\":\"m\",",
    "\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"ok\"},\"finish_reason\":null}]}\n\n",
    "data: [DONE]\n\n"
);

/// A loopback server that answers every connection with one canned response.
struct Mock {
    origin: String,
    hits: Arc<AtomicUsize>,
    requests: Arc<Mutex<Vec<String>>>,
}

fn http_response(status: &str, content_type: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn serve(response: String, delay: Duration) -> Mock {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    let hits = Arc::new(AtomicUsize::new(0));
    let requests = Arc::new(Mutex::new(Vec::new()));
    let (counter, seen) = (Arc::clone(&hits), Arc::clone(&requests));
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            counter.fetch_add(1, Ordering::SeqCst);
            let mut buf = vec![0u8; 16384];
            let n = stream.read(&mut buf).unwrap_or(0);
            seen.lock()
                .expect("request log")
                .push(String::from_utf8_lossy(&buf[..n]).into_owned());
            thread::sleep(delay);
            let _ = stream.write_all(response.as_bytes());
        }
    });
    Mock {
        origin: format!("http://{addr}/v1"),
        hits,
        requests,
    }
}

fn settings_for(id: &str, kind: ProviderKind, base_url: &str) -> ProviderSettings {
    ProviderSettings {
        id: id.to_string(),
        kind,
        base_url: Some(base_url.to_string()),
        default_model: "test-model".to_string(),
        thinking_effort: providers::ThinkingEffort::Default,
    }
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime")
}

/// A key store whose every read sleeps first, then answers from memory.
struct SlowStore {
    inner: MemoryKeyStore,
    delay: Duration,
}

impl KeyStore for SlowStore {
    fn get(&self, provider_id: &str) -> Result<Option<Secret>, KeyStoreError> {
        thread::sleep(self.delay);
        self.inner.get(provider_id)
    }
    fn set(&self, provider_id: &str, key: &Secret) -> Result<(), KeyStoreError> {
        self.inner.set(provider_id, key)
    }
    fn delete(&self, provider_id: &str) -> Result<(), KeyStoreError> {
        self.inner.delete(provider_id)
    }
}

/// A key store whose reads always fail.
struct BrokenStore;

impl KeyStore for BrokenStore {
    fn get(&self, provider_id: &str) -> Result<Option<Secret>, KeyStoreError> {
        Err(KeyStoreError::Backend {
            provider: provider_id.to_string(),
            reason: "boom".to_string(),
        })
    }
    fn set(&self, _: &str, _: &Secret) -> Result<(), KeyStoreError> {
        Ok(())
    }
    fn delete(&self, _: &str) -> Result<(), KeyStoreError> {
        Ok(())
    }
}

/// A key store that must never be read.
struct NoReadStore;

impl KeyStore for NoReadStore {
    fn get(&self, _: &str) -> Result<Option<Secret>, KeyStoreError> {
        panic!("key must not be read for an insecure URL");
    }
    fn set(&self, _: &str, _: &Secret) -> Result<(), KeyStoreError> {
        Ok(())
    }
    fn delete(&self, _: &str) -> Result<(), KeyStoreError> {
        Ok(())
    }
}

#[test]
fn successful_reply_passes_and_sends_key_in_header() {
    let mock = serve(
        http_response("200 OK", "text/event-stream", SSE_OK_BODY),
        Duration::ZERO,
    );
    let keys = Arc::new(MemoryKeyStore::new());
    let key = "sk-conn-success-key-001";
    keys.set("local-openai", &Secret::new(key))
        .expect("store key");
    let settings = settings_for("local-openai", ProviderKind::OpenAi, &mock.origin);

    runtime()
        .block_on(test_connection(&settings, keys, Duration::from_secs(10)))
        .expect("connection test passes");

    assert_eq!(mock.hits.load(Ordering::SeqCst), 1, "one request only");
    let requests = mock.requests.lock().expect("log");
    assert!(
        requests[0]
            .to_ascii_lowercase()
            .contains(&format!("authorization: bearer {key}").to_ascii_lowercase()),
        "key must go in the auth header"
    );
}

#[test]
fn rejected_key_error_names_provider_and_redacts_key() {
    let key = "sk-conn-rejected-key-002";
    let body = format!("{{\"error\":{{\"message\":\"Incorrect API key provided: {key}\"}}}}");
    let mock = serve(
        http_response("401 Unauthorized", "application/json", &body),
        Duration::ZERO,
    );
    let keys = Arc::new(MemoryKeyStore::new());
    keys.set("team-openai", &Secret::new(key))
        .expect("store key");
    let settings = settings_for("team-openai", ProviderKind::OpenAi, &mock.origin);

    let err = runtime()
        .block_on(test_connection(&settings, keys, Duration::from_secs(10)))
        .expect_err("401 must fail the test");

    assert_eq!(err.provider, "team-openai");
    let shown = format!("{err} | {err:?}");
    assert!(
        shown.contains("team-openai"),
        "must name the provider: {shown}"
    );
    assert!(
        shown.contains("401") || shown.contains("Incorrect"),
        "must name the cause: {shown}"
    );
    assert!(
        !shown.contains(key),
        "error text must not hold the key: {shown}"
    );
}

#[test]
fn silent_server_hits_the_time_limit() {
    let mock = serve(String::new(), Duration::from_secs(3));
    let keys = Arc::new(MemoryKeyStore::new());
    keys.set("slow-one", &Secret::new("sk-conn-slow-key-003"))
        .expect("store key");
    let settings = settings_for("slow-one", ProviderKind::OpenAi, &mock.origin);

    let err = runtime()
        .block_on(test_connection(&settings, keys, Duration::from_millis(300)))
        .expect_err("silent server must time out");

    assert_eq!(err.provider, "slow-one");
    assert!(err.cause.contains("no reply within 300 ms"), "{err}");
    assert!(!err.to_string().contains("sk-conn-slow-key-003"));
}

#[test]
fn missing_or_blank_key_fails_without_any_request() {
    let mock = serve(
        http_response("200 OK", "text/event-stream", SSE_OK_BODY),
        Duration::ZERO,
    );
    let keys = Arc::new(MemoryKeyStore::new());
    let settings = settings_for("no-key-yet", ProviderKind::OpenAi, &mock.origin);

    let err = runtime()
        .block_on(test_connection(
            &settings,
            keys.clone(),
            Duration::from_secs(5),
        ))
        .expect_err("missing key must fail");
    assert_eq!(err.provider, "no-key-yet");
    assert!(err.cause.contains("no-key-yet"), "{err}");

    keys.set("no-key-yet", &Secret::new("   "))
        .expect("store blank");
    let blank = runtime()
        .block_on(test_connection(&settings, keys, Duration::from_secs(5)))
        .expect_err("blank key must fail");
    assert_eq!(blank.provider, "no-key-yet");

    assert_eq!(
        mock.hits.load(Ordering::SeqCst),
        0,
        "no request without a key"
    );
}

#[test]
fn insecure_base_url_fails_before_the_key_is_read() {
    let settings = settings_for("remote", ProviderKind::OpenAi, "http://example.com/v1");

    let err = runtime()
        .block_on(test_connection(
            &settings,
            Arc::new(NoReadStore),
            Duration::from_secs(5),
        ))
        .expect_err("insecure URL must fail");
    assert_eq!(err.provider, "remote");
    assert!(err.cause.contains("base URL"), "{err}");
}

#[test]
fn query_url_fails_before_the_key_is_read_or_sent() {
    let mock = serve(
        http_response("200 OK", "text/event-stream", SSE_OK_BODY),
        Duration::ZERO,
    );
    let url = format!("{}?key=sk-query-url-secret-004", mock.origin);
    let settings = settings_for("query-url", ProviderKind::OpenAi, &url);

    let err = runtime()
        .block_on(test_connection(
            &settings,
            Arc::new(NoReadStore),
            Duration::from_secs(5),
        ))
        .expect_err("query URL must fail");

    assert!(err.cause.contains("query or fragment"), "{err}");
    assert!(!format!("{err:?}").contains("sk-query-url-secret-004"));
    assert_eq!(
        mock.hits.load(Ordering::SeqCst),
        0,
        "no request may be sent"
    );
}

#[test]
fn slow_key_store_counts_against_the_time_limit() {
    let mock = serve(
        http_response("200 OK", "text/event-stream", SSE_OK_BODY),
        Duration::ZERO,
    );
    let inner = MemoryKeyStore::new();
    inner
        .set("slow-store", &Secret::new("sk-slow-store-key-005"))
        .expect("store key");
    let keys = Arc::new(SlowStore {
        inner,
        delay: Duration::from_secs(3),
    });
    let settings = settings_for("slow-store", ProviderKind::OpenAi, &mock.origin);

    // Time only the call. Dropping the runtime waits for the sleeping blocking thread.
    let rt = runtime();
    let started = Instant::now();
    let outcome = rt.block_on(test_connection(&settings, keys, Duration::from_millis(300)));
    let elapsed = started.elapsed();
    let err = outcome.expect_err("slow key read must hit the limit");

    assert!(
        elapsed < Duration::from_secs(2),
        "the limit must cover the key read, took {elapsed:?}"
    );
    assert_eq!(err.provider, "slow-store");
    assert!(err.cause.contains("no reply within 300 ms"), "{err}");
    assert_eq!(
        mock.hits.load(Ordering::SeqCst),
        0,
        "no request after a timeout"
    );
}

#[test]
fn key_store_error_names_provider_and_stops_before_any_request() {
    let mock = serve(
        http_response("200 OK", "text/event-stream", SSE_OK_BODY),
        Duration::ZERO,
    );
    let settings = settings_for("broken-store", ProviderKind::OpenAi, &mock.origin);

    let err = runtime()
        .block_on(test_connection(
            &settings,
            Arc::new(BrokenStore),
            Duration::from_secs(5),
        ))
        .expect_err("store error must fail the test");

    assert_eq!(err.provider, "broken-store");
    assert!(err.cause.contains("boom"), "{err}");
    assert_eq!(
        mock.hits.load(Ordering::SeqCst),
        0,
        "no request without a key"
    );
}
