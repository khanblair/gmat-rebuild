use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use agent::{AgentConfig, ToolError, Tools};
use futures::future::BoxFuture;
use providers::{GenAiProvider, ProviderConfig, ProviderKind, ToolCall, ToolDef};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::Mutex;

#[derive(Clone)]
pub struct MockResponse {
    pub status: u16,
    pub content_type: &'static str,
    pub headers: Vec<(&'static str, &'static str)>,
    pub body: String,
}

impl MockResponse {
    pub fn sse(body: impl Into<String>) -> Self {
        Self {
            status: 200,
            content_type: "text/event-stream",
            headers: Vec::new(),
            body: body.into(),
        }
    }

    pub fn json_status(status: u16, body: impl Into<String>) -> Self {
        Self {
            status,
            content_type: "application/json",
            headers: Vec::new(),
            body: body.into(),
        }
    }
}

#[derive(Debug)]
pub struct RecordedRequest {
    pub path: String,
    pub body: Value,
}

pub struct MockServer {
    pub base_url: String,
    pub requests: Arc<Mutex<Vec<RecordedRequest>>>,
    handle: tokio::task::JoinHandle<()>,
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

pub async fn start_mock_server(responses: Vec<MockResponse>) -> MockServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let req_store = requests.clone();

    let handle = tokio::spawn(async move {
        for resp in responses {
            let Ok((mut stream, _)) = listener.accept().await else {
                return;
            };
            let req = read_http_request(&mut stream).await;
            req_store.lock().await.push(req);
            write_http_response(&mut stream, &resp).await;
        }
    });

    MockServer {
        base_url: format!("http://{addr}/"),
        requests,
        handle,
    }
}

async fn read_http_request(stream: &mut tokio::net::TcpStream) -> RecordedRequest {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    let header_end = loop {
        let n = stream.read(&mut tmp).await.unwrap();
        if n == 0 {
            break buf.len();
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = find_bytes(&buf, b"\r\n\r\n") {
            break pos + 4;
        }
    };

    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let path = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap_or("")
        .to_string();

    let content_length = head
        .lines()
        .find_map(|line| {
            let (name, val) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| val.trim().parse::<usize>().ok())
                .flatten()
        })
        .unwrap_or(0);

    while buf.len() < header_end + content_length {
        let n = stream.read(&mut tmp).await.unwrap();
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }

    let body_bytes = &buf[header_end..buf.len().min(header_end + content_length)];
    let body = serde_json::from_slice(body_bytes).unwrap_or(Value::Null);
    RecordedRequest { path, body }
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

async fn write_http_response(stream: &mut tokio::net::TcpStream, resp: &MockResponse) {
    let reason = match resp.status {
        200 => "OK",
        401 => "Unauthorized",
        429 => "Too Many Requests",
        503 => "Service Unavailable",
        _ => "Status",
    };
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n",
        resp.status,
        reason,
        resp.content_type,
        resp.body.len()
    );
    for (name, val) in &resp.headers {
        head.push_str(&format!("{name}: {val}\r\n"));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(resp.body.as_bytes()).await;
    let _ = stream.shutdown().await;
}

pub struct OrbitTool {
    pub calls: Arc<AtomicUsize>,
    fail_with: Option<String>,
}

impl OrbitTool {
    pub fn ok() -> Self {
        Self {
            calls: Arc::new(AtomicUsize::new(0)),
            fail_with: None,
        }
    }

    pub fn failing(message: &str) -> Self {
        Self {
            calls: Arc::new(AtomicUsize::new(0)),
            fail_with: Some(message.to_string()),
        }
    }
}

impl Tools for OrbitTool {
    fn definitions(&self) -> Vec<ToolDef> {
        vec![ToolDef {
            name: "compute_dv".to_string(),
            description: "Compute transfer delta-v in km/s".to_string(),
            schema: json!({
                "type": "object",
                "properties": { "alt_km": { "type": "number" } },
                "required": ["alt_km"]
            }),
        }]
    }

    fn call<'a>(&'a self, call: &'a ToolCall) -> BoxFuture<'a, Result<String, ToolError>> {
        let count = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        let fail = self.fail_with.clone();
        let name = call.name.clone();
        let alt_km = call.arguments["alt_km"].as_i64().unwrap_or(400);
        Box::pin(async move {
            if let Some(msg) = fail {
                return Err(ToolError::new(msg));
            }
            assert_eq!(name, "compute_dv");
            Ok(json!({ "dv_km_s": 3.94, "alt_km": alt_km, "call_num": count }).to_string())
        })
    }
}

pub fn provider_for(
    kind: ProviderKind,
    model: &str,
    base_url: &str,
    api_key: &str,
) -> GenAiProvider {
    GenAiProvider::new(ProviderConfig {
        kind,
        model: model.to_string(),
        api_key: api_key.to_string(),
        base_url: Some(base_url.to_string()),
    })
    .unwrap()
}

pub fn fast_config(max_turns: usize) -> AgentConfig {
    AgentConfig {
        max_turns,
        max_retries: 3,
        base_backoff: Duration::from_millis(1),
    }
}

pub fn sse_openai_tool_call(call_id: &str, reasoning_field: Option<(&str, Value)>) -> String {
    let mut delta = json!({
        "role": "assistant",
        "tool_calls": [{
            "index": 0,
            "id": call_id,
            "type": "function",
            "function": { "name": "compute_dv", "arguments": "{\"alt_km\":400}" }
        }]
    });
    if let Some((key, val)) = reasoning_field {
        delta[key] = val;
    }
    let chunk1 =
        json!({ "choices": [{ "index": 0, "delta": delta, "finish_reason": Value::Null }] });
    let chunk2 = json!({ "choices": [{ "index": 0, "delta": {}, "finish_reason": "tool_calls" }] });
    format!("data: {chunk1}\n\ndata: {chunk2}\n\ndata: [DONE]\n\n")
}

pub fn sse_openai_text(text: &str) -> String {
    let chunk1 = json!({ "choices": [{ "index": 0, "delta": { "content": text }, "finish_reason": Value::Null }] });
    let chunk2 = json!({ "choices": [{ "index": 0, "delta": {}, "finish_reason": "stop" }] });
    format!("data: {chunk1}\n\ndata: {chunk2}\n\ndata: [DONE]\n\n")
}

fn sse_anthropic_events(events: Vec<Value>) -> String {
    events
        .iter()
        .map(|v| {
            let ev = v["type"].as_str().unwrap_or("message");
            format!("event: {ev}\ndata: {v}\n\n")
        })
        .collect()
}

pub fn sse_anthropic_tool_turn(call_id: &str, sig: &str, redacted: &str) -> String {
    sse_anthropic_events(vec![
        json!({ "type": "message_start", "message": { "id": "msg_1", "role": "assistant" } }),
        json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "thinking", "thinking": "", "signature": "" } }),
        json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "thinking_delta", "thinking": "Checking Hohmann." } }),
        json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "signature_delta", "signature": sig } }),
        json!({ "type": "content_block_stop", "index": 0 }),
        json!({ "type": "content_block_start", "index": 1, "content_block": { "type": "redacted_thinking", "data": redacted } }),
        json!({ "type": "content_block_stop", "index": 1 }),
        json!({ "type": "content_block_start", "index": 2, "content_block": { "type": "tool_use", "id": call_id, "name": "compute_dv", "input": {} } }),
        json!({ "type": "content_block_delta", "index": 2, "delta": { "type": "input_json_delta", "partial_json": "{\"alt_km\":400}" } }),
        json!({ "type": "content_block_stop", "index": 2 }),
        json!({ "type": "message_delta", "delta": { "stop_reason": "tool_use" } }),
        json!({ "type": "message_stop" }),
    ])
}

