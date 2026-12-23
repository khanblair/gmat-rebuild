//! Request bodies per provider and effort, captured by a loopback mock server.
//!
//! The mock answers every request with a 400, so `stream` fails after the body is sent.
//! Only the body is checked. No real network, Keychain or API key is used.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use providers::{
    KeyStore, MemoryKeyStore, Message, Provider, ProviderConfig, ProviderKind, ProviderSettings,
    Secret, ThinkingEffort, build_provider,
};
use serde_json::Value;

const ERROR_BODY: &str = r#"{"error":{"message":"mock refusal"}}"#;

/// Reads one HTTP request (headers and body by Content-Length) and returns its body.
fn read_request_body(stream: &mut std::net::TcpStream) -> String {
    let mut raw = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        let n = stream.read(&mut chunk).unwrap_or(0);
        if n == 0 {
            break raw.len();
        }
        raw.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&raw[..header_end.min(raw.len())]).to_ascii_lowercase();
    let length = head
        .lines()
        .find_map(|line| line.strip_prefix("content-length:"))
        .and_then(|value| value.trim().parse::<usize>().ok())
        .unwrap_or(0);
    while raw.len() < header_end + length {
        let n = stream.read(&mut chunk).unwrap_or(0);
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&chunk[..n]);
    }
    let end = (header_end + length).min(raw.len());
    String::from_utf8_lossy(&raw[header_end.min(end)..end]).into_owned()
}

/// A loopback server that sends each request body to the returned channel.
fn mock_origin() -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let body = read_request_body(&mut stream);
            let _ = tx.send(body);
            let response = format!(
                "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ERROR_BODY}",
                ERROR_BODY.len()
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });
    (format!("http://{addr}/v1"), rx)
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
}

/// Sends one user message through a provider built for `kind` and `model`, and returns the body.
fn captured_body(kind: ProviderKind, model: &str, effort: ThinkingEffort) -> Value {
    let (origin, rx) = mock_origin();
    let provider = providers::GenAiProvider::new(ProviderConfig {
        kind,
        model: model.to_owned(),
        api_key: "test-key".to_owned(),
        base_url: Some(origin),
    })
    .expect("provider")
    .with_thinking_effort(effort, model);
    send(&provider);
    let body = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("request body captured");
    serde_json::from_str(&body).expect("request body is JSON")
}

fn send(provider: &dyn Provider) {
    use futures::StreamExt as _;
    let messages = [Message::User("hello".to_owned())];
    runtime().block_on(async {
        // The request is sent on the first poll of the event stream, so poll it once.
        let stream = tokio::time::timeout(Duration::from_secs(10), provider.stream(&messages, &[]))
            .await
            .expect("no timeout");
        if let Ok(mut events) = stream {
            let _ = tokio::time::timeout(Duration::from_secs(10), events.next()).await;
        }
    });
}

#[test]
fn anthropic_sends_output_config_effort_for_each_choice() {
    let model = "claude-sonnet-5-5";
    let high = captured_body(ProviderKind::Anthropic, model, ThinkingEffort::High);
    assert_eq!(high["output_config"]["effort"], "high");
    let low = captured_body(ProviderKind::Anthropic, model, ThinkingEffort::Low);
    assert_eq!(low["output_config"]["effort"], "low");
    let medium = captured_body(ProviderKind::Anthropic, model, ThinkingEffort::Medium);
    assert_eq!(medium["output_config"]["effort"], "medium");
}

#[test]
fn anthropic_default_sends_no_effort_or_thinking_field() {
    let body = captured_body(
        ProviderKind::Anthropic,
        "claude-sonnet-5-5",
        ThinkingEffort::Default,
    );
    assert!(body.pointer("/output_config/effort").is_none(), "{body}");
    assert!(body.get("thinking").is_none(), "{body}");
}

#[test]
fn openai_reasoning_model_sends_reasoning_effort() {
    let body = captured_body(ProviderKind::OpenAi, "gpt-5.5", ThinkingEffort::High);
    assert_eq!(body["reasoning"]["effort"], "high");
}

#[test]
fn openai_default_sends_no_reasoning_effort() {
    let body = captured_body(ProviderKind::OpenAi, "gpt-5.5", ThinkingEffort::Default);
    assert!(body.pointer("/reasoning/effort").is_none(), "{body}");
}

#[test]
fn openai_chat_model_without_effort_control_sends_nothing() {
    let body = captured_body(ProviderKind::OpenAi, "gpt-4o", ThinkingEffort::High);
    assert!(body.pointer("/reasoning/effort").is_none(), "{body}");
    assert!(body.get("reasoning_effort").is_none(), "{body}");
}

