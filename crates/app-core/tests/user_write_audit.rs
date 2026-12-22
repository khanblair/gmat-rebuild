//! Every refusal and failure of a write made as the user leaves an audit line: oversized
//! arguments, a refused path, arguments that do not parse, and a write that fails.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use app_core::actions::{ActionSession, MAX_ARG_BYTES};
use app_core::audit::{Actor, AuditEntry, AuditLog, AuditResult, RotationConfig};
use serde_json::json;

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct Env {
    root: PathBuf,
    workspace: PathBuf,
    audit_path: PathBuf,
}

impl Env {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "gmat-rebuild-user-write-{label}-{}-{id}",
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

    fn entries(&self, audit: &AuditLog) -> Vec<AuditEntry> {
        audit.read_all().expect("read audit").entries
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Asserts that exactly one new user line was added, with `action` and `result`.
fn assert_one_new_line(
    audit: &AuditLog,
    before: usize,
    env: &Env,
    action: &str,
    is_expected: impl Fn(&AuditResult) -> bool,
) {
    let entries = env.entries(audit);
    assert_eq!(entries.len(), before + 1, "one audit line for the refusal");
    let line = entries.last().expect("a line");
    assert!(matches!(line.actor, Actor::User), "the line is the user's");
    assert_eq!(line.action, action);
    assert!(
        is_expected(&line.result),
        "unexpected result: {:?}",
        line.result
    );
}

#[test]
fn oversized_script_edit_as_the_user_is_audited() {
    let env = Env::new("oversized");
    let (session, audit) = env.session();
    let before = env.entries(&audit).len();
    let huge = "x".repeat(MAX_ARG_BYTES + 16);

    let result = session.run_as_user(
        "script.edit",
        json!({ "path": "a.script", "old_text": huge, "new_text": "" }),
    );

    assert!(result.is_err(), "oversized arguments are refused");
    assert_one_new_line(&audit, before, &env, "script.edit", |r| {
        matches!(r, AuditResult::Refused)
    });
}

#[test]
fn refused_path_for_script_edit_as_the_user_is_audited() {
    let env = Env::new("refused-path");
    let (session, audit) = env.session();
    let before = env.entries(&audit).len();

    let result = session.run_as_user(
        "script.edit",
        json!({ "path": "../escape.script", "old_text": "", "new_text": "x" }),
    );

    assert!(result.is_err(), "a path outside the workspace is refused");
    assert_one_new_line(&audit, before, &env, "script.edit", |r| {
        matches!(r, AuditResult::Refused)
    });
    assert!(
        !env.workspace
            .parent()
            .expect("parent")
            .join("escape.script")
            .exists()
    );
}

#[test]
fn script_edit_arguments_that_do_not_parse_are_audited() {
    let env = Env::new("bad-args");
    let (session, audit) = env.session();
    let before = env.entries(&audit).len();

    // `new_text` is missing.
    let result = session.run_as_user("script.edit", json!({ "path": "a.script", "old_text": "" }));

    assert!(result.is_err());
    assert_one_new_line(&audit, before, &env, "script.edit", |r| {
        matches!(r, AuditResult::Refused)
    });
}

#[test]
fn mission_new_that_fails_as_the_user_is_audited() {
    let env = Env::new("mission-new-fail");
    let (session, audit) = env.session();
    fs::write(env.workspace.join("taken.script"), "Create Spacecraft A;\n").expect("seed");
    let before = env.entries(&audit).len();

    let result = session.run_as_user("mission.new", json!({ "path": "taken.script" }));

    assert!(result.is_err(), "an existing mission is not overwritten");
    assert_one_new_line(&audit, before, &env, "mission.new", |r| {
        matches!(r, AuditResult::Failed)
    });
    assert_eq!(
        fs::read_to_string(env.workspace.join("taken.script")).expect("read"),
        "Create Spacecraft A;\n",
        "the file is untouched"
    );
}

#[test]
fn script_edit_that_fails_as_the_user_is_audited_once() {
    let env = Env::new("edit-fail");
    let (session, audit) = env.session();
    fs::write(env.workspace.join("a.script"), "Create Spacecraft A;\n").expect("seed");
    let before = env.entries(&audit).len();

    // The old text does not match the file, so the write is refused before it starts.
    let result = session.run_as_user(
        "script.edit",
        json!({ "path": "a.script", "old_text": "Create Spacecraft Z;\n", "new_text": "x" }),
    );

    assert!(result.is_err());
    assert_eq!(env.entries(&audit).len(), before + 1, "one line, not two");
}
