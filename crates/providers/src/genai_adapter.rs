use std::collections::VecDeque;
use std::fmt;

use futures::StreamExt;
use futures::future::BoxFuture;
use genai::adapter::AdapterKind;
use genai::chat::{
    ChatMessage, ChatOptions, ChatRequest, ChatRole, ChatStreamEvent, ContentPart, MessageContent,
    StreamEnd, Tool, ToolResponse,
};
use genai::resolver::{AuthData, Endpoint, ServiceTargetResolver};
use genai::{Client, ModelIden, ServiceTarget};
use serde::{Deserialize, Serialize};

use crate::http_client::build_http_client;
use crate::{
    EventStream, Message, Provider, ProviderConfig, ProviderData, ProviderError, ProviderKind,
    Reply, Secret, StreamEvent, TokenUsage, ToolCall, ToolDef, redact_secret, validate_base_url,
};

#[derive(Debug, Serialize, Deserialize)]
struct StoredProviderPayload {
    content: Option<MessageContent>,
    reasoning_content: Option<String>,
    response_id: Option<String>,
}

/// Provider adapter backed by `genai`.
pub struct GenAiProvider {
    client: Client,
    model_iden: ModelIden,
    api_key: Secret,
    options: ChatOptions,
}

impl fmt::Debug for GenAiProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GenAiProvider")
            .field("model_iden", &self.model_iden)
            .field("api_key", &self.api_key)
            .finish()
    }
}

impl GenAiProvider {
    pub fn new(config: ProviderConfig) -> Result<Self, ProviderError> {
        if let Some(url) = config.base_url.as_deref() {
            validate_base_url(url)?;
        }
        let adapter_kind = adapter_kind_for(config.kind);
        let model_name = config.model;
        let api_key = Secret::new(config.api_key);
        let base_url = config.base_url.as_deref().map(ensure_trailing_slash);

        let resolver_model = model_name.clone();
        let resolver_key = api_key.clone();
        let resolver_url = base_url;

        let resolver = ServiceTargetResolver::from_resolver_fn(move |target: ServiceTarget| {
            let endpoint = match &resolver_url {
                Some(url) => Endpoint::from_owned(url.clone()),
                None => target.endpoint,
            };
            Ok(ServiceTarget {
                endpoint,
                auth: AuthData::from_single(resolver_key.expose().to_string()),
                model: ModelIden::new(adapter_kind, resolver_model.clone()),
            })
        });

        let http = build_http_client(reqwest::Client::builder(), config.base_url.as_deref())?;
        let client = Client::builder()
            .with_reqwest(http)
            .with_service_target_resolver(resolver)
            .build()
            .map_err(|err| map_error(err, api_key.expose()))?;
        let options = ChatOptions::default()
            .with_capture_content(true)
            .with_capture_tool_calls(true)
            .with_capture_reasoning_content(true)
            .with_capture_usage(true);

        Ok(Self {
            client,
            model_iden: ModelIden::new(adapter_kind, model_name),
            api_key,
            options,
        })
    }
}

impl Provider for GenAiProvider {
    fn stream<'a>(
        &'a self,
        messages: &'a [Message],
        tools: &'a [ToolDef],
    ) -> BoxFuture<'a, Result<EventStream<'a>, ProviderError>> {
        Box::pin(async move {
            let req = build_request(messages, tools)?;
            let api_key = self.api_key.clone();
            let resp = self
                .client
                .exec_chat_stream(self.model_iden.clone(), req, Some(&self.options))
                .await
                .map_err(|err| map_error(err, api_key.expose()))?;

            let state = StreamState {
                inner: resp.stream,
                api_key,
                text: String::new(),
                pending: VecDeque::new(),
                finished: false,
            };

            let stream = futures::stream::unfold(state, next_event);
            Ok(Box::pin(stream) as EventStream<'a>)
        })
    }
}

struct StreamState {
    inner: genai::chat::ChatStream,
    api_key: Secret,
    text: String,
    pending: VecDeque<Result<StreamEvent, ProviderError>>,
    finished: bool,
}

