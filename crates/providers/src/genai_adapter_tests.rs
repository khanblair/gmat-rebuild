//! Unit tests for the `genai` adapter: error mapping, usage and message conversion.

use super::*;

#[test]
fn map_error_unwraps_web_stream_http_status_and_redacts_key() {
    let secret = "sk-stream-secret-42";
    let http_err = genai::Error::HttpError {
        status: 429.try_into().unwrap(),
        canonical_reason: "Too Many Requests".to_string(),
        body: format!(r#"{{"error":{{"message":"rate limited for {secret}"}}}}"#),
        headers: Box::default(),
    };
    let wrapped = genai::Error::WebStream {
        model_iden: ModelIden::new(AdapterKind::Anthropic, "mock-model"),
        cause: http_err.to_string(),
        error: Box::new(http_err),
    };
    let mapped = map_error(wrapped, secret);
    assert!(matches!(
        mapped,
        ProviderError::RateLimited { status: 429, .. }
    ));
    let disp = mapped.to_string();
    assert!(!disp.contains(secret));
    assert!(disp.contains("[REDACTED]"));
}

#[test]
fn token_usage_uses_reported_total_and_fills_missing_parts() {
    let reported = genai::chat::Usage {
        prompt_tokens: Some(10),
        completion_tokens: Some(5),
        total_tokens: Some(20),
        ..Default::default()
    };
    assert_eq!(
        token_usage(&reported),
        Some(TokenUsage {
            input_tokens: 10,
            output_tokens: 5,
            total_tokens: 20,
        })
    );

    let no_total = genai::chat::Usage {
        prompt_tokens: Some(10),
        completion_tokens: Some(5),
        ..Default::default()
    };
    assert_eq!(token_usage(&no_total).map(|u| u.total_tokens), Some(15));
}

#[test]
fn token_usage_is_none_without_counts() {
    assert_eq!(token_usage(&genai::chat::Usage::default()), None);
}

#[test]
fn convert_message_rebuilds_text_and_tool_calls_when_provider_content_is_none() {
    let payload = serde_json::to_value(StoredProviderPayload {
        content: None,
        reasoning_content: Some("thinking step".to_string()),
        response_id: Some("resp_1".to_string()),
        provider: Some(ProviderKind::Anthropic),
    })
    .unwrap();
    let msg = Message::Assistant {
        text: "calling tool".to_string(),
        tool_calls: vec![ToolCall {
            id: "call_1".to_string(),
            name: "compute_dv".to_string(),
            arguments: serde_json::json!({ "alt_km": 400 }),
        }],
        provider_data: Some(ProviderData { payload }),
    };

    let converted = convert_message(&msg, ProviderKind::Anthropic).unwrap();
    assert_eq!(converted.content.first_text(), Some("calling tool"));
    let calls = converted.content.tool_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].call_id, "call_1");
    assert_eq!(calls[0].fn_name, "compute_dv");
    assert_eq!(calls[0].fn_arguments, serde_json::json!({ "alt_km": 400 }));
    assert_eq!(
        converted.content.reasoning_contents(),
        vec!["thinking step"]
    );
}
