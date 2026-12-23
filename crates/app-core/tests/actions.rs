use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use app_core::actions::{
    ActionError, ActionHandle, ActionOutput, ActionSession, CallOutcome, MINIMAL_MISSION_SCRIPT,
    list_actions,
};
use app_core::audit::{Actor, AuditLog, AuditResult, RotationConfig};
use app_core::permissions::{Decision, PermissionMode, RiskClass};
use serde_json::{Value, json};

static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TestEnv {
    root: PathBuf,
    workspace: PathBuf,
    audit_path: PathBuf,
}

impl TestEnv {
    fn new(label: &str) -> Self {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "gmat-rebuild-actions-{label}-{}-{id}",
            std::process::id()
        ));
        let workspace = root.join("workspace");
        let audit_path = root.join("audit.jsonl");
        fs::create_dir_all(&workspace).expect("create workspace");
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
        let full = self.workspace.join(rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(&full, text).expect("write file");
    }

    fn read_file(&self, rel: &str) -> String {
        fs::read_to_string(self.workspace.join(rel)).expect("read file")
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn assert_no_text(audit_path: &Path, secret: &str) {
    let raw = fs::read_to_string(audit_path).expect("read audit log");
    assert!(!raw.contains(secret), "audit log leaked {secret:?}: {raw}");
}

fn expect_pending(
    handle: &ActionHandle,
    name: &str,
    args: Value,
) -> app_core::actions::PendingSummary {
    match handle.call(name, args).expect("expected pending call") {
        CallOutcome::Pending { request } => request,
        other => panic!("expected pending, got {other:?}"),
    }
}

fn edit_args(old_text: &str, new_text: &str) -> Value {
    json!({ "path": "m.script", "old_text": old_text, "new_text": new_text })
}

#[test]
fn registry_names_and_tool_names_are_unique_and_lookup_both() {
    let env = TestEnv::new("registry");
    let (session, _audit) = env.session();
    let agent = session.agent_handle();

    let actions = list_actions();
    assert_eq!(actions.len(), 28);
    assert_eq!(agent.list_actions(), actions);

    let mut names = std::collections::HashSet::new();
    let mut tool_names = std::collections::HashSet::new();
    for spec in &actions {
        assert!(spec.name.contains('.'));
        assert!(!spec.tool_name.contains('.'));
        assert_eq!(spec.name.replace('.', "_"), spec.tool_name);
        assert!(names.insert(spec.name));
        assert!(tool_names.insert(spec.tool_name));
        assert_eq!(spec.input_schema["additionalProperties"], json!(false));
    }

    env.write_file("a.script", "Create Spacecraft Sat;\n");
    let by_name = agent.call("mission.open", json!({ "path": "a.script" }));
    let by_tool = agent.call("mission_open", json!({ "path": "a.script" }));
    assert!(matches!(by_name, Ok(CallOutcome::Completed { .. })));
    assert!(matches!(by_tool, Ok(CallOutcome::Completed { .. })));
}

#[test]
fn action_risk_classes_match_policy() {
    for spec in list_actions() {
        let expected = match spec.name {
            "mission.new" | "script.edit" => RiskClass::Edit,
            "mission.open" | "script.read" | "script.search" => RiskClass::Read,
            "run.start" => RiskClass::External,
            "run.stop" | "run.pause" | "run.resume" => RiskClass::Edit,
            "edit.undo" => RiskClass::Edit,
            "run.status"
            | "run.list"
            | "results.list"
            | "results.read"
            | "results.progress"
            | "results.command_summary" => RiskClass::Read,
            "resource.list" | "resource.get" => RiskClass::Read,
            "help.search" => RiskClass::Read,
            "resource.add" | "resource.set" | "resource.rename" | "resource.remove" => {
                RiskClass::Edit
            }
            "sequence.list" => RiskClass::Read,
            "sequence.insert" | "sequence.set" | "sequence.move" | "sequence.remove" => {
                RiskClass::Edit
            }
            other => panic!("unexpected action {other}"),
        };
        assert_eq!(spec.risk, expected);
    }
}

#[test]
fn unknown_action_and_unknown_args_fail_and_audit_once() {
    let env = TestEnv::new("bad-call");
    let (session, audit) = env.session();
    let agent = session.agent_handle();

    let err = agent
        .call("mission.destroy", json!({ "secret": "TOP_SECRET_VALUE" }))
        .expect_err("unknown action should fail");
    assert!(matches!(err, ActionError::UnknownAction { .. }));

    let err = agent
        .call(
            "mission.open",
            json!({ "path": "a.script", "extra": "BAD_EXTRA_FIELD" }),
        )
        .expect_err("unknown field should fail");
    assert!(matches!(err, ActionError::InvalidArguments { .. }));

    let entries = audit.read_all().expect("read audit").entries;
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].result, AuditResult::Failed);
    assert_eq!(entries[1].result, AuditResult::Failed);
    assert_no_text(&env.audit_path, "TOP_SECRET_VALUE");
    assert_no_text(&env.audit_path, "BAD_EXTRA_FIELD");
}

