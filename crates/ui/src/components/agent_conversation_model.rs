//! Plain data models for the agent conversation, turn state machine, and permission modes.

use gpui_kit::{Hsla, assets::IconName as LucideIcon, component::Theme};

use crate::components::agent_model::{ApprovalRequest, ToolCallItem};
use crate::components::plan_model::PlanRequest;
use crate::components::question_model::QuestionRequest;

/// Shown above the chat box while `bypass` is on.
pub const BYPASS_WARNING: &str = "Bypass is on. Nothing asks first, so text in a script could \
                                  make the agent delete files. Every action is still logged.";

/// Permission mode matching `docs/security.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PermissionMode {
    ReadOnly,
    #[default]
    Ask,
    Auto,
    /// Reads only. The agent proposes a plan, and nothing changes until the user approves it.
    Plan,
    /// Nothing asks. Only the user's own click turns it on. It is remembered across restarts.
    Bypass,
}

impl PermissionMode {
    pub const ALL: &'static [Self] = &[
        Self::ReadOnly,
        Self::Ask,
        Self::Auto,
        Self::Plan,
        Self::Bypass,
    ];

    pub fn index(self) -> usize {
        match self {
            Self::ReadOnly => 0,
            Self::Ask => 1,
            Self::Auto => 2,
            Self::Plan => 3,
            Self::Bypass => 4,
        }
    }

    pub fn id_slug(self) -> &'static str {
        match self {
            Self::ReadOnly => "read-only",
            Self::Ask => "ask",
            Self::Auto => "auto",
            Self::Plan => "plan",
            Self::Bypass => "bypass",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ReadOnly => "Read-only",
            Self::Ask => "Ask",
            Self::Auto => "Auto",
            Self::Plan => "Plan",
            Self::Bypass => "Bypass",
        }
    }

    /// One-line summary of what this mode allows, from `docs/security.md`.
    pub fn description(self) -> &'static str {
        match self {
            Self::ReadOnly => "Reads scripts and results. It refuses edits and runs.",
            Self::Ask => "Reads freely, and asks before every edit and run.",
            Self::Auto => "Edits and clean runs go ahead. Asks for external actions.",
            Self::Plan => "Proposes a plan first. Changes nothing until you approve.",
            Self::Bypass => {
                "Nothing asks. Text in a script could make the agent delete files or send data away."
            }
        }
    }

    pub fn icon(self) -> LucideIcon {
        match self {
            Self::ReadOnly => LucideIcon::FileText,
            Self::Ask => LucideIcon::TriangleAlert,
            Self::Auto => LucideIcon::Activity,
            Self::Plan => LucideIcon::Info,
            Self::Bypass => LucideIcon::TriangleAlert,
        }
    }

    pub fn color(self, theme: &Theme) -> Hsla {
        match self {
            Self::ReadOnly => theme.muted_foreground,
            Self::Ask => theme.primary,
            Self::Auto => theme.warning,
            Self::Plan => theme.success,
            Self::Bypass => theme.danger,
        }
    }
}

/// Terminal outcome for an ended agent turn, matching `docs/architecture.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnEnd {
    Done,
    Stopped,
    Error,
    /// A line from the app that is not the end of a turn, such as "a rule could not be saved".
    Notice,
}

impl TurnEnd {
    pub fn label(self) -> &'static str {
        match self {
            Self::Done => "Done",
            Self::Stopped => "Stopped",
            Self::Error => "Error",
            Self::Notice => "Notice",
        }
    }

    pub fn icon(self) -> LucideIcon {
        match self {
            Self::Done => LucideIcon::CircleCheck,
            Self::Stopped => LucideIcon::Square,
            Self::Error => LucideIcon::CircleX,
            Self::Notice => LucideIcon::TriangleAlert,
        }
    }

    pub fn color(self, theme: &Theme) -> Hsla {
        match self {
            Self::Done => theme.success,
            Self::Stopped => theme.muted_foreground,
            Self::Error => theme.danger,
            Self::Notice => theme.warning,
        }
    }
}

/// Agent turn state machine matching `docs/architecture.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AgentTurnState {
    #[default]
    Idle,
    Streaming,
    AwaitingApproval,
    /// The agent asked the user a question and waits for the answer.
    AwaitingAnswer,
    RunningTool,
    Ended(TurnEnd),
}

