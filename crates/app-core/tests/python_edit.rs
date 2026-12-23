//! The user may read and edit `.py` files in the Script tab. The agent and MCP may not read or
//! write them in any mode, a `.py` link to a file outside the workspace is refused for the user,
//! and `mission.open` and `run.start` still refuse a `.py` path. A run may not write a `.py`
//! output, results may not read or list one, and a pre-run check does not parse a `.py` include.

mod common;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use app_core::actions::{
    ActionError, ActionOutput, ActionSession, CallOutcome, MINIMAL_MISSION_SCRIPT,
};
use app_core::audit::{AuditLog, RotationConfig};
use app_core::permissions::PermissionMode;
use app_core::run_check::RunChecker;
use app_core::run_registry::{LaunchedRun, RunLaunchError, RunLauncher};
use app_core::run_store::RunStore;
use app_core::runs::{RunOutcome, RunState};
use app_core::script_facts::ScriptFacts;
use common::{output, with};
use engine_client::{CheckError, LaunchConfig};
use engine_protocol::CheckResultFrame;
use serde_json::json;

static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

const MODES: [PermissionMode; 4] = [
    PermissionMode::ReadOnly,
    PermissionMode::Plan,
    PermissionMode::Ask,
    PermissionMode::Auto,
];

struct Env {
    root: PathBuf,
    workspace: PathBuf,
    audit_path: PathBuf,
}

