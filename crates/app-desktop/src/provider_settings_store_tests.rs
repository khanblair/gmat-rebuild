//! Tests for the provider settings file and key work. Temp folder, `MemoryKeyStore`, and a
//! local listener on 127.0.0.1. Nothing touches the real settings folder or the Keychain.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use providers::{KeyStore, MemoryKeyStore, SettingsStore};
use ui::components::{ProviderKind, ProviderStatus};

use crate::provider_settings_store::{
    ProviderStorage, SaveRequest, TestRequest, load_state, run_remove, run_save, run_test,
};

const FAKE_KEY: &str = "fake-provider-key-for-store-tests-0001";

/// A settings folder that is removed when the fixture is dropped.
pub(crate) struct Fixture {
    pub(crate) dir: PathBuf,
    pub(crate) memory: Arc<MemoryKeyStore>,
    pub(crate) storage: ProviderStorage,
}

impl Fixture {
    pub(crate) fn new(label: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "gmat-rebuild-provider-{label}-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let memory = Arc::new(MemoryKeyStore::new());
        let storage = ProviderStorage {
            settings: SettingsStore::new(dir.join("settings.toml")),
            keys: memory.clone(),
            test_time_limit: Duration::from_secs(20),
        };
        Self {
            dir,
            memory,
            storage,
        }
    }

    pub(crate) fn settings_text(&self) -> String {
        fs::read_to_string(self.dir.join("settings.toml")).unwrap_or_default()
    }

    pub(crate) fn has_key(&self, provider: ProviderKind) -> bool {
        matches!(
            self.memory.get(provider.id_slug()),
            Ok(Some(secret)) if !secret.expose().is_empty()
        )
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn save(
    fixture: &Fixture,
    provider: ProviderKind,
    api_key: Option<&str>,
    model: &str,
    base_url: Option<&str>,
) -> crate::provider_settings_store::ProviderOutcome {
    run_save(
        &fixture.storage,
        SaveRequest {
            provider,
            api_key: api_key.map(str::to_owned),
            model: model.to_owned(),
            base_url: base_url.map(str::to_owned),
        },
    )
}

/// Answers the first connection with `reply`, then stops listening.
fn serve_once(reply: &'static [u8]) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind local listener");
    let addr = listener.local_addr().expect("local address");
    thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0_u8; 4096];
            let _ = stream.read(&mut buf);
            let _ = stream.write_all(reply);
        }
    });
    format!("http://{addr}/v1")
}

/// Accepts one connection and never answers it.
fn accept_and_stall() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind local listener");
    let addr = listener.local_addr().expect("local address");
    thread::spawn(move || {
        if let Ok((_stream, _)) = listener.accept() {
            thread::sleep(Duration::from_secs(3));
        }
    });
    format!("http://{addr}/v1")
}

#[test]
fn load_shows_saved_model_url_selection_and_key_presence_without_the_key() {
    let fixture = Fixture::new("load");
    let url = "https://gateway.example.com/v1";
    let saved = save(
        &fixture,
        ProviderKind::OpenAi,
        Some(FAKE_KEY),
        "gpt-test-1",
        Some(url),
    );
    assert_eq!(saved.result, Ok(()));

    let state = load_state(&fixture.storage);
    assert_eq!(state.selected, ProviderKind::OpenAi);
    let openai = state.entry(ProviderKind::OpenAi).expect("openai entry");
    assert_eq!(openai.model, "gpt-test-1");
    assert_eq!(openai.base_url.as_deref(), Some(url));
    assert!(openai.has_key);
    let claude = state.entry(ProviderKind::Claude).expect("claude entry");
    assert!(!claude.has_key);
    assert_eq!(claude.status, ProviderStatus::Empty);
    assert!(!format!("{state:?}").contains(FAKE_KEY));
    assert!(!fixture.settings_text().contains(FAKE_KEY));
}

#[test]
fn save_writes_key_and_settings_and_keeps_stored_key_when_none_typed() {
    let fixture = Fixture::new("save");
    let first = save(
        &fixture,
        ProviderKind::Claude,
        Some(FAKE_KEY),
        "claude-test-1",
        None,
    );
    assert_eq!(first.result, Ok(()));
    assert_eq!(first.has_key, Some(true));
    assert_eq!(first.ok_status, ProviderStatus::Ready);
    assert!(fixture.has_key(ProviderKind::Claude));

    let second = save(&fixture, ProviderKind::Claude, None, "claude-test-2", None);
    assert_eq!(second.result, Ok(()));
    assert!(fixture.has_key(ProviderKind::Claude));
    let text = fixture.settings_text();
    assert!(text.contains("claude-test-2"));
    assert!(!text.contains("claude-test-1"));
    assert!(!text.contains(FAKE_KEY));
}

#[test]
fn saves_for_two_providers_keep_both_entries_and_select_the_last_one() {
    let fixture = Fixture::new("two");
    save(&fixture, ProviderKind::Claude, None, "claude-test-1", None);
    save(&fixture, ProviderKind::Gemini, None, "gemini-test-1", None);

    let state = load_state(&fixture.storage);
    assert_eq!(state.selected, ProviderKind::Gemini);
    assert_eq!(
        state.entry(ProviderKind::Claude).expect("claude").model,
        "claude-test-1"
    );
    assert_eq!(
        state.entry(ProviderKind::Gemini).expect("gemini").model,
        "gemini-test-1"
    );
}

