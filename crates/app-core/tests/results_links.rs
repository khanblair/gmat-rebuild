//! Results paths, links and named pipes are refused or skipped, never followed.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use app_core::actions::{
    ActionError, ActionHandle, ActionOutput, ActionSession, CallOutcome, MINIMAL_MISSION_SCRIPT,
};
use app_core::audit::{AuditLog, RotationConfig};
use app_core::run_store::RunStore;
use app_core::runs::{RunOutcome, RunState};
use app_core::safe_file::SafeFileError;
use serde_json::{Value, json};

static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TestEnv {
    root: PathBuf,
    workspace: PathBuf,
}

impl TestEnv {
    fn new(label: &str) -> Self {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "gmat-rebuild-links-{label}-{}-{id}",
            std::process::id()
        ));
        let workspace = root.join("workspace");
        fs::create_dir_all(&workspace).expect("create workspace");
        Self { root, workspace }
    }

    fn session(&self) -> ActionSession {
        let audit_path = self.root.join("audit.jsonl");
        let audit =
            Arc::new(AuditLog::open(&audit_path, RotationConfig::default()).expect("audit"));
        ActionSession::new(&self.workspace, audit).expect("session")
    }

    /// Makes a run of `m.script` and saves it as ended with `outcome`.
    /// Returns the run id and the run's output folder.
    fn finished_run(&self, outcome: RunOutcome) -> (String, PathBuf) {
        put(
            &self.workspace,
            "m.script",
            MINIMAL_MISSION_SCRIPT.as_bytes(),
        );
        let store = RunStore::open(&self.workspace).expect("open store");
        let prepared = store.create("m.script").expect("create run");
        let mut record = prepared.record;
        record.state = RunState::Ended;
        record.outcome = Some(outcome);
        record.ended = Some("2026-12-22T10:00:00Z".to_string());
        store.save(&record).expect("save run");
        (record.id, prepared.output_dir)
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn put(dir: &Path, rel: &str, bytes: &[u8]) {
    let path = dir.join(rel);
    fs::create_dir_all(path.parent().expect("parent")).expect("create folder");
    fs::write(path, bytes).expect("write file");
}

fn call(handle: &ActionHandle, name: &str, args: Value) -> ActionOutput {
    match handle.call(name, args).expect("call succeeds") {
        CallOutcome::Completed { output } => output,
        other => panic!("expected completed, got {other:?}"),
    }
}

fn list_files(handle: &ActionHandle, run_id: &str) -> Vec<(String, u64)> {
    match call(handle, "results.list", json!({ "run_id": run_id })) {
        ActionOutput::ResultsList(list) => list
            .files
            .into_iter()
            .map(|file| (file.path, file.size_bytes))
            .collect(),
        other => panic!("expected results list, got {other:?}"),
    }
}

#[test]
fn symbolic_links_are_neither_listed_nor_followed() {
    let env = TestEnv::new("list");
    let (id, output) = env.finished_run(RunOutcome::Completed);
    let outside = env.root.join("outside");
    put(&outside, "secret.txt", b"secret");
    put(&output, "real.txt", b"real");
    symlink(outside.join("secret.txt"), output.join("link.txt")).expect("file link");
    symlink(&outside, output.join("linkdir")).expect("folder link");
    let agent = env.session().agent_handle();

    assert_eq!(list_files(&agent, &id), [("real.txt".to_string(), 4)]);
}

#[test]
fn escaping_or_odd_paths_are_refused() {
    let env = TestEnv::new("paths");
    let (id, output) = env.finished_run(RunOutcome::Completed);
    put(&output, "a.txt", b"a");
    let agent = env.session().agent_handle();

    for bad in [
        "../m.script",
        "/etc/passwd",
        "sub/../a.txt",
        "./a.txt",
        "",
        "a\u{0}b",
    ] {
        assert!(
            agent
                .call("results.read", json!({ "run_id": id, "path": bad }))
                .is_err(),
            "path {bad:?} should be refused"
        );
    }
}

#[test]
fn a_link_as_the_file_is_refused() {
    let env = TestEnv::new("link-file");
    let (id, output) = env.finished_run(RunOutcome::Completed);
    put(&output, "real.txt", b"real");
    symlink(output.join("real.txt"), output.join("link.txt")).expect("link");
    let agent = env.session().agent_handle();

    assert!(matches!(
        agent.call("results.read", json!({ "run_id": id, "path": "link.txt" })),
        Err(ActionError::SafeFile(SafeFileError::SymbolicLink { .. }))
    ));
}

#[test]
fn a_link_as_a_parent_folder_is_refused() {
    let env = TestEnv::new("link-parent");
    let (id, output) = env.finished_run(RunOutcome::Completed);
    let outside = env.root.join("outside");
    put(&outside, "f.txt", b"f");
    symlink(&outside, output.join("linkdir")).expect("folder link");
    let agent = env.session().agent_handle();

    assert!(matches!(
        agent.call(
            "results.read",
            json!({ "run_id": id, "path": "linkdir/f.txt" })
        ),
        Err(ActionError::SafeFile(SafeFileError::SymbolicLink { .. }))
    ));
}

#[test]
fn a_named_pipe_is_refused_without_blocking() {
    let env = TestEnv::new("pipe");
    let (id, output) = env.finished_run(RunOutcome::Completed);
    let pipe = output.join("pipe");
    let made = Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .expect("run mkfifo");
    assert!(made.success());
    let agent = env.session().agent_handle();

    assert!(
        agent
            .call("results.read", json!({ "run_id": id, "path": "pipe" }))
            .is_err()
    );
    assert!(list_files(&agent, &id).is_empty());
}

#[test]
fn a_link_as_the_output_folder_is_refused() {
    let env = TestEnv::new("link-output");
    let (id, output) = env.finished_run(RunOutcome::Completed);
    fs::remove_dir_all(&output).expect("remove output folder");
    let outside = env.root.join("outside");
    put(&outside, "a.txt", b"a");
    symlink(&outside, &output).expect("output link");
    let agent = env.session().agent_handle();

    assert!(matches!(
        agent.call("results.list", json!({ "run_id": id })),
        Err(ActionError::Run(_))
    ));
    assert!(matches!(
        agent.call("results.read", json!({ "run_id": id, "path": "a.txt" })),
        Err(ActionError::Run(_))
    ));
}
