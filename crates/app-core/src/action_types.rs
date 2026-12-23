//! Action registry definitions, typed arguments, results and errors.

use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

use crate::action_resource::RESOURCE_ACTIONS;
use crate::action_resource_types::{
    ResourceAddArgs, ResourceGetArgs, ResourceGetOutput, ResourceListArgs, ResourceListOutput,
    ResourceRemoveArgs, ResourceRenameArgs, ResourceSetArgs,
};
use crate::action_results_types::{
    ResultsListArgs, ResultsListOutput, ResultsProgressArgs, ResultsProgressOutput,
    ResultsReadArgs, ResultsReadOutput, RunListArgs, RunListOutput, results_list_schema,
    results_progress_schema, results_read_schema, run_list_schema,
};
use crate::action_run_types::{
    RunStartArgs, RunStatusArgs, RunStopArgs, run_start_schema, run_status_schema, run_stop_schema,
};
use crate::action_schemas::{
    mission_new_schema, mission_open_schema, script_edit_schema, script_read_schema,
    script_search_schema,
};
use crate::audit::AuditError;
use crate::permissions::{Decision, PermissionError, RiskClass};
use crate::run_registry::RunRegistryError;
use crate::runs::RunRecord;
use crate::safe_file::SafeFileError;
use crate::undo::UndoError;

/// Maximum allowed size of a mission script file (2 MiB).
pub const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
/// Maximum number of lines returned by one `script.read` call.
pub const MAX_READ_LINES: usize = 2000;
/// Maximum number of matches returned by one `script.search` call.
pub const MAX_SEARCH_MATCHES: usize = 200;
/// Most pending requests kept at once; a new request beyond this is refused.
pub const MAX_PENDING_REQUESTS: usize = 16;
/// Largest serialized argument object accepted for one action call (5 MiB).
pub const MAX_ARG_BYTES: usize = 5 * 1024 * 1024;
/// Longest unknown action name written to the audit log, in characters.
pub const MAX_AUDIT_NAME_CHARS: usize = 64;
/// Longest matching line returned by `script.search`, in characters.
pub const MAX_SEARCH_LINE_CHARS: usize = 400;
/// Most files one `script.search` call reads.
pub const MAX_SEARCH_FILES: usize = 2000;
/// Most bytes one `script.search` call reads (32 MiB).
pub const MAX_SEARCH_BYTES: u64 = 32 * 1024 * 1024;
/// Workspace folder reserved for app state and run records.
pub const RESERVED_DIR: &str = ".gmat-rebuild";
/// Default script written when `mission.new` omits `content`.
pub const MINIMAL_MISSION_SCRIPT: &str = "Create Spacecraft Sat;\nBeginMissionSequence;\n";

/// Identifier for one registered action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActionKind {
    MissionNew,
    MissionOpen,
    ScriptRead,
    ScriptEdit,
    ScriptSearch,
    RunStart,
    RunStop,
    RunStatus,
    RunList,
    ResultsList,
    ResultsRead,
    ResultsProgress,
    ResourceList,
    ResourceGet,
    ResourceAdd,
    ResourceSet,
    ResourceRename,
    ResourceRemove,
}

/// Static table entry describing one action.
pub struct ActionDef {
    pub kind: ActionKind,
    pub name: &'static str,
    pub tool_name: &'static str,
    pub description: &'static str,
    pub risk: RiskClass,
    pub(crate) schema_fn: fn() -> Value,
}

impl ActionDef {
    pub fn to_spec(&self) -> ActionSpec {
        ActionSpec {
            name: self.name,
            tool_name: self.tool_name,
            description: self.description,
            risk: self.risk,
            input_schema: (self.schema_fn)(),
        }
    }
}

/// Public description of an action, used to build agent and MCP tools.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActionSpec {
    pub name: &'static str,
    pub tool_name: &'static str,
    pub description: &'static str,
    pub risk: RiskClass,
    pub input_schema: Value,
}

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
];

/// Every registered action: the table above, then the resource actions.
fn all_actions() -> impl Iterator<Item = &'static ActionDef> {
    ACTIONS.iter().chain(RESOURCE_ACTIONS.iter())
}

