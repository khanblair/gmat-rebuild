//! Shared UI parts assembled by `app-desktop` panels.

mod add_list;
mod agent_conversation_model;
mod agent_markdown;
mod agent_model;
#[cfg(test)]
mod agent_model_tests;
mod agent_panel;
mod agent_panel_empty;
mod agent_panel_header;
mod agent_panel_items;
mod agent_panel_notes;
mod agent_panel_question;
mod agent_panel_rows;
mod approval_card;
mod approval_kind;
mod approval_parts;
mod approval_view;
mod command_form_model;
mod command_panel;
mod command_summary_view;
mod composer;
mod diff_fold;
mod diff_row;
mod diff_view;
mod field_row;
mod help_model;
mod help_panel;
mod line_diff;
mod line_diff_search;
#[cfg(test)]
mod line_diff_tests;
mod lit_row;
mod menu_parts;
mod message_header;
mod message_list;
mod message_model;
mod message_rows;
mod mission_tree;
mod mission_tree_actions;
mod mission_tree_controls;
mod mission_tree_groups;
mod mission_tree_keys;
mod mission_tree_menu;
mod mission_tree_model;
#[cfg(test)]
mod mission_tree_model_tests;
mod mission_tree_rows;
mod mode_menu;
mod model_menu;
mod outline_row;
mod output_model;
mod output_plots;
mod output_rows;
mod output_time;
mod output_tree;
mod output_tree_view;
mod panel_header;
mod panel_placeholder;
mod permission_rule_list;
mod plan_card;
mod plan_model;
mod provider_settings;
mod provider_settings_model;
mod provider_settings_rows;
mod question_card;
mod question_model;
mod report_parser;
mod report_parts;
mod report_table;
mod report_viewer;
mod resource_elements;
mod resource_form_field;
mod resource_form_label;
mod resource_form_model;
mod resource_labels;
mod resource_layout;
mod resource_panel;
mod resource_sections;
mod resource_tree;
mod resource_tree_actions;
mod resource_tree_controls;
mod resource_tree_keys;
mod resource_tree_menu;
mod resource_tree_model;
#[cfg(test)]
mod resource_tree_model_tests;
mod resource_tree_rows;
mod resource_tree_view;
mod run_outcome_badge;
mod run_state;
mod run_toolbar;
mod safe_text;
mod script_editor;
mod script_editor_menu;
mod script_editor_model;
#[cfg(test)]
mod script_editor_model_tests;
mod script_syntax;
mod session_allowance_list;
mod session_allowance_model;
mod settings_permissions;
mod sparkline;
mod thinking_effort;
mod thinking_menu;
mod thinking_row;
mod tool_call_row;
mod tool_words;

mod run_record_parts;
mod run_record_view;
mod summary_body;
mod summary_values;