impl Env {
    fn new(label: &str) -> Self {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "gmat-rebuild-python-edit-{label}-{}-{id}",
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

    fn write_py(&self, text: &str) {
        fs::write(self.workspace.join("hello.py"), text).expect("write python file");
    }

    fn read_py(&self) -> String {
        fs::read_to_string(self.workspace.join("hello.py")).expect("read python file")
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn user_reads_and_edits_a_py_file_and_can_undo_the_edit() {
    let env = Env::new("user-edit");
    let session = env.session();
    env.write_py("print('alpha')\n");

    let read = session
        .run_as_user("script.read", json!({ "path": "hello.py" }))
        .expect("user read");
    match read {
        ActionOutput::ScriptRead { text, .. } => assert_eq!(text, "print('alpha')\n"),
        other => panic!("expected a read, got {other:?}"),
    }

    session
        .run_as_user(
            "script.edit",
            json!({ "path": "hello.py", "old_text": "alpha", "new_text": "beta" }),
        )
        .expect("user edit");
    assert_eq!(env.read_py(), "print('beta')\n");

    session.undo_last().expect("user undo");
    assert_eq!(env.read_py(), "print('alpha')\n");
}

#[test]
fn agent_and_mcp_cannot_read_or_write_a_py_file_in_any_mode() {
    let env = Env::new("agent-refused");
    let session = env.session();
    env.write_py("print('alpha')\n");

    for mode in MODES {
        session.set_mode(mode).expect("mode");
        for handle in [session.agent_handle(), session.mcp_handle()] {
            let read = handle.call("script.read", json!({ "path": "hello.py" }));
            assert!(
                matches!(read, Err(ActionError::UnsupportedExtension { .. })),
                "{mode:?}: read of a .py file must be refused: {read:?}"
            );
            let edit = handle.call(
                "script.edit",
                json!({ "path": "hello.py", "old_text": "alpha", "new_text": "beta" }),
            );
            assert!(
                matches!(edit, Err(ActionError::UnsupportedExtension { .. })),
                "{mode:?}: edit of a .py file must be refused: {edit:?}"
            );
        }
        assert!(
            session.pending_requests().expect("pending").is_empty(),
            "{mode:?}: no approval may be queued for a .py file"
        );
        assert_eq!(
            env.read_py(),
            "print('alpha')\n",
            "{mode:?}: file unchanged"
        );
    }
}

#[test]
fn user_cannot_open_a_py_link_to_a_file_outside_the_workspace() {
    let env = Env::new("py-link");
    let session = env.session();
    let outside = env.root.join("outside");
    fs::create_dir_all(&outside).expect("create outside folder");
    fs::write(outside.join("secret.py"), "SECRET\n").expect("write secret");
    symlink(outside.join("secret.py"), env.workspace.join("link.py")).expect("make link");

    let read = session.run_as_user("script.read", json!({ "path": "link.py" }));
    assert!(
        matches!(read, Err(ActionError::OutsideWorkspace { .. })),
        "read through the link must be refused: {read:?}"
    );

    let edit = session.run_as_user(
        "script.edit",
        json!({ "path": "link.py", "old_text": "SECRET", "new_text": "CHANGED" }),
    );
    assert!(
        matches!(edit, Err(ActionError::OutsideWorkspace { .. })),
        "edit through the link must be refused: {edit:?}"
    );
    assert_eq!(
        fs::read_to_string(outside.join("secret.py")).expect("read secret"),
        "SECRET\n"
    );
}

#[test]
fn mission_open_and_run_start_still_refuse_a_py_path() {
    let env = Env::new("mission-refuse");
    let session = env.session();
    env.write_py("print('alpha')\n");

    let user_open = session.run_as_user("mission.open", json!({ "path": "hello.py" }));
    assert!(
        matches!(user_open, Err(ActionError::UnsupportedExtension { .. })),
        "user mission.open must refuse a .py path: {user_open:?}"
    );
    let user_run = session.run_as_user("run.start", json!({ "path": "hello.py" }));
    assert!(
        matches!(user_run, Err(ActionError::UnsupportedExtension { .. })),
        "user run.start must refuse a .py path: {user_run:?}"
    );

    let agent = session.agent_handle();
    let agent_open = agent.call("mission.open", json!({ "path": "hello.py" }));
    assert!(
        matches!(agent_open, Err(ActionError::UnsupportedExtension { .. })),
        "agent mission.open must refuse a .py path: {agent_open:?}"
    );
    let agent_run = agent.call("run.start", json!({ "path": "hello.py" }));
    assert!(
        matches!(agent_run, Err(ActionError::UnsupportedExtension { .. })),
        "agent run.start must refuse a .py path: {agent_run:?}"
    );
}

#[test]
fn agent_cannot_undo_the_users_py_edit_in_any_mode() {
    let env = Env::new("py-undo");
    let session = env.session();
    env.write_py("print('alpha')\n");

    let edit = session
        .run_as_user(
            "script.edit",
            json!({ "path": "hello.py", "old_text": "alpha", "new_text": "beta" }),
        )
        .expect("user edit");
    let digest = match edit {
        ActionOutput::ScriptEdit { after_digest, .. } => after_digest,
        other => panic!("expected a user edit, got {other:?}"),
    };

    // The agent names a `.script` path, so the path rule passes and only the caller guard can
    // refuse the undo of the newest step, which is the user's `.py` edit.
    for mode in MODES {
        session.set_mode(mode).expect("mode");
        let undo = session.agent_handle().call(
            "edit.undo",
            json!({ "path": "hello.script", "after_digest": digest }),
        );
        assert!(
            matches!(undo, Err(ActionError::UndoOfOtherCaller)),
            "{mode:?}: agent undo of the user's .py edit must be refused: {undo:?}"
        );
        let undo_py = session.agent_handle().call(
            "edit.undo",
            json!({ "path": "hello.py", "after_digest": digest }),
        );
        assert!(
            matches!(undo_py, Err(ActionError::UnsupportedExtension { .. })),
            "{mode:?}: agent edit.undo of a .py path must be refused: {undo_py:?}"
        );
        assert!(
            session.pending_requests().expect("pending").is_empty(),
            "{mode:?}: no approval may be queued for the user's step"
        );
        assert_eq!(env.read_py(), "print('beta')\n", "{mode:?}: file unchanged");
    }

    session.undo_last().expect("user undo");
    assert_eq!(env.read_py(), "print('alpha')\n");
}

/// A checker that answers with the report built by the closure.
type Report = dyn Fn(&LaunchConfig) -> Result<CheckResultFrame, CheckError> + Send + Sync;
struct Scripted(Box<Report>);

impl RunChecker for Scripted {
    fn check(
        &self,
        config: LaunchConfig,
        _time_limit: Duration,
    ) -> Result<CheckResultFrame, CheckError> {
        (self.0)(&config)
    }
}

/// Refuses any launch. A test that reaches a launch fails at the start outcome.
struct NoLaunch;

impl RunLauncher for NoLaunch {
    fn launch(&self, _config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError> {
        Err(RunLaunchError::Message("no run may start".to_string()))
    }
}

fn check_session(env: &Env, report: Box<Report>, mode: PermissionMode) -> ActionSession {
    let session = env
        .session()
        .with_engine_paths("host", "engine")
        .with_run_checker(Arc::new(Scripted(report)))
        .with_run_launcher(Arc::new(NoLaunch));
    session.set_mode(mode).expect("mode");
    session
}

#[test]
fn a_py_output_is_a_finding_in_ask_and_auto_mode() {
    for mode in [PermissionMode::Ask, PermissionMode::Auto] {
        for name in ["helper.py", "Helper.PY"] {
            let env = Env::new("py-output");
            fs::write(env.workspace.join("m.script"), MINIMAL_MISSION_SCRIPT).expect("mission");
            let path = env.workspace.join(name).display().to_string();
            let report = Box::new(move |_: &LaunchConfig| with(|r| r.outputs.push(output(&path))));
            let session = check_session(&env, report, mode);
            let id = match session
                .agent_handle()
                .call("run.start", json!({ "path": "m.script" }))
            {
                Ok(CallOutcome::Pending { request }) => request.id,
                other => panic!("{mode:?} {name}: expected a pending start, got {other:?}"),
            };
            let findings = session
                .pending_requests()
                .expect("pending")
                .into_iter()
                .find(|p| p.id == id)
                .expect("listed")
                .findings;
            assert!(
                findings.iter().any(|f| f.kind == "output"),
                "{mode:?} {name}: a .py output must be a finding: {findings:?}"
            );
        }
    }
}

#[test]
fn a_py_output_inside_the_run_output_folder_is_a_finding() {
    let env = Env::new("py-output-folder");
    fs::write(env.workspace.join("m.script"), MINIMAL_MISSION_SCRIPT).expect("mission");
    let report = Box::new(|config: &LaunchConfig| {
        let path = config.run_dir.join("helper.py").display().to_string();
        with(|r| r.outputs.push(output(&path)))
    });
    let session = check_session(&env, report, PermissionMode::Auto);
    match session
        .agent_handle()
        .call("run.start", json!({ "path": "m.script" }))
    {
        Ok(CallOutcome::Pending { request }) => {
            let findings = session
                .pending_requests()
                .expect("pending")
                .into_iter()
                .find(|p| p.id == request.id)
                .expect("listed")
                .findings;
            assert!(
                findings.iter().any(|f| f.kind == "output"),
                "a .py output in the run folder must be a finding: {findings:?}"
            );
        }
        other => panic!("expected an external start, got {other:?}"),
    }
}

/// Makes a saved run of `m.script` with `a.txt` and `helper.py` in its output folder.
fn finished_run_with_py(env: &Env) -> (String, PathBuf) {
    fs::write(env.workspace.join("m.script"), MINIMAL_MISSION_SCRIPT).expect("mission");
    let store = RunStore::open(&env.workspace).expect("open store");
    let prepared = store.create("m.script").expect("create run");
    let mut record = prepared.record;
    record.state = RunState::Ended;
    record.outcome = Some(RunOutcome::Completed);
    record.ended = Some("2026-12-22T10:00:00Z".to_string());
    store.save(&record).expect("save run");
    let out = prepared.output_dir;
    fs::create_dir_all(&out).expect("output folder");
    fs::write(out.join("a.txt"), b"hello").expect("write a.txt");
    fs::write(out.join("helper.py"), b"print('x')\n").expect("write helper.py");
    (record.id, out)
}

#[test]
fn results_read_refuses_a_py_file_and_results_list_leaves_it_out() {
    let env = Env::new("results-py");
    let (id, _) = finished_run_with_py(&env);
    let session = env.session();
    session.set_mode(PermissionMode::ReadOnly).expect("mode");

    let agent_read = session
        .agent_handle()
        .call("results_read", json!({ "run_id": id, "path": "helper.py" }));
    assert!(
        matches!(agent_read, Err(ActionError::UnsupportedExtension { .. })),
        "agent results.read of a .py file must be refused: {agent_read:?}"
    );
    let user_read =
        session.run_as_user("results.read", json!({ "run_id": id, "path": "helper.py" }));
    assert!(
        matches!(user_read, Err(ActionError::UnsupportedExtension { .. })),
        "user results.read of a .py file must be refused: {user_read:?}"
    );

    let listed = match session
        .agent_handle()
        .call("results.list", json!({ "run_id": id }))
    {
        Ok(CallOutcome::Completed {
            output: ActionOutput::ResultsList(list),
        }) => list.files,
        other => panic!("expected a results list, got {other:?}"),
    };
    let names: Vec<&str> = listed.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(names, ["a.txt"], "the .py file must not be listed");
}

#[test]
fn a_py_include_is_not_parsed() {
    let env = Env::new("py-include");
    let dir = fs::canonicalize(&env.workspace).expect("canonical workspace");
    let mission = dir.join("m.script");
    fs::write(dir.join("inc.py"), "Target DC1;\n").expect("py include");
    fs::write(dir.join("inc.script"), "Target DC1;\n").expect("script include");

    // Control: the same text in a `.script` include is read, so the solver is seen.
    let read = ScriptFacts::analyze(&dir, &mission, b"#Include 'inc.script'\n");
    assert!(read.has_solver_command(), "a .script include must be read");
    assert!(!read.creates_function(), "a readable include is not a risk");

    // The `.py` include is treated as unreadable: its text is not parsed.
    let facts = ScriptFacts::analyze(&dir, &mission, b"#Include 'inc.py'\n");
    assert!(
        !facts.has_solver_command(),
        "a .py include must not be parsed"
    );
    assert!(facts.creates_function(), "an unreadable include is a risk");
}
