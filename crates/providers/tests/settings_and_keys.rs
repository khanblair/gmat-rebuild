use std::sync::atomic::{AtomicBool, Ordering};

use providers::{
    GenAiProvider, KEYCHAIN_SERVICE, KeyStore, KeyStoreError, KeychainKeyStore, MemoryKeyStore,
    ProviderConfig, ProviderError, ProviderKind, ProviderSettings, Secret, build_provider,
    validate_base_url,
};

struct FailIfReadStore {
    read_called: AtomicBool,
}

impl KeyStore for FailIfReadStore {
    fn get(&self, _provider_id: &str) -> Result<Option<Secret>, KeyStoreError> {
        self.read_called.store(true, Ordering::SeqCst);
        Ok(None)
    }

    fn set(&self, _provider_id: &str, _key: &Secret) -> Result<(), KeyStoreError> {
        Ok(())
    }

    fn delete(&self, _provider_id: &str) -> Result<(), KeyStoreError> {
        Ok(())
    }
}

fn sample_settings(id: &str, base_url: Option<&str>) -> ProviderSettings {
    ProviderSettings {
        id: id.to_string(),
        kind: ProviderKind::OpenAi,
        base_url: base_url.map(str::to_string),
        default_model: "test-model".to_string(),
        thinking_effort: providers::ThinkingEffort::Default,
    }
}

#[test]
fn secret_debug_is_redacted() {
    let raw = "sk-do-not-print-12345";
    let secret = Secret::new(raw);
    let dbg = format!("{secret:?}");
    assert!(!dbg.contains(raw));
    assert!(dbg.contains("[REDACTED]"));
    assert_eq!(secret.expose(), raw);
    assert!(!secret.is_empty());
    assert!(Secret::new("").is_empty());
}

#[test]
fn settings_serialize_without_key() {
    let settings = sample_settings("primary-openai", Some("https://api.example.com/v1"));
    let json = serde_json::to_string(&settings).unwrap();
    let parsed: ProviderSettings = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed, settings);
    assert!(!json.contains("api_key"));
    assert!(!json.contains("secret"));

    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    let obj = value.as_object().unwrap();
    assert_eq!(obj.len(), 4);
    assert!(obj.contains_key("id"));
    assert!(obj.contains_key("kind"));
    assert!(obj.contains_key("base_url"));
    assert!(obj.contains_key("default_model"));

    let without_url = sample_settings("primary-anthropic", None);
    let json_without_url = serde_json::to_string(&without_url).unwrap();
    assert!(!json_without_url.contains("base_url"));
}

#[test]
fn memory_key_store_crud_and_redacted_debug() {
    let store = MemoryKeyStore::new();
    let secret = Secret::new("sk-memory-secret-999");

    assert_eq!(store.get("alpha").unwrap(), None);
    store.set("alpha", &secret).unwrap();
    assert_eq!(store.get("alpha").unwrap(), Some(secret.clone()));

    let dbg = format!("{store:?}");
    assert!(!dbg.contains("sk-memory-secret-999"));
    assert!(!dbg.contains("alpha"));
    assert!(dbg.contains("entry_count"));

    let replacement = Secret::new("sk-memory-secret-1000");
    store.set("alpha", &replacement).unwrap();
    assert_eq!(store.get("alpha").unwrap(), Some(replacement));

    store.delete("alpha").unwrap();
    assert_eq!(store.get("alpha").unwrap(), None);

    // Deleting a missing key succeeds.
    store.delete("alpha").unwrap();
}

#[test]
fn key_store_rejects_empty_provider_id() {
    let store = MemoryKeyStore::new();
    let secret = Secret::new("sk-test");
    assert!(matches!(store.get(""), Err(KeyStoreError::EmptyProviderId)));
    assert!(matches!(
        store.set("   ", &secret),
        Err(KeyStoreError::EmptyProviderId)
    ));
    assert!(matches!(
        store.delete("\t"),
        Err(KeyStoreError::EmptyProviderId)
    ));
}

#[test]
fn build_provider_missing_and_blank_key_name_provider_only() {
    let settings = sample_settings("my-openai-slot", Some("https://api.example.com/v1"));
    let store = MemoryKeyStore::new();

    let err = build_provider(&settings, &store).unwrap_err();
    assert!(matches!(
        err,
        ProviderError::MissingKey { ref provider } if provider == "my-openai-slot"
    ));
    let msg = err.to_string();
    assert!(msg.contains("my-openai-slot"));
    assert!(!msg.contains("https://api.example.com/v1"));
    assert!(!msg.contains("test-model"));

    store.set("my-openai-slot", &Secret::new("   ")).unwrap();
    let blank_err = build_provider(&settings, &store).unwrap_err();
    assert!(matches!(
        blank_err,
        ProviderError::MissingKey { ref provider } if provider == "my-openai-slot"
    ));
}

#[test]
fn build_provider_success_and_debug_redacts_key() {
    let secret = "sk-build-provider-secret-77";
    let settings = sample_settings("local-dev", Some("http://127.0.0.1:11434/v1"));
    let store = MemoryKeyStore::new();
    store.set("local-dev", &Secret::new(secret)).unwrap();

    let provider = build_provider(&settings, &store).unwrap();
    let dbg = format!("{provider:?}");
    assert!(!dbg.contains(secret));
    assert!(dbg.contains("[REDACTED]"));
}