#[test]
fn openrouter_sends_top_level_reasoning_effort() {
    let body = captured_body(
        ProviderKind::OpenRouter,
        "deepseek/deepseek-v4",
        ThinkingEffort::Medium,
    );
    assert_eq!(body["reasoning_effort"], "medium");
}

#[test]
fn deepseek_sends_thinking_type_and_reasoning_effort() {
    let body = captured_body(
        ProviderKind::DeepSeek,
        "deepseek-v4-pro",
        ThinkingEffort::High,
    );
    assert_eq!(body["thinking"]["type"], "enabled");
    assert_eq!(body["reasoning_effort"], "high");
}

#[test]
fn deepseek_default_sends_neither_field() {
    let body = captured_body(
        ProviderKind::DeepSeek,
        "deepseek-v4-pro",
        ThinkingEffort::Default,
    );
    assert!(body.get("thinking").is_none(), "{body}");
    assert!(body.get("reasoning_effort").is_none(), "{body}");
}

#[test]
fn gemini_25_sends_thinking_budget_and_gemini_3_sends_level() {
    let budget = captured_body(
        ProviderKind::Gemini,
        "gemini-2.5-pro",
        ThinkingEffort::Medium,
    );
    assert_eq!(
        budget.pointer("/generationConfig/thinkingConfig/thinkingBudget"),
        Some(&Value::from(8000))
    );
    let level = captured_body(ProviderKind::Gemini, "gemini-3-pro", ThinkingEffort::High);
    assert_eq!(
        level.pointer("/generationConfig/thinkingConfig/thinkingLevel"),
        Some(&Value::from("HIGH"))
    );
}

#[test]
fn gemini_without_thinking_setting_sends_nothing() {
    let body = captured_body(
        ProviderKind::Gemini,
        "gemini-1.5-flash",
        ThinkingEffort::High,
    );
    // genai sends `includeThoughts` on its own to show reasoning. The effort itself
    // (a budget or a level) must not be sent to a model without effort control.
    assert!(
        body.pointer("/generationConfig/thinkingConfig/thinkingBudget")
            .is_none(),
        "{body}"
    );
    assert!(
        body.pointer("/generationConfig/thinkingConfig/thinkingLevel")
            .is_none(),
        "{body}"
    );
}

#[test]
fn saved_setting_reaches_the_request_through_build_provider() {
    let keys = MemoryKeyStore::new();
    keys.set("openai", &Secret::new("test-key".to_owned()))
        .expect("store key");
    let (origin, rx) = mock_origin();
    let saved = ProviderSettings {
        id: "openai".to_owned(),
        kind: ProviderKind::OpenAi,
        base_url: Some(origin),
        default_model: "gpt-5.5".to_owned(),
        thinking_effort: ThinkingEffort::Low,
    };
    let provider = build_provider(&saved, &keys).expect("provider");
    send(&provider);
    let body: Value =
        serde_json::from_str(&rx.recv_timeout(Duration::from_secs(10)).expect("body"))
            .expect("json");
    assert_eq!(body["reasoning"]["effort"], "low");
}

#[test]
fn default_choice_is_left_out_of_the_saved_settings() {
    let mut saved = ProviderSettings {
        id: "openai".to_owned(),
        kind: ProviderKind::OpenAi,
        base_url: None,
        default_model: "gpt-5.5".to_owned(),
        thinking_effort: ThinkingEffort::Default,
    };
    let json = serde_json::to_value(&saved).expect("serialize");
    assert!(json.get("thinking_effort").is_none(), "{json}");
    saved.thinking_effort = ThinkingEffort::High;
    let json = serde_json::to_value(&saved).expect("serialize");
    assert_eq!(json["thinking_effort"], "high");
}

/// The Claude models that take `output_config.effort` with adaptive thinking.
/// None of them accepts `thinking.budget_tokens` (checked in `genai` 0.7.7).
#[test]
fn anthropic_current_models_send_effort_with_adaptive_thinking_and_no_budget() {
    let models = [
        "claude-opus-4-8",
        "claude-opus-5-5",
        "claude-sonnet-5-5",
        "claude-haiku-5-5",
        "claude-fable-5-2",
    ];
    let choices = [
        (ThinkingEffort::Low, "low"),
        (ThinkingEffort::Medium, "medium"),
        (ThinkingEffort::High, "high"),
    ];
    for model in models {
        for (effort, expected) in choices {
            let body = captured_body(ProviderKind::Anthropic, model, effort);
            assert_eq!(body["output_config"]["effort"], expected, "{model}: {body}");
            assert_eq!(body["thinking"]["type"], "adaptive", "{model}: {body}");
            assert!(
                body.pointer("/thinking/budget_tokens").is_none(),
                "{model}: {body}"
            );
        }
    }
}
