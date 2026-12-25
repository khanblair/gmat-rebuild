//! Persisted provider settings, base URL validation, and provider construction.

use std::net::{IpAddr, Ipv6Addr};

use serde::{Deserialize, Serialize};

use crate::{
    GenAiProvider, KeyStore, OPENROUTER_AUTO_MODEL, ProviderConfig, ProviderError, ProviderKind,
    ThinkingEffort,
};

/// Persisted provider settings. API keys live in the Keychain, never here.
///
/// Unknown fields are refused, so a key placed in a provider entry fails to load.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderSettings {
    pub id: String,
    pub kind: ProviderKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    pub default_model: String,
    /// Saved only when it is not `Default`, so older settings files load unchanged.
    #[serde(default, skip_serializing_if = "ThinkingEffort::is_default")]
    pub thinking_effort: ThinkingEffort,
}

/// Build a [`GenAiProvider`] from saved settings and a [`KeyStore`].
///
/// Validates `base_url` before reading the key so an insecure URL never pulls
/// a credential out of the Keychain.
pub fn build_provider(
    settings: &ProviderSettings,
    keys: &dyn KeyStore,
) -> Result<GenAiProvider, ProviderError> {
    if let Some(url) = settings.base_url.as_deref() {
        validate_base_url(url)?;
    }
    let secret = keys
        .get(&settings.id)?
        .filter(|value| !value.expose().trim().is_empty())
        .ok_or_else(|| ProviderError::MissingKey {
            provider: settings.id.clone(),
        })?;
    provider_from_key(settings, secret.expose())
}

/// Build a [`GenAiProvider`] from saved settings and a key already read by the caller.
pub(crate) fn provider_from_key(
    settings: &ProviderSettings,
    api_key: &str,
) -> Result<GenAiProvider, ProviderError> {
    // With no model chosen, OpenRouter routes the request itself. The others need a model.
    let model = match settings.default_model.trim() {
        "" if settings.kind == ProviderKind::OpenRouter => OPENROUTER_AUTO_MODEL,
        "" => {
            return Err(ProviderError::MissingModel {
                provider: settings.id.clone(),
            });
        }
        _ => settings.default_model.as_str(),
    };
    let provider = GenAiProvider::new(ProviderConfig {
        kind: settings.kind,
        model: model.to_owned(),
        api_key: api_key.to_string(),
        base_url: settings.base_url.clone(),
    })?;
    Ok(provider.with_thinking_effort(settings.thinking_effort, model))
}

/// Check that a custom base URL uses `https`, or `http` on a loopback address.
///
/// Error messages omit the raw URL so query strings or accidental keys never leak.
pub fn validate_base_url(raw: &str) -> Result<(), ProviderError> {
    if raw.is_empty() {
        return Err(invalid_url("base URL must not be empty"));
    }
    if raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(invalid_url(
            "base URL contains whitespace or control characters",
        ));
    }
    if raw.contains(['?', '#']) {
        return Err(invalid_url("base URL must not contain a query or fragment"));
    }
    let (scheme, rest) = raw
        .split_once("://")
        .ok_or_else(|| invalid_url("base URL must include a scheme"))?;
    let is_https = scheme.eq_ignore_ascii_case("https");
    let is_http = scheme.eq_ignore_ascii_case("http");
    if !is_https && !is_http {
        return Err(invalid_url("base URL scheme must be https or http"));
    }

    let authority = extract_authority(rest)?;
    let host = extract_host(authority)?;
    if is_http && !is_loopback_host(host) {
        return Err(invalid_url(
            "http base URL is allowed only on a loopback address",
        ));
    }
    Ok(())
}

/// True when the host of an already validated base URL is a loopback address.
pub(crate) fn base_url_is_loopback(raw: &str) -> bool {
    let Some((_, rest)) = raw.split_once("://") else {
        return false;
    };
    extract_authority(rest)
        .and_then(extract_host)
        .is_ok_and(is_loopback_host)
}

fn invalid_url(reason: &'static str) -> ProviderError {
    ProviderError::InvalidBaseUrl { reason }
}

fn extract_authority(after_scheme: &str) -> Result<&str, ProviderError> {
    let end = after_scheme
        .find(['/', '?', '#'])
        .unwrap_or(after_scheme.len());
    let authority = &after_scheme[..end];
    if authority.is_empty() {
        return Err(invalid_url("base URL must include a host"));
    }
    if authority.contains('@') {
        return Err(invalid_url("base URL must not contain userinfo"));
    }
    if authority.contains('\\') {
        return Err(invalid_url(
            "base URL authority must not contain backslashes",
        ));
    }
    Ok(authority)
}

fn extract_host(authority: &str) -> Result<&str, ProviderError> {
    if let Some(rest) = authority.strip_prefix('[') {
        let (host, tail) = rest
            .split_once(']')
            .ok_or_else(|| invalid_url("unclosed IPv6 bracket in base URL"))?;
        if host.parse::<Ipv6Addr>().is_err() {
            return Err(invalid_url("invalid IPv6 address in base URL"));
        }
        validate_optional_port(tail)?;
        return Ok(host);
    }
    if authority.contains(']') {
        return Err(invalid_url("unexpected closing bracket in base URL"));
    }
    match authority.split_once(':') {
        Some((host, port)) => {
            if host.is_empty() {
                return Err(invalid_url("base URL must include a host"));
            }
            validate_port(port)?;
            Ok(host)
        }
        None => Ok(authority),
    }
}

fn validate_optional_port(tail: &str) -> Result<(), ProviderError> {
    if tail.is_empty() {
        return Ok(());
    }
    let port = tail
        .strip_prefix(':')
        .ok_or_else(|| invalid_url("unexpected characters after IPv6 host"))?;
    validate_port(port)
}

fn validate_port(port: &str) -> Result<(), ProviderError> {
    if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid_url("invalid port in base URL"));
    }
    let parsed = port
        .parse::<u16>()
        .map_err(|_| invalid_url("port out of range in base URL"))?;
    if parsed == 0 {
        return Err(invalid_url("port must be between 1 and 65535"));
    }
    Ok(())
}

fn is_loopback_host(host: &str) -> bool {
    if host.eq_ignore_ascii_case("localhost") || host.eq_ignore_ascii_case("localhost.") {
        return true;
    }
    let Ok(ip) = host.parse::<IpAddr>() else {
        return false;
    };
    match ip {
        IpAddr::V4(v4) => v4.is_loopback(),
        IpAddr::V6(v6) => {
            v6.is_loopback() || v6.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback())
        }
    }
}