#[test]
fn read_only_mode_allows_reads_and_refuses_edits() {
    let env = TestEnv::new("mode-ro");
    let (session, _audit) = env.session();
    let agent = session.agent_handle();
    let mcp = session.mcp_handle();
    env.write_file("m.script", "Sat.SMA = 7000;\n");

    session.set_mode(PermissionMode::ReadOnly).expect("mode");
    assert!(
        agent
            .call("script.read", json!({ "path": "m.script" }))
            .is_ok()
    );
    assert!(
        agent
            .call("mission.open", json!({ "path": "m.script" }))
            .is_ok()
    );
    assert!(
        agent
            .call("script.search", json!({ "query": "SMA" }))
            .is_ok()
    );
    let edit_err = agent.call("script.edit", edit_args("7000", "7100"));
    assert!(matches!(
        edit_err,
        Err(ActionError::PermissionRefused { .. })
    ));
    let new_err = mcp.call("mission.new", json!({ "path": "new.script" }));
    assert!(matches!(
        new_err,
        Err(ActionError::PermissionRefused { .. })
    ));
    assert_eq!(env.read_file("m.script"), "Sat.SMA = 7000;\n");
}

#[test]
fn ask_mode_allows_reads_and_queues_edits() {
    let env = TestEnv::new("mode-ask");
    let (session, _audit) = env.session();
    let agent = session.agent_handle();
    env.write_file("m.script", "Sat.SMA = 7000;\n");

    session.set_mode(PermissionMode::Ask).expect("mode");
    let read = agent.call("script.read", json!({ "path": "m.script" }));
    assert!(matches!(read, Ok(CallOutcome::Completed { .. })));
    let _ = expect_pending(&agent, "script.edit", edit_args("7000", "7100"));
    let _ = expect_pending(&agent, "mission.new", json!({ "path": "new.script" }));
    assert_eq!(env.read_file("m.script"), "Sat.SMA = 7000;\n");
    assert!(!env.workspace.join("new.script").exists());
}

#[test]
fn auto_mode_allows_reads_and_edits() {
    let env = TestEnv::new("mode-auto");
    let (session, _audit) = env.session();
    let agent = session.agent_handle();
    env.write_file("m.script", "Sat.SMA = 7000;\n");

    session.set_mode(PermissionMode::Auto).expect("mode");
    let read = agent.call("script.read", json!({ "path": "m.script" }));
    assert!(matches!(read, Ok(CallOutcome::Completed { .. })));
    let edit = agent.call("script.edit", edit_args("7000", "7100"));
    assert!(matches!(edit, Ok(CallOutcome::Completed { .. })));
    let new = agent.call("mission.new", json!({ "path": "new.script" }));
    assert!(matches!(new, Ok(CallOutcome::Completed { .. })));
    assert_eq!(env.read_file("m.script"), "Sat.SMA = 7100;\n");
    assert_eq!(env.read_file("new.script"), MINIMAL_MISSION_SCRIPT);
}

