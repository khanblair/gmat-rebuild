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

use crate::error_text::{body_message, provider_error, retry_after_ms, value_message};
use crate::http_client::build_http_client;
use crate::{
    EventStream, Message, Provider, ProviderConfig, ProviderData, ProviderError, ProviderKind,
    Reply, Secret, StreamEvent, ThinkingEffort, TokenUsage, ToolCall, ToolDef, requested_effort,
    validate_base_url,
};

#[derive(Debug, Serialize, Deserialize)]
struct StoredProviderPayload {
    content: Option<MessageContent>,
    reasoning_content: Option<String>,
    response_id: Option<String>,
    /// The provider that wrote this reply. Its blocks are not replayed to another provider.
    #[serde(default)]
    provider: Option<ProviderKind>,
}

/// Provider adapter backed by `genai`.
pub struct GenAiProvider {
    client: Client,
    kind: ProviderKind,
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
            kind: config.kind,
            model_iden: ModelIden::new(adapter_kind, model_name),
            api_key,
            options,
        })
    }

    /// Sets the thinking effort for this model. Sends nothing when the provider or model has
    /// no effort control, or when the choice is `Default`.
    pub fn with_thinking_effort(mut self, effort: ThinkingEffort, model: &str) -> Self {
        if let Some(level) = requested_effort(self.kind, model, effort) {
            self.options = self.options.with_reasoning_effort(level);
        }
        self
    }
}

impl Provider for GenAiProvider {
    fn kind(&self) -> Option<ProviderKind> {
        Some(self.kind)
    }

    fn stream<'a>(
        &'a self,
        messages: &'a [Message],
        tools: &'a [ToolDef],
    ) -> BoxFuture<'a, Result<EventStream<'a>, ProviderError>> {
        Box::pin(async move {
            let req = build_request(messages, tools, self.kind)?;
            let api_key = self.api_key.clone();
            let resp = self
                .client
                .exec_chat_stream(self.model_iden.clone(), req, Some(&self.options))
                .await
                .map_err(|err| map_error(err, api_key.expose()))?;

            let state = StreamState {
                inner: resp.stream,
                kind: self.kind,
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
    kind: ProviderKind,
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
                let event = enqueue_end(&mut state.pending, end, &state.text, state.kind);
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
    kind: ProviderKind,
) -> Result<StreamEvent, ProviderError> {
    let reply = reply_from_end(end, fallback_text, kind)?;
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

pub(crate) fn ensure_trailing_slash(url: &str) -> String {
    if url.ends_with('/') {
        url.to_string()
    } else {
        format!("{url}/")
    }
}

fn build_request(
    messages: &[Message],
    tools: &[ToolDef],
    kind: ProviderKind,
) -> Result<ChatRequest, ProviderError> {
    let mut chat_messages = Vec::with_capacity(messages.len());
    for msg in messages {
        chat_messages.push(convert_message(msg, kind)?);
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

fn convert_message(msg: &Message, kind: ProviderKind) -> Result<ChatMessage, ProviderError> {
    match msg {
        Message::System(text) => Ok(ChatMessage::system(text.clone())),
        Message::User(text) => Ok(ChatMessage::user(text.clone())),
        Message::Assistant {
            text,
            tool_calls,
            provider_data,
        } => {
            // Blocks from another provider, or from a reply with no provider tag, are dropped.
            let stored = provider_data
                .as_ref()
                .map(|data| serde_json::from_value::<StoredProviderPayload>(data.payload.clone()))
                .transpose()
                .map_err(|e| ProviderError::InvalidData(e.to_string()))?
                .filter(|stored| stored.provider == Some(kind));
            if let Some(stored) = stored {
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

fn reply_from_end(
    end: StreamEnd,
    fallback_text: &str,
    kind: ProviderKind,
) -> Result<Reply, ProviderError> {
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
            provider: Some(kind),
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
    let retry = status_err.headers().and_then(retry_after_ms);
    // The `genai` text holds bodies, payloads and model names, so it is never shown.
    let (detail, fallback) = match status_err {
        genai::Error::HttpError { body, .. } | genai::Error::StreamResponseNotSse { body, .. } => {
            (body_message(body), "the reply was not a stream")
        }
        genai::Error::ChatResponse { body, .. } => (
            value_message(body),
            "the provider sent an error in its reply",
        ),
        genai::Error::WebStream { .. } => (None, "the connection to the provider failed"),
        genai::Error::StreamParse { .. } => (None, "the reply could not be read"),
        _ => (None, "the request failed"),
    };
    provider_error(status, detail, fallback, retry, api_key)
}

#[cfg(test)]
#[path = "genai_adapter_tests.rs"]
mod tests;
