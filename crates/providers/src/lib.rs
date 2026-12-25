//! One adapter per AI provider behind a shared streaming trait.

#![forbid(unsafe_code)]

mod connection;
mod error_text;
mod genai_adapter;
mod http_client;
mod key_store;
mod model_list;
mod reasoning;
mod secret;
mod settings;
mod settings_file;

use std::fmt;
use std::time::Duration;

use futures::future::BoxFuture;
use futures::stream::BoxStream;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

pub use connection::{ConnectionTestError, test_connection};
pub use genai_adapter::GenAiProvider;
pub use key_store::{KEYCHAIN_SERVICE, KeyStore, KeyStoreError, KeychainKeyStore, MemoryKeyStore};
pub use model_list::{ModelInfo, OPENROUTER_AUTO_MODEL, list_models, pick_default_model};
pub use reasoning::{EffortSupport, ThinkingEffort, effort_support, requested_effort};
pub use secret::Secret;
pub use settings::{ProviderSettings, build_provider, validate_base_url};
pub use settings_file::{
    SettingsDocument, SettingsError, SettingsStore, validate_document, validate_id,
};

/// Supported AI providers for the spike.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    Anthropic,
    OpenAi,
    OpenRouter,
    DeepSeek,
    Gemini,
}

/// Caller-supplied provider settings. Model IDs and API keys never live in code.
#[derive(Clone)]
pub struct ProviderConfig {
    pub kind: ProviderKind,
    pub model: String,
    pub api_key: String,
    pub base_url: Option<String>,
}

impl fmt::Debug for ProviderConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProviderConfig")
            .field("kind", &self.kind)
            .field("model", &self.model)
            .field("api_key", &"[REDACTED]")
            .field("base_url", &self.base_url)
            .finish()
    }
}

/// Opaque provider-native reply blocks kept verbatim for later turns.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProviderData {
    pub payload: Value,
}

/// Tool schema sent to a provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDef {
    pub name: String,
    pub description: String,
    pub schema: Value,
}

/// Completed tool call requested by the model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}

/// Result of running a tool call, returned to the model on the next turn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolResult {
    pub call_id: String,
    pub tool_name: String,
    pub content: String,
    pub is_error: bool,
}

/// Conversation message exchanged with a provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Message {
    System(String),
    User(String),
    Assistant {
        text: String,
        tool_calls: Vec<ToolCall>,
        provider_data: Option<ProviderData>,
    },
    ToolResults(Vec<ToolResult>),
}

/// Tokens a provider reports for one reply.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TokenUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub total_tokens: u64,
}

/// Final reply assembled at the end of a provider stream.
#[derive(Debug, Clone)]
pub struct Reply {
    pub text: String,
    pub tool_calls: Vec<ToolCall>,
    pub stop_reason: Option<String>,
    pub provider_data: Option<ProviderData>,
    /// `None` when the provider reported no usage.
    pub usage: Option<TokenUsage>,
}

/// Event yielded by a streaming provider call.
#[derive(Debug, Clone)]
pub enum StreamEvent {
    TextDelta(String),
    ReasoningDelta(String),
    ToolCall(ToolCall),
    Done(Reply),
}

