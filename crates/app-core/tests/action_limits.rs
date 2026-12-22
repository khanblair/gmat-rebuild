//! Limits and refusals on the action layer: workspace root, pending queue,
//! argument size, audit name length, approval path, and mode-change cancellation.

use std::fs;
#[cfg(unix)]
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use app_core::actions::{
    ActionError, ActionHandle, ActionOutput, ActionSession, CallOutcome, MAX_ARG_BYTES,
    MAX_PENDING_REQUESTS, PendingSummary, check_workspace_root,
};
use app_core::audit::{Actor, AuditLog, AuditResult, RotationConfig};
use app_core::permissions::{Decision, PermissionMode};
use serde_json::{Value, json};

static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

struct Env {
    root: PathBuf,
    workspace: PathBuf,
    audit_path: PathBuf,
}

impl Env {
    fn new(label: &str) -> Self {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "gmat-rebuild-action-limits-{label}-{}-{id}",
            std::process::id()
        ));
        let workspace = root.join("workspace");
        fs::create_dir_all(&workspace).expect("create workspace");
        let audit_path = root.join("audit.jsonl");
        Self {
            root,
            workspace,
            audit_path,
        }
    }

    fn session(&self) -> (ActionSession, Arc<AuditLog>) {
        let audit =
            Arc::new(AuditLog::open(&self.audit_path, RotationConfig::default()).expect("audit"));
        let session = ActionSession::new(&self.workspace, Arc::clone(&audit)).expect("session");
        (session, audit)
    }

    fn write_file(&self, rel: &str, text: &str) {
        fs::write(self.workspace.join(rel), text).expect("write file");
    }

    fn read_file(&self, rel: &str) -> String {
        fs::read_to_string(self.workspace.join(rel)).expect("read file")
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn expect_pending(handle: &ActionHandle, name: &str, args: Value) -> PendingSummary {
    match handle.call(name, args).expect("expected pending call") {
        CallOutcome::Pending { request } => request,
        other => panic!("expected pending, got {other:?}"),
    }
}

fn edit_args(path: &str, old_text: &str, new_text: &str) -> Value {
    json!({ "path": path, "old_text": old_text, "new_text": new_text })
}

#[test]
fn home_parents_and_root_are_refused_as_workspace() {
    let home = Path::new("/Users/example");
    assert!(check_workspace_root(Path::new("/"), Some(home)).is_err());
    assert!(check_workspace_root(Path::new("/"), None).is_err());
    assert!(check_workspace_root(Path::new("/Users/example/projects"), None).is_err());
    assert!(check_workspace_root(Path::new("/Users"), Some(home)).is_err());
    assert!(check_workspace_root(home, Some(home)).is_err());
    assert!(check_workspace_root(Path::new("/Users/example/projects"), Some(home)).is_ok());
    assert!(check_workspace_root(Path::new("/Users/other"), Some(home)).is_ok());
    assert!(matches!(
        check_workspace_root(home, Some(home)),
        Err(ActionError::WorkspaceTooBroad { .. })
    ));
}

#[test]
fn session_refuses_root_as_workspace() {
    let env = Env::new("root-workspace");
    let audit =
        Arc::new(AuditLog::open(&env.audit_path, RotationConfig::default()).expect("audit"));
    let err = ActionSession::new(Path::new("/"), audit).err();
    assert!(matches!(err, Some(ActionError::WorkspaceTooBroad { .. })));
}

#[test]
fn pending_queue_is_capped_and_refusal_is_audited() {
    let env = Env::new("pending-cap");
    let (session, audit) = env.session();
    let agent = session.agent_handle();

    for i in 0..MAX_PENDING_REQUESTS {
        let args = json!({ "path": format!("m{i}.script") });
        expect_pending(&agent, "mission.new", args);
    }
    assert_eq!(MAX_PENDING_REQUESTS, 16);
    let before = audit.read_all().expect("read").entries.len();

    let full = agent.call("mission.new", json!({ "path": "overflow.script" }));
    assert!(matches!(
        full,
        Err(ActionError::TooManyPending { limit: 16 })
    ));
    assert_eq!(session.pending_requests().expect("pending").len(), 16);

    let entries = audit.read_all().expect("read").entries;
    assert_eq!(entries.len(), before + 1);
    let last = entries.last().expect("refusal line");
    assert_eq!(last.decision, Decision::Refuse);
    assert_eq!(last.result, AuditResult::Refused);

    // Approving one request frees a slot.
    let first = session.pending_requests().expect("pending")[0].id.clone();
    session.approve(&first).expect("approve");
    expect_pending(&agent, "mission.new", json!({ "path": "after.script" }));
}

#[test]
fn agent_outcome_carries_no_file_text() {
    let env = Env::new("no-text");
    let (session, _audit) = env.session();
    let agent = session.agent_handle();
    env.write_file("m.script", "SECRET_BODY_LINE\n");

    let outcome = agent
        .call(
            "script.edit",
            edit_args("m.script", "SECRET_BODY_LINE", "X"),
        )
        .expect("call");
    let value = serde_json::to_value(&outcome).expect("serialize outcome");
    let text = value.to_string();
    assert!(
        !text.contains("SECRET_BODY_LINE"),
        "outcome leaked text: {text}"
    );
    assert!(value["request"].get("before").is_none());
    assert!(value["request"].get("after").is_none());
    assert_eq!(value["request"]["path"], "m.script");
    assert_eq!(value["request"]["action"], "script.edit");
    assert_eq!(env.read_file("m.script"), "SECRET_BODY_LINE\n");

    let shown = session.pending_requests().expect("pending");
    assert_eq!(shown[0].before, "SECRET_BODY_LINE\n");
}

#[test]
fn oversized_arguments_are_refused_with_one_audit_line() {
    let env = Env::new("big-args");
    let (session, audit) = env.session();
    let agent = session.agent_handle();
    let before = audit.read_all().expect("read").entries.len();

    let big = "x".repeat(MAX_ARG_BYTES + 1);
    let result = agent.call("script.search", json!({ "query": big }));
    assert!(matches!(
        result,
        Err(ActionError::ArgumentsTooLarge { limit }) if limit == MAX_ARG_BYTES
    ));

    let entries = audit.read_all().expect("read").entries;
    assert_eq!(entries.len(), before + 1);
    assert_eq!(entries[before].result, AuditResult::Refused);
    assert_eq!(entries[before].decision, Decision::Refuse);
    assert_eq!(entries[before].actor, Actor::Agent);
}

#[test]
fn arguments_at_the_limit_are_accepted() {
    let env = Env::new("limit-args");
    let (session, _audit) = env.session();
    let agent = session.agent_handle();
    // A JSON string of MAX_ARG_BYTES - 40 bytes of "x" plus the key fits under the limit.
    let query = "x".repeat(MAX_ARG_BYTES - 40);
    let result = agent.call("script.search", json!({ "query": query }));
    assert!(
        matches!(result, Ok(CallOutcome::Completed { .. })),
        "{result:?}"
    );
}

#[test]
fn unknown_action_name_is_cut_in_audit_log() {
    let env = Env::new("long-name");
    let (session, audit) = env.session();
    let agent = session.agent_handle();
    let name = "a".repeat(1000);
    let result = agent.call(&name, json!({}));
    assert!(matches!(result, Err(ActionError::UnknownAction { .. })));

    let entries = audit.read_all().expect("read").entries;
    let last = entries.last().expect("audit line");
    assert_eq!(last.action.chars().count(), 64);
    assert!(last.action.chars().all(|c| c == 'a'));
}

#[cfg(unix)]
#[test]
fn approval_refuses_when_link_now_points_elsewhere() {
    let env = Env::new("link-changed");
    let (session, _audit) = env.session();
    let agent = session.agent_handle();
    let body = "Sat.SMA = 7000;\n";
    env.write_file("m.script", body);
    // Same text in another file in the workspace, so a stale write would otherwise pass the digest check.
    env.write_file("other.script", body);

    let req = expect_pending(&agent, "script.edit", edit_args("m.script", "7000", "8000"));

    fs::remove_file(env.workspace.join("m.script")).expect("remove original");
    symlink(
        env.workspace.join("other.script"),
        env.workspace.join("m.script"),
    )
    .expect("link");

    let result = session.approve(&req.id);
    assert!(
        matches!(result, Err(ActionError::FileChanged { .. })),
        "{result:?}"
    );
    assert_eq!(env.read_file("other.script"), body);
}

#[test]
fn mode_change_cancels_each_pending_request_with_an_audit_line() {
    let env = Env::new("cancel");
    let (session, audit) = env.session();
    let agent = session.agent_handle();
    env.write_file("m.script", "Sat.SMA = 7000;\n");
    expect_pending(&agent, "script.edit", edit_args("m.script", "7000", "8000"));
    expect_pending(&agent, "mission.new", json!({ "path": "n.script" }));
    let before = audit.read_all().expect("read").entries.len();

    session.set_mode(PermissionMode::Auto).expect("mode");
    assert!(session.pending_requests().expect("pending").is_empty());

    let entries = audit.read_all().expect("read").entries;
    let cancelled: Vec<_> = entries[before..]
        .iter()
        .filter(|e| e.result == AuditResult::Cancelled)
        .collect();
    assert_eq!(cancelled.len(), 2);
    assert!(cancelled.iter().any(|e| e.action == "script.edit"));
    assert!(cancelled.iter().any(|e| e.action == "mission.new"));
    assert!(cancelled.iter().all(|e| e.actor == Actor::Agent));
}

#[test]
fn failed_audit_write_keeps_pending_request_on_approve_and_mode_change() {
    let env = Env::new("keep-pending");
    let (session, _audit) = env.session();
    let agent = session.agent_handle();
    env.write_file("m.script", "Sat.SMA = 7000;\n");
    let req = expect_pending(&agent, "script.edit", edit_args("m.script", "7000", "8000"));

    // A directory where the log file should be makes every audit write fail.
    fs::remove_file(&env.audit_path).expect("remove audit");
    fs::create_dir_all(&env.audit_path).expect("replace audit with dir");

    assert!(matches!(
        session.approve(&req.id),
        Err(ActionError::Audit(_))
    ));
    assert!(matches!(
        session.set_mode(PermissionMode::Auto),
        Err(ActionError::Audit(_))
    ));
    assert_eq!(session.mode().expect("mode"), PermissionMode::Ask);
    assert_eq!(session.pending_requests().expect("pending").len(), 1);
    assert_eq!(env.read_file("m.script"), "Sat.SMA = 7000;\n");

    fs::remove_dir_all(&env.audit_path).expect("remove dir");
    let approved = session
        .approve(&req.id)
        .expect("approve after log is fixed");
    assert!(matches!(approved, ActionOutput::ScriptEdit { .. }));
    assert_eq!(env.read_file("m.script"), "Sat.SMA = 8000;\n");
}