#[test]
fn approve_writes_once_and_rejects_second_use() {
    let env = TestEnv::new("approve-once");
    let (session, audit) = env.session();
    let agent = session.agent_handle();
    env.write_file("m.script", "Sat.SMA = 7000;\n");

    let req = expect_pending(&agent, "script.edit", edit_args("7000", "7200"));
    // The agent handle carries no file text; the app reads it from pending_requests().
    let shown = session
        .pending_requests()
        .expect("pending")
        .into_iter()
        .find(|p| p.id == req.id)
        .expect("request shown to app");
    assert_eq!(shown.before, "Sat.SMA = 7000;\n");
    assert_eq!(shown.after, "Sat.SMA = 7200;\n");
    assert_eq!(req.path, "m.script");
    assert_eq!(env.read_file("m.script"), "Sat.SMA = 7000;\n");

    let out = session.approve(&req.id).expect("approve once");
    assert!(matches!(out, ActionOutput::ScriptEdit { .. }));
    assert_eq!(env.read_file("m.script"), "Sat.SMA = 7200;\n");

    let second = session.approve(&req.id);
    assert!(matches!(
        second,
        Err(ActionError::UnknownPendingRequest { .. })
    ));

    let entries = audit.read_all().expect("read audit").entries;
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].decision, Decision::Ask);
    assert_eq!(entries[0].result, AuditResult::PendingApproval);
    assert_eq!(entries[1].decision, Decision::Allow);
    assert_eq!(entries[1].result, AuditResult::Succeeded);
    assert_no_text(&env.audit_path, "Sat.SMA");
}

#[test]
fn approve_rejects_changed_file_changed_args_and_manual_reject() {
    let env = TestEnv::new("approve-guards");
    let (session, _audit) = env.session();
    let agent = session.agent_handle();
    env.write_file("m.script", "Sat.SMA = 7200;\n");

    let stale = expect_pending(&agent, "script.edit", edit_args("7200", "7300"));
    env.write_file("m.script", "Sat.SMA = 9999;\n");
    assert!(matches!(
        session.approve(&stale.id),
        Err(ActionError::FileChanged { .. })
    ));
    assert_eq!(env.read_file("m.script"), "Sat.SMA = 9999;\n");

    let arg_req = expect_pending(&agent, "script.edit", edit_args("9999", "8000"));
    let mismatch = session.approve_with_args(&arg_req.id, &edit_args("9999", "1111"));
    assert!(matches!(
        mismatch,
        Err(ActionError::ApprovalArgumentMismatch { .. })
    ));
    assert_eq!(env.read_file("m.script"), "Sat.SMA = 9999;\n");

    let rej = expect_pending(&agent, "script.edit", edit_args("9999", "7777"));
    session.reject(&rej.id).expect("reject");
    assert!(session.pending_requests().expect("list").is_empty());
    assert_eq!(env.read_file("m.script"), "Sat.SMA = 9999;\n");
}

#[test]
fn session_allowance_only_applies_to_edit_in_ask_and_mode_change_resets_it() {
    let env = TestEnv::new("session-allow");
    let (session, _audit) = env.session();
    let agent = session.agent_handle();
    env.write_file("m.script", "Sat.SMA = 7000;\n");

    session.set_mode(PermissionMode::ReadOnly).expect("mode");
    assert!(matches!(
        session.allow_edit_for_session(),
        Err(ActionError::SessionAllowanceDenied(_))
    ));
    session.set_mode(PermissionMode::Auto).expect("mode");
    assert!(matches!(
        session.allow_edit_for_session(),
        Err(ActionError::SessionAllowanceDenied(_))
    ));

    session.set_mode(PermissionMode::Ask).expect("mode");
    let _ = expect_pending(&agent, "script.edit", edit_args("7000", "7050"));
    session.allow_edit_for_session().expect("allow edit");
    let edit = agent.call("script.edit", edit_args("7000", "7100"));
    assert!(matches!(edit, Ok(CallOutcome::Completed { .. })));
    assert_eq!(env.read_file("m.script"), "Sat.SMA = 7100;\n");

    session.set_mode(PermissionMode::Auto).expect("to auto");
    assert!(session.pending_requests().expect("pending").is_empty());
    session.set_mode(PermissionMode::Ask).expect("back to ask");
    let _ = expect_pending(&agent, "script.edit", edit_args("7100", "7200"));
    assert_eq!(env.read_file("m.script"), "Sat.SMA = 7100;\n");
}