/// Typed provider error. Never wraps raw HTTP client errors or keys.
#[derive(Debug, Error)]
pub enum ProviderError {
    #[error("HTTP {status}: {message}")]
    RateLimited {
        status: u16,
        message: String,
        retry_after_ms: Option<u64>,
    },
    #[error("HTTP {status}: {message}")]
    Server { status: u16, message: String },
    #[error("{}", request_text(*status, message))]
    Request {
        status: Option<u16>,
        message: String,
    },
    #[error("invalid provider data: {0}")]
    InvalidData(String),
    #[error("stream ended without completion")]
    IncompleteStream,
    #[error("missing API key for provider '{provider}'")]
    MissingKey { provider: String },
    #[error("no model is saved for provider '{provider}'")]
    MissingModel { provider: String },
    #[error("invalid base URL: {reason}")]
    InvalidBaseUrl { reason: &'static str },
    #[error("key store error: {0}")]
    KeyStore(#[from] KeyStoreError),
}

fn request_text(status: Option<u16>, message: &str) -> String {
    match status {
        Some(status) => format!("HTTP {status}: {message}"),
        None => message.to_owned(),
    }
}

impl ProviderError {
    /// True for transient rate-limit and 5xx errors that may be retried.
    pub fn is_retryable(&self) -> bool {
        matches!(self, Self::RateLimited { .. } | Self::Server { .. })
    }

    /// Server-requested delay from retry headers, when present.
    pub fn retry_after(&self) -> Option<Duration> {
        match self {
            Self::RateLimited {
                retry_after_ms: Some(ms),
                ..
            } => Some(Duration::from_millis(*ms)),
            _ => None,
        }
    }
}

/// Boxed stream of provider events.
pub type EventStream<'a> = BoxStream<'a, Result<StreamEvent, ProviderError>>;

/// Shared interface implemented by each provider adapter.
pub trait Provider: Send + Sync {
    fn stream<'a>(
        &'a self,
        messages: &'a [Message],
        tools: &'a [ToolDef],
    ) -> BoxFuture<'a, Result<EventStream<'a>, ProviderError>>;

    /// The provider's kind, when the adapter knows it. Error text names the
    /// provider with this; an adapter that returns `None` is named generically.
    fn kind(&self) -> Option<ProviderKind> {
        None
    }
}

impl ProviderKind {
    /// The name shown to the user in error text.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Anthropic => "Anthropic",
            Self::OpenAi => "OpenAI",
            Self::OpenRouter => "OpenRouter",
            Self::DeepSeek => "DeepSeek",
            Self::Gemini => "Gemini",
        }
    }
}

/// Remove the API key and any `key=` query parameter value from error text.
pub fn redact_secret(text: &str, api_key: &str) -> String {
    let mut out = if api_key.is_empty() {
        text.to_string()
    } else {
        text.replace(api_key, "[REDACTED]")
    };
    let mut cursor = 0;
    while let Some(offset) = out[cursor..].find("key=") {
        let start = cursor + offset + 4;
        let rest = &out[start..];
        let end = rest
            .find(['&', ' ', '"', '\'', ')', '\n', '\r'])
            .unwrap_or(rest.len());
        out.replace_range(start..start + end, "[REDACTED]");
        cursor = start + "[REDACTED]".len();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_debug_redacts_api_key() {
        let cfg = ProviderConfig {
            kind: ProviderKind::OpenAi,
            model: "test-model".to_string(),
            api_key: "sk-super-secret-value".to_string(),
            base_url: None,
        };
        let dbg = format!("{cfg:?}");
        assert!(!dbg.contains("sk-super-secret-value"));
        assert!(dbg.contains("[REDACTED]"));
    }

    #[test]
    fn redact_secret_scrubs_key_and_query_param() {
        let raw = "auth failed for sk-abc123 at https://example.test/m?key=xyz789&alt=sse";
        let clean = redact_secret(raw, "sk-abc123");
        assert!(!clean.contains("sk-abc123"));
        assert!(!clean.contains("xyz789"));
        assert!(clean.contains("[REDACTED]"));
        assert!(clean.contains("&alt=sse"));
    }

    #[test]
    fn redact_secret_scrubs_multiple_query_keys() {
        let raw =
            "first https://a.test/m?key=sk-abc123&alt=sse second https://b.test/m?key=xyz789&foo=1";
        let clean = redact_secret(raw, "sk-abc123");
        assert!(!clean.contains("sk-abc123"));
        assert!(!clean.contains("xyz789"));
        assert_eq!(clean.matches("[REDACTED]").count(), 2);
        assert!(clean.contains("&alt=sse"));
        assert!(clean.contains("&foo=1"));
    }

    #[test]
    fn retryable_error_classification() {
        let rl = ProviderError::RateLimited {
            status: 429,
            message: "slow down".to_string(),
            retry_after_ms: Some(250),
        };
        assert!(rl.is_retryable());
        assert_eq!(rl.retry_after(), Some(Duration::from_millis(250)));

        let srv = ProviderError::Server {
            status: 503,
            message: "down".to_string(),
        };
        assert!(srv.is_retryable());

        let req = ProviderError::Request {
            status: Some(401),
            message: "bad key".to_string(),
        };
        assert!(!req.is_retryable());
    }
}
