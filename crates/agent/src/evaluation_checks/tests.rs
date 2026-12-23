use futures::future::BoxFuture;
use providers::{ToolCall, ToolDef};
use serde_json::{Value, json};

use super::{CHECK_PAGE_BYTES, run_check};
use crate::{CheckDefinition, CheckReport, ToolError, Tools};

/// Serves one result file in pages of at most `page` bytes, and a run that
/// ended as completed.
struct FakeResults {
    content: String,
    page: usize,
}

impl FakeResults {
    fn answer(&self, call: &ToolCall) -> String {
        match call.name.as_str() {
            "run_status" => json!({
                "action": "run_status",
                "record": {
                    "state": "ended",
                    "outcome": "completed",
                    "solver_results": [{ "status": "converged" }]
                }
            })
            .to_string(),
            "results_read" => self.page(&call.arguments),
            other => panic!("unexpected tool {other}"),
        }
    }

    fn page(&self, arguments: &Value) -> String {
        let offset = arguments["offset"].as_u64().unwrap_or(0);
        let offset = usize::try_from(offset)
            .unwrap_or(usize::MAX)
            .min(self.content.len());
        let limit = arguments["limit"].as_u64().unwrap_or(65_536);
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        let end = (offset + limit.min(self.page)).min(self.content.len());
        let truncated = end < self.content.len();
        json!({
            "action": "results_read",
            "run_id": "r",
            "outcome": "completed",
            "live": false,
            "path": "orbit_report.txt",
            "text": &self.content[offset..end],
            "size_bytes": self.content.len(),
            "offset": offset,
            "next_offset": truncated.then_some(end),
            "truncated": truncated,
            "replaced_invalid_utf8": false
        })
        .to_string()
    }
}

impl Tools for FakeResults {
    fn definitions(&self) -> Vec<ToolDef> {
        Vec::new()
    }

    fn call<'a>(&'a self, call: &'a ToolCall) -> BoxFuture<'a, Result<String, ToolError>> {
        Box::pin(async move { Ok(self.answer(call)) })
    }
}

fn named_check(name: &str, expected: f64) -> CheckDefinition {
    CheckDefinition::NamedValueWithinTolerance {
        output_path: "orbit_report.txt".to_string(),
        name: name.to_string(),
        expected,
        tolerance: 0.01,
    }
}

async fn check_file(content: String, page: usize, check: &CheckDefinition) -> CheckReport {
    let tools = FakeResults { content, page };
    run_check(check, &tools, Some("r")).await
}

#[tokio::test]
async fn value_split_across_pages_is_read_whole() {
    // The value starts its own line, as the line form of a result file has it.
    let content = format!("{}\napogee_km = 42164.5\n", "x".repeat(300));
    let report = check_file(content, 16, &named_check("apogee_km", 42164.5)).await;
    assert!(report.passed, "failure: {:?}", report.failure);
}

#[tokio::test]
async fn value_in_a_later_page_is_found_with_the_default_page_size() {
    let content = format!(
        "{}\napogee_km = 42164.5\n",
        "x".repeat(CHECK_PAGE_BYTES + 10)
    );
    let report = check_file(
        content,
        CHECK_PAGE_BYTES,
        &named_check("apogee_km", 42164.5),
    )
    .await;
    assert!(report.passed, "failure: {:?}", report.failure);
}

#[tokio::test]
async fn repeated_name_fails_and_says_so() {
    let content = "apogee_km = 42164.5\napogee_km = 1.0\n".to_string();
    let report = check_file(content, 1024, &named_check("apogee_km", 42164.5)).await;
    assert!(!report.passed);
    let failure = report.failure.unwrap_or_default();
    assert!(failure.contains("appears 2 times"), "failure: {failure}");
}

#[tokio::test]
async fn repeated_name_with_a_non_number_fails_even_if_one_value_matches() {
    for other in ["n/a", "4,2164"] {
        let content = format!("apogee_km = 42164.5\napogee_km = {other}\n");
        let report = check_file(content, 1024, &named_check("apogee_km", 42164.5)).await;
        assert!(!report.passed, "{other} must fail the check");
        let failure = report.failure.unwrap_or_default();
        assert!(failure.contains("appears 2 times"), "failure: {failure}");
    }
}

#[tokio::test]
async fn name_with_a_non_number_value_fails() {
    let content = "apogee_km = n/a\n".to_string();
    let report = check_file(content, 1024, &named_check("apogee_km", 42164.5)).await;
    assert!(!report.passed);
    let failure = report.failure.unwrap_or_default();
    assert!(failure.contains("is not a number"), "failure: {failure}");
}

#[tokio::test]
async fn repeated_json_key_fails_and_says_so() {
    let content = r#"{"apogee_km": 1.0, "apogee_km": 42164.5}"#.to_string();
    let report = check_file(content, 1024, &named_check("apogee_km", 42164.5)).await;
    assert!(!report.passed, "a repeated JSON key must fail");
    let failure = report.failure.unwrap_or_default();
    assert!(failure.contains("appears 2 times"), "failure: {failure}");
}

#[tokio::test]
async fn single_json_key_still_passes() {
    let content = r#"{"run": {"apogee_km": 42164.5}}"#.to_string();
    let report = check_file(content, 1024, &named_check("apogee_km", 42164.5)).await;
    assert!(report.passed, "failure: {:?}", report.failure);
}

#[tokio::test]
async fn missing_name_fails_and_says_so() {
    let content = "other = 1.0\n".to_string();
    let report = check_file(content, 1024, &named_check("apogee_km", 42164.5)).await;
    assert!(!report.passed);
    let failure = report.failure.unwrap_or_default();
    assert!(failure.contains("was not found"), "failure: {failure}");
}

#[tokio::test]
async fn result_larger_than_the_cap_fails_with_its_reason() {
    let content = "a".repeat(8 * 1024 * 1024 + 1);
    let report = check_file(content, CHECK_PAGE_BYTES, &named_check("apogee_km", 1.0)).await;
    assert!(!report.passed);
    let failure = report.failure.unwrap_or_default();
    assert!(failure.contains("more than"), "failure: {failure}");
}
