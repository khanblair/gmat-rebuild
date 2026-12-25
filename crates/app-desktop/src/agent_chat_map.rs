//! Maps between the agent, app-core and provider types and the types the panel shows.

use agent::EndReason;
use app_core::actions::PendingRequest;
use app_core::permissions::{PermissionMode as AppMode, RiskClass as AppRisk};
use app_core::run_check::RunFinding;
use ui::components::{
    ApprovalRequest, ApprovalState, DiffContent, PermissionMode, RiskClass, ThinkingEffort,
    ToolCallItem, ToolCallState, TurnEnd,
};

/// Lines shown from a pre-run check finding, so the card stays short.
const MAX_FINDINGS_SHOWN: usize = 5;

pub(super) fn turn_end(reason: &EndReason) -> TurnEnd {
    match reason {
        EndReason::Done => TurnEnd::Done,
        EndReason::Stopped => TurnEnd::Stopped,
        EndReason::Limit(_) | EndReason::Error(_) => TurnEnd::Error,
    }
}

/// The row of a tool call that just started. Its target is the file the call names, if any.
pub(super) fn running_tool(
    id: String,
    name: String,
    arguments: &serde_json::Value,
) -> ToolCallItem {
    let path = arguments.get("path").and_then(|path| path.as_str());
    ToolCallItem {
        id,
        action: name,
        target: path.unwrap_or_default().to_owned(),
        state: ToolCallState::Running,
        arguments: argument_pairs(arguments),
        detail: None,
        diff: DiffContent::None,
        expanded: false,
        undo: None,
    }
}

/// Turns the arguments object into name and value pairs. Values are shown as JSON text.
fn argument_pairs(arguments: &serde_json::Value) -> Vec<(String, String)> {
    match arguments.as_object() {
        Some(map) => map
            .iter()
            .map(|(name, value)| (name.clone(), value.to_string()))
            .collect(),
        None => Vec::new(),
    }
}

/// Maps the app-core risk class to the panel's risk class.
pub fn panel_risk(risk: AppRisk) -> RiskClass {
    match risk {
        AppRisk::Read => RiskClass::Read,
        AppRisk::Edit => RiskClass::Edit,
        AppRisk::External => RiskClass::External,
        AppRisk::Forbidden => RiskClass::Forbidden,
    }
}

/// Maps the panel's thinking choice to the provider's choice.
pub fn core_thinking(effort: ThinkingEffort) -> providers::ThinkingEffort {
    match effort {
        ThinkingEffort::Default => providers::ThinkingEffort::Default,
        ThinkingEffort::Low => providers::ThinkingEffort::Low,
        ThinkingEffort::Medium => providers::ThinkingEffort::Medium,
        ThinkingEffort::High => providers::ThinkingEffort::High,
    }
}

/// Maps the provider's thinking choice to the panel's choice.
pub fn panel_thinking(effort: providers::ThinkingEffort) -> ThinkingEffort {
    match effort {
        providers::ThinkingEffort::Default => ThinkingEffort::Default,
        providers::ThinkingEffort::Low => ThinkingEffort::Low,
        providers::ThinkingEffort::Medium => ThinkingEffort::Medium,
        providers::ThinkingEffort::High => ThinkingEffort::High,
    }
}

/// Maps the panel's mode to the app-core permission mode.
pub fn core_mode(mode: PermissionMode) -> AppMode {
    match mode {
        PermissionMode::ReadOnly => AppMode::ReadOnly,
        PermissionMode::Ask => AppMode::Ask,
        PermissionMode::Auto => AppMode::Auto,
        PermissionMode::Plan => AppMode::Plan,
        PermissionMode::Bypass => AppMode::Bypass,
    }
}

/// One readable line for a pre-run check finding: its kind, what it is, and where.
pub fn finding_line(finding: &RunFinding) -> String {
    let mut line = format!("{}: {}", finding.kind, finding.name);
    if !finding.location.trim().is_empty() {
        line.push_str(&format!(" (at {})", finding.location));
    }
    line
}

/// Builds the approval card for a pending request. Pre-run check findings go into the
/// argument list, so the user sees them before deciding.
pub fn approval_card(request: &PendingRequest, risk: RiskClass) -> ApprovalRequest {
    let mut arguments = Vec::new();
    for finding in request.findings.iter().take(MAX_FINDINGS_SHOWN) {
        arguments.push(("Pre-run check".to_owned(), finding_line(finding)));
    }
    if request.findings.len() > MAX_FINDINGS_SHOWN {
        arguments.push((
            "Pre-run check".to_owned(),
            format!(
                "{} more findings",
                request.findings.len() - MAX_FINDINGS_SHOWN
            ),
        ));
    }
    if let Some(note) = &request.note {
        arguments.push(("Note".to_owned(), note.clone()));
    }
    let diff = if request.changes_files {
        DiffContent::Text {
            before: request.before.clone(),
            after: request.after.clone(),
        }
    } else {
        DiffContent::None
    };
    ApprovalRequest {
        id: request.id.clone(),
        action: request.action.clone(),
        changes_files: request.changes_files,
        files: request.files.clone(),
        arguments,
        diff,
        risk,
        state: ApprovalState::Pending,
        incomplete_reason: None,
    }
}
