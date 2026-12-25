//! Deleting every saved run of a workspace, on temporary workspaces only.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use app_core::RunDeleteError;
use app_core::actions::{ActionOutput, ActionSession, CallOutcome, MINIMAL_MISSION_SCRIPT};
use app_core::audit::{AuditLog, RotationConfig};
use app_core::run_registry::{LaunchedRun, RunControl, RunLaunchError, RunLauncher};
use app_core::run_store::RunStoreError;
use engine_client::{LaunchConfig, RunEnd, RunEvent};
use engine_protocol::EndStatus;
use futures::SinkExt;
use futures::channel::mpsc::{self, Sender};
use serde_json::json;

static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TestEnv {
    root: PathBuf,
    workspace: PathBuf,
    audit_path: PathBuf,
}

impl TestEnv {
    fn new(label: &str) -> Self {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "gmat-rebuild-run-delete-{label}-{}-{id}",
            std::process::id()
        ));
        let workspace = root.join("workspace");
        fs::create_dir_all(&workspace).expect("create workspace");
        fs::write(workspace.join("m.script"), MINIMAL_MISSION_SCRIPT).expect("write mission");
        let audit_path = root.join("audit.jsonl");
        Self {
            root,
            workspace,
            audit_path,
        }
    }

    fn session(&self) -> ActionSession {
        let audit = AuditLog::open(&self.audit_path, RotationConfig::default()).expect("audit");
        ActionSession::new(&self.workspace, Arc::new(audit)).expect("session")
    }

    fn runs(&self) -> PathBuf {
        self.workspace.join(".gmat-rebuild/runs")
    }

    /// A folder outside the workspace that holds one file, which must survive.
    fn outside(&self) -> PathBuf {
        let outside = self.root.join("outside");
        fs::create_dir_all(&outside).expect("outside folder");
        fs::write(outside.join("sentinel.txt"), "keep me").expect("sentinel");
        outside
    }

    /// A run folder with a record, an output file and a nested folder.
    fn add_run(&self, id: &str) -> PathBuf {
        let folder = self.runs().join(id);
        fs::create_dir_all(folder.join("output/.engine-paths")).expect("run folder");
        fs::write(folder.join("record.json"), "{}").expect("record");
        fs::write(folder.join("output/Report1.txt"), "data").expect("report");
        folder
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn assert_sentinel(outside: &std::path::Path) {
    let text = fs::read_to_string(outside.join("sentinel.txt")).expect("sentinel is still there");
    assert_eq!(text, "keep me");
}

fn assert_refused_link(result: Result<usize, RunDeleteError>) {
    assert!(
        matches!(
            result,
            Err(RunDeleteError::Store(RunStoreError::SymbolicLink { .. }))
        ),
        "expected a refused link, got {result:?}"
    );
}

#[test]
fn every_run_folder_goes_and_the_audit_log_stays() {
    let env = TestEnv::new("all");
    let session = env.session();
    env.add_run("20260101000000-0001");
    env.add_run("20260101000000-0002");
    // A record that cannot be read is still a run folder, so it is counted and removed.
    fs::write(
        env.runs().join("20260101000000-0002/record.json"),
        "not json",
    )
    .expect("record");
    // Not run folders: a name that is no run id, and a stray file.
    fs::create_dir_all(env.runs().join("not a run")).expect("other folder");
    fs::write(env.runs().join("note"), "x").expect("stray file");
    let other = env.workspace.join(".gmat-rebuild/undo-keep");
    fs::create_dir_all(&other).expect("other state");

    assert_eq!(session.run_folder_count().expect("count"), 2);
    assert_eq!(session.delete_all_runs().expect("delete"), 2);

    assert_eq!(session.run_folder_count().expect("count"), 0);
    assert!(!env.runs().join("20260101000000-0001").exists());
    assert!(env.runs().join("not a run").is_dir());
    assert!(env.runs().join("note").is_file());
    assert!(other.is_dir());
    assert!(env.workspace.join("m.script").is_file());
    let log = fs::read_to_string(&env.audit_path).expect("audit log");
    let line = log.lines().last().expect("audit line");
    assert!(line.contains("run.delete_all"), "{line}");
    assert!(line.contains("user"), "{line}");
}

#[test]
fn a_workspace_with_no_runs_deletes_nothing() {
    let env = TestEnv::new("none");
    let session = env.session();
    assert_eq!(session.run_folder_count().expect("count"), 0);
    assert_eq!(session.delete_all_runs().expect("delete"), 0);
}

#[test]
fn a_linked_run_folder_refuses_the_whole_delete() {
    let env = TestEnv::new("linked-run");
    let session = env.session();
    let outside = env.outside();
    let real = env.add_run("20260101000000-0001");
    symlink(&outside, env.runs().join("20260101000000-0002")).expect("link");

    assert_refused_link(session.delete_all_runs());

    assert!(real.join("record.json").is_file(), "nothing was removed");
    assert_sentinel(&outside);
}

#[test]
fn a_linked_runs_folder_is_refused() {
    let env = TestEnv::new("linked-runs");
    let session = env.session();
    let outside = env.outside();
    fs::create_dir_all(outside.join("20260101000000-0001")).expect("outside run");
    fs::create_dir_all(env.workspace.join(".gmat-rebuild")).expect("reserved");
    let _ = fs::remove_dir_all(env.runs());
    symlink(&outside, env.runs()).expect("link");

    assert_refused_link(session.delete_all_runs());

    assert!(outside.join("20260101000000-0001").is_dir());
    assert_sentinel(&outside);
}

#[test]
fn a_linked_reserved_folder_is_refused() {
    let env = TestEnv::new("linked-reserved");
    let session = env.session();
    let outside = env.outside();
    fs::create_dir_all(outside.join("runs/20260101000000-0001")).expect("outside run");
    let reserved = env.workspace.join(".gmat-rebuild");
    let _ = fs::remove_dir_all(&reserved);
    symlink(&outside, &reserved).expect("link");

    assert_refused_link(session.delete_all_runs());

    assert!(outside.join("runs/20260101000000-0001").is_dir());
    assert_sentinel(&outside);
}

#[test]
fn a_link_inside_a_run_is_removed_and_never_followed() {
    let env = TestEnv::new("link-inside");
    let session = env.session();
    let outside = env.outside();
    let run = env.add_run("20260101000000-0001");
    // The run host makes links such as these to the data folder of the GMAT install.
    symlink(&outside, run.join("output/.engine-paths/data")).expect("folder link");
    symlink(outside.join("sentinel.txt"), run.join("output/file-link")).expect("file link");

    assert_eq!(session.delete_all_runs().expect("delete"), 1);

    assert!(!run.exists());
    assert_sentinel(&outside);
}

/// Keeps each run live until the test ends it.
#[derive(Default, Clone)]
struct HeldLauncher(Arc<Mutex<Vec<Sender<RunEvent>>>>);

struct HeldControl;

impl RunControl for HeldControl {
    fn start(&self) -> Result<(), RunLaunchError> {
        Ok(())
    }

    fn stop(&self) -> Result<(), RunLaunchError> {
        Ok(())
    }
}

impl RunLauncher for HeldLauncher {
    fn launch(&self, _config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError> {
        let (sender, receiver) = mpsc::channel(16);
        self.0.lock().expect("senders").push(sender);
        Ok(LaunchedRun {
            control: Box::new(HeldControl),
            events: receiver,
        })
    }
}

impl HeldLauncher {
    fn end_all(&self) {
        for sender in self.0.lock().expect("senders").iter_mut() {
            let end = RunEvent::Ended(RunEnd {
                status: EndStatus::Stopped,
                engine_status: None,
                plot_points_dropped: 0,
                reason: None,
            });
            futures::executor::block_on(sender.send(end)).expect("send end");
        }
    }
}

#[test]
fn nothing_is_deleted_while_a_run_is_live() {
    let env = TestEnv::new("live");
    let launcher = HeldLauncher::default();
    let session = env
        .session()
        .with_engine_paths("host", "engine")
        .with_run_checker(Arc::new(app_core::run_check::CleanChecker))
        .with_run_launcher(Arc::new(launcher.clone()));
    let agent = session.agent_handle();
    let request = match agent.call("run.start", json!({ "path": "m.script" })) {
        Ok(CallOutcome::Pending { request }) => request.id,
        other => panic!("expected a pending start, got {other:?}"),
    };
    let run_id = match session.approve(&request).expect("approve") {
        ActionOutput::RunStart { run_id } => run_id,
        other => panic!("expected a run start, got {other:?}"),
    };

    let refused = session.delete_all_runs();
    assert!(
        matches!(refused, Err(RunDeleteError::RunActive)),
        "{refused:?}"
    );
    assert!(env.runs().join(&run_id).join("record.json").is_file());

    launcher.end_all();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match session.delete_all_runs() {
            Ok(count) => {
                assert_eq!(count, 1);
                break;
            }
            Err(RunDeleteError::RunActive) => {
                assert!(Instant::now() < deadline, "the run did not end");
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(err) => panic!("unexpected: {err}"),
        }
    }
    assert!(!env.runs().join(&run_id).exists());
}