#[test]
fn every_agent_call_writes_one_audit_line_with_digest_and_no_file_text() {
    let env = TestEnv::new("audit-one-line");
    let (session, audit) = env.session();
    let agent = session.agent_handle();
    let secret = "UNIQUE_ORBIT_MARKER_8675309";
    env.write_file("m.script", &format!("Create Spacecraft {secret};\n"));

    let _ = agent
        .call("script.read", json!({ "path": "m.script" }))
        .expect("read");
    let _ = agent
        .call("mission.open", json!({ "path": "m.script" }))
        .expect("open");
    let _ = agent
        .call("script.search", json!({ "query": secret }))
        .expect("search");

    let entries = audit.read_all().expect("read audit").entries;
    assert_eq!(entries.len(), 3);
    for entry in &entries {
        assert_eq!(entry.actor, Actor::Agent);
        assert_eq!(entry.arg_digest.as_str().len(), 64);
        assert_eq!(entry.result, AuditResult::Succeeded);
    }
    assert_no_text(&env.audit_path, secret);
    assert_eq!(
        session.clear_audit_log().expect("clear").action,
        "audit.clear"
    );
}

#[test]
fn failing_audit_log_stops_read_and_pending_edit() {
    let env = TestEnv::new("audit-fail-ask");
    fs::create_dir_all(&env.audit_path).expect("audit dir");
    let audit = Arc::new(AuditLog::open(&env.audit_path, RotationConfig::default()).expect("open"));
    let session = ActionSession::new(&env.workspace, audit).expect("session");
    let agent = session.agent_handle();
    env.write_file("m.script", "Sat.SMA = 7000;\n");

    let read = agent.call("script.read", json!({ "path": "m.script" }));
    assert!(matches!(read, Err(ActionError::Audit(_))));
    let edit = agent.call("script.edit", edit_args("7000", "8000"));
    assert!(matches!(edit, Err(ActionError::Audit(_))));
    let mode = session.set_mode(PermissionMode::Auto);
    assert!(matches!(mode, Err(ActionError::Audit(_))));
    assert_eq!(session.mode().expect("mode"), PermissionMode::Ask);
    assert!(session.pending_requests().expect("pending").is_empty());
    assert_eq!(env.read_file("m.script"), "Sat.SMA = 7000;\n");
}

#[test]
fn failing_audit_log_stops_approve_and_auto_edit() {
    let env = TestEnv::new("audit-fail-approve");
    let (session, _audit) = env.session();
    let agent = session.agent_handle();
    env.write_file("m.script", "Sat.SMA = 7000;\n");
    let req = expect_pending(&agent, "script.edit", edit_args("7000", "8000"));

    fs::remove_file(&env.audit_path).expect("remove audit");
    fs::create_dir_all(&env.audit_path).expect("replace audit with dir");
    assert!(matches!(
        session.approve(&req.id),
        Err(ActionError::Audit(_))
    ));
    assert_eq!(env.read_file("m.script"), "Sat.SMA = 7000;\n");

    let env2 = TestEnv::new("audit-fail-auto");
    let (session2, _audit2) = env2.session();
    let agent2 = session2.agent_handle();
    env2.write_file("m.script", "Sat.SMA = 7000;\n");
    session2.set_mode(PermissionMode::Auto).expect("auto");
    fs::remove_file(&env2.audit_path).expect("remove audit");
    fs::create_dir_all(&env2.audit_path).expect("replace audit with dir");
    let edit = agent2.call("script.edit", edit_args("7000", "8000"));
    assert!(matches!(edit, Err(ActionError::Audit(_))));
    assert_eq!(env2.read_file("m.script"), "Sat.SMA = 7000;\n");
}

#[test]
fn undo_restores_edit_and_removes_new_mission() {
    let env = TestEnv::new("undo");
    let (session, _audit) = env.session();
    let agent = session.agent_handle();
    session.set_mode(PermissionMode::Auto).expect("mode");

    let new_args = json!({ "path": "m.script", "content": "Sat.SMA = 7000;\n" });
    agent.call("mission.new", new_args).expect("new");
    agent
        .call("script.edit", edit_args("7000", "7500"))
        .expect("edit");
    assert_eq!(env.read_file("m.script"), "Sat.SMA = 7500;\n");

    session.undo_last().expect("undo edit");
    assert_eq!(env.read_file("m.script"), "Sat.SMA = 7000;\n");
    session.undo_last().expect("undo new");
    assert!(!env.workspace.join("m.script").exists());
}
