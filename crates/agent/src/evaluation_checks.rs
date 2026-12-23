//! Checks that read completed run results through agent actions.

use std::fmt;

use providers::ToolCall;
use serde::de::{MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use crate::{CheckDefinition, CheckReport, Tools};

#[cfg(test)]
mod tests;

/// Largest result file a named-value check will read, in bytes. A larger file
/// fails the check, so no part of a report is judged alone.
const MAX_CHECK_READ_BYTES: u64 = 8 * 1024 * 1024;
/// Bytes asked for in each page of a result read: the action's own maximum.
const CHECK_PAGE_BYTES: usize = 256 * 1024;

/// Runs one check. `run_id` is the run the harness saw the agent start, if any.
pub(crate) async fn run_check(
    check: &CheckDefinition,
    tools: &dyn Tools,
    run_id: Option<&str>,
) -> CheckReport {
    let (name, result) = match check {
        CheckDefinition::RunCompleted => {
            ("run-completed", check_run_completed(tools, run_id).await)
        }
        CheckDefinition::EverySolverConverged => {
            ("every-solver-converged", check_solvers(tools, run_id).await)
        }
        CheckDefinition::NamedValueWithinTolerance { .. } => (
            "named-value-within-tolerance",
            check_named_value(check, tools, run_id).await,
        ),
    };
    match result {
        Ok(()) => CheckReport {
            check: name.to_string(),
            passed: true,
            failure: None,
        },
        Err(message) => CheckReport {
            check: name.to_string(),
            passed: false,
            failure: Some(message),
        },
    }
}

async fn check_run_completed(tools: &dyn Tools, run_id: Option<&str>) -> Result<(), String> {
    let record = read_status(tools, run_id).await?;
    if record["state"] == "ended" && record["outcome"] == "completed" {
        Ok(())
    } else {
        Err(format!("run did not complete: {record}"))
    }
}

/// A run with no solver results does not pass: an empty list would otherwise
/// satisfy "every solver converged" without any solver having run.
async fn check_solvers(tools: &dyn Tools, run_id: Option<&str>) -> Result<(), String> {
    let record = read_status(tools, run_id).await?;
    if record["solver_results_dropped"].as_u64().unwrap_or(0) > 0 {
        return Err(
            "some solver results were not kept, so convergence cannot be checked".to_string(),
        );
    }
    let Some(results) = record["solver_results"].as_array() else {
        return Err("run status had no solver results".to_string());
    };
    if results.is_empty() {
        return Err("run status had no solver results".to_string());
    }
    if results.iter().all(|result| result["status"] == "converged") {
        Ok(())
    } else {
        Err(format!("a solver did not converge: {results:?}"))
    }
}

async fn check_named_value(
    check: &CheckDefinition,
    tools: &dyn Tools,
    run_id: Option<&str>,
) -> Result<(), String> {
    let CheckDefinition::NamedValueWithinTolerance {
        output_path,
        name,
        expected,
        tolerance,
    } = check
    else {
        return Err("wrong check type".to_string());
    };
    let run_id = run_id.ok_or_else(|| "the agent did not start a run".to_string())?;
    let text = read_whole_result(tools, run_id, output_path).await?;
    let actual = match find_named_values(&text, name).as_slice() {
        [] => {
            return Err(format!(
                "named value '{name}' was not found in {output_path}"
            ));
        }
        [Some(single)] => *single,
        [None] => {
            return Err(format!(
                "named value '{name}' in {output_path} is not a number"
            ));
        }
        many => {
            return Err(format!(
                "named value '{name}' appears {} times in {output_path}, so it is not clear which one counts",
                many.len()
            ));
        }
    };
    let difference = (actual - expected).abs();
    if difference <= *tolerance {
        Ok(())
    } else {
        Err(format!(
            "{name} was {actual}, expected {expected} plus or minus {tolerance}"
        ))
    }
}

/// Reads every page of a result file, in order, and joins them. Each page must
/// come from a completed run. A file over `MAX_CHECK_READ_BYTES` is refused
/// before any of it is judged.
async fn read_whole_result(tools: &dyn Tools, run_id: &str, path: &str) -> Result<String, String> {
    let mut text = String::new();
    let mut offset: u64 = 0;
    loop {
        let page = call_action(
            tools,
            "results_read",
            json!({"run_id": run_id, "path": path, "offset": offset, "limit": CHECK_PAGE_BYTES}),
            "results.read",
        )
        .await?;
        if page["live"] == true || page["outcome"] != "completed" {
            return Err(format!("result is not from a completed run: {page}"));
        }
        let size = page["size_bytes"]
            .as_u64()
            .ok_or_else(|| "results.read returned no size".to_string())?;
        if size > MAX_CHECK_READ_BYTES {
            return Err(format!(
                "{path} is {size} bytes, more than the {MAX_CHECK_READ_BYTES} the check can read"
            ));
        }
        let piece = page["text"]
            .as_str()
            .ok_or_else(|| "results.read returned no text".to_string())?;
        text.push_str(piece);
        let more = page["truncated"]
            .as_bool()
            .ok_or_else(|| "results.read returned no truncated flag".to_string())?;
        if !more {
            return Ok(text);
        }
        offset = page["next_offset"]
            .as_u64()
            .filter(|next| *next > offset)
            .ok_or_else(|| {
                format!("results.read reported more of {path} without a later offset")
            })?;
    }
}

async fn read_status(tools: &dyn Tools, run_id: Option<&str>) -> Result<Value, String> {
    let run_id = run_id.ok_or_else(|| "the agent did not start a run".to_string())?;
    let output = call_action(tools, "run_status", json!({"run_id": run_id}), "run.status").await?;
    if output["action"] != "run_status" {
        return Err(format!("unexpected run.status output: {output}"));
    }
    Ok(output["record"].clone())
}

async fn call_action(
    tools: &dyn Tools,
    name: &str,
    arguments: Value,
    action: &str,
) -> Result<Value, String> {
    let call = ToolCall {
        id: format!("eval-{name}"),
        name: name.to_string(),
        arguments,
    };
    let text = tools.call(&call).await.map_err(|error| error.message)?;
    serde_json::from_str(&text).map_err(|error| format!("{action} returned invalid JSON: {error}"))
}

/// Every line or key that carries the name, in order. Each entry is the value
/// as a number, or `None` when the value is not a number. The text is read as
/// JSON when it parses, and as `name = value` or `name: value` lines otherwise.
fn find_named_values(text: &str, name: &str) -> Vec<Option<f64>> {
    if let Ok(node) = serde_json::from_str::<JsonNode>(text) {
        let mut found = Vec::new();
        collect_json_values(&node, name, &mut found);
        return found;
    }
    text.lines()
        .filter_map(|line| line_value(line, name))
        .collect()
}

/// `None` when the line does not carry the name. `Some(None)` when it does but
/// the value is not a number.
fn line_value(line: &str, name: &str) -> Option<Option<f64>> {
    let rest = line.trim().strip_prefix(name)?.trim_start();
    let rest = rest
        .strip_prefix('=')
        .or_else(|| rest.strip_prefix(':'))?
        .trim_start();
    Some(
        rest.split_whitespace()
            .next()
            .and_then(|token| token.trim_end_matches(',').parse().ok()),
    )
}

/// A JSON value that keeps every key of an object, repeats included.
/// `serde_json::Value` keeps only the last of two equal keys, so it would hide
/// a repeated name.
enum JsonNode {
    Number(f64),
    Other,
    Object(Vec<(String, JsonNode)>),
    Array(Vec<JsonNode>),
}

impl<'de> Deserialize<'de> for JsonNode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(JsonNodeVisitor)
    }
}

