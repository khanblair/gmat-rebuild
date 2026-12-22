mod common;

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use agent::{AgentError, run_agent};
use common::{
    MockResponse, OrbitTool, fast_config, provider_for, sse_anthropic_text_turn,
    sse_anthropic_tool_turn, sse_gemini_text_turn, sse_gemini_tool_turn, sse_openai_resp_text_turn,
    sse_openai_resp_tool_turn, sse_openai_text, sse_openai_tool_call, start_mock_server,
};
use providers::{Message, ProviderError, ProviderKind};
use serde_json::json;

#[tokio::test]
async fn anthropic_two_turn_preserves_thinking_and_redacted_blocks() {
    let server = start_mock_server(vec![
        MockResponse::sse(sse_anthropic_tool_turn("toolu_1", "sig_ant_1", "red_ant_1")),
        MockResponse::sse(sse_anthropic_text_turn("dv is 3.94 km/s")),
    ])
    .await;
    let provider = provider_for(
        ProviderKind::Anthropic,
        "mock-claude",
        &server.base_url,
        "test-key-000",
    );
    let tools = OrbitTool::ok();
    let out = run_agent(
        &provider,
        &tools,
        vec![Message::User("compute dv".into())],
        &fast_config(5),
    )
    .await
    .unwrap();
    assert_eq!(out.turns, 2);
    assert_eq!(out.text, "dv is 3.94 km/s");
    assert_eq!(tools.calls.load(Ordering::SeqCst), 1);

    let reqs = server.requests.lock().await;
    assert_eq!(reqs.len(), 2);
    assert_eq!(reqs[1].path, "/messages");
    let serialized = reqs[1].body.to_string();
    assert!(
        serialized.contains("sig_ant_1"),
        "missing thinking signature: {serialized}"
    );
    assert!(
        serialized.contains("red_ant_1"),
        "missing redacted_thinking: {serialized}"
    );
    assert!(
        serialized.contains("3.94"),
        "missing tool result: {serialized}"
    );
}

#[tokio::test]
async fn openai_two_turn_uses_responses_api_and_preserves_reasoning_item() {
    let server = start_mock_server(vec![
        MockResponse::sse(sse_openai_resp_tool_turn("call_oa_1", "enc_oa_1")),
        MockResponse::sse(sse_openai_resp_text_turn("dv is 3.94 km/s")),
    ])
    .await;
    let provider = provider_for(
        ProviderKind::OpenAi,
        "mock-openai",
        &server.base_url,
        "test-key-000",
    );
    let tools = OrbitTool::ok();
    let out = run_agent(
        &provider,
        &tools,
        vec![Message::User("compute dv".into())],
        &fast_config(5),
    )
    .await
    .unwrap();
    assert_eq!(out.turns, 2);
    assert_eq!(out.text, "dv is 3.94 km/s");

    let reqs = server.requests.lock().await;
    assert_eq!(reqs.len(), 2);
    assert_eq!(reqs[1].path, "/responses");
    let input = reqs[1].body["input"].as_array().unwrap();
    assert!(
        input
            .iter()
            .any(|item| item["type"] == "reasoning" && item["encrypted_content"] == "enc_oa_1")
    );
    assert!(
        input
            .iter()
            .any(|item| item["type"] == "function_call_output"
                && item["output"].as_str().unwrap_or("").contains("3.94"))
    );
}

#[tokio::test]
async fn openrouter_two_turn_preserves_reasoning_details_verbatim() {
    let details = json!([
        { "type": "reasoning.text", "text": "Checking.", "signature": "sig_or_1", "format": "anthropic-claude-v1", "index": 0 },
        { "type": "reasoning.encrypted", "data": "enc_or_1", "format": "openai-responses-v1", "index": 1 }
    ]);
    let server = start_mock_server(vec![
        MockResponse::sse(sse_openai_tool_call(
            "call_or_1",
            Some(("reasoning_details", details.clone())),
        )),
        MockResponse::sse(sse_openai_text("dv is 3.94 km/s")),
    ])
    .await;
    let provider = provider_for(
        ProviderKind::OpenRouter,
        "vendor/mock",
        &server.base_url,
        "test-key-000",
    );
    let tools = OrbitTool::ok();
    let out = run_agent(
        &provider,
        &tools,
        vec![Message::User("compute dv".into())],
        &fast_config(5),
    )
    .await
    .unwrap();
    assert_eq!(out.turns, 2);
    assert_eq!(out.text, "dv is 3.94 km/s");

    let reqs = server.requests.lock().await;
    assert_eq!(reqs.len(), 2);
    assert_eq!(reqs[1].path, "/chat/completions");
    let msgs = reqs[1].body["messages"].as_array().unwrap();
    assert_eq!(msgs[1]["reasoning_details"], details);
    assert_eq!(msgs[2]["role"], "tool");
    assert!(msgs[2]["content"].as_str().unwrap().contains("3.94"));
}

