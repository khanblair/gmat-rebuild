//! A provider key must stay out of files, session events and debug output.
//!
//! The test sends one turn with a tool call, then one turn where the mock server
//! answers 401 with an error that echoes the key. The key is fake.

#[allow(dead_code)]
mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use agent::{
    EndReason, SessionConfig, SessionEvent, SessionLink, SessionOutcome, StopHandle, ToolError,
    Tools, run_session,
};
use common::{MockResponse, OrbitTool, provider_for, sse_openai_resp_tool_turn, start_mock_server};
use futures::future::BoxFuture;
use providers::{GenAiProvider, Message, ProviderConfig, ProviderKind, ToolCall, ToolDef};
use tokio::sync::mpsc::unbounded_channel;

const FAKE_KEY: &str = "sk-test-LEAKCHECK-4f9c2a7e61";

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A temporary folder, removed when the test ends.
struct TempTree(PathBuf);

impl TempTree {
    fn new(label: &str) -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("agent-key-{label}-{}-{n}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Wraps the test tool and writes each call to the workspace and the audit folder,
/// the way the app's own tools record their work.
struct RecordingTools {
    inner: OrbitTool,
    workspace: PathBuf,
    audit: PathBuf,
}

impl Tools for RecordingTools {
    fn definitions(&self) -> Vec<ToolDef> {
        self.inner.definitions()
    }

    fn call<'a>(&'a self, call: &'a ToolCall) -> BoxFuture<'a, Result<String, ToolError>> {
        let record = format!("{} {}\n", call.name, call.arguments);
        fs::write(self.workspace.join(format!("{}.json", call.id)), &record).unwrap();
        fs::write(self.audit.join("audit.log"), &record).unwrap();
        self.inner.call(call)
    }
}

fn error_body() -> String {
    format!(r#"{{"error":{{"message":"Incorrect API key provided: {FAKE_KEY}"}}}}"#)
}

fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files_under(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn assert_no_key_in_files(dir: &Path) -> usize {
    let mut files = Vec::new();
    files_under(dir, &mut files);
    for file in &files {
        let bytes = fs::read(file).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(
            !text.contains(FAKE_KEY),
            "provider key found in {}",
            file.display()
        );
    }
    files.len()
}

fn session_config() -> SessionConfig {
    SessionConfig {
        max_turns: 5,
        max_retries: 0,
        base_backoff: Duration::from_millis(1),
        max_wall_time: None,
        max_total_tokens: None,
        max_tool_calls: 5,
    }
}

fn assert_no_key_in_session(outcome: &SessionOutcome, events: &[SessionEvent]) {
    assert!(!format!("{outcome:?}").contains(FAKE_KEY));
    assert!(!outcome.reason.to_string().contains(FAKE_KEY));
    for event in events {
        assert!(
            !format!("{event:?}").contains(FAKE_KEY),
            "provider key found in session event {event:?}"
        );
    }
}

fn assert_no_key_in_settings(provider: &GenAiProvider, base_url: &str) {
    let settings = ProviderConfig {
        kind: ProviderKind::OpenAi,
        model: "mock-openai".to_string(),
        api_key: FAKE_KEY.to_string(),
        base_url: Some(base_url.to_string()),
    };
    assert!(!format!("{settings:?}").contains(FAKE_KEY));
    assert!(!format!("{provider:?}").contains(FAKE_KEY));
}

#[tokio::test]
async fn provider_key_stays_out_of_files_events_and_debug_output() {
    let server = start_mock_server(vec![
        MockResponse::sse(sse_openai_resp_tool_turn("call_key_1", "enc_key_1")),
        MockResponse::json_status(401, error_body()),
    ])
    .await;
    let provider = provider_for(
        ProviderKind::OpenAi,
        "mock-openai",
        &server.base_url,
        FAKE_KEY,
    );
    let workspace = TempTree::new("workspace");
    let audit = TempTree::new("audit");
    let tools = RecordingTools {
        inner: OrbitTool::ok(),
        workspace: workspace.path().to_path_buf(),
        audit: audit.path().to_path_buf(),
    };

    let (events, mut rx) = unbounded_channel();
    let link = SessionLink {
        events,
        stop: StopHandle::new(),
    };
    let config = session_config();
    let outcome = run_session(
        &provider,
        &tools,
        vec![Message::User("compute dv".into())],
        &config,
        &link,
    )
    .await;
    drop(link);
    let mut seen_events = Vec::new();
    while let Some(event) = rx.recv().await {
        seen_events.push(event);
    }

    // Both turns reached the server, and the tool ran once.
    assert_eq!(server.requests.lock().await.len(), 2);
    assert_eq!(
        tools.inner.calls.load(std::sync::atomic::Ordering::SeqCst),
        1
    );
    assert!(
        matches!(outcome.reason, EndReason::Error(_)),
        "expected a provider error, got {:?}",
        outcome.reason
    );

    // The echoed error reached the session, so the key check ran on a real error.
    assert!(
        outcome.reason.to_string().contains("Incorrect API key"),
        "error text should carry the echoed message: {}",
        outcome.reason
    );

    // Files in the workspace and the audit folder.
    assert!(assert_no_key_in_files(workspace.path()) > 0);
    assert!(assert_no_key_in_files(audit.path()) > 0);

    // Everything the session hands to the application, and the provider's Debug output.
    assert_no_key_in_session(&outcome, &seen_events);
    assert_no_key_in_settings(&provider, &server.base_url);
}
