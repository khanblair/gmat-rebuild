//! The models a provider offers, read from its own list endpoint, and the one the app takes
//! when the user chose none. Listing costs nothing. Redirects are not followed, the reply size
//! and the page count are capped, and no error text holds the key.

use std::sync::Arc;
use std::time::Duration;

use reqwest::header::{HeaderName, HeaderValue};
use reqwest::{Client, Url};
use serde_json::Value;

use crate::connection::saved_key;
use crate::error_text::{body_message, provider_error, retry_after_ms};
use crate::genai_adapter::ensure_trailing_slash;
use crate::http_client::build_http_client;
use crate::{KeyStore, ProviderError, ProviderKind, ProviderSettings, validate_base_url};

/// OpenRouter's own router. It takes tool calls, so it needs no list to be chosen.
pub const OPENROUTER_AUTO_MODEL: &str = "openrouter/auto";

/// Largest list reply that is read.
const MAX_LIST_BYTES: usize = 8 * 1024 * 1024;
/// Most pages that are followed.
const MAX_PAGES: usize = 20;
/// Ids of OpenAI models that do not chat.
const OPENAI_NOT_CHAT: [&str; 9] = [
    "embedding",
    "whisper",
    "tts",
    "dall-e",
    "moderation",
    "transcribe",
    "image",
    "audio",
    "realtime",
];

/// One model as the provider lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelInfo {
    pub id: String,
    /// The display name, when the provider gives one.
    pub name: Option<String>,
    /// When the model was made, as text that sorts by time. `None` when not given.
    pub created: Option<String>,
}

/// List the models of a saved provider with its saved key.
///
/// The URL is checked before the key is read. The key read and every page share one
/// `time_limit`.
pub async fn list_models(
    settings: &ProviderSettings,
    keys: Arc<dyn KeyStore>,
    time_limit: Duration,
) -> Result<Vec<ModelInfo>, ProviderError> {
    if let Some(url) = settings.base_url.as_deref() {
        validate_base_url(url)?;
    }
    tokio::time::timeout(time_limit, fetch(settings, keys))
        .await
        .unwrap_or_else(|_| {
            Err(failed(&format!(
                "no reply within {} ms",
                time_limit.as_millis()
            )))
        })
}

fn failed(message: &str) -> ProviderError {
    ProviderError::Request {
        status: None,
        message: message.to_owned(),
    }
}

async fn fetch(
    settings: &ProviderSettings,
    keys: Arc<dyn KeyStore>,
) -> Result<Vec<ModelInfo>, ProviderError> {
    let key = saved_key(&settings.id, keys).await?;
    let client = build_http_client(Client::builder(), settings.base_url.as_deref())?;
    let kind = settings.kind;
    let base = settings.base_url.as_deref().unwrap_or(default_base(kind));
    let url = |path: &str| {
        Url::parse(&format!("{}{path}", ensure_trailing_slash(base)))
            .map_err(|_| failed("the base URL could not be read"))
    };
    let all = url("models")?;
    if kind != ProviderKind::OpenRouter {
        return pages(&client, kind, &all, key.expose()).await;
    }
    // OpenRouter's list for this account. A server without it answers 404.
    match pages(&client, kind, &url("models/user")?, key.expose()).await {
        Err(ProviderError::Request {
            status: Some(404), ..
        }) => pages(&client, kind, &all, key.expose()).await,
        listed => listed,
    }
}

async fn pages(
    client: &Client,
    kind: ProviderKind,
    url: &Url,
    key: &str,
) -> Result<Vec<ModelInfo>, ProviderError> {
    let mut models = Vec::new();
    let mut cursor = None;
    for _ in 0..MAX_PAGES {
        let page_url = page_url(url, kind, cursor.as_deref());
        let page = get_page(client, kind, page_url, key).await?;
        models.extend(parse_models(kind, &page)?);
        cursor = next_cursor(kind, &page);
        if cursor.is_none() {
            break;
        }
    }
    Ok(models)
}

/// The same base addresses the chat requests go to.
fn default_base(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::Anthropic => "https://api.anthropic.com/v1/",
        ProviderKind::OpenAi => "https://api.openai.com/v1/",
        ProviderKind::OpenRouter => "https://openrouter.ai/api/v1/",
        ProviderKind::DeepSeek => "https://api.deepseek.com/v1/",
        ProviderKind::Gemini => "https://generativelanguage.googleapis.com/v1beta/",
    }
}

fn page_url(url: &Url, kind: ProviderKind, cursor: Option<&str>) -> Url {
    let (size, after) = match kind {
        ProviderKind::Anthropic => ("limit", "after_id"),
        ProviderKind::Gemini => ("pageSize", "pageToken"),
        _ => return url.clone(),
    };
    let mut url = url.clone();
    url.query_pairs_mut().append_pair(size, "1000");
    if let Some(cursor) = cursor {
        url.query_pairs_mut().append_pair(after, cursor);
    }
    url
}

fn auth_headers(
    kind: ProviderKind,
    key: &str,
) -> Result<Vec<(HeaderName, HeaderValue)>, ProviderError> {
    let secret = |text: &str| {
        let mut value = HeaderValue::from_str(text)
            .map_err(|_| failed("the saved key has characters that cannot be sent"))?;
        value.set_sensitive(true);
        Ok::<_, ProviderError>(value)
    };
    Ok(match kind {
        ProviderKind::Anthropic => vec![
            (HeaderName::from_static("x-api-key"), secret(key)?),
            (
                HeaderName::from_static("anthropic-version"),
                HeaderValue::from_static("2023-06-01"),
            ),
        ],
        ProviderKind::Gemini => vec![(HeaderName::from_static("x-goog-api-key"), secret(key)?)],
        _ => vec![(
            reqwest::header::AUTHORIZATION,
            secret(&format!("Bearer {key}"))?,
        )],
    })
}

