//! Plain data types, events, and formatting helpers for `ProviderSettings`.

use std::fmt;

use gpui_kit::{Hsla, assets::IconName as LucideIcon, component::Theme};

use crate::components::safe_text::escape_visible_text;

/// Supported AI model providers in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProviderKind {
    Claude,
    OpenAi,
    OpenRouter,
    DeepSeek,
    Gemini,
}

impl ProviderKind {
    pub const ALL: &'static [Self] = &[
        Self::Claude,
        Self::OpenAi,
        Self::OpenRouter,
        Self::DeepSeek,
        Self::Gemini,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::OpenAi => "OpenAI",
            Self::OpenRouter => "OpenRouter",
            Self::DeepSeek => "DeepSeek",
            Self::Gemini => "Gemini",
        }
    }

    pub fn id_slug(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::OpenAi => "openai",
            Self::OpenRouter => "openrouter",
            Self::DeepSeek => "deepseek",
            Self::Gemini => "gemini",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Claude => 0,
            Self::OpenAi => 1,
            Self::OpenRouter => 2,
            Self::DeepSeek => 3,
            Self::Gemini => 4,
        }
    }

    pub fn base_url_placeholder(self) -> &'static str {
        match self {
            Self::Claude => "Optional: https://api.anthropic.com",
            Self::OpenAi => "Optional: https://api.openai.com/v1",
            Self::OpenRouter => "Optional: https://openrouter.ai/api/v1",
            Self::DeepSeek => "Optional: https://api.deepseek.com",
            Self::Gemini => "Optional: https://generativelanguage.googleapis.com",
        }
    }
}

/// Connection and key state for one provider, always rendered as icon and word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderStatus {
    Empty,
    Saving,
    Testing,
    Ready,
    Error { cause: String },
}

impl ProviderStatus {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Empty => "Empty",
            Self::Saving => "Saving",
            Self::Testing => "Testing",
            Self::Ready => "Ready",
            Self::Error { .. } => "Error",
        }
    }

    pub fn state_slug(&self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::Saving => "saving",
            Self::Testing => "testing",
            Self::Ready => "ready",
            Self::Error { .. } => "error",
        }
    }

    pub fn icon(&self) -> LucideIcon {
        match self {
            Self::Empty => LucideIcon::CircleDashed,
            Self::Saving | Self::Testing => LucideIcon::Activity,
            Self::Ready => LucideIcon::CircleCheck,
            Self::Error { .. } => LucideIcon::CircleX,
        }
    }

    pub fn color(&self, theme: &Theme) -> Hsla {
        match self {
            Self::Empty => theme.muted_foreground,
            Self::Saving | Self::Testing => theme.primary,
            Self::Ready => theme.success,
            Self::Error { .. } => theme.danger,
        }
    }

    pub fn uses_spinner(&self) -> bool {
        matches!(self, Self::Saving | Self::Testing)
    }
}

/// Non-secret configuration state for one provider. Never holds an API key value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderEntry {
    pub provider: ProviderKind,
    pub has_key: bool,
    pub model: String,
    pub base_url: Option<String>,
    pub status: ProviderStatus,
}

impl ProviderEntry {
    /// True while a save or a test of this provider runs.
    pub fn is_busy(&self) -> bool {
        self.status.uses_spinner()
    }

    pub fn empty(provider: ProviderKind) -> Self {
        Self {
            provider,
            has_key: false,
            model: String::new(),
            base_url: None,
            status: ProviderStatus::Empty,
        }
    }

    /// Formats an error message that always names the provider and escaped cause.
    pub fn formatted_error(&self) -> Option<String> {
        let ProviderStatus::Error { cause } = &self.status else {
            return None;
        };
        let trimmed = cause.trim();
        let detail = if trimmed.is_empty() {
            "Unknown error.".to_owned()
        } else {
            escape_visible_text(trimmed).text
        };
        Some(format!("{}: {detail}", self.provider.label()))
    }
}

/// Complete view state for `ProviderSettings`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderSettingsState {
    /// The provider whose fields the Settings screen shows.
    pub selected: ProviderKind,
    /// The provider the agent uses: the one saved as selected. `None` when nothing is saved.
    pub in_use: Option<ProviderKind>,
    pub entries: Vec<ProviderEntry>,
}

