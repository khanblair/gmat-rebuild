//! Model lists read from a loopback server. No real network, key or Keychain.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use providers::{
    KeyStore, MemoryKeyStore, ModelInfo, ProviderError, ProviderKind, ProviderSettings, Secret,
    ThinkingEffort, build_provider, list_models, pick_default_model,
};

const KEY: &str = "sk-model-list-test-key";

/// Answers request `n` with `replies[n]`, and the last reply from then on.
fn serve(replies: Vec<String>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    let requests = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&requests);
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut buf = vec![0u8; 8192];
            let n = stream.read(&mut buf).unwrap_or(0);
            let mut log = seen.lock().expect("request log");
            let reply = replies
                .get(log.len())
                .or_else(|| replies.last())
                .expect("a reply")
                .clone();
            log.push(String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase());
            drop(log);
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    (format!("http://{addr}/v1"), requests)
}

fn reply(status: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn ok(body: &str) -> String {
    reply("200 OK", body)
}

fn settings(kind: ProviderKind, base_url: &str) -> ProviderSettings {
    ProviderSettings {
        id: "listed".to_owned(),
        kind,
        base_url: Some(base_url.to_owned()),
        default_model: String::new(),
        thinking_effort: ThinkingEffort::Default,
    }
}

fn list(kind: ProviderKind, url: &str) -> Result<Vec<ModelInfo>, ProviderError> {
    let keys = Arc::new(MemoryKeyStore::new());
    keys.set("listed", &Secret::new(KEY)).expect("store key");
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime")
        .block_on(list_models(
            &settings(kind, url),
            keys,
            Duration::from_secs(10),
        ))
}

fn ids(models: &[ModelInfo]) -> Vec<&str> {
    models.iter().map(|model| model.id.as_str()).collect()
}

#[test]
fn claude_follows_pages_and_reads_names_and_dates() {
    let (url, requests) = serve(vec![
        ok(
            r#"{"data":[{"id":"claude-sonnet-9","display_name":"Sonnet 9",
            "created_at":"2030-01-01T00:00:00Z"}],"has_more":true,"last_id":"claude-sonnet-9"}"#,
        ),
        ok(r#"{"data":[{"id":"claude-opus-9"}],"has_more":false,"last_id":"claude-opus-9"}"#),
    ]);
    let models = list(ProviderKind::Anthropic, &url).expect("list");

    assert_eq!(ids(&models), ["claude-sonnet-9", "claude-opus-9"]);
    assert_eq!(models[0].name.as_deref(), Some("Sonnet 9"));
    assert_eq!(models[0].created.as_deref(), Some("2030-01-01T00:00:00Z"));
    let requests = requests.lock().expect("log");
    assert_eq!(requests.len(), 2);
    assert!(requests[0].starts_with("get /v1/models?limit=1000 "));
    assert!(requests[1].starts_with("get /v1/models?limit=1000&after_id=claude-sonnet-9 "));
    assert!(requests[0].contains(&format!("x-api-key: {KEY}")));
    assert!(requests[0].contains("anthropic-version: 2023-06-01"));
}

#[test]
fn gemini_follows_pages_keeps_chat_models_and_strips_the_prefix() {
    let (url, requests) = serve(vec![
        ok(r#"{"models":[
            {"name":"models/gemini-9-flash","displayName":"Flash 9",
             "supportedGenerationMethods":["generateContent"]},
            {"name":"models/text-embedding-9","supportedGenerationMethods":["embedContent"]}],
            "nextPageToken":"next one"}"#),
        ok(r#"{"models":[{"name":"models/gemini-9-pro",
            "supportedGenerationMethods":["generateContent"]}]}"#),
    ]);
    let models = list(ProviderKind::Gemini, &url).expect("list");

    assert_eq!(ids(&models), ["gemini-9-flash", "gemini-9-pro"]);
    assert_eq!(models[0].name.as_deref(), Some("Flash 9"));
    let requests = requests.lock().expect("log");
    assert!(requests[1].starts_with("get /v1/models?pagesize=1000&pagetoken=next+one "));
    assert!(requests[0].contains(&format!("x-goog-api-key: {KEY}")));
    assert!(!requests[0].lines().next().expect("line").contains(KEY));
}

