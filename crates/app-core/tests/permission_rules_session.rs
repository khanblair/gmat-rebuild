//! Saved rules and session allowances through a real session: the agent and MCP get the same
//! answer, removal makes an edit ask again, and every rule change and rule decision is audited.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use app_core::actions::{ActionError, ActionSession, CallOutcome};
use app_core::audit::{Actor, AuditLog, AuditResult, RotationConfig};
use app_core::permission_rules::{PermissionRule, PermissionRules};
use serde_json::json;

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct Env {
    root: PathBuf,
    workspace: PathBuf,
    rules_path: PathBuf,
    audit_path: PathBuf,
}

impl Env {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "gmat-rebuild-rules-session-{label}-{}-{id}",
            std::process::id()
        ));
        let workspace = root.join("workspace");
        fs::create_dir_all(&workspace).expect("create workspace");
        fs::write(workspace.join("m.script"), "aaa foo bbb\n").expect("write mission");
        Self {
            rules_path: root.join("permission-rules.json"),
            audit_path: root.join("audit.jsonl"),
            workspace,
            root,
        }
    }

    fn session(&self) -> ActionSession {
        let audit =
            Arc::new(AuditLog::open(&self.audit_path, RotationConfig::default()).expect("audit"));
        ActionSession::new(&self.workspace, audit).expect("session")
    }

    fn audit_actions(&self) -> Vec<(Actor, String, AuditResult)> {
        let log = AuditLog::open(&self.audit_path, RotationConfig::default()).expect("audit");
        log.read_all()
            .expect("read audit")
            .entries
            .into_iter()
            .map(|entry| (entry.actor, entry.action, entry.result))
            .collect()
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn edit_args() -> serde_json::Value {
    json!({ "path": "m.script", "old_text": "foo", "new_text": "bar" })
}

#[test]
fn an_edit_asks_without_a_rule_and_completes_with_an_allow_rule() {
    let env = Env::new("allow");
    let session = env.session().with_permission_rules(&env.rules_path);
    let agent = session.agent_handle();

    let asked = agent.call("script.edit", edit_args()).expect("call");
    assert!(matches!(asked, CallOutcome::Pending { .. }));

    session
        .set_permission_rule("script.edit", Some(PermissionRule::Allow))
        .expect("save allow");
    let done = agent.call("script.edit", edit_args()).expect("call");
    assert!(matches!(done, CallOutcome::Completed { .. }));
}

#[test]
fn a_refuse_rule_is_enforced_for_the_agent_and_for_mcp() {
    let env = Env::new("refuse");
    let session = env.session().with_permission_rules(&env.rules_path);
    session
        .set_permission_rule("script.edit", Some(PermissionRule::Refuse))
        .expect("save refuse");

    let agent = session.agent_handle();
    let mcp = session.mcp_handle();
    assert!(matches!(
        agent.call("script.edit", edit_args()),
        Err(ActionError::PermissionRefused { .. })
    ));
    assert!(matches!(
        mcp.call("script.edit", edit_args()),
        Err(ActionError::PermissionRefused { .. })
    ));
    let text = fs::read_to_string(env.workspace.join("m.script")).expect("read mission");
    assert_eq!(
        text, "aaa foo bbb\n",
        "refused edit must not change the file"
    );
}

#[test]
fn a_rule_is_saved_to_the_settings_file_and_loads_back() {
    let env = Env::new("save");
    let session = env.session().with_permission_rules(&env.rules_path);
    session
        .set_permission_rule("script.edit", Some(PermissionRule::Ask))
        .expect("save ask");
    session
        .set_permission_rule("script.search", Some(PermissionRule::Refuse))
        .expect("save refuse");

    let loaded = PermissionRules::load(env.rules_path.clone());
    assert!(loaded.problem().is_none());
    assert_eq!(loaded.rule_for("script.edit"), Some(PermissionRule::Ask));
    assert_eq!(
        loaded.rule_for("script.search"),
        Some(PermissionRule::Refuse)
    );

    session
        .set_permission_rule("script.edit", None)
        .expect("clear");
    let cleared = PermissionRules::load(env.rules_path.clone());
    assert_eq!(cleared.rule_for("script.edit"), None);
    assert_eq!(
        cleared.rule_for("script.search"),
        Some(PermissionRule::Refuse)
    );
}

#[test]
fn a_rule_change_and_a_rule_decision_are_audited() {
    let env = Env::new("audit");
    let session = env.session().with_permission_rules(&env.rules_path);
    session
        .set_permission_rule("script.edit", Some(PermissionRule::Allow))
        .expect("save allow");
    session
        .agent_handle()
        .call("script.edit", edit_args())
        .expect("call");

    let lines = env.audit_actions();
    assert!(
        lines
            .iter()
            .any(|(actor, action, _)| *actor == Actor::User && action == "permission.rule_set"),
        "rule change is audited as the user: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|(actor, action, _)| *actor == Actor::Agent && action == "permission.rule_applied"),
        "rule decision is audited: {lines:?}"
    );
}

#[test]
fn a_rule_that_is_not_allowed_is_not_saved() {
    let env = Env::new("invalid");
    let session = env.session().with_permission_rules(&env.rules_path);
    assert!(
        session
            .set_permission_rule("script.read", Some(PermissionRule::Allow))
            .is_err()
    );
    assert!(
        session
            .set_permission_rule("script.edit", Some(PermissionRule::Ask))
            .is_ok()
    );
    assert!(
        session
            .set_permission_rule("script_edit", Some(PermissionRule::Refuse))
            .is_err()
    );
    assert!(
        session
            .set_permission_rule("mission.destroy", Some(PermissionRule::Refuse))
            .is_err()
    );
    assert_eq!(
        session
            .permission_rules()
            .expect("rules")
            .rule_for("script.read"),
        None
    );
}

#[test]
fn a_rule_needs_a_settings_file() {
    let env = Env::new("nofile");
    let session = env.session();
    assert!(
        session
            .set_permission_rule("script.edit", Some(PermissionRule::Refuse))
            .is_err()
    );
}

#[test]
fn a_broken_rules_file_loosens_nothing_and_is_reported() {
    let env = Env::new("broken");
    fs::write(&env.rules_path, "{ not json").expect("write broken file");
    let session = env.session().with_permission_rules(&env.rules_path);
    let rules = session.permission_rules().expect("rules");
    assert!(rules.problem().is_some());

    let outcome = session
        .agent_handle()
        .call("script.edit", edit_args())
        .expect("call");
    assert!(
        matches!(outcome, CallOutcome::Pending { .. }),
        "edit still asks"
    );
}

#[test]
fn removing_a_session_allowance_makes_the_next_edit_ask_again() {
    let env = Env::new("revoke");
    let session = env.session();
    let agent = session.agent_handle();

    session.allow_edit_for_session().expect("allow for session");
    assert_eq!(
        session.session_allowances().expect("list"),
        vec![Actor::Agent]
    );
    assert!(matches!(
        agent.call("script.edit", edit_args()).expect("call"),
        CallOutcome::Completed { .. }
    ));

    session
        .revoke_session_allowance(Actor::Agent)
        .expect("remove allowance");
    assert!(session.session_allowances().expect("list").is_empty());
    assert!(matches!(
        agent
            .call(
                "script.edit",
                json!({ "path": "m.script", "old_text": "bbb", "new_text": "ccc" })
            )
            .expect("call"),
        CallOutcome::Pending { .. }
    ));

    let lines = env.audit_actions();
    assert!(
        lines
            .iter()
            .any(|(actor, action, result)| *actor == Actor::User
                && action == "permission.session_revoke"
                && *result == AuditResult::Recorded),
        "removal is audited: {lines:?}"
    );
}