pub fn sse_anthropic_text_turn(text: &str) -> String {
    sse_anthropic_events(vec![
        json!({ "type": "message_start", "message": { "id": "msg_2", "role": "assistant" } }),
        json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text", "text": "" } }),
        json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": text } }),
        json!({ "type": "content_block_stop", "index": 0 }),
        json!({ "type": "message_delta", "delta": { "stop_reason": "end_turn" } }),
        json!({ "type": "message_stop" }),
    ])
}

pub fn sse_openai_resp_tool_turn(call_id: &str, encrypted: &str) -> String {
    let events = [
        json!({
            "type": "response.output_item.done",
            "output_index": 0,
            "item": { "id": "rs_1", "type": "reasoning", "encrypted_content": encrypted, "summary": [{ "type": "summary_text", "text": "Checking orbit." }] }
        }),
        json!({
            "type": "response.output_item.added",
            "output_index": 1,
            "item": { "type": "function_call", "call_id": call_id, "name": "compute_dv", "arguments": "" }
        }),
        json!({
            "type": "response.output_item.done",
            "output_index": 1,
            "item": { "type": "function_call", "call_id": call_id, "name": "compute_dv", "arguments": "{\"alt_km\":400}" }
        }),
        json!({
            "type": "response.completed",
            "response": { "id": "resp_1", "model": "mock-openai", "status": "completed", "output": [] }
        }),
    ];
    events.iter().map(|v| format!("data: {v}\n\n")).collect()
}

pub fn sse_openai_resp_text_turn(text: &str) -> String {
    let delta = json!({ "type": "response.output_text.delta", "output_index": 0, "content_index": 0, "delta": text });
    let completed = json!({ "type": "response.completed", "response": { "id": "resp_2", "model": "mock-openai", "status": "completed", "output": [] } });
    format!("data: {delta}\n\ndata: {completed}\n\n")
}

pub fn sse_gemini_tool_turn(call_id: Option<&str>, alt_km: i64, sig: &str) -> String {
    let mut fc = json!({ "name": "compute_dv", "args": { "alt_km": alt_km } });
    if let Some(id) = call_id {
        fc["id"] = json!(id);
    }
    let chunk = json!({
        "candidates": [{
            "content": {
                "role": "model",
                "parts": [{ "functionCall": fc, "thoughtSignature": sig }]
            },
            "finishReason": "STOP"
        }]
    });
    format!("data: {chunk}\n\n")
}

pub fn sse_gemini_text_turn(text: &str) -> String {
    let chunk = json!({
        "candidates": [{
            "content": { "role": "model", "parts": [{ "text": text }] },
            "finishReason": "STOP"
        }]
    });
    format!("data: {chunk}\n\n")
}
