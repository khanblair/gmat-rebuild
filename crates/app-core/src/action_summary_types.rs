//! Argument, output and schema types for `results.command_summary`.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::action_results_types::MAX_RESULT_READ;
use crate::runs::RunOutcome;

/// Coordinate system used when the caller names none.
pub const DEFAULT_COORDINATE_SYSTEM: &str = "EarthMJ2000Eq";
/// Longest coordinate system name, in characters.
pub const MAX_COORDINATE_SYSTEM_CHARS: usize = 64;
/// Most summary text kept for one command, before JSON escaping.
pub const MAX_COMMAND_TEXT_BYTES: usize = 32 * 1024;
/// Most bytes kept of a command type name, before JSON escaping.
pub const MAX_COMMAND_TYPE_BYTES: usize = 64;
/// Upper bound on the JSON of one item. JSON escapes a control byte in six bytes, so the text
/// and type can grow six times, and the fixed fields add about 100 bytes:
/// 6 * 32 KiB + 6 * 64 + 100 is under 197 KiB.
pub const MAX_ITEM_JSON_BYTES: usize = 6 * (MAX_COMMAND_TEXT_BYTES + MAX_COMMAND_TYPE_BYTES) + 128;

/// Arguments of `results.command_summary`. `offset` is a position in the command list, and
/// `limit` is the most bytes of JSON one page holds (a page always holds one command).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandSummaryArgs {
    pub run_id: String,
    #[serde(default)]
    pub coordinate_system: Option<String>,
    #[serde(default)]
    pub offset: Option<usize>,
    #[serde(default)]
    pub limit: Option<usize>,
}

/// One command in a `results.command_summary` page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommandSummaryItem {
    /// Position in the mission sequence. The first command is 0.
    pub index: usize,
    #[serde(rename = "type")]
    pub command_type: String,
    /// GMAT's summary text for the command, in the requested coordinate system.
    pub summary: String,
    /// True when the host cut the text at its own cap.
    pub summary_truncated: bool,
    /// True when this action cut the summary text to `MAX_COMMAND_TEXT_BYTES` or the type name to
    /// `MAX_COMMAND_TYPE_BYTES`.
    pub text_cut: bool,
}

/// Output of `results.command_summary`: one page of a finished run's command summaries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommandSummaryOutput {
    pub run_id: String,
    pub outcome: Option<RunOutcome>,
    pub coordinate_system: String,
    /// Commands in the mission sequence, whether or not the host sent them all.
    pub command_count: usize,
    /// True when the host stopped sending commands at its cap.
    pub commands_truncated: bool,
    pub commands: Vec<CommandSummaryItem>,
    /// Position in the command list this page starts at.
    pub offset: usize,
    /// Position of the next page, or `None` when this page reaches the end.
    pub next_offset: Option<usize>,
    pub truncated: bool,
}

pub(crate) fn command_summary_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "run_id": { "type": "string", "description": "Id of a finished run, as returned by run.start or run.list." },
            "coordinate_system": { "type": "string", "description": "Coordinate system the run defined: a letter or underscore, then letters, digits or underscores, at most 64 characters (default EarthMJ2000Eq)." },
            "offset": { "type": "integer", "minimum": 0, "description": "Position in the command list to start from (default 0), as next_offset gives it." },
            "limit": { "type": "integer", "minimum": 1, "maximum": MAX_RESULT_READ, "description": "Most bytes of JSON to return (default 65536, at most 262144). A page always holds at least one command." }
        },
        "required": ["run_id"],
        "additionalProperties": false
    })
}