#[test]
fn save_is_refused_when_the_settings_file_does_not_load() {
    let fixture = Fixture::new("broken");
    let broken = "selected = \"claude\"\n[[providers]\nid = \n";
    fs::create_dir_all(&fixture.dir).expect("create settings folder");
    fs::write(fixture.dir.join("settings.toml"), broken).expect("write broken file");

    let outcome = save(
        &fixture,
        ProviderKind::Claude,
        Some(FAKE_KEY),
        "claude-x",
        None,
    );
    let Err(cause) = outcome.result else {
        panic!("save over a broken file must fail");
    };
    assert!(cause.contains("not loaded"), "cause was: {cause}");
    assert!(!fixture.has_key(ProviderKind::Claude));
    assert_eq!(fixture.settings_text(), broken);
}

#[test]
fn load_reports_a_broken_settings_file_on_every_provider() {
    let fixture = Fixture::new("load-broken");
    fs::create_dir_all(&fixture.dir).expect("create settings folder");
    fs::write(fixture.dir.join("settings.toml"), "providers = 7\n").expect("write file");

    let state = load_state(&fixture.storage);
    for entry in &state.entries {
        assert!(
            matches!(&entry.status, ProviderStatus::Error { cause } if cause.contains("not loaded")),
            "entry {:?} status was {:?}",
            entry.provider,
            entry.status
        );
    }
}

#[test]
fn insecure_base_url_is_refused_before_any_key_is_written() {
    let fixture = Fixture::new("insecure");
    let outcome = save(
        &fixture,
        ProviderKind::OpenAi,
        Some(FAKE_KEY),
        "gpt-test-1",
        Some("http://remote.example.com/v1"),
    );
    assert!(outcome.result.is_err());
    assert!(!fixture.has_key(ProviderKind::OpenAi));
    assert!(!fixture.dir.join("settings.toml").exists());
}

#[test]
fn remove_deletes_only_the_key() {
    let fixture = Fixture::new("remove");
    save(
        &fixture,
        ProviderKind::DeepSeek,
        Some(FAKE_KEY),
        "deepseek-test",
        None,
    );

    let outcome = run_remove(&fixture.storage, ProviderKind::DeepSeek);
    assert_eq!(outcome.result, Ok(()));
    assert_eq!(outcome.has_key, Some(false));
    assert!(!fixture.has_key(ProviderKind::DeepSeek));

    let state = load_state(&fixture.storage);
    let entry = state.entry(ProviderKind::DeepSeek).expect("deepseek entry");
    assert_eq!(entry.model, "deepseek-test");
    assert!(!entry.has_key);
}

#[test]
fn test_is_refused_when_fields_differ_from_the_saved_settings() {
    let fixture = Fixture::new("differ");
    save(
        &fixture,
        ProviderKind::Gemini,
        Some(FAKE_KEY),
        "gemini-saved",
        None,
    );

    let outcome = crate::provider_settings_store::run_test(
        &fixture.storage,
        TestRequest {
            provider: ProviderKind::Gemini,
            model: "gemini-typed".to_owned(),
            base_url: None,
            key_typed: false,
        },
        Duration::from_secs(5),
    );
    let Err(cause) = outcome.result else {
        panic!("test on unsaved fields must be refused");
    };
    assert!(cause.contains("differ"), "cause was: {cause}");

    let typed_key = run_test(
        &fixture.storage,
        TestRequest {
            provider: ProviderKind::Gemini,
            model: "gemini-saved".to_owned(),
            base_url: None,
            key_typed: true,
        },
        Duration::from_secs(5),
    );
    assert!(typed_key.result.is_err());
}

#[test]
fn test_is_refused_for_a_provider_that_was_never_saved() {
    let fixture = Fixture::new("unsaved");
    let outcome = run_test(
        &fixture.storage,
        TestRequest {
            provider: ProviderKind::OpenRouter,
            model: String::new(),
            base_url: None,
            key_typed: false,
        },
        Duration::from_secs(5),
    );
    let Err(cause) = outcome.result else {
        panic!("test on a never-saved provider must fail");
    };
    assert!(cause.contains("Save this provider"), "cause was: {cause}");
}

#[test]
fn test_reports_the_provider_rejection_and_never_the_key() {
    let fixture = Fixture::new("reject");
    let url = serve_once(
        b"HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
    );
    save(
        &fixture,
        ProviderKind::OpenAi,
        Some(FAKE_KEY),
        "gpt-test-1",
        Some(&url),
    );

    let outcome = run_test(
        &fixture.storage,
        TestRequest {
            provider: ProviderKind::OpenAi,
            model: "gpt-test-1".to_owned(),
            base_url: Some(url),
            key_typed: false,
        },
        Duration::from_secs(10),
    );
    let Err(cause) = outcome.result else {
        panic!("a 401 reply must fail the test");
    };
    assert!(!cause.is_empty());
    assert!(!cause.contains(FAKE_KEY), "cause leaked the key: {cause}");
    assert_eq!(outcome.has_key, Some(true));
}

#[test]
fn test_gives_up_after_the_time_limit_when_the_provider_never_replies() {
    let fixture = Fixture::new("stall");
    let url = accept_and_stall();
    save(
        &fixture,
        ProviderKind::OpenAi,
        Some(FAKE_KEY),
        "gpt-test-1",
        Some(&url),
    );

    let outcome = run_test(
        &fixture.storage,
        TestRequest {
            provider: ProviderKind::OpenAi,
            model: "gpt-test-1".to_owned(),
            base_url: Some(url),
            key_typed: false,
        },
        Duration::from_millis(300),
    );
    let Err(cause) = outcome.result else {
        panic!("a stalled provider must fail the test");
    };
    assert!(
        cause.contains("no reply within 300 ms"),
        "cause was: {cause}"
    );
}