/// Returns all registered actions with their JSON Schemas.
pub fn list_actions() -> Vec<ActionSpec> {
    all_actions().map(ActionDef::to_spec).collect()
}

/// Looks up an action by its `group.verb` name or its `group_verb` tool name.
pub fn find_action(name_or_tool: &str) -> Option<&'static ActionDef> {
    all_actions().find(|def| def.name == name_or_tool || def.tool_name == name_or_tool)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MissionNewArgs {
    pub path: String,
    #[serde(default)]
    pub content: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MissionOpenArgs {
    pub path: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptReadArgs {
    pub path: String,
    #[serde(default)]
    pub first_line: Option<usize>,
    #[serde(default)]
    pub line_count: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptEditArgs {
    pub path: String,
    pub old_text: String,
    pub new_text: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptSearchArgs {
    pub query: String,
}

/// Parsed, typed arguments for one registered action.
#[derive(Debug)]
pub(crate) enum ParsedArgs {
    MissionNew(MissionNewArgs),
    MissionOpen(MissionOpenArgs),
    ScriptRead(ScriptReadArgs),
    ScriptEdit(ScriptEditArgs),
    ScriptSearch(ScriptSearchArgs),
    RunStart(RunStartArgs),
    RunStop(RunStopArgs),
    RunStatus(RunStatusArgs),
    RunList(RunListArgs),
    ResultsList(ResultsListArgs),
    ResultsRead(ResultsReadArgs),
    ResultsProgress(ResultsProgressArgs),
    ResourceList(ResourceListArgs),
    ResourceGet(ResourceGetArgs),
    ResourceAdd(ResourceAddArgs),
    ResourceSet(ResourceSetArgs),
    ResourceRename(ResourceRenameArgs),
    ResourceRemove(ResourceRemoveArgs),
}

impl ParsedArgs {
    /// The workspace path of the call, if it has one. A results path is
    /// relative to a run's output folder, so it is not one.
    pub(crate) fn path(&self) -> Option<&str> {
        match self {
            Self::MissionNew(a) => Some(&a.path),
            Self::MissionOpen(a) => Some(&a.path),
            Self::ScriptRead(a) => Some(&a.path),
            Self::ScriptEdit(a) => Some(&a.path),
            Self::RunStart(a) => Some(&a.path),
            Self::ResourceList(a) => Some(&a.path),
            Self::ResourceGet(a) => Some(&a.path),
            Self::ResourceAdd(a) => Some(&a.path),
            Self::ResourceSet(a) => Some(&a.path),
            Self::ResourceRename(a) => Some(&a.path),
            Self::ResourceRemove(a) => Some(&a.path),
            Self::ScriptSearch(_)
            | Self::RunStop(_)
            | Self::RunStatus(_)
            | Self::RunList(_)
            | Self::ResultsList(_)
            | Self::ResultsRead(_)
            | Self::ResultsProgress(_) => None,
        }
    }
}

/// Single line match returned by `script.search`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchMatch {
    pub path: String,
    pub line: usize,
    pub text: String,
    /// True when `text` was cut to `MAX_SEARCH_LINE_CHARS` characters.
    #[serde(default)]
    pub text_cut: bool,
}

/// Typed result produced by a completed action.
///
/// Not `Eq`: `RunRecord` derives only `PartialEq`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ActionOutput {
    MissionNew {
        path: String,
        line_count: usize,
        digest: String,
    },
    MissionOpen {
        path: String,
        line_count: usize,
        digest: String,
    },
    ScriptRead {
        path: String,
        text: String,
        first_line: usize,
        line_count: usize,
        total_lines: usize,
        truncated: bool,
        digest: String,
    },
    ScriptEdit {
        path: String,
        before_digest: String,
        after_digest: String,
        line_count: usize,
    },
    ScriptSearch {
        matches: Vec<SearchMatch>,
        truncated: bool,
    },
    RunStart {
        run_id: String,
    },
    RunStop {
        run_id: String,
    },
    RunStatus {
        record: Box<RunRecord>,
        live: bool,
        follow_error: Option<String>,
    },
    RunList(RunListOutput),
    ResultsList(ResultsListOutput),
    ResultsRead(ResultsReadOutput),
    ResultsProgress(ResultsProgressOutput),
    ResourceList(ResourceListOutput),
    ResourceGet(ResourceGetOutput),
}

/// Request returned to the caller when an action needs user approval.
///
/// `before` and `after` are empty unless the request writes a file. For a run
/// start, `files` lists the mission and its includes, and `findings` lists why
/// the run is not `edit` (empty when it is). `note` says what the approval
/// does not cover.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingRequest {
    pub id: String,
    pub action: String,
    /// The risk class the permission check used for this request. For a run start it is the
    /// class after the pre-run check (`edit` only for a clean check).
    pub risk: RiskClass,
    pub path: String,
    pub before: String,
    pub after: String,
    /// True when approving this request changes a file in the workspace.
    pub changes_files: bool,
    pub files: Vec<String>,
    /// Pre-run check findings that made a run start `external`, capped in number and length.
    #[serde(default)]
    pub findings: Vec<crate::run_check::RunFinding>,
    pub note: Option<String>,
}

/// Agent-facing view of a pending request. It carries no file text; the app
/// reads the texts through `ActionSession::pending_requests`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingSummary {
    pub id: String,
    pub action: String,
    pub path: String,
}

