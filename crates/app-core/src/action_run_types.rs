//! Argument types and JSON Schemas for the run actions.

use serde::Deserialize;
use serde_json::{Value, json};

/// Arguments of `run.start`: the mission to run, relative to the workspace.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunStartArgs {
    pub path: String,
}

/// Arguments of `run.stop`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunStopArgs {
    pub run_id: String,
}

/// Arguments of `run.pause` and `run.resume`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunControlArgs {
    pub run_id: String,
}

pub(crate) fn run_control_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "run_id": { "type": "string", "description": "Id of a live run, as returned by run.start." }
        },
        "required": ["run_id"],
        "additionalProperties": false
    })
}

/// Arguments of `run.status`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunStatusArgs {
    pub run_id: String,
}

pub(crate) fn run_start_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "path": { "type": "string", "description": "Workspace-relative mission path ending in .script or .gmf." }
        },
        "required": ["path"],
        "additionalProperties": false
    })
}

pub(crate) fn run_stop_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "run_id": { "type": "string", "description": "Id of a live run, as returned by run.start." }
        },
        "required": ["run_id"],
        "additionalProperties": false
    })
}

pub(crate) fn run_status_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "run_id": { "type": "string", "description": "Id of a run, as returned by run.start." }
        },
        "required": ["run_id"],
        "additionalProperties": false
    })
}
