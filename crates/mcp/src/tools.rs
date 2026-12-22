//! MCP tool definitions, built from the action registry.

use app_core::actions::{ActionSpec, list_actions};
use rmcp::model::Tool;
use serde_json::{Map, Value};

/// One MCP tool per registered action. The MCP name is the action's
/// `tool_name` (`group_verb`), because MCP tool names cannot hold a dot.
pub fn tool_list() -> Vec<Tool> {
    list_actions().into_iter().map(tool_for).collect()
}

/// The `group.verb` action name for an MCP tool name, or `None` for a name
/// that is not registered.
pub fn action_name(tool_name: &str) -> Option<&'static str> {
    list_actions()
        .into_iter()
        .find(|spec| spec.tool_name == tool_name)
        .map(|spec| spec.name)
}

fn tool_for(spec: ActionSpec) -> Tool {
    Tool::new(
        spec.tool_name,
        spec.description,
        schema_object(spec.input_schema),
    )
}

/// The schema as the JSON object MCP needs. Every registered schema is an
/// object, so the fallback is never used.
fn schema_object(schema: Value) -> Map<String, Value> {
    match schema {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}