impl Default for ProviderSettingsState {
    fn default() -> Self {
        Self {
            selected: ProviderKind::Claude,
            in_use: None,
            entries: ProviderKind::ALL
                .iter()
                .copied()
                .map(ProviderEntry::empty)
                .collect(),
        }
    }
}

impl ProviderSettingsState {
    /// Returns a normalized copy containing every provider in fixed display order.
    pub fn normalized(self) -> Self {
        let mut entries = Vec::with_capacity(ProviderKind::ALL.len());
        for provider in ProviderKind::ALL {
            let entry = self
                .entries
                .iter()
                .find(|item| item.provider == *provider)
                .cloned()
                .unwrap_or_else(|| ProviderEntry::empty(*provider));
            entries.push(entry);
        }
        Self {
            selected: self.selected,
            in_use: self.in_use,
            entries,
        }
    }

    pub fn entry(&self, provider: ProviderKind) -> Option<&ProviderEntry> {
        self.entries.iter().find(|item| item.provider == provider)
    }

    pub fn selected_entry(&self) -> Option<&ProviderEntry> {
        self.entry(self.selected)
    }

    /// Replaces the entry for the same provider. Other entries and the selection stay as they are.
    pub fn replace_entry(&mut self, entry: ProviderEntry) {
        if let Some(slot) = self
            .entries
            .iter_mut()
            .find(|item| item.provider == entry.provider)
        {
            *slot = entry;
        }
    }
}

/// Wrapper for an entered API key whose `Debug` output always hides the value.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretKey(String);

impl SecretKey {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Returns the raw key value for storage wiring. Do not log or render it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretKey([REDACTED])")
    }
}

/// Event emitted by `ProviderSettings` when the user acts on a provider or closes the view.
#[derive(Clone, PartialEq, Eq)]
pub enum ProviderSettingsEvent {
    Save {
        provider: ProviderKind,
        api_key: Option<SecretKey>,
        model: String,
        base_url: Option<String>,
    },
    /// Saves what is on screen, then tests it. A failed save tests nothing.
    SaveAndTest {
        provider: ProviderKind,
        api_key: Option<SecretKey>,
        model: String,
        base_url: Option<String>,
    },
    RemoveKey {
        provider: ProviderKind,
    },
    Test {
        provider: ProviderKind,
    },
    Close,
}

impl fmt::Debug for ProviderSettingsEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Save {
                provider,
                api_key,
                model,
                base_url,
            }
            | Self::SaveAndTest {
                provider,
                api_key,
                model,
                base_url,
            } => {
                let name = match self {
                    Self::Save { .. } => "Save",
                    _ => "SaveAndTest",
                };
                let redacted = api_key.as_ref().map(|_| "[REDACTED]");
                f.debug_struct(name)
                    .field("provider", provider)
                    .field("api_key", &redacted)
                    .field("model", model)
                    .field("base_url", base_url)
                    .finish()
            }
            Self::RemoveKey { provider } => f
                .debug_struct("RemoveKey")
                .field("provider", provider)
                .finish(),
            Self::Test { provider } => f.debug_struct("Test").field("provider", provider).finish(),
            Self::Close => f.write_str("Close"),
        }
    }
}

/// Extracts the scheme and escaped host name from a custom base URL string.
pub fn parse_base_url(raw: &str) -> Option<(String, String)> {
    let trimmed = raw.trim();
    let (scheme, rest) = trimmed.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority
        .rsplit_once('@')
        .map_or(authority, |(_, right)| right);
    if host_port.is_empty() {
        return None;
    }
    let host = if host_port.starts_with('[') {
        let end = host_port.find(']')?;
        &host_port[..=end]
    } else {
        host_port
            .split_once(':')
            .map_or(host_port, |(left, _)| left)
    };
    if host.trim().is_empty() {
        return None;
    }
    Some((
        scheme.to_ascii_lowercase(),
        escape_visible_text(host.trim()).text,
    ))
}

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "[::1]")
}

