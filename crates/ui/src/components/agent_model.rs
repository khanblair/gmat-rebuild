//! Plain data models for agent tool call rows and approval cards.
use crate::components::{
    agent_conversation_model::PermissionMode,
    safe_text::{MAX_DIFF_BYTES, MAX_DIFF_LINE_BYTES, MAX_FIELD_BYTES},
};
use gpui_kit::{Hsla, assets::IconName as LucideIcon, component::Theme};
/// Risk class matching `docs/security.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiskClass {
    Read,
    Edit,
    External,
    Forbidden,
}

impl RiskClass {
    pub fn label(self) -> &'static str {
        match self {
            Self::Read => "Read",
            Self::Edit => "Edit",
            Self::External => "External",
            Self::Forbidden => "Forbidden",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Read => "Read-only action inside the workspace",
            Self::Edit => "Reversible change inside the workspace",
            Self::External => "External action that asks every time",
            Self::Forbidden => "Forbidden action that cannot be allowed",
        }
    }

    pub fn icon(self) -> LucideIcon {
        match self {
            Self::Read => LucideIcon::FileText,
            Self::Edit => LucideIcon::FileText,
            Self::External => LucideIcon::TriangleAlert,
            Self::Forbidden => LucideIcon::CircleX,
        }
    }

    pub fn color(self, theme: &Theme) -> Hsla {
        match self {
            Self::Read => theme.muted_foreground,
            Self::Edit => theme.info,
            Self::External => theme.warning,
            Self::Forbidden => theme.danger,
        }
    }

    /// Only `edit` requests offer "Allow edits for this session".
    pub fn allows_session_grant(self) -> bool {
        matches!(self, Self::Edit)
    }

    /// Forbidden actions are refused in every permission mode.
    pub fn can_ever_be_allowed(self) -> bool {
        !matches!(self, Self::Forbidden)
    }
}
/// Execution state for one tool call row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolCallState {
    Running,
    Done,
    Failed,
    Refused,
}

impl ToolCallState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Done => "Done",
            Self::Failed => "Failed",
            Self::Refused => "Refused",
        }
    }

    pub fn icon(self) -> LucideIcon {
        match self {
            Self::Running => LucideIcon::Activity,
            Self::Done => LucideIcon::CircleCheck,
            Self::Failed => LucideIcon::CircleX,
            Self::Refused => LucideIcon::Square,
        }
    }

    pub fn color(self, theme: &Theme) -> Hsla {
        match self {
            Self::Running => theme.primary,
            Self::Done => theme.success,
            Self::Failed => theme.danger,
            Self::Refused => theme.warning,
        }
    }
}
/// Diff payload attached to a tool call row or approval request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffContent {
    None,
    Text { before: String, after: String },
    Unavailable { reason: String },
}
/// Plain data describing one tool call row in the agent panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCallItem {
    pub id: String,
    pub action: String,
    pub target: String,
    pub state: ToolCallState,
    pub arguments: Vec<(String, String)>,
    pub detail: Option<String>,
    pub diff: DiffContent,
    pub expanded: bool,
}

/// Lifecycle state of an approval card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalState {
    Pending,
    Allowed,
    Refused,
}

impl ApprovalState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "Pending approval",
            Self::Allowed => "Allowed",
            Self::Refused => "Refused",
        }
    }

    pub fn icon(self) -> LucideIcon {
        match self {
            Self::Pending => LucideIcon::TriangleAlert,
            Self::Allowed => LucideIcon::CircleCheck,
            Self::Refused => LucideIcon::Square,
        }
    }

    pub fn color(self, theme: &Theme) -> Hsla {
        match self {
            Self::Pending => theme.warning,
            Self::Allowed => theme.success,
            Self::Refused => theme.muted_foreground,
        }
    }
}

/// Event emitted when the user activates an approval card button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalDecision {
    Allow,
    AllowEditsForSession,
    Refuse,
}

/// Plain data describing one permission request in the agent panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalRequest {
    pub id: String,
    pub action: String,
    pub changes_files: bool,
    pub files: Vec<String>,
    pub arguments: Vec<(String, String)>,
    pub diff: DiffContent,
    pub risk: RiskClass,
    pub state: ApprovalState,
    /// Set when any part of the request could not be shown in full.
    pub incomplete_reason: Option<String>,
}

fn non_empty_or(text: &str, fallback: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        fallback.to_owned()
    } else {
        trimmed.to_owned()
    }
}

pub(crate) fn diff_too_large_reason(before: &str, after: &str) -> Option<String> {
    if before.len().saturating_add(after.len()) > MAX_DIFF_BYTES {
        return Some("The diff is too large to show in full.".to_owned());
    }
    let has_long_line = before
        .split('\n')
        .chain(after.split('\n'))
        .any(|line| line.len() > MAX_DIFF_LINE_BYTES);
    if has_long_line {
        return Some("A line in the diff is too long to show in full.".to_owned());
    }
    None
}

