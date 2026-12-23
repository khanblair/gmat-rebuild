//! Undo through the action session: restores a user edit, and refuses when the file
//! changed after the edit. Each attempt leaves an audit line.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use app_core::actions::{ActionError, ActionSession};
use app_core::audit::{AuditLog, RotationConfig};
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
            "gmat-rebuild-undo-session-{label}-{}-{id}",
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
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn undo_restores_the_file_after_a_user_edit() {
    let env = Env::new("restore");
    fs::write(env.workspace.join("m.script"), "alpha beta\n").expect("write script");
    let (session, _audit) = env.session();

    session
        .run_as_user(
            "script.edit",
            json!({ "path": "m.script", "old_text": "alpha", "new_text": "gamma" }),
        )
        .expect("edit");
    let edited = fs::read_to_string(env.workspace.join("m.script")).expect("read");
    assert!(edited.contains("gamma"), "edit applied: {edited}");

    session.undo_last().expect("undo restores the file");
    let restored = fs::read_to_string(env.workspace.join("m.script")).expect("read");
    assert_eq!(restored, "alpha beta\n");
}

#[test]
fn undo_is_refused_after_an_outside_change_and_keeps_the_file() {
    let env = Env::new("conflict");
    fs::write(env.workspace.join("m.script"), "alpha beta\n").expect("write script");
    let (session, _audit) = env.session();

    session
        .run_as_user(
            "script.edit",
            json!({ "path": "m.script", "old_text": "alpha", "new_text": "gamma" }),
        )
        .expect("edit");
    // A change made outside the app after the edit.
    fs::write(env.workspace.join("m.script"), "outside change\n").expect("outside write");

    let err = session.undo_last().expect_err("undo must refuse");
    assert!(
        matches!(err, ActionError::Undo(_)),
        "conflict expected, got {err:?}"
    );
    let kept = fs::read_to_string(env.workspace.join("m.script")).expect("read");
    assert_eq!(
        kept, "outside change\n",
        "the outside change is not overwritten"
    );
}

#[test]
fn undo_with_no_steps_is_an_error_and_writes_an_audit_line() {
    let env = Env::new("empty");
    let (session, _audit) = env.session();

    assert!(session.undo_last().is_err(), "empty stack must not undo");
    let log = fs::read_to_string(&env.audit_path).expect("audit log");
    assert!(log.contains("undo"), "audit line for undo: {log}");
}
