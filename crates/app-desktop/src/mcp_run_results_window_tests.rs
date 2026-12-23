//! Window test for an MCP client that reads a run's results after the run ends: the run list,
//! the run status, the results list, a report's text and the solver progress. The run is
//! approved on its card in ask mode, and the report is a real file in the run's output folder.

use std::fs;
use std::path::Path;

use app_core::actions::RESERVED_DIR;
use gpui_kit::TestAppContext;
use serde_json::{Value, json};
use ui::components::ApprovalDecision;

use crate::agent_window_support::decide;
use crate::mcp_run_window_tests::{open_socket_window, run_start_call, settle_until};
use crate::mcp_window_tests::{Client, TempFolder, is_tool_error, tool_call};
use crate::mcp_wiring::mcp_card_id;
use crate::run_test_support::{FakePlan, LiveEnv, ScriptedLauncher, pump_until};

/// What the run's report holds. It is 12 bytes long.
const REPORT_TEXT: &str = "Report line\n";

/// The text of a tool reply, parsed as the JSON the tool wrote.
fn reply_json(reply: &Value) -> Value {
    assert!(!is_tool_error(reply), "{reply}");
    let text = reply["result"]["content"][0]["text"]
        .as_str()
        .expect("tool reply has text");
    serde_json::from_str(text).expect("tool text is JSON")
}

/// Calls a read tool from a new client, as an outside client does, and parses the reply.
fn read_tool(folder: &Path, name: &'static str, arguments: Value) -> Value {
    let reply = tool_call(Client::connect(folder), name, arguments)
        .join()
        .expect("client thread");
    reply_json(&reply)
}

/// Writes the report the run would write into its output folder in the mission's workspace.
fn write_report(env: &LiveEnv, run_id: &str) {
    let workspace = env.mission_a.parent().expect("workspace folder");
    let output = workspace
        .join(RESERVED_DIR)
        .join("runs")
        .join(run_id)
        .join("output");
    fs::create_dir_all(&output).expect("output folder");
    fs::write(output.join("report.txt"), REPORT_TEXT).expect("write report");
}

/// The run list names the run, its mission, and an ended run with a completed outcome.
fn check_run_list(folder: &Path, run_id: &str) {
    let listed = read_tool(folder, "run_list", json!({}));
    let runs = listed["runs"].as_array().expect("runs array");
    let run = runs
        .iter()
        .find(|run| run["id"].as_str() == Some(run_id))
        .expect("the run is listed");
    assert_eq!(run["mission"], "Alpha.script");
    assert_eq!(run["state"], "ended");
    assert_eq!(run["outcome"], "completed");
    assert_eq!(run["live"], json!(false));
}

/// The run status shows the same run as ended and completed.
fn check_status(folder: &Path, run_id: &str) {
    let status = read_tool(folder, "run_status", json!({ "run_id": run_id }));
    assert_eq!(status["live"], json!(false));
    assert_eq!(status["record"]["state"], "ended");
    assert_eq!(status["record"]["outcome"], "completed");
}

/// The results list names the report with its size, and carries the run's outcome.
fn check_results_list(folder: &Path, run_id: &str) {
    let listed = read_tool(folder, "results_list", json!({ "run_id": run_id }));
    assert_eq!(listed["outcome"], "completed");
    assert_eq!(listed["live"], json!(false));
    let files = listed["files"].as_array().expect("files array");
    let report = files
        .iter()
        .find(|file| file["path"].as_str() == Some("report.txt"))
        .expect("report.txt is listed");
    assert_eq!(report["size_bytes"], json!(REPORT_TEXT.len()));
}

/// Reading the report returns the text the run wrote.
fn check_report_text(folder: &Path, run_id: &str) {
    let report = read_tool(
        folder,
        "results_read",
        json!({ "run_id": run_id, "path": "report.txt" }),
    );
    assert_eq!(report["text"].as_str(), Some(REPORT_TEXT));
    assert_eq!(report["outcome"], "completed");
    assert_eq!(report["truncated"], json!(false));
}

/// The solver progress carries the outcome and is not live.
fn check_progress(folder: &Path, run_id: &str) {
    let progress = read_tool(folder, "results_progress", json!({ "run_id": run_id }));
    assert_eq!(progress["run_id"].as_str(), Some(run_id));
    assert_eq!(progress["outcome"], "completed");
    assert_eq!(progress["live"], json!(false));
}

#[gpui_kit::test]
fn mcp_client_reads_the_run_list_outcome_and_report_after_an_approved_run(cx: &mut TestAppContext) {
    let folder = TempFolder::new("run-results");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (env, shell, cx) =
        open_socket_window(cx, "mcp-run-results", &folder, None, launcher.clone());
    let call = run_start_call(&folder);
    pump_until(cx, &shell, |this| mcp_card_id(this).is_some());
    let card = cx
        .update(|_, cx| mcp_card_id(shell.read(cx)))
        .expect("run card");
    decide(&shell, cx, &card, ApprovalDecision::Allow);
    settle_until(cx, "the run to end", |_| call.is_finished());
    let started = reply_json(&call.join().expect("client thread"));
    let run_id = started["run_id"].as_str().expect("run id").to_owned();
    assert_eq!(launcher.launches(), 1, "the approved card started one run");

    write_report(&env, &run_id);
    check_run_list(&folder.0, &run_id);
    check_status(&folder.0, &run_id);
    check_results_list(&folder.0, &run_id);
    check_report_text(&folder.0, &run_id);
    check_progress(&folder.0, &run_id);
}