impl ApprovalRequest {
    fn missing_required_fields_reason(&self) -> Option<String> {
        if self.action.trim().is_empty() {
            return Some("The action description is empty.".to_owned());
        }
        if self.changes_files && self.files.is_empty() {
            return Some("No target files are listed for this file change.".to_owned());
        }
        if self.files.iter().any(|path| path.trim().is_empty()) {
            return Some("A file path is empty.".to_owned());
        }
        if self
            .arguments
            .iter()
            .any(|(name, _)| name.trim().is_empty())
        {
            return Some("An argument name is empty.".to_owned());
        }
        None
    }

    fn diff_unshowable_reason(&self) -> Option<String> {
        match &self.diff {
            DiffContent::None if self.changes_files => {
                Some("No diff is available for this file change.".to_owned())
            }
            DiffContent::Unavailable { reason } => {
                Some(non_empty_or(reason, "The full diff could not be shown."))
            }
            DiffContent::Text { before, after } => diff_too_large_reason(before, after),
            DiffContent::None => None,
        }
    }

    fn field_too_long_reason(&self) -> Option<String> {
        if self.action.len() > MAX_FIELD_BYTES {
            return Some("The action description is too long to show in full.".to_owned());
        }
        if self.files.iter().any(|path| path.len() > MAX_FIELD_BYTES) {
            return Some("A file path is too long to show in full.".to_owned());
        }
        let arg_too_long = self
            .arguments
            .iter()
            .any(|(k, v)| k.len() > MAX_FIELD_BYTES || v.len() > MAX_FIELD_BYTES);
        if arg_too_long {
            return Some("An argument is too long to show in full.".to_owned());
        }
        None
    }

    /// Returns the reason why full content cannot be shown, if any.
    pub fn unshowable_reason(&self) -> Option<String> {
        if let Some(reason) = &self.incomplete_reason {
            return Some(non_empty_or(
                reason,
                "Some content could not be shown in full.",
            ));
        }
        if let Some(reason) = self.missing_required_fields_reason() {
            return Some(reason);
        }
        if let Some(reason) = self.diff_unshowable_reason() {
            return Some(reason);
        }
        self.field_too_long_reason()
    }

    /// True when the single-action Allow button should be enabled.
    pub fn allow_enabled(&self) -> bool {
        self.state == ApprovalState::Pending
            && self.risk.can_ever_be_allowed()
            && self.unshowable_reason().is_none()
    }

    /// True when the card should render "Allow edits for this session".
    pub fn shows_session_button(&self) -> bool {
        self.risk.allows_session_grant()
    }

    /// True when "Allow edits for this session" should be enabled.
    pub fn session_allow_enabled(&self) -> bool {
        self.allow_enabled() && self.risk.allows_session_grant()
    }
}

/// One entry rendered inside the agent panel when not empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentEntry {
    ToolCall(ToolCallItem),
    Approval(ApprovalRequest),
}

/// Data state displayed by the agent panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentPanelState {
    Empty,
    Filled(Vec<AgentEntry>),
}

/// Event emitted by a `ToolCallRow`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolCallRowEvent {
    ToggleExpanded { id: String },
}

