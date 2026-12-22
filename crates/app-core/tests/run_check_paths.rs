//! Pre-run check: which output and include paths count as inside the workspace,
//! and what a load error reports. Each test uses a fake checker. The real check
//! on the fixtures is in `run_check_live.rs`.

mod common;

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use app_core::actions::{ActionSession, CallOutcome, MINIMAL_MISSION_SCRIPT};
use app_core::audit::{AuditLog, RotationConfig};
use app_core::permissions::PermissionMode;
use app_core::run_check::{RunChecker, RunFinding};
use app_core::run_registry::{LaunchedRun, RunControl, RunLaunchError, RunLauncher};
use common::{file, output, with};
use engine_client::{CheckError, LaunchConfig, RunEnd, RunEvent};
use engine_protocol::{CheckResultFrame, EndStatus};
use futures::SinkExt;
use futures::channel::mpsc::{self, Sender};
use serde_json::{Value, json};

/// The reserved folder that agent file actions refuse (`RESERVED_DIR`).
const RESERVED: &str = ".gmat-rebuild";

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A workspace with `m.script` in it, removed when the test ends.
struct Env {
    root: PathBuf,
    workspace: PathBuf,
}

impl Env {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "gmat-run-check-paths-{label}-{}-{id}",
            std::process::id()
        ));
        let workspace = root.join("workspace");
        fs::create_dir_all(&workspace).expect("workspace");
        fs::write(workspace.join("m.script"), MINIMAL_MISSION_SCRIPT).expect("mission");
        Self { root, workspace }
    }

    fn audit(&self) -> Arc<AuditLog> {
        let path = self.root.join("audit.jsonl");
        Arc::new(AuditLog::open(path, RotationConfig::default()).expect("audit"))
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Counts launches.
#[derive(Default)]
struct Launches {
    count: Mutex<usize>,
}

struct Launcher(Arc<Launches>);

/// Holds the event sender. A stop sends `Ended`, so the follow thread ends
/// when the registry is dropped.
struct Control {
    sender: Mutex<Option<Sender<RunEvent>>>,
}

impl RunControl for Control {
    fn start(&self) -> Result<(), RunLaunchError> {
        Ok(())
    }

    fn stop(&self) -> Result<(), RunLaunchError> {
        let Some(mut sender) = self.sender.lock().unwrap().take() else {
            return Ok(());
        };
        futures::executor::block_on(sender.send(RunEvent::Ended(RunEnd {
            status: EndStatus::Stopped,
            engine_status: None,
            plot_points_dropped: 0,
            reason: Some("fake stop".to_string()),
        })))
        .map_err(|_| RunLaunchError::Message("fake receiver closed".to_string()))
    }
}

impl RunLauncher for Launcher {
    fn launch(&self, _config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError> {
        *self.0.count.lock().unwrap() += 1;
        let (sender, receiver) = mpsc::channel(16);
        Ok(LaunchedRun {
            control: Box::new(Control {
                sender: Mutex::new(Some(sender)),
            }),
            events: receiver,
        })
    }
}

type Report = dyn Fn(&LaunchConfig) -> Result<CheckResultFrame, CheckError> + Send + Sync;

/// A checker that answers with the report built by the closure.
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

fn make_session(
    env: &Env,
    launches: &Arc<Launches>,
    report: Box<Report>,
    mode: PermissionMode,
) -> ActionSession {
    let session = ActionSession::new(&env.workspace, env.audit())
        .expect("session")
        .with_engine_paths("host", "engine")
        .with_run_checker(Arc::new(Scripted(report)))
        .with_run_launcher(Arc::new(Launcher(Arc::clone(launches))));
    session.set_mode(mode).expect("mode");
    session
}

fn start_args() -> Value {
    json!({ "path": "m.script" })
}

fn pending_findings(session: &ActionSession, id: &str) -> Vec<RunFinding> {
    session
        .pending_requests()
        .expect("pending")
        .into_iter()
        .find(|p| p.id == id)
        .expect("pending request is listed")
        .findings
}

/// Ask mode asks for an edit; auto mode runs it. An edit has no findings.
fn assert_edit(session: &ActionSession, mode: PermissionMode, label: &str) {
    let outcome = session.agent_handle().call("run.start", start_args());
    match (mode, outcome) {
        (PermissionMode::Ask, Ok(CallOutcome::Pending { request })) => {
            let shown = pending_findings(session, &request.id);
            assert!(shown.is_empty(), "{label} in ask: {shown:?}");
        }
        (PermissionMode::Auto, Ok(CallOutcome::Completed { .. })) => {}
        (mode, other) => panic!("{label} in {mode:?}: expected an edit, got {other:?}"),
    }
}

#[test]
fn an_output_inside_the_workspace_is_edit_in_ask_and_auto() {
    for mode in [PermissionMode::Ask, PermissionMode::Auto] {
        let env = Env::new("output-in");
        let out = env.workspace.join("out.txt").display().to_string();
        let report = Box::new(move |_: &LaunchConfig| with(|r| r.outputs.push(output(&out))));
        let launches = Arc::new(Launches::default());
        let session = make_session(&env, &launches, report, mode);
        assert_edit(&session, mode, "output inside the workspace");
    }
}

#[test]
fn a_hashed_include_listed_in_the_report_is_edit_in_ask_and_auto() {
    for mode in [PermissionMode::Ask, PermissionMode::Auto] {
        let env = Env::new("include");
        fs::write(
            env.workspace.join("inc.script"),
            "Create Variable Included;\n",
        )
        .expect("include file");
        fs::write(env.workspace.join("m.script"), "#Include 'inc.script'\n").expect("mission");
        let inc = env.workspace.join("inc.script").display().to_string();
        let report =
            Box::new(move |_: &LaunchConfig| with(|r| r.files.push(file("include", &inc))));
        let launches = Arc::new(Launches::default());
        let session = make_session(&env, &launches, report, mode);
        assert_edit(&session, mode, "hashed include listed in the report");
    }
}

#[test]
fn an_output_under_the_reserved_folder_is_a_finding() {
    let env = Env::new("reserved");
    let out = env
        .workspace
        .join(RESERVED)
        .join("out.txt")
        .display()
        .to_string();
    let report = Box::new(move |_: &LaunchConfig| with(|r| r.outputs.push(output(&out))));
    let launches = Arc::new(Launches::default());
    let session = make_session(&env, &launches, report, PermissionMode::Auto);
    let id = match session.agent_handle().call("run.start", start_args()) {
        Ok(CallOutcome::Pending { request }) => request.id,
        other => panic!("expected an external start, got {other:?}"),
    };
    let findings = pending_findings(&session, &id);
    assert!(
        findings.iter().any(|f| f.kind == "output"),
        "reserved-folder output must be a finding: {findings:?}"
    );
    assert_eq!(*launches.count.lock().unwrap(), 0);
}

#[test]
fn a_load_error_names_its_lines_in_the_finding() {
    let env = Env::new("load-error");
    let report = Box::new(|_: &LaunchConfig| {
        Err(CheckError::LoadError {
            message: "unexpected token".to_string(),
            lines: vec![3, 7],
        })
    });
    let launches = Arc::new(Launches::default());
    let session = make_session(&env, &launches, report, PermissionMode::Ask);
    let id = match session.agent_handle().call("run.start", start_args()) {
        Ok(CallOutcome::Pending { request }) => request.id,
        other => panic!("expected a pending request, got {other:?}"),
    };
    let findings = pending_findings(&session, &id);
    let found = findings
        .iter()
        .find(|f| f.kind == "check-failed")
        .expect("a check-failed finding");
    assert_eq!(found.name, "unexpected token");
    assert_eq!(found.location, "lines 3, 7");
}