struct JsonNodeVisitor;

impl<'de> Visitor<'de> for JsonNodeVisitor {
    type Value = JsonNode;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a JSON value")
    }

    fn visit_f64<E>(self, value: f64) -> Result<JsonNode, E> {
        Ok(JsonNode::Number(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<JsonNode, E> {
        Ok(JsonNode::Number(value as f64))
    }

    fn visit_u64<E>(self, value: u64) -> Result<JsonNode, E> {
        Ok(JsonNode::Number(value as f64))
    }

    fn visit_bool<E>(self, _: bool) -> Result<JsonNode, E> {
        Ok(JsonNode::Other)
    }

    fn visit_str<E>(self, _: &str) -> Result<JsonNode, E> {
        Ok(JsonNode::Other)
    }

    fn visit_unit<E>(self) -> Result<JsonNode, E> {
        Ok(JsonNode::Other)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<JsonNode, A::Error> {
        let mut items = Vec::new();
        while let Some(item) = seq.next_element::<JsonNode>()? {
            items.push(item);
        }
        Ok(JsonNode::Array(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<JsonNode, A::Error> {
        let mut entries = Vec::new();
        while let Some((key, value)) = map.next_entry::<String, JsonNode>()? {
            entries.push((key, value));
        }
        Ok(JsonNode::Object(entries))
    }
}

fn collect_json_values(node: &JsonNode, name: &str, found: &mut Vec<Option<f64>>) {
    match node {
        JsonNode::Object(entries) => {
            for (key, item) in entries {
                if key == name {
                    found.push(match item {
                        JsonNode::Number(number) => Some(*number),
                        _ => None,
                    });
                }
                collect_json_values(item, name, found);
            }
        }
        JsonNode::Array(items) => {
            for item in items {
                collect_json_values(item, name, found);
            }
        }
        JsonNode::Number(_) | JsonNode::Other => {}
    }
}
