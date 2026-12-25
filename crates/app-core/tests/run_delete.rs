//! Deleting every saved run of a workspace, on temporary workspaces only.

use std::fs::{self, File};
use std::io::{BufRead as _, BufReader};
use std::os::unix::fs::{PermissionsExt as _, symlink};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use app_core::actions::{ActionOutput, ActionSession, CallOutcome, MINIMAL_MISSION_SCRIPT};
use app_core::audit::{AuditLog, RotationConfig};
use app_core::run_registry::{LaunchedRun, RunControl, RunLaunchError, RunLauncher};
use app_core::run_store::{RunStore, RunStoreError};
use app_core::{DeletedRuns, RunDeleteError};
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

    /// The audit lines of "delete all", oldest first.
    fn delete_lines(&self) -> Vec<String> {
        fs::read_to_string(&self.audit_path)
            .expect("audit log")
            .lines()
            .filter(|line| line.contains("run.delete_all"))
            .map(str::to_owned)
            .collect()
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

fn deleted(removed: usize) -> DeletedRuns {
    DeletedRuns {
        removed,
        audit_problem: None,
    }
}

fn assert_sentinel(outside: &std::path::Path) {
    let text = fs::read_to_string(outside.join("sentinel.txt")).expect("sentinel is still there");
    assert_eq!(text, "keep me");
}

fn assert_refused_link(result: Result<DeletedRuns, RunDeleteError>) {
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
    assert_eq!(session.delete_all_runs().expect("delete"), deleted(2));

    assert_eq!(session.run_folder_count().expect("count"), 0);
    assert!(!env.runs().join("20260101000000-0001").exists());
    assert!(env.runs().join("not a run").is_dir());
    assert!(env.runs().join("note").is_file());
    assert!(other.is_dir());
    assert!(env.workspace.join("m.script").is_file());
    // One line before the delete and one after it.
    let lines = env.delete_lines();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].contains("recorded"), "{}", lines[0]);
    assert!(lines[1].contains("succeeded"), "{}", lines[1]);
    assert!(lines.iter().all(|line| line.contains("user")), "{lines:?}");
}

#[test]
fn a_delete_that_stops_part_way_says_how_many_runs_went() {
    let env = TestEnv::new("partial");
    let session = env.session();
    env.add_run("20260101000000-0001");
    let second = env.add_run("20260101000000-0002");
    let locked = second.join("output/locked");
    fs::create_dir_all(&locked).expect("locked folder");
    fs::write(locked.join("held"), "x").expect("held file");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).expect("lock");

    let result = session.delete_all_runs();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).expect("unlock");

    let message = result.expect_err("the delete stops").to_string();
    assert!(message.contains("removed 1 of 2 runs"), "{message}");
    assert!(!env.runs().join("20260101000000-0001").exists());
    assert!(second.exists());
    let lines = env.delete_lines();
    assert!(lines.last().expect("line").contains("failed"), "{lines:?}");
}

#[test]
fn an_audit_write_that_fails_after_the_delete_does_not_fail_the_delete() {
    let env = TestEnv::new("audit-after");
    // The log sits in a run folder, so the delete itself takes away the place to write to.
    let run = env.add_run("20260101000000-0001");
    let audit =
        AuditLog::open(run.join("log/audit.jsonl"), RotationConfig::default()).expect("audit");
    let session = ActionSession::new(&env.workspace, Arc::new(audit)).expect("session");

    let done = session.delete_all_runs().expect("the delete went through");

    assert_eq!(done.removed, 1);
    assert!(done.audit_problem.is_some(), "the missing line is reported");
    assert!(!run.exists());
}