/// Returns a warning naming the host when a custom base URL is configured.
pub fn base_url_warning(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let Some((scheme, host)) = parse_base_url(trimmed) else {
        return Some("Custom base URL does not include a valid host name.".to_owned());
    };
    if scheme == "https" {
        return Some(format!(
            "Custom base URL sends requests and the API key to {host}."
        ));
    }
    if scheme == "http" && is_loopback_host(&host.to_ascii_lowercase()) {
        return Some(format!(
            "Custom base URL sends requests and the API key to local host {host} over HTTP."
        ));
    }
    Some(format!(
        "Custom base URL uses unencrypted {scheme} for host {host}. Use HTTPS unless connecting to a local model."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_list_has_all_five_providers_in_order() {
        let labels: Vec<&str> = ProviderKind::ALL.iter().map(|p| p.label()).collect();
        assert_eq!(
            labels,
            vec!["Claude", "OpenAI", "OpenRouter", "DeepSeek", "Gemini"]
        );
        let state = ProviderSettingsState::default();
        assert_eq!(state.entries.len(), 5);
        for provider in ProviderKind::ALL {
            let entry = state.entry(*provider).expect("provider present");
            assert!(!entry.has_key);
            assert_eq!(entry.status, ProviderStatus::Empty);
        }
    }

    #[test]
    fn secret_key_and_save_event_debug_redact_the_key() {
        let fake_key = "fake-secret-value-for-unit-test";
        let secret = SecretKey::new(fake_key);
        let secret_dbg = format!("{secret:?}");
        assert!(!secret_dbg.contains(fake_key));
        assert!(secret_dbg.contains("REDACTED"));

        let event = ProviderSettingsEvent::Save {
            provider: ProviderKind::OpenAi,
            api_key: Some(secret),
            model: "gpt-5".to_owned(),
            base_url: None,
        };
        let event_dbg = format!("{event:?}");
        assert!(!event_dbg.contains(fake_key));
        assert!(event_dbg.contains("REDACTED"));
        assert!(event_dbg.contains("OpenAi"));
        assert!(event_dbg.contains("gpt-5"));
    }

    #[test]
    fn formatted_error_names_provider_and_escapes_control_chars() {
        let entry = ProviderEntry {
            provider: ProviderKind::DeepSeek,
            has_key: true,
            model: "deepseek-reasoner".to_owned(),
            base_url: None,
            status: ProviderStatus::Error {
                cause: "HTTP 401 unauthorized\u{202E}".to_owned(),
            },
        };
        let formatted = entry.formatted_error().expect("error text");
        assert!(formatted.starts_with("DeepSeek: "));
        assert!(formatted.contains("HTTP 401 unauthorized"));
        assert!(formatted.contains("\\u{202E}"));
        assert!(!formatted.contains('\u{202E}'));

        let empty_cause = ProviderEntry {
            provider: ProviderKind::Gemini,
            has_key: false,
            model: String::new(),
            base_url: None,
            status: ProviderStatus::Error {
                cause: "   ".to_owned(),
            },
        };
        assert_eq!(
            empty_cause.formatted_error().as_deref(),
            Some("Gemini: Unknown error.")
        );
    }

    #[test]
    fn base_url_warning_names_host_and_flags_insecure_remote_http() {
        assert_eq!(base_url_warning(""), None);
        assert_eq!(base_url_warning("   "), None);

        let https = base_url_warning("https://proxy.example.com:8443/v1").expect("warning");
        assert!(https.contains("proxy.example.com"));

        let loopback = base_url_warning("http://127.0.0.1:11434/v1").expect("warning");
        assert!(loopback.contains("127.0.0.1"));
        assert!(loopback.contains("local host"));

        let ipv6_loopback = base_url_warning("http://[::1]:11434/v1").expect("warning");
        assert!(ipv6_loopback.contains("[::1]"));

        let insecure = base_url_warning("http://remote.example.com/v1").expect("warning");
        assert!(insecure.contains("remote.example.com"));
        assert!(insecure.contains("Use HTTPS"));

        let invalid = base_url_warning("not-a-url").expect("warning");
        assert!(invalid.contains("valid host name"));
    }
}
