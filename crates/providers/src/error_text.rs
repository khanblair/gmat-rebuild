//! Provider error text: the HTTP status and the provider's own words on one line. Never a raw
//! body, a request payload or a key.

use reqwest::StatusCode;
use reqwest::header::HeaderMap;
use serde_json::Value;

use crate::{ProviderError, redact_secret};

/// Longest message kept, in characters.
const MAX_MESSAGE_CHARS: usize = 300;
/// Longest reply body that is shown as it is, when it is plain text.
const MAX_PLAIN_BODY_CHARS: usize = 200;

/// The error for a failed request. `detail` is what the provider said; without it the status
/// name, or `fallback` when there is no status, is used. Every text has the key removed.
pub(crate) fn provider_error(
    status: Option<u16>,
    detail: Option<String>,
    fallback: &str,
    retry_after_ms: Option<u64>,
    api_key: &str,
) -> ProviderError {
    let detail = detail
        .map(|text| one_line(&redact_secret(&text, api_key)))
        .filter(|text| !text.is_empty());
    let message = detail.unwrap_or_else(|| {
        status
            .and_then(|code| StatusCode::from_u16(code).ok())
            .and_then(|code| code.canonical_reason())
            .unwrap_or(fallback)
            .to_owned()
    });
    // A refused key has to read as one, whatever words the provider chose.
    let message = match status {
        Some(401) => format!("the key was rejected ({})", message.trim_end_matches('.')),
        _ => message,
    };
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

/// What a reply body says went wrong: its `error.message`, or the body itself when it is one
/// short line of plain text. Any other body gives `None`.
pub(crate) fn body_message(body: &str) -> Option<String> {
    let body = body.trim();
    if let Ok(value) = serde_json::from_str::<Value>(body) {
        return value_message(&value);
    }
    let plain = !body.is_empty()
        && !body.contains(['\n', '\r', '<', '{', '['])
        && body.chars().count() <= MAX_PLAIN_BODY_CHARS;
    plain.then(|| body.to_owned())
}

/// The message inside a JSON error, in the shapes the five providers use.
pub(crate) fn value_message(value: &Value) -> Option<String> {
    [
        "/error/message",
        "/0/error/message",
        "/response/error/message",
        "/message",
        "/error",
    ]
    .iter()
    .find_map(|path| value.pointer(path).and_then(Value::as_str))
    .map(str::to_owned)
}

/// The delay the provider asked for, in milliseconds.
pub(crate) fn retry_after_ms(headers: &HeaderMap) -> Option<u64> {
    let number = |name: &str| {
        let value = headers.get(name)?.to_str().ok()?;
        value.trim().parse::<u64>().ok()
    };
    number("retry-after-ms").or_else(|| number("retry-after").map(|s| s.saturating_mul(1000)))
}

fn one_line(text: &str) -> String {
    let text = text.replace("\\n", " ");
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    joined.chars().take(MAX_MESSAGE_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_providers_message_is_kept() {
        let body = r#"{"error":{"message":"No models\nprovided","code":400},"user_id":"user_x"}"#;
        let error = provider_error(Some(400), body_message(body), "unused", None, "sk-key");
        assert_eq!(error.to_string(), "HTTP 400: No models provided");
    }

    #[test]
    fn a_body_that_is_not_an_error_message_is_dropped() {
        for body in [
            "<html>bad</html>",
            "line one\nline two",
            r#"{"user_id":"u"}"#,
            "",
        ] {
            assert_eq!(body_message(body), None, "{body:?}");
        }
        let error = provider_error(Some(502), None, "unused", None, "");
        assert_eq!(error.to_string(), "HTTP 502: Bad Gateway");
    }
}