#[tokio::test]
async fn deepseek_two_turn_preserves_reasoning_content() {
    let server = start_mock_server(vec![
        MockResponse::sse(sse_openai_tool_call(
            "call_ds_1",
            Some(("reasoning_content", json!("Need Hohmann transfer delta-v."))),
        )),
        MockResponse::sse(sse_openai_text("dv is 3.94 km/s")),
    ])
    .await;
    let provider = provider_for(
        ProviderKind::DeepSeek,
        "mock-deepseek",
        &server.base_url,
        "test-key-000",
    );
    let tools = OrbitTool::ok();
    let out = run_agent(
        &provider,
        &tools,
        vec![Message::User("compute dv".into())],
        &fast_config(5),
    )
    .await
    .unwrap();
    assert_eq!(out.turns, 2);
    assert_eq!(out.text, "dv is 3.94 km/s");

    let reqs = server.requests.lock().await;
    assert_eq!(reqs.len(), 2);
    let msgs = reqs[1].body["messages"].as_array().unwrap();
    assert_eq!(
        msgs[1]["reasoning_content"],
        "Need Hohmann transfer delta-v."
    );
    assert_eq!(msgs[2]["role"], "tool");
    assert!(msgs[2]["content"].as_str().unwrap().contains("3.94"));
}

#[tokio::test]
async fn gemini_two_turn_preserves_thought_signature() {
    let server = start_mock_server(vec![
        MockResponse::sse(sse_gemini_tool_turn(Some("call_gm_1"), 400, "sig_gem_1")),
        MockResponse::sse(sse_gemini_text_turn("dv is 3.94 km/s")),
    ])
    .await;
    let provider = provider_for(
        ProviderKind::Gemini,
        "mock-gemini",
        &server.base_url,
        "test-key-000",
    );
    let tools = OrbitTool::ok();
    let out = run_agent(
        &provider,
        &tools,
        vec![Message::User("compute dv".into())],
        &fast_config(5),
    )
    .await
    .unwrap();
    assert_eq!(out.turns, 2);
    assert_eq!(out.text, "dv is 3.94 km/s");

    let reqs = server.requests.lock().await;
    assert_eq!(reqs.len(), 2);
    let serialized = reqs[1].body.to_string();
    assert!(
        serialized.contains("sig_gem_1"),
        "missing thoughtSignature: {serialized}"
    );
    assert!(
        serialized.contains("functionResponse"),
        "missing functionResponse: {serialized}"
    );
    assert!(
        serialized.contains("3.94"),
        "missing tool result: {serialized}"
    );
}

