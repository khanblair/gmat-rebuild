//! The `bypass` mode: nothing asks, `forbidden` is still refused, the audit log is still written,
//! no action can set the mode, and the remembered mode file gives `bypass` or `ask` only.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use app_core::actions::{ActionSession, CallOutcome};
use app_core::audit::{Actor, AuditLog, AuditResult, RotationConfig};
use app_core::mode_store;
use app_core::permission_rules::PermissionRule;
use app_core::permissions::{
    Decision, PermissionMode, PermissionRequest, RiskClass, SessionAllowances, decide_with_rule,
};
use serde_json::json;

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct Env {
    root: PathBuf,
    workspace: PathBuf,
    mode_path: PathBuf,
    audit_path: PathBuf,
}

impl Env {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "gmat-rebuild-bypass-{label}-{}-{id}",
            std::process::id()
        ));
        let workspace = root.join("workspace");
        fs::create_dir_all(&workspace).expect("create workspace");
        fs::write(workspace.join("m.script"), "aaa foo bbb\n").expect("write mission");
        Self {
            mode_path: root.join("permission-mode.json"),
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

fn decide_in(mode: PermissionMode, risk: RiskClass, rule: Option<PermissionRule>) -> Decision {
    let session = SessionAllowances::new();
    let request = PermissionRequest {
        mode,
        risk,
        action: "script.edit",
        arg_digest: "digest",
    };
    decide_with_rule(Actor::Agent, request, &session, rule, None).decision
}

#[test]
fn bypass_allows_read_edit_and_external_without_asking() {
    assert_eq!(
        decide_in(PermissionMode::Bypass, RiskClass::Read, None),
        Decision::Allow
    );
    assert_eq!(
        decide_in(PermissionMode::Bypass, RiskClass::Edit, None),
        Decision::Allow
    );
    assert_eq!(
        decide_in(PermissionMode::Bypass, RiskClass::External, None),
        Decision::Allow
    );
}

#[test]
fn bypass_still_refuses_forbidden() {
    assert_eq!(
        decide_in(PermissionMode::Bypass, RiskClass::Forbidden, None),
        Decision::Refuse
    );
    assert_eq!(
        decide_in(
            PermissionMode::Bypass,
            RiskClass::Forbidden,
            Some(PermissionRule::Allow)
        ),
        Decision::Refuse
    );
}

#[test]
fn a_user_rule_can_still_tighten_bypass() {
    assert_eq!(
        decide_in(
            PermissionMode::Bypass,
            RiskClass::Edit,
            Some(PermissionRule::Refuse)
        ),
        Decision::Refuse
    );
    assert_eq!(
        decide_in(
            PermissionMode::Bypass,
            RiskClass::Edit,
            Some(PermissionRule::Ask)
        ),
        Decision::Ask
    );
    assert_eq!(
        decide_in(
            PermissionMode::Bypass,
            RiskClass::External,
            Some(PermissionRule::Refuse)
        ),
        Decision::Refuse
    );
}

#[test]
fn an_edit_completes_in_bypass_and_is_audited() {
    let env = Env::new("edit");
    let session = env.session();
    session.set_mode(PermissionMode::Bypass).expect("mode");
    let outcome = session
        .agent_handle()
        .call("script.edit", edit_args())
        .expect("call");
    assert!(matches!(outcome, CallOutcome::Completed { .. }));

    let actions = env.audit_actions();
    assert!(
        actions
            .iter()
            .any(|(actor, name, result)| *actor == Actor::User
                && name == "permission.mode"
                && *result == AuditResult::Recorded),
        "mode change is audited: {actions:?}"
    );
    assert!(
        actions
            .iter()
            .any(|(actor, name, _)| *actor == Actor::Agent && name == "script.edit"),
        "the agent's edit is audited: {actions:?}"
    );
}

#[test]
fn no_action_can_set_the_mode() {
    let env = Env::new("no-action");
    let session = env.session();
    session.set_mode(PermissionMode::Ask).expect("mode");
    let refused = session
        .agent_handle()
        .call("permission.mode", json!({ "mode": "bypass" }));
    assert!(refused.is_err(), "no action named permission.mode");
    assert_eq!(session.mode().expect("mode"), PermissionMode::Ask);
}

#[test]
fn the_remembered_mode_round_trips_through_a_restart() {
    let env = Env::new("round-trip");
    let first = env.session().with_mode_file(&env.mode_path);
    assert_eq!(first.mode().expect("mode"), PermissionMode::Ask);

    first.set_mode(PermissionMode::Bypass).expect("save bypass");
    let restarted = env.session().with_mode_file(&env.mode_path);
    assert_eq!(restarted.mode().expect("mode"), PermissionMode::Bypass);

    restarted.set_mode(PermissionMode::Ask).expect("save ask");
    let again = env.session().with_mode_file(&env.mode_path);
    assert_eq!(again.mode().expect("mode"), PermissionMode::Ask);
}

#[test]
fn other_modes_are_remembered_as_ask() {
    let env = Env::new("other-modes");
    let session = env.session().with_mode_file(&env.mode_path);
    session.set_mode(PermissionMode::Bypass).expect("bypass");
    session.set_mode(PermissionMode::Auto).expect("auto");
    assert_eq!(mode_store::load(&env.mode_path), PermissionMode::Ask);
    let restarted = env.session().with_mode_file(&env.mode_path);
    assert_eq!(restarted.mode().expect("mode"), PermissionMode::Ask);
}

#[test]
fn a_mode_file_in_the_mission_folder_is_ignored() {
    let env = Env::new("in-workspace");
    let planted = env.workspace.join("permission-mode.json");
    mode_store::save(&planted, PermissionMode::Bypass).expect("plant the file");
    let session = env.session().with_mode_file(&planted);
    assert_eq!(session.mode().expect("mode"), PermissionMode::Ask);
}

#[test]
fn a_mode_file_behind_a_linked_folder_is_ignored() {
    let env = Env::new("linked-folder");
    let planted = env.workspace.join("permission-mode.json");
    mode_store::save(&planted, PermissionMode::Bypass).expect("plant the file");
    let link = env.workspace.with_file_name("settings-link");
    std::os::unix::fs::symlink(&env.workspace, &link).expect("link the folder");
    let through_link = link.join("permission-mode.json");
    assert_eq!(mode_store::load(&through_link), PermissionMode::Ask);
}

#[test]
fn a_missing_mode_file_gives_ask() {
    let env = Env::new("missing");
    assert_eq!(mode_store::load(&env.mode_path), PermissionMode::Ask);
    let session = env.session().with_mode_file(&env.mode_path);
    assert_eq!(session.mode().expect("mode"), PermissionMode::Ask);
}

#[test]
fn a_broken_mode_file_gives_ask() {
    let env = Env::new("broken");
    let cases = [
        "not json at all",
        r#"{"version":1,"mode":"bypass","extra":true}"#,
        r#"{"version":2,"mode":"bypass"}"#,
        r#"{"version":1,"mode":"auto"}"#,
        r#"{"version":1,"mode":"BYPASS"}"#,
    ];
    for text in cases {
        fs::create_dir_all(&env.root).expect("root");
        fs::write(&env.mode_path, text).expect("write");
        assert_eq!(
            mode_store::load(&env.mode_path),
            PermissionMode::Ask,
            "{text}"
        );
    }
}

#[test]
fn a_large_mode_file_gives_ask() {
    let env = Env::new("large");
    fs::create_dir_all(&env.root).expect("root");
    let padding = " ".repeat(mode_store::MAX_MODE_FILE_BYTES as usize + 10);
    let text = format!(r#"{{"version":1,"mode":"bypass"{padding}}}"#);
    fs::write(&env.mode_path, text).expect("write");
    assert_eq!(mode_store::load(&env.mode_path), PermissionMode::Ask);
}

#[test]
fn a_folder_in_place_of_the_mode_file_gives_ask() {
    let env = Env::new("folder");
    fs::create_dir_all(&env.mode_path).expect("folder");
    assert_eq!(mode_store::load(&env.mode_path), PermissionMode::Ask);
}

#[cfg(unix)]
#[test]
fn a_linked_mode_file_gives_ask() {
    let env = Env::new("linked");
    fs::create_dir_all(&env.root).expect("root");
    let target = env.root.join("real.json");
    fs::write(&target, r#"{"version":1,"mode":"bypass"}"#).expect("write target");
    std::os::unix::fs::symlink(&target, &env.mode_path).expect("link");
    assert_eq!(mode_store::load(&env.mode_path), PermissionMode::Ask);
    let session = env.session().with_mode_file(&env.mode_path);
    assert_eq!(session.mode().expect("mode"), PermissionMode::Ask);
}

#[test]
fn a_saved_bypass_file_is_read_as_bypass() {
    let env = Env::new("valid");
    fs::create_dir_all(&env.root).expect("root");
    fs::write(&env.mode_path, r#"{"version":1,"mode":"bypass"}"#).expect("write");
    assert_eq!(mode_store::load(&env.mode_path), PermissionMode::Bypass);
}
