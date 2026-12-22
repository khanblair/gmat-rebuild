//! Shared UI parts assembled by `app-desktop` panels.

mod agent_conversation_model;
mod agent_model;
mod agent_panel;
mod agent_panel_rows;
mod approval_card;
mod approval_parts;
mod diff_view;
mod line_diff;
#[cfg(test)]
mod line_diff_tests;
mod message_list;
mod message_model;
mod message_rows;
mod mode_menu;
mod output_model;
mod output_rows;
mod output_tree;
mod panel_header;
mod panel_placeholder;
mod provider_settings;
mod provider_settings_model;
mod provider_settings_rows;
mod report_parser;
mod report_table;
mod report_viewer;
mod run_outcome_badge;
mod run_state;
mod run_toolbar;
mod safe_text;
mod tool_call_row;

pub use agent_conversation_model::{
    AgentConversationState, AgentTurnState, ConversationItem, ModeMenuEvent, PermissionMode,
    TurnEnd,
};
pub use agent_model::{
    AgentEntry, AgentPanelEvent, AgentPanelState, ApprovalCardEvent, ApprovalDecision,
    ApprovalRequest, ApprovalState, DiffContent, RiskClass, ToolCallItem, ToolCallRowEvent,
    ToolCallState,
};
pub use agent_panel::AgentPanel;
pub use agent_panel_rows::{
    AGENT_CLOSE_DOCKED_TOOLTIP, AGENT_CLOSE_OVERLAY_TOOLTIP, AGENT_TEXT_WRAP_COLS,
    AgentConversationRow, AgentEntryView,
};
pub use approval_card::ApprovalCard;
pub use diff_view::{DIFF_WRAP_COLS, DiffView, WrappedDiffRow, wrap_diff_lines};
pub use line_diff::{
    DiffLine, DiffLineKind, LineDiff, MAX_DIFF_LINES, MAX_LCS_CELLS, compute_line_diff,
};
pub use message_list::MessageList;
pub use message_model::{
    EngineMessage, FlattenedMessages, MESSAGE_WRAP_COLS, MessageCounts, MessageFilter,
    MessageLevel, MessageListEvent, MessageListRow, MessageListState, MessageRun,
    flatten_message_rows, sorted_message_runs_newest_first, wrapped_line_count,
};
pub use mode_menu::ModeMenu;
pub use output_model::{
    OutputSelection, OutputTreeEvent, OutputTreeRow, OutputTreeState, RunOutcome, RunOutputFile,
    RunOutputFileKind, RunRecord, flatten_output_rows, sorted_runs_newest_first,
};
pub use output_tree::OutputTree;
pub use panel_header::panel_header;
pub use panel_placeholder::panel_placeholder;
pub use provider_settings::ProviderSettings;
pub use provider_settings_model::{
    ProviderEntry, ProviderKind, ProviderSettingsEvent, ProviderSettingsState, ProviderStatus,
    SecretKey, base_url_warning, parse_base_url,
};
pub use provider_settings_rows::PROVIDER_ERROR_WRAP_COLS;
pub use report_parser::{
    MAX_REPORT_BYTES, MAX_REPORT_ROWS, ParsedReport, ReportLimitReason, ReportTable,
    format_too_large_message, parse_report, split_report_columns,
};
pub use report_table::{ReportTableDelegate, ReportViewerState, column_width_px};
pub use report_viewer::ReportViewer;
pub use run_outcome_badge::RunOutcomeBadge;
pub use run_state::{ButtonRule, RunControls, RunPhase, RunStatus, format_duration};
pub use run_toolbar::{
    RunToolbarAction, RunToolbarFocus, render_run_controls, render_run_detail_strip,
    render_run_status,
};
pub use safe_text::{
    EscapedText, MAX_DIFF_BYTES, MAX_DIFF_LINE_BYTES, MAX_FIELD_BYTES, escape_str,
    escape_visible_text, is_control_or_direction_char, wrap_text_columns,
};
pub use tool_call_row::ToolCallRow;