#[tokio::test]
async fn gemini_two_turns_without_call_ids_run_tool_twice() {
    let server = start_mock_server(vec![
        MockResponse::sse(sse_gemini_tool_turn(None, 400, "sig_gem_t1")),
        MockResponse::sse(sse_gemini_tool_turn(None, 800, "sig_gem_t2")),
        MockResponse::sse(sse_gemini_text_turn("both altitudes computed")),
    ])
    .await;
    let provider = provider_for(
        ProviderKind::Gemini,
        "mock-gemini",
        &server.base_url,
        "test-key-000",
    );
    let tools = OrbitTool::ok();
    let out = run_agent(
        &provider,
        &tools,
        vec![Message::User("compute for 400 and 800 km".into())],
        &fast_config(5),
    )
    .await
    .unwrap();
    assert_eq!(out.turns, 3);
    assert_eq!(out.text, "both altitudes computed");
    assert_eq!(tools.calls.load(Ordering::SeqCst), 2);
    assert_eq!(out.executed_call_ids.len(), 2);

    let reqs = server.requests.lock().await;
    assert_eq!(reqs.len(), 3);
    let third = reqs[2].body.to_string();
    assert!(
        third.contains(r#"\"alt_km\":400,\"call_num\":1"#),
        "missing first call: {third}"
    );
    assert!(
        third.contains(r#"\"alt_km\":800,\"call_num\":2"#),
        "missing second call: {third}"
    );
}

#[tokio::test]
async fn turn_limit_stops_loop_and_keeps_history() {
    let server = start_mock_server(vec![
        MockResponse::sse(sse_openai_tool_call("c1", None)),
        MockResponse::sse(sse_openai_tool_call("c2", None)),
    ])
    .await;
    let provider = provider_for(
        ProviderKind::DeepSeek,
        "mock-ds",
        &server.base_url,
        "test-key-000",
    );
    let tools = OrbitTool::ok();
    let err = run_agent(
        &provider,
        &tools,
        vec![Message::User("loop".into())],
        &fast_config(2),
    )
    .await
    .unwrap_err();
    assert!(matches!(err, AgentError::TurnLimit { limit: 2, .. }));
    assert_eq!(tools.calls.load(Ordering::SeqCst), 2);
    assert_eq!(err.executed_call_ids(), &["c1", "c2"]);
    assert_eq!(err.messages().len(), 5);
}

#[tokio::test]
async fn failing_tool_is_reported_to_model() {
    let server = start_mock_server(vec![
        MockResponse::sse(sse_openai_tool_call(
            "fail_1",
            Some(("reasoning_content", json!("try"))),
        )),
        MockResponse::sse(sse_openai_text("stopped after failure")),
    ])
    .await;
    let provider = provider_for(
        ProviderKind::DeepSeek,
        "mock-ds",
        &server.base_url,
        "test-key-000",
    );
    let tools = OrbitTool::failing("orbit diverged");
    let out = run_agent(
        &provider,
        &tools,
        vec![Message::User("run".into())],
        &fast_config(5),
    )
    .await
    .unwrap();
    assert_eq!(out.turns, 2);
    assert_eq!(out.text, "stopped after failure");
    assert_eq!(tools.calls.load(Ordering::SeqCst), 1);

    let reqs = server.requests.lock().await;
    let serialized = reqs[1].body.to_string();
    assert!(serialized.contains("orbit diverged"));
}

#[tokio::test]
async fn retries_429_three_times_then_succeeds() {
    let mut rate_limit = MockResponse::json_status(429, r#"{"error":{"message":"slow down"}}"#);
    rate_limit.headers.push(("retry-after-ms", "1"));
    let server = start_mock_server(vec![
        rate_limit.clone(),
        rate_limit.clone(),
        rate_limit,
        MockResponse::sse(sse_openai_text("ok after retries")),
    ])
    .await;
    let provider = provider_for(
        ProviderKind::DeepSeek,
        "mock-ds",
        &server.base_url,
        "test-key-000",
    );
    let tools = OrbitTool::ok();
    let out = run_agent(
        &provider,
        &tools,
        vec![Message::User("hi".into())],
        &fast_config(3),
    )
    .await
    .unwrap();
    assert_eq!(out.text, "ok after retries");
    assert_eq!(server.requests.lock().await.len(), 4);
}

#[tokio::test]
async fn retry_after_above_60s_returns_rate_limit_without_sleeping() {
    let mut rate_limit = MockResponse::json_status(429, r#"{"error":{"message":"wait longer"}}"#);
    rate_limit.headers.push(("retry-after", "61"));
    let server = start_mock_server(vec![rate_limit]).await;
    let provider = provider_for(
        ProviderKind::DeepSeek,
        "mock-ds",
        &server.base_url,
        "test-key-000",
    );
    let tools = OrbitTool::ok();
    let start = Instant::now();
    let err = run_agent(
        &provider,
        &tools,
        vec![Message::User("hi".into())],
        &fast_config(3),
    )
    .await
    .unwrap_err();
    assert!(start.elapsed() < Duration::from_secs(1));
    assert_eq!(server.requests.lock().await.len(), 1);
    assert!(matches!(
        err,
        AgentError::Provider {
            source: ProviderError::RateLimited {
                status: 429,
                retry_after_ms: Some(61_000),
                ..
            },
            ..
        }
    ));
}

#[tokio::test]
async fn api_key_is_redacted_from_error_display_and_debug() {
    let secret = concat!("sk-", "test-only");
    let body = format!(r#"{{"error":{{"message":"Incorrect API key provided: {secret}"}}}}"#);
    let server = start_mock_server(vec![MockResponse::json_status(401, body)]).await;
    let provider = provider_for(ProviderKind::DeepSeek, "mock-ds", &server.base_url, secret);
    let tools = OrbitTool::ok();
    let err = run_agent(
        &provider,
        &tools,
        vec![Message::User("hi".into())],
        &fast_config(2),
    )
    .await
    .unwrap_err();
    let disp = err.to_string();
    let dbg = format!("{err:?}");
    assert!(!disp.contains(secret), "key leaked in Display: {disp}");
    assert!(!dbg.contains(secret), "key leaked in Debug: {dbg}");
    assert!(disp.contains("[REDACTED]"));
}