/// Event emitted by an `ApprovalCard`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalCardEvent {
    Decision {
        id: String,
        decision: ApprovalDecision,
    },
}
/// Event emitted by the agent panel for child interactions, input actions, and mode changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentPanelEvent {
    ToggleToolCall {
        id: String,
    },
    ApprovalAction {
        id: String,
        decision: ApprovalDecision,
    },
    /// The user answered a question card. The answer is conversation text only.
    QuestionAnswered {
        id: String,
        answer: crate::components::question_model::QuestionAnswer,
    },
    /// The user approved a plan card (`approved`), or chose to keep planning on it.
    PlanAnswered {
        id: String,
        approved: bool,
    },
    SendMessage {
        text: String,
    },
    StopTurn,
    ModeChanged {
        mode: PermissionMode,
    },
    RemoveSessionAllowance {
        key: &'static str,
    },
    RuleChanged {
        action: String,
        rule: Option<&'static str>,
    },
    /// The user picked a thinking effort. It applies from the next turn.
    ThinkingEffortChanged {
        effort: crate::components::thinking_effort::ThinkingEffort,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_request(risk: RiskClass) -> ApprovalRequest {
        ApprovalRequest {
            id: "req-1".to_owned(),
            action: "Edit Hohmann.script".to_owned(),
            changes_files: true,
            files: vec!["Hohmann.script".to_owned()],
            arguments: vec![("path".to_owned(), "Hohmann.script".to_owned())],
            diff: DiffContent::Text {
                before: "a\n".to_owned(),
                after: "b\n".to_owned(),
            },
            risk,
            state: ApprovalState::Pending,
            incomplete_reason: None,
        }
    }

    #[test]
    fn only_edit_risk_shows_session_button() {
        assert!(!base_request(RiskClass::Read).shows_session_button());
        assert!(base_request(RiskClass::Edit).shows_session_button());
        assert!(!base_request(RiskClass::External).shows_session_button());
        assert!(!base_request(RiskClass::Forbidden).shows_session_button());
    }

    #[test]
    fn forbidden_request_cannot_be_allowed() {
        let req = base_request(RiskClass::Forbidden);
        assert!(!req.allow_enabled());
        assert!(!req.session_allow_enabled());
    }

    #[test]
    fn unshowable_content_disables_both_allow_buttons() {
        let mut unavailable = base_request(RiskClass::Edit);
        unavailable.diff = DiffContent::Unavailable {
            reason: "Binary file cannot be shown as a diff.".to_owned(),
        };
        assert!(!unavailable.allow_enabled());
        assert!(!unavailable.session_allow_enabled());
        assert!(unavailable.unshowable_reason().is_some());

        let mut incomplete = base_request(RiskClass::Edit);
        incomplete.incomplete_reason = Some("Diff was truncated by the host.".to_owned());
        assert!(!incomplete.allow_enabled());
        assert!(!incomplete.session_allow_enabled());

        let mut huge_line = base_request(RiskClass::Edit);
        huge_line.diff = DiffContent::Text {
            before: "x".repeat(MAX_DIFF_LINE_BYTES + 1),
            after: "y".to_owned(),
        };
        assert!(!huge_line.allow_enabled());
        assert!(!huge_line.session_allow_enabled());

        let mut huge_path = base_request(RiskClass::Edit);
        huge_path.files = vec!["a".repeat(MAX_FIELD_BYTES + 1)];
        assert!(!huge_path.allow_enabled());
        assert!(!huge_path.session_allow_enabled());
    }

    #[test]
    fn diff_and_file_requirement_follows_changes_files_not_risk_class() {
        let mut edit_run = base_request(RiskClass::Edit);
        edit_run.action = "Run Hohmann.script".to_owned();
        edit_run.changes_files = false;
        edit_run.files.clear();
        edit_run.diff = DiffContent::None;
        assert!(edit_run.allow_enabled());
        assert!(edit_run.shows_session_button());
        assert!(edit_run.session_allow_enabled());
        assert!(edit_run.unshowable_reason().is_none());

        let mut edit_file_no_diff = base_request(RiskClass::Edit);
        edit_file_no_diff.changes_files = true;
        edit_file_no_diff.diff = DiffContent::None;
        assert!(!edit_file_no_diff.allow_enabled());
        assert!(!edit_file_no_diff.session_allow_enabled());

        let mut ext_file_no_diff = base_request(RiskClass::External);
        ext_file_no_diff.changes_files = true;
        ext_file_no_diff.diff = DiffContent::None;
        assert!(!ext_file_no_diff.allow_enabled());
        assert!(!ext_file_no_diff.shows_session_button());
        assert!(ext_file_no_diff.unshowable_reason().is_some());

        let mut ext_file_no_files = base_request(RiskClass::External);
        ext_file_no_files.changes_files = true;
        ext_file_no_files.files.clear();
        assert!(!ext_file_no_files.allow_enabled());

        let mut ext_no_change = base_request(RiskClass::External);
        ext_no_change.changes_files = false;
        ext_no_change.diff = DiffContent::None;
        ext_no_change.files.clear();
        assert!(ext_no_change.allow_enabled());
        assert!(!ext_no_change.shows_session_button());

        let mut unavailable_non_file = base_request(RiskClass::Edit);
        unavailable_non_file.changes_files = false;
        unavailable_non_file.files.clear();
        unavailable_non_file.diff = DiffContent::Unavailable {
            reason: "Output could not be shown.".to_owned(),
        };
        assert!(!unavailable_non_file.allow_enabled());
        assert!(!unavailable_non_file.session_allow_enabled());
    }

    #[test]
    fn empty_required_fields_count_as_unshowable() {
        let mut empty_action = base_request(RiskClass::External);
        empty_action.action = "   ".to_owned();
        assert!(!empty_action.allow_enabled());
        assert!(empty_action.unshowable_reason().is_some());

        let mut edit_no_files = base_request(RiskClass::Edit);
        edit_no_files.files.clear();
        assert!(!edit_no_files.allow_enabled());
        assert!(!edit_no_files.session_allow_enabled());

        let mut empty_path = base_request(RiskClass::External);
        empty_path.files = vec!["valid.script".to_owned(), "  ".to_owned()];
        assert!(!empty_path.allow_enabled());

        let mut empty_arg_name = base_request(RiskClass::Edit);
        empty_arg_name.arguments = vec![("".to_owned(), "value".to_owned())];
        assert!(!empty_arg_name.allow_enabled());
        assert!(!empty_arg_name.session_allow_enabled());
    }

    #[test]
    fn settled_requests_disable_allow_buttons() {
        let mut allowed = base_request(RiskClass::Edit);
        allowed.state = ApprovalState::Allowed;
        assert!(!allowed.allow_enabled());
        assert!(!allowed.session_allow_enabled());

        let mut refused = base_request(RiskClass::Edit);
        refused.state = ApprovalState::Refused;
        assert!(!refused.allow_enabled());
        assert!(!refused.session_allow_enabled());
    }
}