pub use add_list::{ADD_LIST_HEIGHT, ADD_LIST_MIN_HEIGHT};
pub use agent_conversation_model::{
    AgentConversationState, AgentTurnState, ConversationItem, ModeMenuEvent, PermissionMode,
    TurnEnd,
};
pub use agent_model::{
    AgentEntry, AgentPanelEvent, AgentPanelState, ApprovalCardEvent, ApprovalDecision,
    ApprovalRequest, ApprovalState, DiffContent, RiskClass, ToolCallItem, ToolCallRowEvent,
    ToolCallState, UndoOffer, UndoStatus,
};
pub use agent_panel::AgentPanel;
pub use agent_panel_header::{AGENT_CLOSE_DOCKED_TOOLTIP, AGENT_CLOSE_OVERLAY_TOOLTIP};
pub use agent_panel_rows::{AgentConversationRow, AgentEntryView};
pub use approval_card::ApprovalCard;
pub use command_form_model::{CommandField, CommandForm, CommandLayout};
pub use command_panel::{CommandPanel, CommandPanelEvent};
pub use command_summary_view::{
    CommandSummaryEvent, CommandSummaryState, CommandSummaryView, SummaryHeading,
};
pub use diff_fold::{FOLD_CONTEXT_LINES, ShownRow};
pub use diff_view::{
    APPROVAL_DIFF_ROWS, DIFF_WRAP_COLS, DiffView, WrappedDiffRow, wrap_diff_lines,
};
pub use field_row::{
    ERROR_LINE_CHARS, ERROR_LINE_PX, FIELD_ROW_PX, FieldRowProps, GROUP_ROW_PX, field_row,
    field_row_height, group_header,
};
pub use help_model::{HELP_HISTORY_LIMIT, HelpBlockView, HelpHitView, HelpPanelEvent, HelpView};
pub use help_panel::HelpPanel;
pub use line_diff::{
    DiffLine, DiffLineKind, LineDiff, MAX_DIFF_LINES, MAX_LCS_CELLS, compute_line_diff,
};
pub use message_header::RunGroup;
pub use message_list::MessageList;
pub use message_model::{
    EngineMessage, FlattenedMessages, MESSAGE_WRAP_COLS, MessageCounts, MessageFilter,
    MessageLevel, MessageListEvent, MessageListRow, MessageListState, MessageRun,
    flatten_message_rows, sorted_message_runs_newest_first, wrapped_line_count,
};
pub use mission_tree::MissionTree;
pub use mission_tree_actions::{
    CommandAction, CommandAppend, CommandDelete, CommandInsertAfter, CommandInsertBefore,
    CommandMoveDown, CommandMoveUp, CommandRename, CommandSummary,
};
pub use mission_tree_menu::{mission_append_button, mission_filter_button};
pub use mission_tree_model::{
    AddPlace, CommandNameError, MissionCommand, MissionRow, MissionTreeEvent, check_command_name,
    flatten_mission_rows,
};
pub use mission_tree_rows::command_label;
pub use mode_menu::ModeMenu;
pub use model_menu::{ModelMenu, ModelOffer};
pub use outline_row::{RowParts, outline_empty_line, outline_row_content, outline_row_frame};
pub use output_model::{
    OutputSelection, OutputTreeEvent, OutputTreeRow, OutputTreeState, RunOutcome, RunOutputFile,
    RunOutputFileKind, RunPlot, RunPlotKind, RunRecord, flatten_output_rows,
    flatten_output_rows_matching, sorted_runs_newest_first,
};
pub use output_tree::OutputTree;
pub use panel_header::panel_header;
pub use panel_placeholder::{PlaceholderAction, panel_placeholder, panel_placeholder_with_actions};
pub use permission_rule_list::{ChangeRule, PermissionRuleRow, render_permission_rules};
pub use plan_card::PlanCard;
pub use plan_model::{PlanCardEvent, PlanRequest, PlanStatus};
pub use provider_settings::ProviderSettings;
pub use provider_settings_model::{
    ProviderEntry, ProviderKind, ProviderSettingsEvent, ProviderSettingsState, ProviderStatus,
    SecretKey, base_url_warning, parse_base_url,
};
pub use provider_settings_rows::PROVIDER_ERROR_WRAP_COLS;
pub use question_card::QuestionCard;
pub use question_model::{
    MAX_OPTION_DESCRIPTION_BYTES, MAX_OPTION_LABEL_BYTES, MAX_QUESTION_BYTES, MAX_QUESTION_OPTIONS,
    MAX_TYPED_ANSWER_BYTES, MIN_QUESTION_OPTIONS, QuestionAnswer, QuestionCardEvent, QuestionError,
    QuestionOption, QuestionRequest, QuestionStatus, answer_from_input, clamp_bytes,
    escape_question, truncate_bytes,
};
pub use report_parser::{
    MAX_REPORT_BYTES, MAX_REPORT_ROWS, ParsedReport, ReportLimitReason, ReportTable,
    format_too_large_message, parse_report, split_report_columns,
};
pub use report_table::{ReportTableDelegate, ReportViewerState, column_width_px};
pub use report_viewer::ReportViewer;
pub use resource_elements::{ANOMALY_TYPES, state_type_names};
pub use resource_form_label::readable_label;
pub use resource_form_model::{
    Control, FieldChange, FieldGroup, FieldKind, FieldSpec, FormField, FormRow, FormStatus,
    ResourceForm,
};
pub use resource_layout::{OTHER_ELEMENTS_TITLE, OTHER_TITLE, SectionSpec, layout_for};
pub use resource_panel::{ResourcePanel, ResourcePanelEvent};
pub use resource_sections::{Section, plan_sections};
pub use resource_tree::ResourceTree;
pub use resource_tree_actions::{
    ResourceAdd, ResourceClone, ResourceCommand, ResourceDelete, ResourceRename,
};
pub use resource_tree_menu::resource_add_button;
pub use resource_tree_model::{
    NameError, ResourceGroup, ResourceItem, ResourceRow, ResourceTreeEvent, check_name,
    flatten_rows,
};
pub use resource_tree_rows::resource_group_glyph;
pub use run_outcome_badge::RunOutcomeBadge;
pub use run_record_view::{
    GoalStatus, RecordError, RecordFigure, RecordGoal, RecordSheet, RecordSolver, RecordState,
    RunRecordEvent, RunRecordView,
};
pub use run_state::{ButtonRule, RunControls, RunPhase, RunStatus, format_duration};
pub use run_toolbar::{
    RunStatusText, RunToolbarAction, RunToolbarFocus, render_run_controls, render_run_detail_strip,
    render_run_status,
};
pub use safe_text::{
    EscapedText, MAX_DIFF_BYTES, MAX_DIFF_LINE_BYTES, MAX_FIELD_BYTES, escape_layout_text,
    escape_str, escape_visible_text, is_control_or_direction_char, layout_rows, message_lines,
    one_line, wrap_text_columns,
};
pub use script_editor::{
    ScriptBarControl, ScriptCommand, ScriptComment, ScriptComplete, ScriptEditor,
    ScriptEditorEvent, ScriptFind, ScriptGoToLine, ScriptIndent, ScriptNextProblem, ScriptOutdent,
    ScriptSaveAndSync, command_for_key,
};
pub use script_editor_menu::bind_script_editor_keys;
pub use script_editor_model::{
    CompletionSource, DiagnosticList, DiagnosticSeverity, ScriptDiagnostic, ScriptSyncState,
    TextEdit, change_indent, find_next, line_offset, line_start, replace_all, toggle_comment,
};
pub use session_allowance_list::{RemoveAllowance, render_session_allowance_list};
pub use session_allowance_model::{
    SessionAllowanceRow, session_allowance_row, session_allowance_rows,
};
pub use settings_permissions::render_settings_permissions;
pub use sparkline::miss_sparkline;
pub use thinking_effort::ThinkingEffort;
pub use thinking_menu::{ThinkingMenu, ThinkingMenuEvent};
pub use thinking_row::{MAX_THINKING_CHARS, ThinkingRow, ThinkingRowEvent, push_thinking_text};
pub use tool_call_row::ToolCallRow;