impl AgentTurnState {
    pub const ALL: &'static [Self] = &[
        Self::Idle,
        Self::Streaming,
        Self::AwaitingApproval,
        Self::AwaitingAnswer,
        Self::RunningTool,
        Self::Ended(TurnEnd::Done),
        Self::Ended(TurnEnd::Stopped),
        Self::Ended(TurnEnd::Error),
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Streaming => "Streaming",
            Self::AwaitingApproval => "Awaiting approval",
            Self::AwaitingAnswer => "Waiting for your answer",
            Self::RunningTool => "Running tool",
            Self::Ended(end) => end.label(),
        }
    }

    pub fn icon(self) -> LucideIcon {
        match self {
            Self::Idle => LucideIcon::Clock,
            Self::Streaming => LucideIcon::Activity,
            Self::AwaitingApproval => LucideIcon::TriangleAlert,
            Self::AwaitingAnswer => LucideIcon::CircleQuestionMark,
            Self::RunningTool => LucideIcon::Activity,
            Self::Ended(end) => end.icon(),
        }
    }

    pub fn uses_spinner(self) -> bool {
        matches!(self, Self::Streaming | Self::RunningTool)
    }

    /// True while a turn is active (disables Send, shows Stop).
    pub fn is_running(self) -> bool {
        matches!(
            self,
            Self::Streaming | Self::AwaitingApproval | Self::AwaitingAnswer | Self::RunningTool
        )
    }

    pub fn color(self, theme: &Theme) -> Hsla {
        match self {
            Self::Idle => theme.muted_foreground,
            Self::Streaming | Self::RunningTool => theme.primary,
            Self::AwaitingApproval | Self::AwaitingAnswer => theme.warning,
            Self::Ended(end) => end.color(theme),
        }
    }
}

/// One item in the virtualized agent conversation list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConversationItem {
    UserMessage {
        id: String,
        text: String,
    },
    AgentText {
        id: String,
        text: String,
    },
    /// Reasoning the model streamed, shown as a collapsed "Thinking" row.
    Thinking {
        id: String,
        text: String,
        /// How long the reasoning took, once the model has moved on.
        seconds: Option<u64>,
    },
    ToolCall(ToolCallItem),
    Approval(ApprovalRequest),
    /// A question card. Its status says whether it still takes answers.
    Question(QuestionRequest),
    /// A plan card. Its status says whether it still takes an answer.
    Plan(PlanRequest),
    EndLine {
        kind: TurnEnd,
        detail: Option<String>,
    },
}

/// Full plain-data state for `AgentPanel`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AgentConversationState {
    pub mode: PermissionMode,
    pub turn_state: AgentTurnState,
    pub items: Vec<ConversationItem>,
}

/// Event emitted when the user chooses a permission mode in `ModeMenu`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeMenuEvent {
    Changed(PermissionMode),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_mode_defaults_to_ask_with_unique_labels_and_descriptions() {
        assert_eq!(PermissionMode::default(), PermissionMode::Ask);
        assert_eq!(PermissionMode::ALL.len(), 5);

        for (ix, mode) in PermissionMode::ALL.iter().enumerate() {
            assert_eq!(mode.index(), ix);
            assert!(!mode.label().is_empty());
            assert!(!mode.description().is_empty());
            assert!(!mode.id_slug().is_empty());
        }
        assert!(PermissionMode::ReadOnly.description().contains("refuses"));
        assert!(PermissionMode::Ask.description().contains("asks"));
        assert!(
            PermissionMode::Auto
                .description()
                .contains("external actions")
        );
    }

    #[test]
    fn turn_state_running_and_labels_cover_all_states() {
        assert_eq!(AgentTurnState::default(), AgentTurnState::Idle);
        assert!(!AgentTurnState::Idle.is_running());
        assert!(AgentTurnState::Streaming.is_running());
        assert!(AgentTurnState::AwaitingApproval.is_running());
        assert!(AgentTurnState::AwaitingAnswer.is_running());
        assert!(AgentTurnState::RunningTool.is_running());
        assert!(!AgentTurnState::Ended(TurnEnd::Done).is_running());
        assert!(!AgentTurnState::Ended(TurnEnd::Stopped).is_running());
        assert!(!AgentTurnState::Ended(TurnEnd::Error).is_running());

        assert!(AgentTurnState::Streaming.uses_spinner());
        assert!(AgentTurnState::RunningTool.uses_spinner());
        assert!(!AgentTurnState::Idle.uses_spinner());
        assert!(!AgentTurnState::AwaitingApproval.uses_spinner());

        let labels: Vec<&str> = AgentTurnState::ALL.iter().map(|s| s.label()).collect();
        assert_eq!(
            labels,
            vec![
                "Idle",
                "Streaming",
                "Awaiting approval",
                "Waiting for your answer",
                "Running tool",
                "Done",
                "Stopped",
                "Error",
            ]
        );
    }
}