#[test]
fn a_workspace_with_no_runs_deletes_nothing() {
    let env = TestEnv::new("none");
    let session = env.session();
    assert_eq!(session.run_folder_count().expect("count"), 0);
    assert_eq!(session.delete_all_runs().expect("delete"), deleted(0));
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

    assert_eq!(session.delete_all_runs().expect("delete"), deleted(1));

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
    let record_kept = env.runs().join(&run_id).join("record.json").is_file();
    let lines = env.delete_lines();
    let open = session.has_open_runs();

    launcher.end_all();
    assert!(open, "a live run is open");
    assert!(record_kept);
    assert!(
        lines.last().is_some_and(|line| line.contains("refused")),
        "{lines:?}"
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match session.delete_all_runs() {
            Ok(done) => {
                assert_eq!(done, deleted(1));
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
    assert!(!session.has_open_runs());
}

/// Names the workspace for the child half of the test below.
const HOLD_WORKSPACE: &str = "GMAT_TEST_HOLD_WORKSPACE";

/// Kills its process when dropped, so a test that fails leaves none behind.
struct Holder(Child);

impl Drop for Holder {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The child half of `a_run_of_another_process_refuses_the_delete_until_it_ends`: it makes a
/// run as the command line does and holds it. Without the variable it does nothing.
#[test]
fn holds_a_run_for_the_parent_test() {
    let Some(workspace) = std::env::var_os(HOLD_WORKSPACE) else {
        return;
    };
    let store = RunStore::open(workspace).expect("store");
    let prepared = store.create("m.script").expect("run");
    println!("holding {}", prepared.record.id);
    std::thread::sleep(Duration::from_secs(60));
}

#[test]
fn a_run_of_another_process_refuses_the_delete_until_it_ends() {
    let env = TestEnv::new("process");
    let session = env.session();
    env.add_run("20260101000000-0001");
    let child = Command::new(std::env::current_exe().expect("test binary"))
        .args(["--exact", "holds_a_run_for_the_parent_test", "--nocapture"])
        .env(HOLD_WORKSPACE, &env.workspace)
        .stdout(Stdio::piped())
        .spawn()
        .expect("child");
    let mut child = Holder(child);
    let id = BufReader::new(child.0.stdout.take().expect("output"))
        .lines()
        .map_while(Result::ok)
        .find_map(|line| Some(line.split_once("holding ")?.1.to_owned()))
        .expect("the child holds a run");

    let refused = session.delete_all_runs();
    let kept = env.runs().join(&id).join("record.json").is_file();
    let other_kept = env.runs().join("20260101000000-0001").is_dir();
    let lines = env.delete_lines();
    // A killed process stands for a crashed one: its lock goes with it.
    drop(child);

    assert!(
        matches!(refused, Err(RunDeleteError::RunActive)),
        "{refused:?}"
    );
    assert!(kept && other_kept, "nothing is removed");
    assert!(
        lines.last().is_some_and(|line| line.contains("refused")),
        "{lines:?}"
    );
    assert_eq!(session.delete_all_runs().expect("delete"), deleted(2));
}

#[test]
fn a_run_of_another_session_refuses_the_delete_until_it_ends() {
    let env = TestEnv::new("session");
    let launcher = HeldLauncher::default();
    let runner = env
        .session()
        .with_engine_paths("host", "engine")
        .with_run_checker(Arc::new(app_core::run_check::CleanChecker))
        .with_run_launcher(Arc::new(launcher.clone()));
    runner
        .run_as_user("run.start", json!({ "path": "m.script" }))
        .expect("start");
    let other = env.session();

    let refused = other.delete_all_runs();
    launcher.end_all();

    assert!(
        matches!(refused, Err(RunDeleteError::RunActive)),
        "{refused:?}"
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while runner.has_open_runs() {
        assert!(Instant::now() < deadline, "the run did not end");
        std::thread::sleep(Duration::from_millis(10));
    }
    // The lock is gone as soon as the run has left its slot.
    assert_eq!(other.delete_all_runs().expect("delete"), deleted(1));
}

#[test]
fn a_new_run_waits_while_a_delete_holds_the_runs_folder() {
    let env = TestEnv::new("waits");
    fs::create_dir_all(env.runs()).expect("runs folder");
    // What a delete holds from its first look at the folders to the last removal.
    let held = File::open(env.runs()).expect("runs folder");
    held.lock().expect("lock");
    let workspace = env.workspace.clone();
    let creator = std::thread::spawn(move || {
        let store = RunStore::open(workspace).expect("store");
        store.create("m.script").expect("run").record.id
    });

    std::thread::sleep(Duration::from_millis(300));
    let waited = !creator.is_finished();
    held.unlock().expect("unlock");
    let id = creator.join().expect("creator");

    assert!(waited, "no run folder is made under a delete");
    assert!(env.runs().join(id).join("record.json").is_file());
}
