//! Pre-run check: the risk class a report gives a run start, and what the
//! session does with that class. Each test uses a fake checker. The real check
//! on the fixtures is in `run_check_live.rs`.

mod common;

use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use app_core::actions::{
    ActionError, ActionHandle, ActionSession, CallOutcome, MINIMAL_MISSION_SCRIPT, PendingRequest,
};
use app_core::audit::{AuditLog, RotationConfig};
use app_core::permissions::PermissionMode;
use app_core::run_check::{CleanChecker, RunChecker};
use app_core::run_registry::{LaunchedRun, RunControl, RunLaunchError, RunLauncher};
use app_core::run_store::RunStore;
use common::{Build, call, external_cases, file, output, with};
use engine_client::{CheckError, LaunchConfig, RunEnd, RunEvent};
use engine_protocol::{CheckResultFrame, EndStatus};
use futures::SinkExt;
use futures::channel::mpsc::{self, Sender};
use serde_json::{Value, json};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A workspace with `m.script` in it, removed when the test ends.
struct Env {
    root: PathBuf,
    workspace: PathBuf,
}

impl Env {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = env::temp_dir().join(format!(
            "gmat-run-check-{label}-{}-{id}",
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

/// Holds the event sender. A stop sends `Ended`, as the engine host does, so the
/// follow thread ends when the registry is dropped.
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

/// A checker that answers with the report built by `report`, and records each call.
struct Scripted {
    report: Box<Report>,
    calls: AtomicUsize,
    check_dirs: Mutex<Vec<PathBuf>>,
}

impl Scripted {
    fn new(report: Box<Report>) -> Self {
        Self {
            report,
            calls: AtomicUsize::new(0),
            check_dirs: Mutex::new(Vec::new()),
        }
    }
}

impl RunChecker for Scripted {
    fn check(
        &self,
        config: LaunchConfig,
        _time_limit: Duration,
    ) -> Result<CheckResultFrame, CheckError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.check_dirs.lock().unwrap().push(config.run_dir.clone());
        (self.report)(&config)
    }
}

fn make_session(
    env: &Env,
    launches: &Arc<Launches>,
    checker: Arc<dyn RunChecker>,
    mode: PermissionMode,
) -> ActionSession {
    let session = ActionSession::new(&env.workspace, env.audit())
        .expect("session")
        .with_engine_paths("host", "engine")
        .with_run_checker(checker)
        .with_run_launcher(Arc::new(Launcher(Arc::clone(launches))));
    session.set_mode(mode).expect("mode");
    session
}

fn start_args() -> Value {
    json!({ "path": "m.script" })
}

/// Reports that the check has started, then blocks until the test sends `go`.
struct GatedChecker {
    started: Mutex<std::sync::mpsc::Sender<()>>,
    go: Mutex<std::sync::mpsc::Receiver<()>>,
}

impl RunChecker for GatedChecker {
    fn check(
        &self,
        _config: LaunchConfig,
        _time_limit: Duration,
    ) -> Result<CheckResultFrame, CheckError> {
        self.started.lock().unwrap().send(()).expect("started");
        self.go.lock().unwrap().recv().expect("go");
        with(|_| {})
    }
}

#[test]
fn a_mode_change_during_the_check_decides_the_start() {
    let env = Env::new("mode-change");
    let launches = Arc::new(Launches::default());
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let (go_tx, go_rx) = std::sync::mpsc::channel();
    let checker = Arc::new(GatedChecker {
        started: Mutex::new(started_tx),
        go: Mutex::new(go_rx),
    });
    let session = make_session(&env, &launches, checker, PermissionMode::Ask);
    let agent = session.agent_handle();
    let caller = std::thread::spawn(move || agent.call("run.start", start_args()));

    started_rx.recv().expect("check started");
    session
        .set_mode(PermissionMode::ReadOnly)
        .expect("read-only");
    go_tx.send(()).expect("go");
    let outcome = caller.join().expect("caller thread");

    assert!(
        matches!(outcome, Err(ActionError::PermissionRefused { .. })),
        "the mode after the check must refuse the start: {outcome:?}"
    );
    assert_eq!(*launches.count.lock().unwrap(), 0);
}

fn pending(session: &ActionSession, id: &str) -> PendingRequest {
    session
        .pending_requests()
        .expect("pending")
        .into_iter()
        .find(|p| p.id == id)
        .expect("pending request is listed")
}

fn runs_on_disk(env: &Env) -> usize {
    RunStore::open(&env.workspace)
        .expect("store")
        .list()
        .expect("list")
        .len()
}

#[test]
fn each_outside_effect_makes_a_start_external_in_ask_and_auto() {
    for (label, kind, report) in external_cases() {
        let build: Build = report;
        for mode in [PermissionMode::Ask, PermissionMode::Auto] {
            let env = Env::new("external");
            let launches = Arc::new(Launches::default());
            let checker = Arc::new(Scripted::new(Box::new(build)));
            let session = make_session(&env, &launches, checker.clone(), mode);
            let agent = session.agent_handle();

            let outcome = agent.call("run.start", start_args()).expect(label);
            let CallOutcome::Pending { request } = outcome else {
                panic!("{label} in {mode:?}: expected a pending request, got {outcome:?}");
            };
            let shown = pending(&session, &request.id);
            assert!(
                shown.findings.iter().any(|f| f.kind == kind),
                "{label} in {mode:?}: findings {:?}",
                shown.findings
            );
            assert_eq!(*launches.count.lock().unwrap(), 0, "{label}: no launch");
            assert_eq!(
                runs_on_disk(&env),
                0,
                "{label}: a check makes no run folder"
            );
            assert_eq!(checker.calls.load(Ordering::SeqCst), 1, "{label}");
            for dir in checker.check_dirs.lock().unwrap().iter() {
                assert!(!dir.exists(), "{label}: check folder was removed");
            }
        }
    }
}

#[test]
fn clean_report_is_edit_asks_in_ask_mode_runs_in_auto_and_is_refused_read_only() {
    let env = Env::new("clean-ask");
    let launches = Arc::new(Launches::default());
    let session = make_session(&env, &launches, Arc::new(CleanChecker), PermissionMode::Ask);
    let id = match session.agent_handle().call("run.start", start_args()) {
        Ok(CallOutcome::Pending { request }) => request.id,
        other => panic!("ask: expected pending, got {other:?}"),
    };
    assert!(pending(&session, &id).findings.is_empty());
    assert_eq!(*launches.count.lock().unwrap(), 0);

    let env = Env::new("clean-auto");
    let launches = Arc::new(Launches::default());
    let session = make_session(
        &env,
        &launches,
        Arc::new(CleanChecker),
        PermissionMode::Auto,
    );
    let outcome = session.agent_handle().call("run.start", start_args());
    assert!(
        matches!(outcome, Ok(CallOutcome::Completed { .. })),
        "auto: {outcome:?}"
    );
    assert_eq!(*launches.count.lock().unwrap(), 1);

    let env = Env::new("clean-read-only");
    let launches = Arc::new(Launches::default());
    let session = make_session(
        &env,
        &launches,
        Arc::new(CleanChecker),
        PermissionMode::ReadOnly,
    );
    let outcome = session.agent_handle().call("run.start", start_args());
    assert!(
        matches!(outcome, Err(ActionError::PermissionRefused { .. })),
        "read-only: {outcome:?}"
    );
    assert_eq!(*launches.count.lock().unwrap(), 0);
}

#[test]
fn output_inside_the_check_folder_is_clean() {
    let env = Env::new("inside-check");
    let launches = Arc::new(Launches::default());
    let report = Box::new(|config: &LaunchConfig| {
        let inside = config.run_dir.join("report.txt").display().to_string();
        with(|r| r.outputs.push(output(&inside)))
    });
    let checker = Arc::new(Scripted::new(report));
    let session = make_session(&env, &launches, checker, PermissionMode::Auto);
    let outcome = session.agent_handle().call("run.start", start_args());
    assert!(
        matches!(outcome, Ok(CallOutcome::Completed { .. })),
        "{outcome:?}"
    );
}

#[test]
fn an_input_listed_in_the_report_is_clean_only_when_it_is_the_mission() {
    let env = Env::new("mission-input");
    let launches = Arc::new(Launches::default());
    let mission = env.workspace.join("m.script").display().to_string();
    let report =
        Box::new(move |_config: &LaunchConfig| with(|r| r.files.push(file("input", &mission))));
    let session = make_session(
        &env,
        &launches,
        Arc::new(Scripted::new(report)),
        PermissionMode::Auto,
    );
    let outcome = session.agent_handle().call("run.start", start_args());
    assert!(
        matches!(outcome, Ok(CallOutcome::Completed { .. })),
        "{outcome:?}"
    );
}

#[test]
fn findings_are_capped_and_the_rest_are_counted() {
    let env = Env::new("cap");
    let launches = Arc::new(Launches::default());
    let report = Box::new(|_config: &LaunchConfig| {
        with(|r| {
            for _ in 0..25 {
                r.python_calls.push(call("python", "os.system"));
            }
        })
    });
    let session = make_session(
        &env,
        &launches,
        Arc::new(Scripted::new(report)),
        PermissionMode::Ask,
    );
    let id = match session.agent_handle().call("run.start", start_args()) {
        Ok(CallOutcome::Pending { request }) => request.id,
        other => panic!("expected pending, got {other:?}"),
    };
    let findings = pending(&session, &id).findings;
    assert_eq!(findings.len(), 21);
    // The test engine folder has no Python, so the setup finding comes first and is counted.
    assert_eq!(findings[0].kind, "python-setup");
    assert_eq!(findings[20].name, "6 more findings");
}

#[test]
fn mission_changed_during_the_check_refuses_the_start() {
    let env = Env::new("changed");
    let launches = Arc::new(Launches::default());
    let report = Box::new(|config: &LaunchConfig| {
        fs::write(&config.mission_script, "changed while checking\n").expect("write");
        with(|_| {})
    });
    let session = make_session(
        &env,
        &launches,
        Arc::new(Scripted::new(report)),
        PermissionMode::Auto,
    );
    let outcome = session.agent_handle().call("run.start", start_args());
    assert!(
        outcome.is_err(),
        "a changed mission must not start: {outcome:?}"
    );
    assert_eq!(*launches.count.lock().unwrap(), 0);
}

#[test]
fn the_session_lock_is_free_during_the_check() {
    let env = Env::new("lock-free");
    let launches = Arc::new(Launches::default());
    let slot: Arc<Mutex<Option<ActionHandle>>> = Arc::new(Mutex::new(None));
    let probe = Arc::clone(&slot);
    let report = Box::new(move |_config: &LaunchConfig| {
        let guard = probe.lock().unwrap();
        let handle = guard.as_ref().expect("handle");
        let read = handle.call("script.read", json!({ "path": "m.script" }));
        assert!(read.is_ok(), "read during check: {read:?}");
        with(|_| {})
    });
    let session = make_session(
        &env,
        &launches,
        Arc::new(Scripted::new(report)),
        PermissionMode::Auto,
    );
    *slot.lock().unwrap() = Some(session.agent_handle());
    let outcome = session.agent_handle().call("run.start", start_args());
    assert!(
        matches!(outcome, Ok(CallOutcome::Completed { .. })),
        "{outcome:?}"
    );
}

#[test]
fn a_user_run_is_not_checked() {
    let env = Env::new("user");
    let launches = Arc::new(Launches::default());
    let checker = Arc::new(Scripted::new(Box::new(|_| with(|_| {}))));
    let session = make_session(&env, &launches, checker.clone(), PermissionMode::Ask);
    session
        .run_as_user("run.start", start_args())
        .expect("user run starts");
    assert_eq!(checker.calls.load(Ordering::SeqCst), 0);
    assert_eq!(*launches.count.lock().unwrap(), 1);
}

#[test]
fn auto_mode_asks_for_an_external_start_and_an_edit_allowance_does_not_cover_it() {
    let env = Env::new("allowance");
    let launches = Arc::new(Launches::default());
    let report = Box::new(|_: &LaunchConfig| with(|r| r.python_calls.push(call("python", "x"))));
    let session = make_session(
        &env,
        &launches,
        Arc::new(Scripted::new(report)),
        PermissionMode::Ask,
    );
    let agent = session.agent_handle();
    session.allow_edit_for_session().expect("allow edit");
    let ask = agent.call("run.start", start_args());
    assert!(
        matches!(ask, Ok(CallOutcome::Pending { .. })),
        "ask: {ask:?}"
    );

    session.set_mode(PermissionMode::Auto).expect("auto");
    let auto = agent.call("run.start", start_args());
    assert!(
        matches!(auto, Ok(CallOutcome::Pending { .. })),
        "auto: {auto:?}"
    );
    assert_eq!(*launches.count.lock().unwrap(), 0);
    assert_eq!(runs_on_disk(&env), 0);
}
