//! Argument types, JSON Schemas and output types for `run.list`, `results.list`
//! and `results.read`.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::run_progress::SolverProgressSummary;
use crate::runs::{RunOutcome, RunState};
use crate::safe_file::ListedFile;

/// Runs `run.list` returns when `limit` is omitted.
pub const DEFAULT_RUN_LIST: usize = 50;
/// Most runs one `run.list` call returns.
pub const MAX_RUN_LIST: usize = 200;
/// Bytes `results.read` returns when `limit` is omitted (64 KiB).
pub const DEFAULT_RESULT_READ: usize = 64 * 1024;
/// Most bytes one `results.read` call returns (256 KiB).
pub const MAX_RESULT_READ: usize = 256 * 1024;

/// Arguments of `run.list`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunListArgs {
    #[serde(default)]
    pub limit: Option<usize>,
}

/// Arguments of `results.list`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultsListArgs {
    pub run_id: String,
}

/// Arguments of `results.read`. `path` is relative to the run's `output/` folder.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultsReadArgs {
    pub run_id: String,
    pub path: String,
    #[serde(default)]
    pub offset: Option<u64>,
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultsProgressArgs {
    pub run_id: String,
    #[serde(default)]
    pub offset: Option<u64>,
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResultsProgressOutput {
    pub run_id: String,
    pub outcome: Option<RunOutcome>,
    pub live: bool,
    pub text: String,
    pub size_bytes: u64,
    pub offset: u64,
    pub next_offset: Option<u64>,
    pub truncated: bool,
}

/// One run in a `run.list` answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunSummary {
    pub id: String,
    pub mission: String,
    pub state: RunState,
    pub outcome: Option<RunOutcome>,
    pub started: String,
    pub ended: Option<String>,
    pub live: bool,
    pub solver_progress: Vec<SolverProgressSummary>,
}

/// Output of `run.list`, newest run first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunListOutput {
    pub runs: Vec<RunSummary>,
    /// True when more runs exist than `limit` allowed.
    pub truncated: bool,
}

/// Output of `results.list`. `outcome` and `live` come from the run, so a run
/// that is still going or did not converge is never read as a success.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResultsListOutput {
    pub run_id: String,
    pub outcome: Option<RunOutcome>,
    pub live: bool,
    pub files: Vec<ListedFile>,
    pub truncated: bool,
}

/// Output of `results.read`: one page of a file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResultsReadOutput {
    pub run_id: String,
    pub outcome: Option<RunOutcome>,
    pub live: bool,
    pub path: String,
    pub text: String,
    pub size_bytes: u64,
    /// Byte offset this page starts at.
    pub offset: u64,
    /// Offset of the next page, or `None` when this page reaches the end.
    pub next_offset: Option<u64>,
    pub truncated: bool,
    /// True when the page held bytes that are not valid UTF-8. Those bytes
    /// are shown as replacement characters.
    pub replaced_invalid_utf8: bool,
}

pub(crate) fn run_list_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "limit": { "type": "integer", "minimum": 1, "maximum": MAX_RUN_LIST, "description": "Most runs to return, newest first (default 50, at most 200)." }
        },
        "additionalProperties": false
    })
}

pub(crate) fn results_list_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "run_id": { "type": "string", "description": "Id of a run, as returned by run.start or run.list." }
        },
        "required": ["run_id"],
        "additionalProperties": false
    })
}

pub(crate) fn results_read_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "run_id": { "type": "string", "description": "Id of a run, as returned by run.start or run.list." },
            "path": { "type": "string", "description": "Path relative to the run's output folder, as results.list gives it." },
            "offset": { "type": "integer", "minimum": 0, "description": "Byte offset to start from (default 0)." },
            "limit": { "type": "integer", "minimum": 1, "maximum": MAX_RESULT_READ, "description": "Most bytes to return (default 65536, at most 262144)." }
        },
        "required": ["run_id", "path"],
        "additionalProperties": false
    })
}

pub(crate) fn results_progress_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "run_id": { "type": "string" },
            "offset": { "type": "integer", "minimum": 0 },
            "limit": { "type": "integer", "minimum": 1, "maximum": MAX_RESULT_READ }
        },
        "required": ["run_id"],
        "additionalProperties": false
    })
}
