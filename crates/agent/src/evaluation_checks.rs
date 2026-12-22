//! Checks that read completed run results through agent actions.

use providers::ToolCall;
use serde_json::{Value, json};

use crate::{CheckDefinition, CheckReport, Tools};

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
    let output = call_action(
        tools,
        "results_read",
        json!({"run_id": run_id, "path": output_path}),
        "results.read",
    )
    .await?;
    if output["live"] == true || output["outcome"] != "completed" {
        return Err(format!("result is not from a completed run: {output}"));
    }
    let text = output["text"]
        .as_str()
        .ok_or_else(|| "results.read returned no text".to_string())?;
    let actual = find_named_value(text, name)
        .ok_or_else(|| format!("named value '{name}' was not found in {output_path}"))?;
    let difference = (actual - expected).abs();
    if difference <= *tolerance {
        Ok(())
    } else {
        Err(format!(
            "{name} was {actual}, expected {expected} plus or minus {tolerance}"
        ))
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

fn find_named_value(text: &str, name: &str) -> Option<f64> {
    if let Ok(value) = serde_json::from_str::<Value>(text)
        && let Some(number) = find_json_number(&value, name)
    {
        return Some(number);
    }
    text.lines().find_map(|line| {
        let line = line.trim();
        let rest = line.strip_prefix(name)?.trim_start();
        let rest = rest
            .strip_prefix('=')
            .or_else(|| rest.strip_prefix(':'))?
            .trim_start();
        rest.split_whitespace()
            .next()?
            .trim_end_matches(',')
            .parse()
            .ok()
    })
}

fn find_json_number(value: &Value, name: &str) -> Option<f64> {
    match value {
        Value::Object(map) => map.iter().find_map(|(key, value)| {
            if key == name {
                value.as_f64().or_else(|| find_json_number(value, name))
            } else {
                find_json_number(value, name)
            }
        }),
        Value::Array(values) => values
            .iter()
            .find_map(|value| find_json_number(value, name)),
        _ => None,
    }
}