async fn get_page(
    client: &Client,
    kind: ProviderKind,
    url: Url,
    key: &str,
) -> Result<Value, ProviderError> {
    let mut request = client.get(url);
    for (name, value) in auth_headers(kind, key)? {
        request = request.header(name, value);
    }
    let mut response = request
        .send()
        .await
        .map_err(|_| failed("could not reach the provider"))?;
    let status = response.status();
    let retry = retry_after_ms(response.headers());

    let mut body = Vec::new();
    let too_large = || failed("the model list is larger than 8 MB");
    if response.content_length().unwrap_or(0) > MAX_LIST_BYTES as u64 {
        return Err(too_large());
    }
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| failed("the connection to the provider failed"))?
    {
        if body.len() + chunk.len() > MAX_LIST_BYTES {
            return Err(too_large());
        }
        body.extend_from_slice(&chunk);
    }

    if !status.is_success() {
        let detail = body_message(&String::from_utf8_lossy(&body));
        return Err(provider_error(
            Some(status.as_u16()),
            detail,
            "the request failed",
            retry,
            key,
        ));
    }
    serde_json::from_slice(&body).map_err(|_| failed("the model list could not be read"))
}

fn parse_models(kind: ProviderKind, page: &Value) -> Result<Vec<ModelInfo>, ProviderError> {
    let field = if kind == ProviderKind::Gemini {
        "models"
    } else {
        "data"
    };
    let items = page
        .get(field)
        .and_then(Value::as_array)
        .ok_or_else(|| failed("the model list could not be read"))?;
    Ok(items.iter().filter_map(|item| model(kind, item)).collect())
}

/// One list entry, or `None` for a model the agent cannot use.
fn model(kind: ProviderKind, item: &Value) -> Option<ModelInfo> {
    let text = |field: &str| item.get(field).and_then(Value::as_str);
    let has = |field: &str, wanted: &str| {
        item.get(field)
            .and_then(Value::as_array)
            .is_some_and(|list| list.iter().any(|v| v.as_str() == Some(wanted)))
    };
    let id = match kind {
        ProviderKind::Gemini => {
            if !has("supportedGenerationMethods", "generateContent") {
                return None;
            }
            text("name")?.trim_start_matches("models/")
        }
        _ => text("id")?,
    };
    if id.is_empty() || id.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let unusable = match kind {
        // The agent needs tool calls.
        ProviderKind::OpenRouter => !has("supported_parameters", "tools"),
        ProviderKind::OpenAi => OPENAI_NOT_CHAT.iter().any(|word| id.contains(word)),
        _ => false,
    };
    if unusable {
        return None;
    }
    let name = match kind {
        ProviderKind::Gemini => text("displayName"),
        ProviderKind::Anthropic => text("display_name"),
        _ => text("name"),
    };
    let created = text("created_at").map(str::to_owned).or_else(|| {
        let seconds = item.get("created")?.as_u64()?;
        Some(format!("{seconds:020}"))
    });
    Some(ModelInfo {
        id: id.to_owned(),
        name: name.map(str::to_owned),
        created,
    })
}

fn next_cursor(kind: ProviderKind, page: &Value) -> Option<String> {
    let cursor = match kind {
        ProviderKind::Anthropic if page.get("has_more") == Some(&Value::Bool(true)) => {
            page.get("last_id")
        }
        ProviderKind::Gemini => page.get("nextPageToken"),
        _ => None,
    };
    let cursor = cursor?.as_str()?;
    (!cursor.is_empty()).then(|| cursor.to_owned())
}

/// The model the app takes when the user chose none. `None` when the list is empty, except
/// for OpenRouter, which needs no list.
pub fn pick_default_model(kind: ProviderKind, models: &[ModelInfo]) -> Option<String> {
    let first_with = |test: &dyn Fn(&str) -> bool| models.iter().find(|model| test(&model.id));
    let preferred = match kind {
        ProviderKind::OpenRouter => return Some(OPENROUTER_AUTO_MODEL.to_owned()),
        ProviderKind::Anthropic => newest(models, |id| id.contains("sonnet")),
        ProviderKind::Gemini => first_with(&|id| id == "gemini-flash-latest")
            .or_else(|| newest(models, is_gemini_flash)),
        ProviderKind::DeepSeek => first_with(&|id| id.contains("chat") || id.contains("flash")),
        ProviderKind::OpenAi => newest(models, |id| {
            id.starts_with("gpt")
                && !id
                    .split('-')
                    .any(|part| matches!(part, "mini" | "nano" | "pro"))
        }),
    };
    preferred
        .or_else(|| models.first())
        .map(|model| model.id.clone())
}

fn is_gemini_flash(id: &str) -> bool {
    id.contains("flash")
        && !["lite", "image", "tts", "audio", "live"]
            .iter()
            .any(|word| id.contains(word))
}

/// The newest matching model: by its date, then by the version in its id, then the shortest
/// id. The earlier entry wins a tie.
fn newest(models: &[ModelInfo], wanted: impl Fn(&str) -> bool) -> Option<&ModelInfo> {
    let key = |model: &ModelInfo| {
        (
            model.created.clone(),
            version(&model.id),
            std::cmp::Reverse(model.id.len()),
        )
    };
    models
        .iter()
        .rev()
        .filter(|model| wanted(&model.id))
        .max_by_key(|model| key(model))
}

/// The first version number in an id, for example `[2, 5]` in `gemini-2.5-flash`.
fn version(id: &str) -> Vec<u32> {
    id.split('-')
        .find_map(|part| {
            part.split('.')
                .map(|number| number.parse::<u32>().ok())
                .collect::<Option<Vec<_>>>()
        })
        .unwrap_or_default()
}
