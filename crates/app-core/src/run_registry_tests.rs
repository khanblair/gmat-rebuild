use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use engine_client::{LaunchConfig, RunEnd, RunEvent};
use engine_protocol::EndStatus;
use futures::SinkExt;
use futures::channel::mpsc::{self, Sender};

use std::panic::{self, AssertUnwindSafe};

use super::registry_state::{FollowExit, MAX_LIVE_RUNS};
use super::{LaunchedRun, RunControl, RunLaunchError, RunLauncher, RunRegistry, RunRegistryError};
use crate::run_store::{RunStore, RunStoreError};
use crate::runs::{RunOutcome, RunState};

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = env::temp_dir().join(format!("app-core-registry-{tag}-{stamp}"));
        fs::create_dir_all(&path).expect("create temp directory");
        Self(fs::canonicalize(path).expect("canonical temp directory"))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Default)]
struct FakeControlState {
    started: bool,
    stopped: bool,
}

struct FakeControl {
    state: Arc<Mutex<FakeControlState>>,
    sender: Mutex<Option<Sender<RunEvent>>>,
}

impl RunControl for FakeControl {
    fn start(&self) -> Result<(), RunLaunchError> {
        self.state.lock().unwrap().started = true;
        Ok(())
    }

    fn stop(&self) -> Result<(), RunLaunchError> {
        self.state.lock().unwrap().stopped = true;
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

struct FakeRun {
    state: Arc<Mutex<FakeControlState>>,
    mission: PathBuf,
}

type BeforeHandle = Arc<Mutex<Option<Box<dyn Fn(String) + Send + Sync>>>>;

struct FakeLauncher {
    runs: Arc<Mutex<Vec<FakeRun>>>,
    fail: bool,
    before_handle: BeforeHandle,
}

impl FakeLauncher {
    fn new() -> (Self, Arc<Mutex<Vec<FakeRun>>>) {
        let runs = Arc::new(Mutex::new(Vec::new()));
        (
            Self {
                runs: Arc::clone(&runs),
                fail: false,
                before_handle: Arc::new(Mutex::new(None)),
            },
            runs,
        )
    }

    fn failing() -> Self {
        let (mut launcher, _) = Self::new();
        launcher.fail = true;
        launcher
    }
}

impl RunLauncher for FakeLauncher {
    fn launch(&self, config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError> {
        if self.fail {
            return Err(RunLaunchError::Message("fake spawn failed".to_string()));
        }
        let (sender, receiver) = mpsc::channel(16);
        let state = Arc::new(Mutex::new(FakeControlState::default()));
        self.runs.lock().unwrap().push(FakeRun {
            state: Arc::clone(&state),
            mission: config.mission_script.clone(),
        });
        if let Some(callback) = self.before_handle.lock().unwrap().as_ref() {
            let id = config
                .run_dir
                .parent()
                .and_then(Path::file_name)
                .and_then(|name| name.to_str())
                .expect("fake run id")
                .to_string();
            callback(id);
        }
        Ok(LaunchedRun {
            control: Box::new(FakeControl {
                state,
                sender: Mutex::new(Some(sender)),
            }),
            events: receiver,
        })
    }
}

fn workspace(tag: &str, script: &str) -> (TempDir, Arc<RunStore>) {
    let dir = TempDir::new(tag);
    fs::write(dir.path().join("mission.script"), script).expect("write mission");
    let store = Arc::new(RunStore::open(dir.path()).expect("open store"));
    (dir, store)
}

fn registry(store: Arc<RunStore>, launcher: FakeLauncher) -> RunRegistry<FakeLauncher> {
    RunRegistry::with_launcher(
        store,
        Some(PathBuf::from("host")),
        Some(PathBuf::from("engine")),
        None,
        launcher,
    )
}

fn wait_until_ended<L: RunLauncher + 'static>(registry: &RunRegistry<L>, id: &str) {
    for _ in 0..100 {
        if !registry.status(id).expect("status").live {
            return;
        }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("run did not end");
}

#[test]
fn start_returns_while_live_and_status_changes_after_stop() {
    let (_dir, store) = workspace("live", "BeginMissionSequence;\n");
    let (launcher, _runs) = FakeLauncher::new();
    let registry = registry(Arc::clone(&store), launcher);
    let id = registry
        .start(registry.inspect("mission.script").unwrap())
        .unwrap();
    assert!(registry.status(&id).unwrap().live);
    registry.stop(&id).unwrap();
    wait_until_ended(&registry, &id);
    let status = registry.status(&id).unwrap();
    assert!(!status.live);
    assert_eq!(status.record.outcome, Some(RunOutcome::Stopped));
}

#[test]
fn stop_before_handle_install_is_applied() {
    let (_dir, store) = workspace("early-stop", "BeginMissionSequence;\n");
    let (launcher, runs) = FakeLauncher::new();
    let callback = Arc::clone(&launcher.before_handle);
    let registry = registry(Arc::clone(&store), launcher);
    let for_callback = registry.clone();
    *callback.lock().unwrap() = Some(Box::new(move |id| {
        for_callback.stop(&id).unwrap();
    }));
    let id = registry
        .start(registry.inspect("mission.script").unwrap())
        .unwrap();
    *callback.lock().unwrap() = None;
    wait_until_ended(&registry, &id);
    assert!(runs.lock().unwrap()[0].state.lock().unwrap().stopped);
}

#[test]
fn spawn_failure_is_saved_as_run_error() {
    let (_dir, store) = workspace("spawn-failure", "BeginMissionSequence;\n");
    let registry = registry(Arc::clone(&store), FakeLauncher::failing());
    let error = registry.start(registry.inspect("mission.script").unwrap());
    assert!(matches!(error, Err(RunRegistryError::Launch { .. })));
    let records = store.list().unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].outcome, Some(RunOutcome::RunError));
}

#[test]
fn changed_script_and_include_fail_before_folder_creation() {
    let (dir, store) = workspace("changed-script", "#Include 'inc.script'\n");
    fs::write(dir.path().join("inc.script"), "one\n").unwrap();
    let registry = registry(Arc::clone(&store), FakeLauncher::new().0);
    let inspection = registry.inspect("mission.script").unwrap();
    fs::write(dir.path().join("mission.script"), "changed\n").unwrap();
    assert!(matches!(
        registry.start(inspection),
        Err(RunRegistryError::Store(RunStoreError::FileChanged { .. }))
    ));
    assert!(!dir.path().join(".gmat-rebuild").exists());

    fs::write(dir.path().join("mission.script"), "#Include 'inc.script'\n").unwrap();
    let inspection = registry.inspect("mission.script").unwrap();
    fs::write(dir.path().join("inc.script"), "two\n").unwrap();
    assert!(matches!(
        registry.start(inspection),
        Err(RunRegistryError::Store(RunStoreError::FileChanged { .. }))
    ));
    assert!(!dir.path().join(".gmat-rebuild").exists());
}

#[test]
fn missing_paths_and_slot_cap_are_enforced_and_dropped_slots_release() {
    let (_dir, store) = workspace("slots", "BeginMissionSequence;\n");
    let (launcher, _runs) = FakeLauncher::new();
    let missing_paths = RunRegistry::with_launcher(Arc::clone(&store), None, None, None, launcher);
    assert!(matches!(
        missing_paths.start(missing_paths.inspect("mission.script").unwrap()),
        Err(RunRegistryError::MissingEnginePaths)
    ));

    let (launcher, _runs) = FakeLauncher::new();
    let registry = registry(Arc::clone(&store), launcher);
    let mut ids = Vec::new();
    for _ in 0..4 {
        ids.push(
            registry
                .start(registry.inspect("mission.script").unwrap())
                .unwrap(),
        );
    }
    assert!(matches!(
        registry.start(registry.inspect("mission.script").unwrap()),
        Err(RunRegistryError::SlotLimit)
    ));
    registry.stop(&ids[0]).unwrap();
    wait_until_ended(&registry, &ids[0]);
    let fifth = registry.start(registry.inspect("mission.script").unwrap());
    assert!(fifth.is_ok());
}

#[test]
fn dropped_unused_slot_releases_and_drop_stops_live_runs() {
    let (_dir, store) = workspace("drop", "BeginMissionSequence;\n");
    let (launcher, runs) = FakeLauncher::new();
    let registry = registry(Arc::clone(&store), launcher);
    {
        let _slot = registry.reserve().unwrap();
        assert!(registry.reserve().is_ok());
    }
    let _id = registry
        .start(registry.inspect("mission.script").unwrap())
        .unwrap();
    drop(registry);
    assert!(runs.lock().unwrap()[0].state.lock().unwrap().stopped);
}

#[test]
fn unfinished_stored_record_without_live_entry_is_not_live() {
    let (_dir, store) = workspace("orphan", "BeginMissionSequence;\n");
    let prepared = store.create("mission.script").unwrap();
    let registry = registry(Arc::clone(&store), FakeLauncher::new().0);
    let status = registry.status(&prepared.record.id).unwrap();
    assert!(!status.live);
    assert_eq!(status.record.id, prepared.record.id);
}

fn wait_until_threads_finished<L: RunLauncher + 'static>(registry: &RunRegistry<L>) {
    for _ in 0..100 {
        let all_done = registry
            .inner()
            .threads
            .lock()
            .unwrap()
            .values()
            .all(|handle| handle.is_finished());
        if all_done {
            return;
        }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("follow threads did not finish");
}

#[test]
fn dropping_one_clone_keeps_live_runs_until_the_last_clone_drops() {
    let (_dir, store) = workspace("clones", "BeginMissionSequence;\n");
    let (launcher, runs) = FakeLauncher::new();
    let registry = registry(Arc::clone(&store), launcher);
    let _id = registry
        .start(registry.inspect("mission.script").unwrap())
        .unwrap();
    let other = registry.clone();
    drop(registry);
    assert!(!runs.lock().unwrap()[0].state.lock().unwrap().stopped);
    drop(other);
    assert!(runs.lock().unwrap()[0].state.lock().unwrap().stopped);
}

#[test]
fn stop_does_not_overwrite_the_stored_record() {
    let (_dir, store) = workspace("stop-save", "BeginMissionSequence;\n");
    let (launcher, _runs) = FakeLauncher::new();
    let callback = Arc::clone(&launcher.before_handle);
    let registry = registry(Arc::clone(&store), launcher);
    let for_callback = registry.clone();
    let check_store = Arc::clone(&store);
    let seen: Arc<Mutex<Option<RunState>>> = Arc::new(Mutex::new(None));
    let for_check = Arc::clone(&seen);
    *callback.lock().unwrap() = Some(Box::new(move |id: String| {
        for_callback.stop(&id).unwrap();
        let stored = check_store.load(&id).unwrap();
        *for_check.lock().unwrap() = Some(stored.state);
    }));
    let id = registry
        .start(registry.inspect("mission.script").unwrap())
        .unwrap();
    *callback.lock().unwrap() = None;
    wait_until_ended(&registry, &id);
    assert_eq!(*seen.lock().unwrap(), Some(RunState::Queued));
}

#[test]
fn missing_engine_paths_create_no_run_folder() {
    let (dir, store) = workspace("no-paths", "BeginMissionSequence;\n");
    let (launcher, _runs) = FakeLauncher::new();
    let registry = RunRegistry::with_launcher(
        Arc::clone(&store),
        Some(PathBuf::from("host")),
        None,
        None,
        launcher,
    );
    assert!(matches!(
        registry.start(registry.inspect("mission.script").unwrap()),
        Err(RunRegistryError::MissingEnginePaths)
    ));
    assert!(!dir.path().join(".gmat-rebuild").exists());
    assert!(store.list().unwrap().is_empty());
}

#[test]
fn finished_follow_threads_are_joined_when_the_next_run_starts() {
    let (_dir, store) = workspace("reap", "BeginMissionSequence;\n");
    let (launcher, _runs) = FakeLauncher::new();
    let registry = registry(Arc::clone(&store), launcher);
    for _ in 0..3 {
        let id = registry
            .start(registry.inspect("mission.script").unwrap())
            .unwrap();
        registry.stop(&id).unwrap();
        wait_until_ended(&registry, &id);
        wait_until_threads_finished(&registry);
    }
    // Each start joined the threads that had ended, so only the last one is kept.
    assert_eq!(registry.inner().threads.lock().unwrap().len(), 1);
}

#[test]
fn follow_guard_releases_slot_and_live_entry_on_panic() {
    let (_dir, store) = workspace("panic", "BeginMissionSequence;\n");
    let (launcher, _runs) = FakeLauncher::new();
    let registry = registry(store, launcher);
    let id = registry
        .start(registry.inspect("mission.script").unwrap())
        .unwrap();
    let inner = Arc::clone(registry.inner());
    let guard_id = id.clone();
    let result = panic::catch_unwind(AssertUnwindSafe(move || {
        let _exit = FollowExit::new(Arc::downgrade(&inner), guard_id);
        panic!("simulated follow failure");
    }));
    assert!(result.is_err());
    assert!(!registry.status(&id).unwrap().live);
    let mut held = Vec::new();
    for _ in 0..MAX_LIVE_RUNS {
        held.push(registry.reserve().unwrap());
    }
    assert!(matches!(
        registry.reserve(),
        Err(RunRegistryError::SlotLimit)
    ));
}

#[cfg(unix)]
#[test]
fn include_swapped_for_a_fifo_is_refused_without_blocking() {
    let (dir, store) = workspace("fifo", "#Include 'inc.script'\n");
    fs::write(dir.path().join("inc.script"), "one\n").unwrap();
    let registry = registry(Arc::clone(&store), FakeLauncher::new().0);
    let inspection = registry.inspect("mission.script").unwrap();
    fs::remove_file(dir.path().join("inc.script")).unwrap();
    let made = std::process::Command::new("mkfifo")
        .arg(dir.path().join("inc.script"))
        .status()
        .expect("run mkfifo");
    assert!(made.success());
    assert!(matches!(
        registry.start(inspection),
        Err(RunRegistryError::Store(RunStoreError::FileChanged { .. }))
    ));
    assert!(!dir.path().join(".gmat-rebuild").exists());
}

#[test]
fn slot_from_another_registry_is_refused_and_counts_stay_correct() {
    let (_dir, store) = workspace("foreign", "BeginMissionSequence;\n");
    let first = registry(Arc::clone(&store), FakeLauncher::new().0);
    let second = registry(Arc::clone(&store), FakeLauncher::new().0);
    let slot = first.reserve().unwrap();
    let inspection = second.inspect("mission.script").unwrap();
    assert!(matches!(
        second.start_reserved(slot, inspection),
        Err(RunRegistryError::ForeignSlot)
    ));
    let mut second_slots = Vec::new();
    for _ in 0..MAX_LIVE_RUNS {
        second_slots.push(second.reserve().unwrap());
    }
    assert!(matches!(second.reserve(), Err(RunRegistryError::SlotLimit)));
    let mut first_slots = Vec::new();
    for _ in 0..MAX_LIVE_RUNS {
        first_slots.push(first.reserve().unwrap());
    }
    assert!(matches!(first.reserve(), Err(RunRegistryError::SlotLimit)));
}

#[test]
fn host_gets_the_canonical_mission_path() {
    let (dir, store) = workspace("canonical", "BeginMissionSequence;\n");
    let (launcher, runs) = FakeLauncher::new();
    let registry = registry(store, launcher);
    let id = registry
        .start(registry.inspect("mission.script").unwrap())
        .unwrap();
    let expected = fs::canonicalize(dir.path().join("mission.script")).unwrap();
    assert_eq!(runs.lock().unwrap()[0].mission, expected);
    registry.stop(&id).unwrap();
    wait_until_ended(&registry, &id);
}

#[test]
fn after_a_release_exactly_four_reserves_succeed_and_the_fifth_fails() {
    let (_dir, store) = workspace("slot-count", "BeginMissionSequence;\n");
    let registry = registry(store, FakeLauncher::new().0);
    let mut held: Vec<_> = (0..MAX_LIVE_RUNS)
        .map(|_| registry.reserve().unwrap())
        .collect();
    assert!(matches!(
        registry.reserve(),
        Err(RunRegistryError::SlotLimit)
    ));
    held.pop();
    let mut successes = 0;
    for _ in 0..5 {
        if let Ok(slot) = registry.reserve() {
            held.push(slot);
            successes += 1;
        }
    }
    assert_eq!(successes, 1);
    assert_eq!(held.len(), MAX_LIVE_RUNS);
    assert!(matches!(
        registry.reserve(),
        Err(RunRegistryError::SlotLimit)
    ));
}
