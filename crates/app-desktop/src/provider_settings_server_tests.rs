//! A listener that stands in for a provider, and the tests of what an entry with no model
//! does at Test and before an agent message.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use providers::{ProviderKind as ApiKind, ProviderSettings, Secret, SettingsDocument};
use ui::components::ProviderKind;

use crate::{
    provider_settings_store::{TestRequest, adopt_default_model, run_test},
    provider_settings_store_more_tests::{FAKE_KEY, STREAM_OK},
    provider_settings_store_tests::Fixture,
};

pub(super) const TWO_MODELS: &str = r#"{"data":[
    {"id":"claude-opus-9","created_at":"2031-01-01T00:00:00Z"},
    {"id":"claude-sonnet-9","created_at":"2030-01-01T00:00:00Z"}]}"#;
pub(super) const GPT_MODELS: &str = r#"{"data":[{"id":"gpt-9"},{"id":"gpt-zeta","name":"Zeta"}]}"#;
pub(super) const PREFIXED: &str = r#"{"data":[{"id":"gpt-9-mini"},{"id":"gpt-9"}]}"#;

pub(super) struct Server {
    pub(super) url: String,
    requests: Arc<Mutex<Vec<String>>>,
}

impl Server {
    /// Answers list request `n` with `lists[n]` (the last one from then on) after `delay`,
    /// and every other request with a good streamed reply.
    pub(super) fn new(lists: &[(&'static str, &'static str)], delay: Duration) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind local listener");
        let url = format!("http://{}/v1", listener.local_addr().expect("address"));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let (seen, lists) = (Arc::clone(&requests), lists.to_vec());
        thread::spawn(move || serve(&listener, &seen, &lists, delay));
        Self { url, requests }
    }

    pub(super) fn ok(body: &'static str) -> Self {
        Self::new(&[("200 OK", body)], Duration::ZERO)
    }

    /// The requests so far, as their first words: "GET" or "POST".
    pub(super) fn methods(&self) -> Vec<String> {
        let requests = self.requests.lock().expect("log");
        requests
            .iter()
            .filter_map(|r| r.split(' ').next().map(str::to_owned))
            .collect()
    }
}

fn serve(
    listener: &TcpListener,
    seen: &Mutex<Vec<String>>,
    lists: &[(&str, &str)],
    delay: Duration,
) {
    let mut listed = 0;
    for mut stream in listener.incoming().flatten() {
        let request = read_request(&mut stream);
        let is_list = request.starts_with("GET ");
        seen.lock().expect("log").push(request);
        if !is_list {
            let _ = stream.write_all(STREAM_OK);
            continue;
        }
        let (status, body) = lists[listed.min(lists.len() - 1)];
        listed += 1;
        thread::sleep(delay);
        let _ = write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
    }
}

/// Headers and the whole body.
fn read_request(stream: &mut std::net::TcpStream) -> String {
    let mut data = Vec::new();
    let mut buf = [0_u8; 8192];
    loop {
        let n = stream.read(&mut buf).unwrap_or(0);
        data.extend_from_slice(&buf[..n]);
        let text = String::from_utf8_lossy(&data);
        let whole = text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
            let length = head.to_ascii_lowercase();
            let length = length
                .lines()
                .find_map(|line| line.strip_prefix("content-length:"))
                .and_then(|value| value.trim().parse::<usize>().ok());
            body.len() >= length.unwrap_or(0)
        });
        if n == 0 || whole {
            return text.into_owned();
        }
    }
}

/// An entry as an earlier version saved it: no model.
fn old_entry(fixture: &Fixture, kind: ApiKind, id: &str, url: &str) {
    fixture
        .storage
        .settings
        .save(&SettingsDocument {
            selected: Some(id.to_owned()),
            providers: vec![ProviderSettings {
                id: id.to_owned(),
                kind,
                base_url: Some(url.to_owned()),
                default_model: String::new(),
                thinking_effort: Default::default(),
            }],
        })
        .expect("save the old entry");
    fixture
        .storage
        .keys
        .set(id, &Secret::new(FAKE_KEY))
        .expect("store key");
}

#[test]
fn an_old_openrouter_entry_with_no_model_is_tested_with_openrouter_auto() {
    let fixture = Fixture::new("old-router");
    let server = Server::ok(GPT_MODELS);
    old_entry(&fixture, ApiKind::OpenRouter, "openrouter", &server.url);

    let outcome = run_test(
        &fixture.storage,
        TestRequest {
            provider: ProviderKind::OpenRouter,
            model: String::new(),
            base_url: Some(server.url.clone()),
            key_typed: false,
        },
        Duration::from_secs(10),
    );

    assert_eq!(outcome.result, Ok(()));
    assert_eq!(outcome.adopted.as_deref(), Some("openrouter/auto"));
    assert!(fixture.settings_text().contains("openrouter/auto"));
    assert_eq!(server.methods(), ["POST"]);
    let sent = server.requests.lock().expect("log")[0].clone();
    assert!(sent.contains("\"openrouter/auto\""), "request was: {sent}");
}

#[test]
fn before_an_agent_message_openrouter_gets_its_router_and_others_ask_for_a_save() {
    let fixture = Fixture::new("old-agent");
    old_entry(
        &fixture,
        ApiKind::OpenRouter,
        "openrouter",
        "http://127.0.0.1:9",
    );
    assert_eq!(
        adopt_default_model(&fixture.storage),
        Ok(Some((
            ProviderKind::OpenRouter,
            "openrouter/auto".to_owned()
        )))
    );
    assert!(fixture.settings_text().contains("openrouter/auto"));
    assert_eq!(adopt_default_model(&fixture.storage), Ok(None));

    old_entry(&fixture, ApiKind::Anthropic, "claude", "http://127.0.0.1:9");
    let message = adopt_default_model(&fixture.storage).expect_err("Claude needs a list");
    assert!(message.contains("press Save"), "message was: {message}");
}