async fn next_event(
    mut state: StreamState,
) -> Option<(Result<StreamEvent, ProviderError>, StreamState)> {
    loop {
        if let Some(item) = state.pending.pop_front() {
            return Some((item, state));
        }
        if state.finished {
            return None;
        }
        match state.inner.next().await {
            Some(Ok(ChatStreamEvent::Chunk(chunk))) => {
                state.text.push_str(&chunk.content);
                return Some((Ok(StreamEvent::TextDelta(chunk.content)), state));
            }
            Some(Ok(ChatStreamEvent::ReasoningChunk(chunk))) => {
                return Some((Ok(StreamEvent::ReasoningDelta(chunk.content)), state));
            }
            Some(Ok(ChatStreamEvent::End(end))) => {
                state.finished = true;
                let event = enqueue_end(&mut state.pending, end, &state.text);
                return Some((event, state));
            }
            Some(Ok(_)) => continue,
            Some(Err(err)) => {
                state.finished = true;
                let mapped = map_error(err, state.api_key.expose());
                return Some((Err(mapped), state));
            }
            None => {
                state.finished = true;
                return Some((Err(ProviderError::IncompleteStream), state));
            }
        }
    }
}

fn enqueue_end(
    pending: &mut VecDeque<Result<StreamEvent, ProviderError>>,
    end: StreamEnd,
    fallback_text: &str,
) -> Result<StreamEvent, ProviderError> {
    let reply = reply_from_end(end, fallback_text)?;
    for call in &reply.tool_calls {
        pending.push_back(Ok(StreamEvent::ToolCall(call.clone())));
    }
    pending.push_back(Ok(StreamEvent::Done(reply)));
    pending
        .pop_front()
        .unwrap_or(Err(ProviderError::IncompleteStream))
}

fn adapter_kind_for(kind: ProviderKind) -> AdapterKind {
    match kind {
        ProviderKind::Anthropic => AdapterKind::Anthropic,
        // Use the Responses API adapter regardless of the caller's model name.
        ProviderKind::OpenAi => AdapterKind::OpenAIResp,
        ProviderKind::OpenRouter => AdapterKind::OpenRouter,
        ProviderKind::DeepSeek => AdapterKind::DeepSeek,
        ProviderKind::Gemini => AdapterKind::Gemini,
    }
}

fn ensure_trailing_slash(url: &str) -> String {
    if url.ends_with('/') {
        url.to_string()
    } else {
        format!("{url}/")
    }
}

fn build_request(messages: &[Message], tools: &[ToolDef]) -> Result<ChatRequest, ProviderError> {
    let mut chat_messages = Vec::with_capacity(messages.len());
    for msg in messages {
        chat_messages.push(convert_message(msg)?);
    }
    let mut req = ChatRequest::from_messages(chat_messages);
    if !tools.is_empty() {
        let converted = tools.iter().map(|t| {
            Tool::new(t.name.clone())
                .with_description(t.description.clone())
                .with_schema(t.schema.clone())
        });
        req = req.with_tools(converted);
    }
    Ok(req)
}

fn convert_message(msg: &Message) -> Result<ChatMessage, ProviderError> {
    match msg {
        Message::System(text) => Ok(ChatMessage::system(text.clone())),
        Message::User(text) => Ok(ChatMessage::user(text.clone())),
        Message::Assistant {
            text,
            tool_calls,
            provider_data,
        } => {
            if let Some(data) = provider_data {
                let stored: StoredProviderPayload = serde_json::from_value(data.payload.clone())
                    .map_err(|e| ProviderError::InvalidData(e.to_string()))?;
                let content = stored
                    .content
                    .filter(|c| !c.is_empty())
                    .unwrap_or_else(|| build_assistant_content(text, tool_calls));
                let contains_reasoning = content.contains_reasoning_content();
                let mut assistant = ChatMessage::assistant(content);
                if !contains_reasoning {
                    assistant = assistant.with_reasoning_content(stored.reasoning_content);
                }
                return Ok(assistant);
            }
            Ok(ChatMessage::assistant(build_assistant_content(
                text, tool_calls,
            )))
        }
        Message::ToolResults(results) => {
            let parts: Vec<ContentPart> = results
                .iter()
                .map(|r| {
                    ContentPart::ToolResponse(
                        ToolResponse::new(r.call_id.clone(), r.content.clone())
                            .with_fn_name(r.tool_name.clone()),
                    )
                })
                .collect();
            Ok(ChatMessage {
                role: ChatRole::Tool,
                content: MessageContent::from_parts(parts),
                options: None,
            })
        }
    }
}

