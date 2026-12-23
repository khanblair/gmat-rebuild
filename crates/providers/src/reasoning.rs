//! Thinking effort the user chooses, and which providers and models accept it.
//!
//! The effort maps onto `genai::chat::ReasoningEffort`, which `genai` turns into each
//! provider's own field. The support table below follows what `genai` 0.7.7 sends:
//!
//! - Anthropic: `output_config.effort` on models that take effort, or a `thinking` budget
//!   on older ones.
//! - OpenAI (Responses API): `reasoning.effort`, for reasoning models only.
//! - OpenRouter: top-level `reasoning_effort` through the Chat Completions adapter.
//! - DeepSeek: `thinking.type` plus `reasoning_effort` (`managed_body_thinking`).
//! - Gemini: `thinkingConfig.thinkingLevel` on Gemini 3 and later, otherwise a
//!   `thinkingBudget`. Only Gemini 2.5 and Gemini 3 and later are gated as thinking models.
//!
//! OpenRouter and DeepSeek accept the field only if the provider does. The provider
//! documentation was not checked for that, so those two rows are unconfirmed.

use serde::{Deserialize, Serialize};

use crate::ProviderKind;

/// How hard the model thinks. `Default` sends nothing, so the provider's own default applies.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThinkingEffort {
    #[default]
    Default,
    Low,
    Medium,
    High,
}

impl ThinkingEffort {
    /// True for the value that is not saved to the settings file.
    pub fn is_default(&self) -> bool {
        *self == Self::Default
    }

    /// The `genai` effort for this choice. `None` for `Default`.
    pub fn genai_effort(self) -> Option<genai::chat::ReasoningEffort> {
        match self {
            Self::Default => None,
            Self::Low => Some(genai::chat::ReasoningEffort::Low),
            Self::Medium => Some(genai::chat::ReasoningEffort::Medium),
            Self::High => Some(genai::chat::ReasoningEffort::High),
        }
    }
}

/// Whether a provider and model take a thinking effort setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffortSupport {
    Supported,
    /// The model has no effort setting. The reason is shown to the user; nothing is sent.
    NoControl(&'static str),
}

/// Support for one provider kind and model name.
pub fn effort_support(kind: ProviderKind, model: &str) -> EffortSupport {
    let name = model.to_ascii_lowercase();
    match kind {
        ProviderKind::Anthropic | ProviderKind::OpenRouter | ProviderKind::DeepSeek => {
            EffortSupport::Supported
        }
        ProviderKind::OpenAi => {
            if openai_reasoning_model(&name) {
                EffortSupport::Supported
            } else {
                EffortSupport::NoControl("This OpenAI model has no reasoning effort setting.")
            }
        }
        ProviderKind::Gemini => {
            if gemini_thinking_model(&name) {
                EffortSupport::Supported
            } else {
                EffortSupport::NoControl("This Gemini model has no thinking setting.")
            }
        }
    }
}

/// The effort to send for this provider, model and choice. `None` sends nothing.
pub fn requested_effort(
    kind: ProviderKind,
    model: &str,
    effort: ThinkingEffort,
) -> Option<genai::chat::ReasoningEffort> {
    match effort_support(kind, model) {
        EffortSupport::Supported => effort.genai_effort(),
        EffortSupport::NoControl(_) => None,
    }
}

fn openai_reasoning_model(name: &str) -> bool {
    if name.contains("-chat") {
        return false;
    }
    name.starts_with("gpt-5")
        || name.starts_with("gpt-6")
        || name.starts_with("o1")
        || name.starts_with("o3")
        || name.starts_with("o4")
}

fn gemini_thinking_model(name: &str) -> bool {
    name.contains("gemini-2.5") || name.contains("gemini-3") || name.contains("gemini-4")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `genai` effort has no `PartialEq`, so tests compare its keyword.
    fn keyword(effort: Option<genai::chat::ReasoningEffort>) -> Option<&'static str> {
        effort.and_then(|effort| effort.as_keyword())
    }

    #[test]
    fn default_sends_nothing_for_every_provider() {
        for kind in [
            ProviderKind::Anthropic,
            ProviderKind::OpenAi,
            ProviderKind::OpenRouter,
            ProviderKind::DeepSeek,
            ProviderKind::Gemini,
        ] {
            assert_eq!(
                keyword(requested_effort(kind, "gpt-5.5", ThinkingEffort::Default)),
                None
            );
        }
    }

    #[test]
    fn openai_chat_and_older_models_report_no_control() {
        assert!(matches!(
            effort_support(ProviderKind::OpenAi, "gpt-4o"),
            EffortSupport::NoControl(_)
        ));
        assert!(matches!(
            effort_support(ProviderKind::OpenAi, "gpt-5-chat-latest"),
            EffortSupport::NoControl(_)
        ));
        assert_eq!(
            keyword(requested_effort(
                ProviderKind::OpenAi,
                "gpt-4o",
                ThinkingEffort::High
            )),
            None
        );
    }

    #[test]
    fn gemini_gate_covers_2_5_and_3() {
        assert_eq!(
            effort_support(ProviderKind::Gemini, "gemini-2.5-pro"),
            EffortSupport::Supported
        );
        assert_eq!(
            effort_support(ProviderKind::Gemini, "gemini-3-pro"),
            EffortSupport::Supported
        );
        assert!(matches!(
            effort_support(ProviderKind::Gemini, "gemini-1.5-flash"),
            EffortSupport::NoControl(_)
        ));
    }

    #[test]
    fn explicit_choices_map_to_genai_levels() {
        let low = requested_effort(
            ProviderKind::Anthropic,
            "claude-sonnet-5-5",
            ThinkingEffort::Low,
        );
        assert_eq!(keyword(low), Some("low"));
        let medium = requested_effort(
            ProviderKind::Anthropic,
            "claude-sonnet-5-5",
            ThinkingEffort::Medium,
        );
        assert_eq!(keyword(medium), Some("medium"));
        let high = requested_effort(ProviderKind::DeepSeek, "deepseek-v4", ThinkingEffort::High);
        assert_eq!(keyword(high), Some("high"));
    }

    #[test]
    fn effort_serializes_as_snake_case_and_defaults_when_absent() {
        assert_eq!(
            serde_json::to_string(&ThinkingEffort::High).unwrap(),
            "\"high\""
        );
        assert_eq!(ThinkingEffort::default(), ThinkingEffort::Default);
    }
}