/// Outcome of calling an action through an agent or MCP handle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum CallOutcome {
    Completed { output: ActionOutput },
    Pending { request: PendingSummary },
}

/// Errors returned by the action layer.
#[derive(Debug, Error)]
pub enum ActionError {
    #[error("unknown action: {name}")]
    UnknownAction { name: String },
    #[error("invalid arguments for {action}: {message}")]
    InvalidArguments { action: String, message: String },
    #[error("invalid path {path}: {reason}")]
    InvalidPath { path: String, reason: &'static str },
    #[error("path is outside the workspace: {path}")]
    OutsideWorkspace { path: String },
    #[error("path is inside reserved folder {RESERVED_DIR}: {path}")]
    ReservedPath { path: String },
    #[error("unsupported file extension (only .script and .gmf are allowed): {path}")]
    UnsupportedExtension { path: String },
    #[error("file exceeds maximum size of {max_bytes} bytes ({size_bytes} bytes): {path}")]
    FileTooLarge {
        path: String,
        size_bytes: u64,
        max_bytes: u64,
    },
    #[error("path is not a regular file: {path}")]
    NotAFile { path: String },
    #[error("mission file already exists: {path}")]
    FileExists { path: String },
    #[error("mission file not found: {path}")]
    FileNotFound { path: String },
    #[error("file is not valid UTF-8: {path}")]
    InvalidUtf8 { path: String },
    #[error("edit text was not found in {path}")]
    EditTextNotFound { path: String },
    #[error("edit text must occur exactly once in {path} (found {count})")]
    EditTextNotUnique { path: String, count: usize },
    #[error("action {action} refused by permission policy")]
    PermissionRefused { action: String },
    #[error(transparent)]
    SessionAllowanceDenied(#[from] PermissionError),
    #[error("unknown or already used pending request: {id}")]
    UnknownPendingRequest { id: String },
    #[error("approval arguments do not match pending request {id}")]
    ApprovalArgumentMismatch { id: String },
    #[error("approval for pending request {id} was not granted ({decision:?})")]
    ApprovalNotAllowed { id: String, decision: Decision },
    #[error("file changed after the approval preview was shown: {path}")]
    FileChanged { path: String },
    #[error("workspace folder is too broad (the home folder, a parent of it, or /): {path}")]
    WorkspaceTooBroad { path: String },
    #[error("too many pending requests (limit {limit}); approve or reject one first")]
    TooManyPending { limit: usize },
    #[error("action arguments exceed {limit} bytes")]
    ArgumentsTooLarge { limit: usize },
    #[error("action session lock is poisoned")]
    LockPoisoned,
    #[error(transparent)]
    Audit(#[from] AuditError),
    #[error(transparent)]
    Undo(#[from] UndoError),
    #[error(transparent)]
    SafeFile(#[from] SafeFileError),
    #[error("action I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    /// Boxed because a run error can hold an `ActionError` (through `RunStoreError`).
    #[error(transparent)]
    Run(Box<RunRegistryError>),
}

impl From<RunRegistryError> for ActionError {
    fn from(error: RunRegistryError) -> Self {
        Self::Run(Box::new(error))
    }
}
