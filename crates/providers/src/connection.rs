//! Connection test: one minimal request to a saved provider, under a time limit.

use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use thiserror::Error;

use crate::settings::provider_from_key;
use crate::{
    GenAiProvider, KeyStore, Message, Provider, ProviderError, ProviderSettings, Secret,
    redact_secret, validate_base_url,
};

/// A failed connection test. Names the provider and the cause; never the key.
#[derive(Debug, Error)]
#[error("connection test for provider '{provider}' failed: {cause}")]
pub struct ConnectionTestError {
    pub provider: String,
    pub cause: String,
}

/// Send one short request to the provider and wait for its first reply event.
///
/// The URL is checked first. Then the key is read on a blocking thread, and the
/// key read plus the request share one `time_limit`. Every error text has the
/// key removed.
pub async fn test_connection(
    settings: &ProviderSettings,
    keys: Arc<dyn KeyStore>,
    time_limit: Duration,
) -> Result<(), ConnectionTestError> {
    let fail = |cause: String| ConnectionTestError {
        provider: settings.id.clone(),
        cause,
    };

    // Check the URL first, so an insecure one never pulls a key from the store.
    if let Some(url) = settings.base_url.as_deref() {
        validate_base_url(url).map_err(|err| fail(err.to_string()))?;
    }
    match tokio::time::timeout(time_limit, attempt(settings, keys)).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(cause)) => Err(fail(cause)),
        Err(_) => Err(fail(format!(
            "no reply within {} ms",
            time_limit.as_millis()
        ))),
    }
}

/// Read the saved key on a blocking thread. A missing or blank key is an error.
pub(crate) async fn saved_key(id: &str, keys: Arc<dyn KeyStore>) -> Result<Secret, ProviderError> {
    let lookup_id = id.to_owned();
    let stored = tokio::task::spawn_blocking(move || keys.get(&lookup_id))
        .await
        .map_err(|err| ProviderError::Request {
            status: None,
            message: format!("key lookup did not finish: {err}"),
        })??;
    stored
        .filter(|secret| !secret.expose().trim().is_empty())
        .ok_or_else(|| ProviderError::MissingKey {
            provider: id.to_owned(),
        })
}

/// Key lookup and request. Returns a cause with the key already removed.
async fn attempt(settings: &ProviderSettings, keys: Arc<dyn KeyStore>) -> Result<(), String> {
    let key = saved_key(&settings.id, keys)
        .await
        .map_err(|err| err.to_string())?;
    let api_key = key.expose().to_string();
    let redact = |text: &str| redact_secret(text, &api_key);

    let provider = provider_from_key(settings, &api_key).map_err(|err| redact(&err.to_string()))?;
    first_reply(&provider)
        .await
        .map_err(|err| redact(&err.to_string()))
}

async fn first_reply(provider: &GenAiProvider) -> Result<(), ProviderError> {
    let messages = [Message::User("Reply with one word.".to_string())];
    let mut events = provider.stream(&messages, &[]).await?;
    match events.next().await {
        Some(Ok(_)) => Ok(()),
        Some(Err(err)) => Err(err),
        None => Err(ProviderError::IncompleteStream),
    }
}
