//! The action table: one entry for each action that is not a resource or a sequence action.

use crate::action_help::help_search_schema;
use crate::action_results_types::{
    results_list_schema, results_progress_schema, results_read_schema, run_list_schema,
};
use crate::action_run_types::{
    run_control_schema, run_start_schema, run_status_schema, run_stop_schema,
};
use crate::action_schemas::{
    mission_new_schema, mission_open_schema, script_edit_schema, script_read_schema,
    script_search_schema,
};
use crate::action_summary_types::command_summary_schema;
use crate::action_types::{ActionDef, ActionKind};
use crate::actions::undo_action::edit_undo_schema;
use crate::permissions::RiskClass;

/// Single source of truth for every registered action.
pub(crate) const ACTIONS: &[ActionDef] = &[
    ActionDef {
        kind: ActionKind::MissionNew,
        name: "mission.new",
        tool_name: "mission_new",
        description: "Create a new mission script file in the workspace.",
        risk: RiskClass::Edit,
        schema_fn: mission_new_schema,
    },
    ActionDef {
        kind: ActionKind::MissionOpen,
        name: "mission.open",
        tool_name: "mission_open",
        description: "Check a mission file and return its path, line count and digest.",
        risk: RiskClass::Read,
        schema_fn: mission_open_schema,
    },
    ActionDef {
        kind: ActionKind::ScriptRead,
        name: "script.read",
        tool_name: "script_read",
        description: "Read up to 2000 lines from a mission script file.",
        risk: RiskClass::Read,
        schema_fn: script_read_schema,
    },
    ActionDef {
        kind: ActionKind::ScriptEdit,
        name: "script.edit",
        tool_name: "script_edit",
        description: "Replace one exact text match in a mission script file.",
        risk: RiskClass::Edit,
        schema_fn: script_edit_schema,
    },
    ActionDef {
        kind: ActionKind::ScriptSearch,
        name: "script.search",
        tool_name: "script_search",
        description: "Search mission files in the workspace for plain text.",
        risk: RiskClass::Read,
        schema_fn: script_search_schema,
    },
    ActionDef {
        kind: ActionKind::RunStart,
        name: "run.start",
        tool_name: "run_start",
        description: "Start a run of a mission file in the workspace. Needs approval.",
        risk: RiskClass::External,
        schema_fn: run_start_schema,
    },
    ActionDef {
        kind: ActionKind::RunStop,
        name: "run.stop",
        tool_name: "run_stop",
        description: "Stop a live run by its run id.",
        risk: RiskClass::Edit,
        schema_fn: run_stop_schema,
    },
    ActionDef {
        kind: ActionKind::RunPause,
        name: "run.pause",
        tool_name: "run_pause",
        description: "Pause a live run by its run id. The run pauses at its next plot frame or check.",
        risk: RiskClass::Edit,
        schema_fn: run_control_schema,
    },
    ActionDef {
        kind: ActionKind::RunResume,
        name: "run.resume",
        tool_name: "run_resume",
        description: "Resume a paused run by its run id.",
        risk: RiskClass::Edit,
        schema_fn: run_control_schema,
    },
    ActionDef {
        kind: ActionKind::RunStatus,
        name: "run.status",
        tool_name: "run_status",
        description: "Read the stored or live record of a run by its run id.",
        risk: RiskClass::Read,
        schema_fn: run_status_schema,
    },
    ActionDef {
        kind: ActionKind::RunList,
        name: "run.list",
        tool_name: "run_list",
        description: "List recent runs, newest first, with their state, outcome and live flag.",
        risk: RiskClass::Read,
        schema_fn: run_list_schema,
    },
    ActionDef {
        kind: ActionKind::ResultsList,
        name: "results.list",
        tool_name: "results_list",
        description: "List the files a run wrote to its output folder, with the run's outcome.",
        risk: RiskClass::Read,
        schema_fn: results_list_schema,
    },
    ActionDef {
        kind: ActionKind::ResultsRead,
        name: "results.read",
        tool_name: "results_read",
        description: "Read one page of a file from a run's output folder, with the run's outcome.",
        risk: RiskClass::Read,
        schema_fn: results_read_schema,
    },
    ActionDef {
        kind: ActionKind::ResultsProgress,
        name: "results.progress",
        tool_name: "results_progress",
        description: "Read one page of a run's solver progress JSON with its outcome.",
        risk: RiskClass::Read,
        schema_fn: results_progress_schema,
    },
    ActionDef {
        kind: ActionKind::ResultsCommandSummary,
        name: "results.command_summary",
        tool_name: "results_command_summary",
        description: "Read one page of the spacecraft state after each command of a finished run, in one coordinate system, with the run's outcome.",
        risk: RiskClass::Read,
        schema_fn: command_summary_schema,
    },
    ActionDef {
        kind: ActionKind::HelpSearch,
        name: "help.search",
        tool_name: "help_search",
        description: "Search GMAT's help pages for words (up to 20 hits), or read one help page by its file name (up to 2000 lines).",
        risk: RiskClass::Read,
        schema_fn: help_search_schema,
    },
    ActionDef {
        kind: ActionKind::EditUndo,
        name: "edit.undo",
        tool_name: "edit_undo",
        description: "Undo the newest file edit, named by its path and after-digest. Refused when a newer edit exists or the file changed since.",
        risk: RiskClass::Edit,
        schema_fn: edit_undo_schema,
    },
];
