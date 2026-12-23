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

fn path_property() -> Value {
    json!({ "type": "string", "description": "Workspace-relative path ending in .script or .gmf." })
}

fn name_property(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

pub(crate) fn resource_list_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "path": path_property() },
        "required": ["path"],
        "additionalProperties": false
    })
}

pub(crate) fn resource_get_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "path": path_property(),
            "name": name_property("Name of the resource to read.")
        },
        "required": ["path", "name"],
        "additionalProperties": false
    })
}

pub(crate) fn resource_add_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "path": path_property(),
            "type_name": name_property("GMAT resource type, for example Spacecraft or ReportFile."),
            "name": name_property("New resource name. Must be unique in the mission."),
            "clone_from": name_property("Optional resource of the same type whose header fields are copied.")
        },
        "required": ["path", "type_name", "name"],
        "additionalProperties": false
    })
}

pub(crate) fn resource_set_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "path": path_property(),
            "name": name_property("Name of the resource."),
            "field": name_property("Field path, for example Element1 or Orbit.SMA."),
            "value": name_property("One statement value, on one line, with no ';' or '%' outside quotes.")
        },
        "required": ["path", "name", "field", "value"],
        "additionalProperties": false
    })
}

pub(crate) fn resource_rename_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "path": path_property(),
            "name": name_property("Current resource name."),
            "new_name": name_property("New resource name. Must be unique in the mission.")
        },
        "required": ["path", "name", "new_name"],
        "additionalProperties": false
    })
}

pub(crate) fn resource_remove_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "path": path_property(),
            "name": name_property("Name of the resource to remove.")
        },
        "required": ["path", "name"],
        "additionalProperties": false
    })
}