#[test]
fn openai_drops_ids_that_do_not_chat() {
    let (url, requests) = serve(vec![ok(
        r#"{"data":[{"id":"gpt-9","created":200},{"id":"text-embedding-9"},{"id":"whisper-9"},
            {"id":"tts-9"},{"id":"dall-e-9"},{"id":"omni-moderation-9"},
            {"id":"gpt-9-transcribe"},{"id":"gpt-image-9"},{"id":"gpt-audio-9"},
            {"id":"gpt-realtime-9"},{"id":"o9"}]}"#,
    )]);
    let models = list(ProviderKind::OpenAi, &url).expect("list");

    assert_eq!(ids(&models), ["gpt-9", "o9"]);
    let requests = requests.lock().expect("log");
    assert!(requests[0].starts_with("get /v1/models "));
    assert!(requests[0].contains(&format!("authorization: bearer {KEY}")));
}

#[test]
fn openrouter_reads_the_account_list_and_falls_back_only_on_404() {
    let listed = ok(r#"{"data":[{"id":"a/tools","supported_parameters":["tools"]}]}"#);
    let (url, requests) = serve(vec![reply("404 Not Found", ""), listed]);
    assert_eq!(
        ids(&list(ProviderKind::OpenRouter, &url).expect("list")),
        ["a/tools"]
    );
    let seen = requests.lock().expect("log").clone();
    assert!(seen[0].starts_with("get /v1/models/user "));
    assert!(seen[0].contains(&format!("authorization: bearer {KEY}")));
    assert!(seen[1].starts_with("get /v1/models "));

    let (url, requests) = serve(vec![reply("401 Unauthorized", "")]);
    let error = list(ProviderKind::OpenRouter, &url).expect_err("401");
    assert_eq!(
        error.to_string(),
        "HTTP 401: the key was rejected (Unauthorized)"
    );
    assert_eq!(requests.lock().expect("log").len(), 1);
}

#[test]
fn openrouter_keeps_models_with_tools() {
    let (url, _) = serve(vec![ok(
        r#"{"data":[{"id":"a/tools","name":"With tools","supported_parameters":["tools"]},
            {"id":"a/none","supported_parameters":["seed"]},{"id":"a/unknown"}]}"#,
    )]);
    let models = list(ProviderKind::OpenRouter, &url).expect("list");

    assert_eq!(ids(&models), ["a/tools"]);
    assert_eq!(models[0].name.as_deref(), Some("With tools"));
}

#[test]
fn deepseek_lists_its_ids() {
    let (url, _) = serve(vec![ok(
        r#"{"object":"list","data":[{"id":"deepseek-reasoner"},{"id":"deepseek-chat"}]}"#,
    )]);
    let models = list(ProviderKind::DeepSeek, &url).expect("list");

    assert_eq!(ids(&models), ["deepseek-reasoner", "deepseek-chat"]);
}

#[test]
fn a_server_that_always_has_more_is_cut_off() {
    let (url, requests) = serve(vec![ok(
        r#"{"data":[{"id":"m"}],"has_more":true,"last_id":"m"}"#,
    )]);
    let models = list(ProviderKind::Anthropic, &url).expect("list");

    assert_eq!(models.len(), 20);
    assert_eq!(requests.lock().expect("log").len(), 20);
}

#[test]
fn a_reply_over_8_mb_is_refused_by_length_and_while_reading() {
    let body = "x".repeat(8 * 1024 * 1024 + 1);
    let unsized_reply = format!("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{body}");
    let declared = "HTTP/1.1 200 OK\r\nContent-Length: 9000000\r\nConnection: close\r\n\r\n";
    for raw in [unsized_reply, declared.to_owned()] {
        let (url, _) = serve(vec![raw]);
        let error = list(ProviderKind::OpenAi, &url).expect_err("too large");
        assert_eq!(error.to_string(), "the model list is larger than 8 MB");
    }
}

