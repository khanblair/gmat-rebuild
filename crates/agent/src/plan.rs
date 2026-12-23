//! The `propose_plan` tool: the agent gives its plan in plan mode and the turn ends.
//!
//! The plan is text for the user. It is not an action and grants nothing. The app stores it,
//! and only the user's click on "Approve" moves the session to `ask`. The tool never reaches
//! the MCP clients.

use providers::ToolDef;
use serde_json::{Value, json};

use crate::ToolError;

/// Name of the agent tool. It is listed with the app's action tools, never over MCP.
pub const PROPOSE_PLAN_TOOL: &str = "propose_plan";
/// Largest plan argument, in bytes. The app also limits the text in characters.
pub const MAX_PLAN_ARG_BYTES: usize = 32 * 1024;
/// Tool result after a plan is stored. It tells the model to stop.
pub const PLAN_SENT_TEXT: &str = "The plan is with the user. Do not carry it out until the user \
    approves it. Stop here and give no further tool calls.";

/// The tool definition the model sees.
pub fn plan_definition() -> ToolDef {
    ToolDef {
        name: PROPOSE_PLAN_TOOL.to_string(),
        description: "In plan mode, give the user your plan and end your turn. Describe the \
            steps in plain words. Changes wait until the user approves the plan. Calling this \
            does not approve anything."
            .to_string(),
        schema: json!({
            "type": "object",
            "properties": {
                "plan": {
                    "type": "string",
                    "description": "The plan: the steps you would take, in plain words."
                }
            },
            "required": ["plan"]
        }),
    }
}

/// Checks the arguments of a `propose_plan` call and returns the plan text.
pub fn parse_plan(arguments: &Value) -> Result<String, ToolError> {
    let text = arguments
        .get("plan")
        .and_then(Value::as_str)
        .ok_or_else(|| ToolError::new("plan must be text"))?;
    if text.len() > MAX_PLAN_ARG_BYTES {
        return Err(ToolError::new("the plan is too long"));
    }
    Ok(text.to_string())
}
