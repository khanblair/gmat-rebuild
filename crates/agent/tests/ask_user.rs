//! The `ask_user` tool through a real `ActionTools` on a temporary workspace.
//! The provider is scripted; the user's answer comes from `QuestionDesk`.

mod scripted;

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use agent::{
    ASK_USER_TOOL, ActionTools, ApprovalDesk, AskAnswer, EndReason, QuestionDesk, SessionEvent,
    SessionOutcome, StopHandle, Tools, run_session,
};
use app_core::actions::ActionSession;
use app_core::audit::{AuditLog, RotationConfig};
use providers::{Message, Reply, ToolCall, ToolResult};
use scripted::{Script, Scripted, drain, fast_config, link, text_reply, wait_for};
use serde_json::{Value, json};

const MISSION: &str = "Create Spacecraft Sat;\nBeginMissionSequence;\n";

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TestEnv {
    root: PathBuf,
    workspace: PathBuf,
}

impl TestEnv {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "agent-ask-user-{label}-{}-{id}",
            std::process::id()
        ));
        let workspace = root.join("workspace");
        fs::create_dir_all(&workspace).expect("create workspace");
        fs::write(workspace.join("mission.script"), MISSION).expect("write mission");
        Self { root, workspace }
    }

    fn session(&self) -> Arc<ActionSession> {
        let audit = Arc::new(
            AuditLog::open(self.root.join("audit.jsonl"), RotationConfig::default())
                .expect("audit"),
        );
        Arc::new(ActionSession::new(&self.workspace, audit).expect("session"))
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// A reply that asks for one tool call.
fn call_reply(id: &str, name: &str, arguments: Value) -> Reply {
    Reply {
        text: String::new(),
        tool_calls: vec![ToolCall {
            id: id.to_string(),
            name: name.to_string(),
            arguments,
        }],
        stop_reason: Some("tool_use".to_string()),
        provider_data: None,
        usage: None,
    }
}

fn ask_args(multi: bool) -> Value {
    json!({
        "question": "Which orbit?",
        "options": [
            { "label": "LEO", "description": "Low Earth orbit" },
            { "label": "GEO" }
        ],
        "multi_select": multi,
    })
}

fn results(outcome: &SessionOutcome) -> Vec<ToolResult> {
    outcome
        .messages
        .iter()
        .filter_map(|message| match message {
            Message::ToolResults(results) => Some(results.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

fn asked(events: &[SessionEvent]) -> bool {
    events
        .iter()
        .any(|event| matches!(event, SessionEvent::QuestionAsked { .. }))
}

#[tokio::test]
async fn answer_round_trip_returns_the_choice_as_text() {
    let env = TestEnv::new("round");
    let session = env.session();
    let questions = QuestionDesk::new();
    let (link, mut rx) = link();
    let tools = ActionTools::new(
        session.agent_handle(),
        ApprovalDesk::new(),
        link.stop.clone(),
    )
    .with_questions(questions.clone());
    let provider = Scripted::new(vec![
        Script::reply(&[], call_reply("q1", ASK_USER_TOOL, ask_args(false))),
        Script::reply(&[], text_reply("Going with GEO.")),
    ]);
    let mut seen = Vec::new();
    let config = fast_config();
    let run = run_session(
        &provider,
        &tools,
        vec![Message::User("pick".into())],
        &config,
        &link,
    );
    let driver = async {
        wait_for(&mut rx, &mut seen, |e| {
            matches!(e, SessionEvent::QuestionAsked { .. })
        })
        .await;
        let answer = AskAnswer {
            chosen: vec![1],
            typed: None,
        };
        assert!(questions.answer("q1", answer));
    };
    let (outcome, ()) = tokio::join!(run, driver);
    seen.extend(drain(&mut rx));

    assert_eq!(outcome.reason, EndReason::Done);
    let result = results(&outcome);
    assert_eq!(result.len(), 1);
    assert!(!result[0].is_error);
    assert!(result[0].content.contains("The user chose: GEO."));
    assert!(result[0].content.contains("does not approve any action"));
    assert!(!outcome.executed_call_ids.contains(&"q1".to_string()));
    assert!(
        !seen
            .iter()
            .any(|e| matches!(e, SessionEvent::ApprovalNeeded { .. })),
        "an answer must not raise a permission request"
    );
}

#[tokio::test]
async fn typed_answer_is_returned_as_text() {
    let env = TestEnv::new("typed");
    let session = env.session();
    let questions = QuestionDesk::new();
    let (link, mut rx) = link();
    let tools = ActionTools::new(
        session.agent_handle(),
        ApprovalDesk::new(),
        link.stop.clone(),
    )
    .with_questions(questions.clone());
    let provider = Scripted::new(vec![
        Script::reply(&[], call_reply("q2", ASK_USER_TOOL, ask_args(true))),
        Script::reply(&[], text_reply("Noted.")),
    ]);
    let mut seen = Vec::new();
    let config = fast_config();
    let run = run_session(
        &provider,
        &tools,
        vec![Message::User("pick".into())],
        &config,
        &link,
    );
    let driver = async {
        wait_for(&mut rx, &mut seen, |e| {
            matches!(e, SessionEvent::QuestionAsked { .. })
        })
        .await;
        let answer = AskAnswer {
            chosen: vec![0, 1],
            typed: Some("both, then Mars".into()),
        };
        assert!(questions.answer("q2", answer));
    };
    let (outcome, ()) = tokio::join!(run, driver);

    let result = results(&outcome);
    assert!(result[0].content.contains("The user chose: LEO, GEO."));
    assert!(
        result[0]
            .content
            .contains("The user typed: both, then Mars")
    );
}

#[tokio::test]
async fn stop_while_waiting_ends_with_no_answer() {
    let env = TestEnv::new("stop");
    let session = env.session();
    let questions = QuestionDesk::new();
    let (link, mut rx) = link();
    let tools = ActionTools::new(
        session.agent_handle(),
        ApprovalDesk::new(),
        link.stop.clone(),
    )
    .with_questions(questions.clone());
    let provider = Scripted::new(vec![Script::reply(
        &[],
        call_reply("q3", ASK_USER_TOOL, ask_args(false)),
    )]);
    let mut seen = Vec::new();
    let config = fast_config();
    let run = run_session(
        &provider,
        &tools,
        vec![Message::User("pick".into())],
        &config,
        &link,
    );
    let driver = async {
        wait_for(&mut rx, &mut seen, |e| {
            matches!(e, SessionEvent::QuestionAsked { .. })
        })
        .await;
        link.stop.stop();
    };
    let (outcome, ()) = tokio::join!(run, driver);
    seen.extend(drain(&mut rx));

    assert_eq!(outcome.reason, EndReason::Stopped);
    let result = results(&outcome);
    assert!(result[0].content.contains("gave no answer"));
    assert!(!result[0].is_error);
    // The wait is gone: a late answer is refused.
    let late = AskAnswer {
        chosen: vec![0],
        typed: None,
    };
    assert!(!questions.answer("q3", late));
    assert_eq!(seen.last(), Some(&SessionEvent::Ended(EndReason::Stopped)));
}

#[tokio::test]
async fn bad_arguments_give_a_tool_error_and_no_card() {
    let env = TestEnv::new("bad");
    let session = env.session();
    let questions = QuestionDesk::new();
    let (link, mut rx) = link();
    let tools = ActionTools::new(
        session.agent_handle(),
        ApprovalDesk::new(),
        link.stop.clone(),
    )
    .with_questions(questions);
    let provider = Scripted::new(vec![
        Script::reply(
            &[],
            call_reply(
                "q4",
                ASK_USER_TOOL,
                json!({ "question": "Pick?", "options": [{ "label": "only" }] }),
            ),
        ),
        Script::reply(&[], text_reply("Fixing it.")),
    ]);
    let outcome = run_session(
        &provider,
        &tools,
        vec![Message::User("pick".into())],
        &fast_config(),
        &link,
    )
    .await;
    let events = drain(&mut rx);

    assert!(!asked(&events));
    let result = results(&outcome);
    assert!(result[0].is_error);
    assert!(result[0].content.contains("ask_user"));
}

#[tokio::test]
async fn no_desk_means_no_user_is_available() {
    let env = TestEnv::new("nouser");
    let session = env.session();
    let (link, mut rx) = link();
    let tools = ActionTools::new(
        session.agent_handle(),
        ApprovalDesk::new(),
        link.stop.clone(),
    );
    let provider = Scripted::new(vec![
        Script::reply(&[], call_reply("q5", ASK_USER_TOOL, ask_args(false))),
        Script::reply(&[], text_reply("No answer available.")),
    ]);
    let outcome = run_session(
        &provider,
        &tools,
        vec![Message::User("pick".into())],
        &fast_config(),
        &link,
    )
    .await;
    let events = drain(&mut rx);

    assert!(!asked(&events));
    let result = results(&outcome);
    assert!(result[0].is_error);
    assert!(result[0].content.contains("no user is available"));
}

#[tokio::test]
async fn ask_user_is_listed_with_the_action_tools() {
    let env = TestEnv::new("listed");
    let session = env.session();
    let tools = ActionTools::new(
        session.agent_handle(),
        ApprovalDesk::new(),
        StopHandle::new(),
    );
    let defs = Tools::definitions(&tools);
    assert!(defs.iter().any(|def| def.name == ASK_USER_TOOL));
}