#[test]
fn a_redirect_is_not_followed() {
    let (second, second_requests) = serve(vec![ok(r#"{"data":[]}"#)]);
    let redirect = format!(
        "HTTP/1.1 302 Found\r\nLocation: {second}/moved\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    let (url, _) = serve(vec![redirect]);
    let error = list(ProviderKind::Anthropic, &url).expect_err("redirect");

    assert_eq!(error.to_string(), "HTTP 302: Found");
    assert!(second_requests.lock().expect("log").is_empty());
}

#[test]
fn an_error_is_one_line_with_no_key_or_user_id() {
    let body =
        format!("{{\"error\":{{\"message\":\"Bad key:\\n{KEY}\"}},\"user_id\":\"user_secret\"}}");
    let (url, _) = serve(vec![reply("401 Unauthorized", &body)]);
    let error = list(ProviderKind::OpenAi, &url).expect_err("401");

    assert_eq!(
        error.to_string(),
        "HTTP 401: the key was rejected (Bad key: [REDACTED])"
    );
    assert!(!format!("{error:?}").contains(KEY));
    assert!(!format!("{error:?}").contains("user_secret"));
}

#[test]
fn the_default_model_follows_each_providers_rule() {
    let models = |entries: &[(&str, Option<&str>)]| -> Vec<ModelInfo> {
        entries
            .iter()
            .map(|(id, created)| ModelInfo {
                id: (*id).to_owned(),
                name: None,
                created: created.map(str::to_owned),
            })
            .collect()
    };
    let pick = |kind, entries: &[(&str, Option<&str>)]| pick_default_model(kind, &models(entries));
    let is = |id: &str| Some(id.to_owned());

    let claude = [
        ("claude-opus-9", Some("2031")),
        ("claude-sonnet-8", Some("2029")),
        ("claude-sonnet-9", Some("2030")),
    ];
    assert_eq!(
        pick(ProviderKind::Anthropic, &claude),
        is("claude-sonnet-9")
    );
    let gemini = [
        ("gemini-2.5-flash", None),
        ("gemini-3-flash-lite", None),
        ("gemini-3-flash", None),
        ("gemini-4-flash-image", None),
    ];
    assert_eq!(pick(ProviderKind::Gemini, &gemini), is("gemini-3-flash"));
    let latest = [("gemini-3-flash", None), ("gemini-flash-latest", None)];
    assert_eq!(
        pick(ProviderKind::Gemini, &latest),
        is("gemini-flash-latest")
    );
    let deepseek = [("deepseek-reasoner", None), ("deepseek-chat", None)];
    assert_eq!(pick(ProviderKind::DeepSeek, &deepseek), is("deepseek-chat"));
    let openai = [
        ("o9", Some("9")),
        ("gpt-9-mini", Some("8")),
        ("gpt-9-pro", Some("8")),
        ("gpt-9-nano", Some("8")),
        ("gpt-8", Some("5")),
        ("gpt-9", Some("7")),
    ];
    assert_eq!(pick(ProviderKind::OpenAi, &openai), is("gpt-9"));
    assert_eq!(
        pick(ProviderKind::OpenAi, &[("o9", None), ("o8", None)]),
        is("o9")
    );
    assert_eq!(pick(ProviderKind::DeepSeek, &[]), None);
    assert_eq!(pick(ProviderKind::OpenRouter, &[]), is("openrouter/auto"));
}

#[test]
fn an_empty_model_routes_on_openrouter_and_is_an_error_elsewhere() {
    let keys = MemoryKeyStore::new();
    keys.set("listed", &Secret::new(KEY)).expect("store key");
    let url = "http://127.0.0.1:9/v1";

    let router = build_provider(&settings(ProviderKind::OpenRouter, url), &keys).expect("router");
    assert!(format!("{router:?}").contains("openrouter/auto"));
    let other = build_provider(&settings(ProviderKind::OpenAi, url), &keys);
    assert!(matches!(other, Err(ProviderError::MissingModel { .. })));
}
