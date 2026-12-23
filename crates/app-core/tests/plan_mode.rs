//! Plan mode through a real session: nothing that changes anything runs, no saved rule or
//! session allowance lifts it, only the user's approval moves the mode, and the agent and MCP
//! clients cannot change the mode.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use app_core::actions::{ActionError, ActionSession, CallOutcome};
use app_core::audit::{AuditLog, RotationConfig};
use app_core::permission_rules::PermissionRule;
use app_core::permissions::{
    Decision, PermissionMode, PermissionRequest, RiskClass, SessionAllowances, decide_with_rule,
};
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
            "gmat-rebuild-plan-mode-{label}-{}-{id}",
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

    fn mission_text(&self) -> String {
        fs::read_to_string(self.workspace.join("m.script")).expect("read mission")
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

fn is_refused(result: &Result<CallOutcome, ActionError>) -> bool {
    matches!(result, Err(ActionError::PermissionRefused { .. }))
}

#[test]
fn plan_mode_refuses_every_changing_action_for_the_agent_and_mcp() {
    let env = Env::new("matrix");
    let session = env.session();
    session.set_mode(PermissionMode::Plan).expect("enter plan");
    let agent = session.agent_handle();
    let mcp = session.mcp_handle();

    for spec in session.list_actions() {
        if spec.risk == RiskClass::Read {
            continue;
        }
        // Arbitrary arguments: the call may fail to parse, but it must never complete or ask.
        for result in [
            agent.call(spec.name, json!({})),
            mcp.call(spec.name, json!({})),
        ] {
            assert!(
                !matches!(
                    result,
                    Ok(CallOutcome::Completed { .. }) | Ok(CallOutcome::Pending { .. })
                ),
                "{} ran or queued in plan mode",
                spec.name
            );
        }
    }
    assert!(
        is_refused(&agent.call("script.edit", edit_args())),
        "a valid edit is refused in plan mode"
    );
    assert_eq!(
        env.mission_text(),
        "aaa foo bbb\n",
        "the mission is unchanged"
    );
}

#[test]
fn plan_mode_decisions_ignore_rules_and_allowances_for_every_changing_risk_class() {
    let mut allowances = SessionAllowances::new();
    // An allowance made in ask mode must not carry into plan mode.
    allowances
        .allow_for_session_as(
            app_core::audit::Actor::Agent,
            PermissionMode::Ask,
            RiskClass::Edit,
        )
        .expect("allow in ask");
    let rules = [
        None,
        Some(PermissionRule::Allow),
        Some(PermissionRule::Ask),
        Some(PermissionRule::Refuse),
    ];
    for risk in [RiskClass::Edit, RiskClass::External, RiskClass::Forbidden] {
        for rule in rules {
            for actor in [app_core::audit::Actor::Agent, app_core::audit::Actor::Mcp] {
                let request = PermissionRequest {
                    mode: PermissionMode::Plan,
                    risk,
                    action: "script.edit",
                    arg_digest: "digest",
                };
                let outcome = decide_with_rule(actor, request, &allowances, rule, None);
                assert_eq!(
                    outcome.decision,
                    Decision::Refuse,
                    "risk={risk:?} rule={rule:?} actor={actor:?}"
                );
            }
        }
    }
}

#[test]
fn plan_mode_still_allows_reads() {
    let env = Env::new("reads");
    let session = env.session();
    session.set_mode(PermissionMode::Plan).expect("enter plan");
    let agent = session.agent_handle();
    let result = agent.call("script.read", json!({ "path": "m.script" }));
    assert!(
        matches!(result, Ok(CallOutcome::Completed { .. })),
        "a read runs in plan mode: {result:?}"
    );
}

#[test]
fn a_saved_allow_rule_does_not_let_an_edit_through_in_plan_mode() {
    let env = Env::new("rule");
    let session = env.session().with_permission_rules(&env.rules_path);
    session
        .set_permission_rule("script.edit", Some(PermissionRule::Allow))
        .expect("save allow");
    session.set_mode(PermissionMode::Plan).expect("enter plan");

    assert!(is_refused(
        &session.mcp_handle().call("script.edit", edit_args())
    ));
    assert!(is_refused(
        &session.agent_handle().call("script.edit", edit_args())
    ));
    assert_eq!(env.mission_text(), "aaa foo bbb\n");
}

#[test]
fn a_pending_edit_from_ask_mode_is_cancelled_when_plan_mode_starts() {
    let env = Env::new("pending");
    let session = env.session();
    let agent = session.agent_handle();
    let asked = agent.call("script.edit", edit_args()).expect("call asks");
    assert!(matches!(asked, CallOutcome::Pending { .. }));

    session.set_mode(PermissionMode::Plan).expect("enter plan");
    assert!(session.pending_requests().expect("pending").is_empty());
    assert_eq!(env.mission_text(), "aaa foo bbb\n");
}

#[test]
fn allowing_edits_for_the_session_fails_in_plan_mode() {
    let env = Env::new("allow-plan");
    let session = env.session();
    session.set_mode(PermissionMode::Plan).expect("enter plan");
    assert!(session.allow_edit_for_session().is_err());
    assert!(
        session
            .allow_edit_for_session_as(app_core::audit::Actor::Mcp)
            .is_err()
    );
    assert!(session.session_allowances().expect("list").is_empty());
}

#[test]
fn the_agent_and_mcp_cannot_change_the_mode() {
    let env = Env::new("mode-action");
    let session = env.session();
    let agent = session.agent_handle();
    let mcp = session.mcp_handle();
    for name in ["permission.mode", "plan.approve", "plan.keep_planning"] {
        assert!(
            matches!(
                agent.call(name, json!({ "mode": "ask" })),
                Err(ActionError::UnknownAction { .. })
            ),
            "{name} is not an action for the agent"
        );
        assert!(
            matches!(
                mcp.call(name, json!({ "mode": "ask" })),
                Err(ActionError::UnknownAction { .. })
            ),
            "{name} is not an action for mcp"
        );
    }
    assert_eq!(session.mode().expect("mode"), PermissionMode::Ask);
}

#[test]
fn only_the_agent_proposes_a_plan_and_only_in_plan_mode() {
    let env = Env::new("propose");
    let session = env.session();
    let agent = session.agent_handle();
    let mcp = session.mcp_handle();

    assert!(
        agent
            .propose_plan("Read the mission, then edit it.")
            .is_err()
    );
    session.set_mode(PermissionMode::Plan).expect("enter plan");
    assert!(mcp.propose_plan("Edit the mission.").is_err());
    assert!(session.pending_plan().expect("plan").is_none());

    agent
        .propose_plan("  Read the mission, then edit it.  ")
        .expect("agent proposes in plan mode");
    assert_eq!(
        session.pending_plan().expect("plan").as_deref(),
        Some("Read the mission, then edit it.")
    );
}

#[test]
fn a_plan_is_checked_for_size_and_control_characters() {
    let env = Env::new("plan-text");
    let session = env.session();
    session.set_mode(PermissionMode::Plan).expect("enter plan");
    let agent = session.agent_handle();
    assert!(agent.propose_plan("   ").is_err());
    assert!(agent.propose_plan("a\u{0007}b").is_err());
    // One more than the limit in `action_plan.rs` (8,000 characters).
    let too_long = "x".repeat(8_001);
    assert!(agent.propose_plan(&too_long).is_err());
    assert!(session.pending_plan().expect("plan").is_none());
}

#[test]
fn approve_plan_fails_outside_plan_mode() {
    for mode in [
        PermissionMode::ReadOnly,
        PermissionMode::Ask,
        PermissionMode::Auto,
    ] {
        let env = Env::new("approve-other");
        let session = env.session();
        session.set_mode(mode).expect("set mode");
        assert!(session.approve_plan("").is_err(), "approve in {mode:?}");
        assert_eq!(session.mode().expect("mode"), mode, "mode unchanged");
    }
}

#[test]
fn approve_plan_fails_without_a_waiting_plan() {
    let env = Env::new("approve-none");
    let session = env.session();
    session.set_mode(PermissionMode::Plan).expect("enter plan");
    assert!(session.approve_plan("").is_err());
    assert_eq!(session.mode().expect("mode"), PermissionMode::Plan);
}

#[test]
fn approve_plan_refuses_a_replaced_plan() {
    let env = Env::new("approve-stale");
    let session = env.session();
    session.set_mode(PermissionMode::Plan).expect("enter plan");
    let agent = session.agent_handle();
    agent.propose_plan("First plan").expect("first plan");
    let first = app_core::audit::ArgumentDigest::of_str("First plan");
    agent.propose_plan("Second plan").expect("second plan");
    assert!(session.approve_plan(first.as_str()).is_err());
    assert_eq!(session.mode().expect("mode"), PermissionMode::Plan);
    assert_eq!(
        session.pending_plan().expect("plan").as_deref(),
        Some("Second plan")
    );
}

#[test]
fn rules_file_inside_the_workspace_is_ignored() {
    let env = Env::new("workspace-rules");
    let path = env.workspace.join("permission-rules.json");
    fs::write(&path, r#"{"version":1,"rules":{"script.edit":"allow"}}"#).expect("write rules");
    let session = env.session().with_permission_rules(path);
    let rules = session.permission_rules().expect("rules");
    assert!(rules.problem().is_some());
    assert_eq!(rules.rule_for("script.edit"), None);
}

#[test]
fn only_the_user_approval_moves_plan_mode_to_ask_and_then_edits_are_checked() {
    let env = Env::new("approve");
    let session = env.session();
    session.set_mode(PermissionMode::Plan).expect("enter plan");
    session
        .agent_handle()
        .propose_plan("Edit the mission.")
        .expect("propose");

    let digest = app_core::audit::ArgumentDigest::of_str("Edit the mission.");
    session
        .approve_plan(digest.as_str())
        .expect("user approves");
    assert_eq!(session.mode().expect("mode"), PermissionMode::Ask);
    assert!(session.pending_plan().expect("plan").is_none());

    // The plan grants nothing: the edit asks as usual.
    let asked = session
        .agent_handle()
        .call("script.edit", edit_args())
        .expect("call");
    assert!(matches!(asked, CallOutcome::Pending { .. }));
    assert_eq!(env.mission_text(), "aaa foo bbb\n");
}

#[test]
fn keep_planning_drops_the_plan_and_stays_in_plan_mode() {
    let env = Env::new("keep");
    let session = env.session();
    session.set_mode(PermissionMode::Plan).expect("enter plan");
    session
        .agent_handle()
        .propose_plan("Edit the mission.")
        .expect("propose");
    session.keep_planning().expect("keep planning");
    assert!(session.pending_plan().expect("plan").is_none());
    assert_eq!(session.mode().expect("mode"), PermissionMode::Plan);
}

#[test]
fn a_run_start_is_refused_in_plan_mode() {
    let env = Env::new("run");
    let session = env.session();
    session.set_mode(PermissionMode::Plan).expect("enter plan");
    let result = session
        .agent_handle()
        .call("run.start", json!({ "path": "m.script" }));
    assert!(
        !matches!(
            result,
            Ok(CallOutcome::Completed { .. }) | Ok(CallOutcome::Pending { .. })
        ),
        "a run does not start or queue in plan mode"
    );
}