fn build_assistant_content(text: &str, tool_calls: &[ToolCall]) -> MessageContent {
    let mut parts = Vec::new();
    if !text.is_empty() {
        parts.push(ContentPart::Text(text.to_string()));
    }
    for call in tool_calls {
        parts.push(ContentPart::ToolCall(genai::chat::ToolCall {
            call_id: call.id.clone(),
            fn_name: call.name.clone(),
            fn_arguments: call.arguments.clone(),
            thought_signatures: None,
        }));
    }
    MessageContent::from_parts(parts)
}

fn reply_from_end(end: StreamEnd, fallback_text: &str) -> Result<Reply, ProviderError> {
    let tool_calls = end
        .captured_tool_calls()
        .map(|calls| {
            calls
                .into_iter()
                .map(|tc| ToolCall {
                    id: tc.call_id.clone(),
                    name: tc.fn_name.clone(),
                    arguments: tc.fn_arguments.clone(),
                })
                .collect()
        })
        .unwrap_or_default();

    let text = end
        .captured_texts()
        .map(|parts| parts.join(""))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_text.to_string());

    let stop_reason = end
        .captured_stop_reason
        .as_ref()
        .map(|r| r.raw().to_string());

    let has_provider_data = end.captured_content.is_some()
        || end.captured_reasoning_content.is_some()
        || end.captured_response_id.is_some();

    let provider_data = if has_provider_data {
        let payload = StoredProviderPayload {
            content: end.captured_content,
            reasoning_content: end.captured_reasoning_content,
            response_id: end.captured_response_id,
        };
        let value =
            serde_json::to_value(payload).map_err(|e| ProviderError::InvalidData(e.to_string()))?;
        Some(ProviderData { payload: value })
    } else {
        None
    };

    let usage = end.captured_usage.as_ref().and_then(token_usage);

    Ok(Reply {
        text,
        tool_calls,
        stop_reason,
        provider_data,
        usage,
    })
}

/// `None` when the provider gave no token counts at all.
fn token_usage(usage: &genai::chat::Usage) -> Option<TokenUsage> {
    let count = |value: Option<i32>| value.map(|n| u64::from(n.max(0).unsigned_abs()));
    let input = count(usage.prompt_tokens);
    let output = count(usage.completion_tokens);
    let total = count(usage.total_tokens);
    if input.is_none() && output.is_none() && total.is_none() {
        return None;
    }
    let input_tokens = input.unwrap_or(0);
    let output_tokens = output.unwrap_or(0);
    Some(TokenUsage {
        input_tokens,
        output_tokens,
        total_tokens: total.unwrap_or(input_tokens + output_tokens),
    })
}

fn map_error(err: genai::Error, api_key: &str) -> ProviderError {
    // Streaming HTTP failures wrap `genai::Error::HttpError` inside `Error::WebStream`,
    // and `genai::Error::status()` / `headers()` do not unwrap `WebStream`.
    let inner = match &err {
        genai::Error::WebStream { error, .. } => error.downcast_ref::<genai::Error>(),
        _ => None,
    };
    let status_err = inner.unwrap_or(&err);
    let status = status_err.status().map(|s| s.as_u16());
    let retry_after_ms = status_err.headers().and_then(|headers| {
        if let Some(ms) = headers.get("retry-after-ms").and_then(|v| v.to_str().ok())
            && let Ok(parsed) = ms.trim().parse::<u64>()
        {
            return Some(parsed);
        }
        let secs = headers.get("retry-after").and_then(|v| v.to_str().ok())?;
        secs.trim()
            .parse::<u64>()
            .ok()
            .map(|s| s.saturating_mul(1000))
    });
    let message = redact_secret(&err.to_string(), api_key);

    match status {
        Some(429) => ProviderError::RateLimited {
            status: 429,
            message,
            retry_after_ms,
        },
        Some(s) if (500..=599).contains(&s) => ProviderError::Server { status: s, message },
        _ => ProviderError::Request { status, message },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_error_unwraps_web_stream_http_status_and_redacts_key() {
        let secret = "sk-stream-secret-42";
        let http_err = genai::Error::HttpError {
            status: 429.try_into().unwrap(),
            canonical_reason: "Too Many Requests".to_string(),
            body: format!("rate limited for {secret}"),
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

        let converted = convert_message(&msg).unwrap();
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
}
