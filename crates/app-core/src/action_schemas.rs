//! JSON Schemas for the mission and script actions.

use serde_json::{Value, json};

use crate::action_types::MAX_READ_LINES;

pub(crate) fn mission_new_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "path": { "type": "string", "description": "Workspace-relative path ending in .script or .gmf." },
            "content": { "type": "string", "description": "Optional initial script text." }
        },
        "required": ["path"],
        "additionalProperties": false
    })
}

pub(crate) fn mission_open_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "path": { "type": "string", "description": "Workspace-relative path ending in .script or .gmf." }
        },
        "required": ["path"],
        "additionalProperties": false
    })
}

pub(crate) fn script_read_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "path": { "type": "string", "description": "Workspace-relative path ending in .script or .gmf." },
            "first_line": { "type": "integer", "minimum": 1, "description": "1-based first line to read." },
            "line_count": { "type": "integer", "minimum": 0, "maximum": MAX_READ_LINES, "description": "Maximum lines to return (at most 2000)." }
        },
        "required": ["path"],
        "additionalProperties": false
    })
}

pub(crate) fn script_edit_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "path": { "type": "string", "description": "Workspace-relative path ending in .script or .gmf." },
            "old_text": { "type": "string", "description": "Exact text to replace. Must appear once." },
            "new_text": { "type": "string", "description": "Replacement text." }
        },
        "required": ["path", "old_text", "new_text"],
        "additionalProperties": false
    })
}

pub(crate) fn script_search_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "query": { "type": "string", "description": "Plain text to find in mission files." }
        },
        "required": ["query"],
        "additionalProperties": false
    })
}
