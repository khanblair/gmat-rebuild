//! `edit.undo` for the agent: undoes only the named newest edit, refuses otherwise, and follows
//! the mode table (`edit` risk: refused in plan, asks in ask, runs in auto). Also checks that
//! `run.pause` and `run.resume` follow the same `edit` row.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use app_core::actions::{ActionError, ActionOutput, ActionSession, CallOutcome};
use app_core::audit::{AuditLog, RotationConfig};
use app_core::permissions::PermissionMode;
use serde_json::json;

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
            "gmat-rebuild-edit-undo-{label}-{}-{id}",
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

    fn session(&self) -> ActionSession {
        let audit =
            Arc::new(AuditLog::open(&self.audit_path, RotationConfig::default()).expect("audit"));
        ActionSession::new(&self.workspace, audit).expect("session")
    }

    fn read(&self) -> String {
        fs::read_to_string(self.workspace.join("m.script")).expect("read script")
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Runs one edit through the agent handle and returns the digest it left the file with.
fn edit(session: &ActionSession, old: &str, new: &str) -> String {
    let agent = session.agent_handle();
    let outcome = agent
        .call(
            "script.edit",
            json!({ "path": "m.script", "old_text": old, "new_text": new }),
        )
        .expect("edit call");
    match outcome {
        CallOutcome::Completed {
            output: ActionOutput::ScriptEdit { after_digest, .. },
        } => after_digest,
        other => panic!("expected a completed edit, got {other:?}"),
    }
}

/// Two edits on one file: "alpha beta" -> "gamma beta" -> "gamma delta". Returns both digests.
fn two_edits(env: &Env, session: &ActionSession) -> (String, String) {
    fs::write(env.workspace.join("m.script"), "alpha beta\n").expect("write script");
    session.set_mode(PermissionMode::Auto).expect("auto mode");
    let first = edit(session, "alpha", "gamma");
    let second = edit(session, "beta", "delta");
    (first, second)
}

#[test]
fn named_newest_edit_is_undone_and_an_older_one_is_refused() {
    let env = Env::new("named");
    let session = env.session();
    let (first, second) = two_edits(&env, &session);
    let agent = session.agent_handle();

    // The older edit is not the newest step: refused, nothing changes.
    let refused = agent.call(
        "edit.undo",
        json!({ "path": "m.script", "after_digest": first }),
    );
    assert!(
        matches!(refused, Err(ActionError::UndoNotNewest { .. })),
        "older edit must be refused: {refused:?}"
    );
    assert_eq!(env.read(), "gamma delta\n");

    // The newest edit is undone, and the file goes back to its state before that edit.
    let undone = agent.call(
        "edit.undo",
        json!({ "path": "m.script", "after_digest": second }),
    );
    assert!(
        matches!(
            undone,
            Ok(CallOutcome::Completed {
                output: ActionOutput::EditUndo { .. }
            })
        ),
        "newest edit must undo: {undone:?}"
    );
    assert_eq!(env.read(), "gamma beta\n");
}

#[test]
fn edit_undo_is_refused_in_plan_mode() {
    let env = Env::new("plan");
    let session = env.session();
    let (_first, second) = two_edits(&env, &session);
    session.set_mode(PermissionMode::Plan).expect("plan mode");

    let result = session.agent_handle().call(
        "edit.undo",
        json!({ "path": "m.script", "after_digest": second }),
    );
    assert!(
        matches!(result, Err(ActionError::PermissionRefused { .. })),
        "plan mode must refuse an edit risk action: {result:?}"
    );
    assert_eq!(env.read(), "gamma delta\n");
}

#[test]
fn edit_undo_queues_for_approval_in_ask_mode_and_restores_on_approve() {
    let env = Env::new("ask");
    let session = env.session();
    let (_first, second) = two_edits(&env, &session);
    session.set_mode(PermissionMode::Ask).expect("ask mode");

    let pending = session.agent_handle().call(
        "edit.undo",
        json!({ "path": "m.script", "after_digest": second }),
    );
    let request = match pending {
        Ok(CallOutcome::Pending { request }) => request,
        other => panic!("ask mode must queue the undo: {other:?}"),
    };
    assert_eq!(
        env.read(),
        "gamma delta\n",
        "nothing changes before approval"
    );

    let approved = session.approve(&request.id).expect("approve undo");
    assert!(matches!(approved, ActionOutput::EditUndo { .. }));
    assert_eq!(env.read(), "gamma beta\n");
}

/// Makes one edit as the user and returns the digest the file has after it.
fn user_edit(session: &ActionSession, old: &str, new: &str) -> String {
    let output = session
        .run_as_user(
            "script.edit",
            json!({ "path": "m.script", "old_text": old, "new_text": new }),
        )
        .expect("user edit");
    match output {
        ActionOutput::ScriptEdit { after_digest, .. } => after_digest,
        other => panic!("expected a user edit, got {other:?}"),
    }
}

#[test]
fn agent_undo_of_a_user_step_is_refused_in_every_mode() {
    let env = Env::new("user-step");
    let session = env.session();
    fs::write(env.workspace.join("m.script"), "alpha beta\n").expect("write script");
    session.set_mode(PermissionMode::Auto).expect("auto mode");
    let after_user = user_edit(&session, "alpha", "gamma");
    let agent = session.agent_handle();

    for mode in [
        PermissionMode::Plan,
        PermissionMode::Ask,
        PermissionMode::Auto,
    ] {
        session.set_mode(mode).expect("mode");
        let result = agent.call(
            "edit.undo",
            json!({ "path": "m.script", "after_digest": after_user }),
        );
        assert!(
            matches!(result, Err(ActionError::UndoOfOtherCaller)),
            "{mode:?}: agent must not undo the user's step: {result:?}"
        );
        assert!(
            session.pending_requests().expect("pending").is_empty(),
            "{mode:?}: no approval may be queued for a user step"
        );
        assert_eq!(env.read(), "gamma beta\n", "{mode:?}: file unchanged");
    }

    // The user's own undo of that step still works.
    session.undo_last().expect("user undo");
    assert_eq!(env.read(), "alpha beta\n");
}

#[test]
fn approval_of_an_agent_undo_is_refused_when_the_user_edited_after_it_was_queued() {
    let env = Env::new("user-after-queue");
    let session = env.session();
    let (_first, second) = two_edits(&env, &session);
    session.set_mode(PermissionMode::Ask).expect("ask mode");
    let request = match session.agent_handle().call(
        "edit.undo",
        json!({ "path": "m.script", "after_digest": second }),
    ) {
        Ok(CallOutcome::Pending { request }) => request,
        other => panic!("ask mode must queue the undo: {other:?}"),
    };
    user_edit(&session, "delta", "epsilon");

    let approved = session.approve(&request.id);
    assert!(
        matches!(approved, Err(ActionError::UndoOfOtherCaller)),
        "approval must not undo the user's newer step: {approved:?}"
    );
    assert_eq!(env.read(), "gamma epsilon\n");
}

#[test]
fn pending_agent_undo_carries_the_text_before_and_after_the_undo() {
    let env = Env::new("undo-texts");
    let session = env.session();
    let (_first, second) = two_edits(&env, &session);
    session.set_mode(PermissionMode::Ask).expect("ask mode");

    let request = match session.agent_handle().call(
        "edit.undo",
        json!({ "path": "m.script", "after_digest": second }),
    ) {
        Ok(CallOutcome::Pending { request }) => request,
        other => panic!("ask mode must queue the undo: {other:?}"),
    };
    let listed = session.pending_requests().expect("pending list");
    let item = listed
        .iter()
        .find(|item| item.id == request.id)
        .expect("the undo request is listed");
    assert_eq!(item.before, "gamma delta\n", "text the undo will revert");
    assert_eq!(item.after, "gamma beta\n", "text after the undo");
    assert!(item.changes_files);
}

#[test]
fn run_pause_and_resume_are_refused_in_plan_mode() {
    let env = Env::new("run-plan");
    let session = env.session();
    session.set_mode(PermissionMode::Plan).expect("plan mode");
    let agent = session.agent_handle();

    for name in ["run.pause", "run.resume"] {
        let result = agent.call(name, json!({ "run_id": "20261222-000000-000000" }));
        assert!(
            matches!(result, Err(ActionError::PermissionRefused { .. })),
            "{name} in plan mode: {result:?}"
        );
    }
}

#[test]
fn run_pause_of_an_unknown_run_is_an_error_in_auto_mode() {
    let env = Env::new("run-auto");
    let session = env.session();
    session.set_mode(PermissionMode::Auto).expect("auto mode");

    let result = session
        .agent_handle()
        .call("run.pause", json!({ "run_id": "20261222-000000-000000" }));
    assert!(
        matches!(result, Err(ActionError::Run(_))),
        "a run that is not live cannot be paused: {result:?}"
    );
}

#[test]
fn a_caller_cannot_undo_the_step_of_another_caller() {
    let env = Env::new("other-caller");
    let session = env.session();
    let (_first, second) = two_edits(&env, &session);

    let result = session.mcp_handle().call(
        "edit.undo",
        json!({ "path": "m.script", "after_digest": second }),
    );
    assert!(
        matches!(result, Err(ActionError::UndoOfOtherCaller)),
        "an MCP client must not undo the agent's step: {result:?}"
    );
    assert_eq!(env.read(), "gamma delta\n");
}