#[test]
fn build_provider_checks_base_url_before_reading_key() {
    let settings = sample_settings("remote-insecure", Some("http://example.com/v1?key=sk-leak"));
    let store = FailIfReadStore {
        read_called: AtomicBool::new(false),
    };

    let err = build_provider(&settings, &store).unwrap_err();
    assert!(!store.read_called.load(Ordering::SeqCst));
    assert!(matches!(err, ProviderError::InvalidBaseUrl { .. }));

    let msg = err.to_string();
    let dbg = format!("{err:?}");
    assert!(!msg.contains("sk-leak"));
    assert!(!dbg.contains("sk-leak"));
}

#[test]
fn base_url_allows_https_and_loopback_http() {
    let allowed = [
        "https://api.example.com/v1",
        "https://api.example.com:8443/v1",
        "HTTPS://API.EXAMPLE.COM",
        "http://localhost:11434/v1",
        "http://LOCALHOST/v1",
        "http://localhost.:8080/v1",
        "http://127.0.0.1:8080/v1",
        "http://127.42.0.1:8080",
        "http://[::1]:8080/v1",
        "http://[::ffff:127.0.0.1]:8080/v1",
    ];
    for url in allowed {
        assert!(validate_base_url(url).is_ok(), "expected allowed: {url}");
    }
}

#[test]
fn base_url_rejects_cleartext_non_loopback_and_malformed_urls() {
    let secret = "sk-url-secret-123";
    let rejected = [
        format!("http://example.com/v1?key={secret}"),
        "http://192.168.1.10:8080/v1".to_string(),
        "http://10.0.0.1/v1".to_string(),
        "http://0.0.0.0:8080/v1".to_string(),
        "http://[2001:db8::1]:8080/v1".to_string(),
        "http://[::ffff:8.8.8.8]:8080/v1".to_string(),
        "http://localhost.evil.com/v1".to_string(),
        "http://127.0.0.1.evil.com/v1".to_string(),
        "http://localhost@evil.com/v1".to_string(),
        "https://user:pass@example.com/v1".to_string(),
        "http://127.0.0.1\\@evil.com".to_string(),
        "ftp://127.0.0.1/v1".to_string(),
        "ws://localhost:8080".to_string(),
        "http://".to_string(),
        "https://".to_string(),
        "https://:443".to_string(),
        "http://localhost:0/v1".to_string(),
        "http://localhost:99999/v1".to_string(),
        "http://localhost:abc/v1".to_string(),
        "".to_string(),
        "http://127.0.0.1/a b".to_string(),
        "http://::1/".to_string(),
        "http://0x7f000001/".to_string(),
        "http://127.1/".to_string(),
        "http://127.0.0.1:8080:9090/".to_string(),
        "http://[::1]extra".to_string(),
        "http://127.0.0.1]/".to_string(),
        "http://[::1".to_string(),
    ];
    for url in rejected {
        let err = validate_base_url(&url).unwrap_err();
        assert!(
            matches!(err, ProviderError::InvalidBaseUrl { .. }),
            "unexpected error for {url}: {err:?}"
        );
        assert!(!err.to_string().contains(secret));
        assert!(!format!("{err:?}").contains(secret));
    }
}

#[test]
fn genai_provider_new_enforces_base_url_rule() {
    let err = GenAiProvider::new(ProviderConfig {
        kind: ProviderKind::OpenAi,
        model: "test-model".to_string(),
        api_key: "sk-direct-secret".to_string(),
        base_url: Some("http://example.com/v1".to_string()),
    })
    .unwrap_err();
    assert!(matches!(err, ProviderError::InvalidBaseUrl { .. }));
    assert!(!err.to_string().contains("sk-direct-secret"));
    assert!(!format!("{err:?}").contains("sk-direct-secret"));
}

#[test]
fn keychain_store_uses_fixed_service_name() {
    let store = KeychainKeyStore::new();
    assert_eq!(store.service(), KEYCHAIN_SERVICE);
    assert_eq!(KeychainKeyStore::default().service(), KEYCHAIN_SERVICE);
}

#[test]
#[ignore = "touches the real macOS Keychain; run manually only"]
fn keychain_round_trip_and_delete() {
    let store = KeychainKeyStore::with_service("gmat-rebuild.providers.test");
    let provider_id = "p1-08-test-provider";
    let first = Secret::new("sk-keychain-test-one");
    let second = Secret::new("sk-keychain-test-two");

    store.delete(provider_id).unwrap();
    assert_eq!(store.get(provider_id).unwrap(), None);

    store.set(provider_id, &first).unwrap();
    assert_eq!(store.get(provider_id).unwrap(), Some(first));

    store.set(provider_id, &second).unwrap();
    assert_eq!(store.get(provider_id).unwrap(), Some(second));

    store.delete(provider_id).unwrap();
    assert_eq!(store.get(provider_id).unwrap(), None);
    store.delete(provider_id).unwrap();
}
