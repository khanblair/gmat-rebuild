//! Run store: round trips, ids, symbolic links, size limits and `follow`.

use std::env;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use app_core::actions::ActionError;
use app_core::run_store::{RunStore, RunStoreError, follow};
use app_core::runs::{RunOutcome, RunState, RunTracker};
use engine_client::{RunEnd, RunEvent};
use engine_protocol::{EndStatus, RunState as HostState, RunStateFrame};
use futures::SinkExt;
use futures::channel::mpsc;
use futures::executor::block_on;

const SCRIPT: &str =
    "Create Spacecraft Sat;\nBeginMissionSequence;\nPropagate Prop(Sat) {Sat.ElapsedDays = 1};\n";

/// Gives each temp folder of this file its own name, even when two tests start in the same
/// clock step.
static TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let id = TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = env::temp_dir().join(format!(
            "app-core-store-{tag}-{}-{nanos}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create temp dir");
        Self(fs::canonicalize(&path).expect("canonical temp dir"))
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

/// A workspace with `mission.script` in it, and a store opened on it.
fn workspace(tag: &str) -> (TempDir, RunStore) {
    let ws = TempDir::new(tag);
    fs::write(ws.path().join("mission.script"), SCRIPT).expect("write mission");
    let store = RunStore::open(ws.path()).expect("open store");
    (ws, store)
}

fn run_dir(ws: &TempDir, id: &str) -> PathBuf {
    ws.path().join(".gmat-rebuild").join("runs").join(id)
}

#[test]
fn create_then_load_round_trip() {
    let (ws, store) = workspace("round-trip");
    let prepared = store.create("mission.script").expect("create run");
    let loaded = store.load(&prepared.record.id).expect("load run");
    assert_eq!(loaded, prepared.record);
    assert_eq!(loaded.state, RunState::Queued);
    assert_eq!(loaded.mission, "mission.script");
    assert_eq!(loaded.script_sha256.len(), 64);
    assert!(prepared.output_dir.is_dir());
    assert!(prepared.output_dir.ends_with("output"));
    assert!(
        run_dir(&ws, &prepared.record.id)
            .join("script-copy.script")
            .is_file()
    );
    assert_eq!(prepared.mission_path, ws.path().join("mission.script"));
}

#[test]
fn record_keeps_outcome_after_save() {
    let (_ws, store) = workspace("save");
    let prepared = store.create("mission.script").expect("create run");
    let mut record = prepared.record.clone();
    record.state = RunState::Ended;
    record.outcome = Some(RunOutcome::NotConverged);
    store.save(&record).expect("save run");
    assert_eq!(store.load(&record.id).expect("load run"), record);
}

#[test]
fn list_is_newest_first() {
    let (_ws, store) = workspace("list");
    let ids: Vec<String> = (0..3)
        .map(|_| {
            store
                .create("mission.script")
                .expect("create run")
                .record
                .id
        })
        .collect();
    let listed: Vec<String> = store
        .list()
        .expect("list")
        .into_iter()
        .map(|r| r.id)
        .collect();
    let mut expected = ids.clone();
    expected.sort_unstable_by(|a, b| b.cmp(a));
    assert_eq!(listed, expected);
    assert_eq!(listed.len(), 3);
}

#[test]
fn list_skips_a_record_it_cannot_read() {
    let (ws, store) = workspace("list-skip");
    let good = store
        .create("mission.script")
        .expect("create run")
        .record
        .id;
    let bad = store
        .create("mission.script")
        .expect("create run")
        .record
        .id;
    fs::write(run_dir(&ws, &bad).join("record.json"), b"{ not json").expect("corrupt record");
    let listed: Vec<String> = store
        .list()
        .expect("list")
        .into_iter()
        .map(|r| r.id)
        .collect();
    assert_eq!(listed, vec![good]);
}

#[test]
fn bad_ids_are_refused() {
    let (_ws, store) = workspace("bad-id");
    for id in ["", "../escape", "a/b", "has space", "dot.id"] {
        assert!(
            matches!(store.load(id), Err(RunStoreError::InvalidId { .. })),
            "load should refuse {id:?}"
        );
    }
    let mut record = store.create("mission.script").expect("create run").record;
    record.id = "x/y".to_string();
    assert!(matches!(
        store.save(&record),
        Err(RunStoreError::InvalidId { .. })
    ));
}

#[test]
fn record_id_must_match_its_folder() {
    let (ws, store) = workspace("id-mismatch");
    let prepared = store.create("mission.script").expect("create run");
    let mut other = prepared.record.clone();
    other.id = "19990101000000000-0001".to_string();
    fs::write(
        run_dir(&ws, &prepared.record.id).join("record.json"),
        serde_json::to_vec(&other).expect("serialize"),
    )
    .expect("write record");
    assert!(matches!(
        store.load(&prepared.record.id),
        Err(RunStoreError::IdMismatch { .. })
    ));
}

#[test]
fn broad_workspace_is_refused() {
    let err = RunStore::open(Path::new("/"))
        .err()
        .expect("root must be refused");
    assert!(matches!(
        err,
        RunStoreError::Action(ActionError::WorkspaceTooBroad { .. })
    ));
}

#[test]
fn symlinked_reserved_folder_is_refused() {
    let ws = TempDir::new("link-root");
    fs::write(ws.path().join("mission.script"), SCRIPT).expect("write mission");
    let elsewhere = ws.path().join("elsewhere");
    fs::create_dir(&elsewhere).expect("make target");
    symlink(&elsewhere, ws.path().join(".gmat-rebuild")).expect("link reserved folder");
    let store = RunStore::open(ws.path()).expect("open store");
    assert!(matches!(
        store.create("mission.script"),
        Err(RunStoreError::SymbolicLink { .. })
    ));
    assert_eq!(fs::read_dir(&elsewhere).expect("read target").count(), 0);
}

#[test]
fn symlinked_runs_folder_is_refused() {
    let ws = TempDir::new("link-runs");
    fs::write(ws.path().join("mission.script"), SCRIPT).expect("write mission");
    let reserved = ws.path().join(".gmat-rebuild");
    fs::create_dir(&reserved).expect("make reserved folder");
    let elsewhere = ws.path().join("elsewhere");
    fs::create_dir(&elsewhere).expect("make target");
    symlink(&elsewhere, reserved.join("runs")).expect("link runs folder");
    let store = RunStore::open(ws.path()).expect("open store");
    assert!(matches!(
        store.create("mission.script"),
        Err(RunStoreError::SymbolicLink { .. })
    ));
}

#[test]
fn symlinked_run_folder_is_refused_on_load_and_save() {
    let (ws, store) = workspace("link-run");
    let id = "20000101000000000-0001";
    let elsewhere = ws.path().join("elsewhere");
    fs::create_dir(&elsewhere).expect("make target");
    fs::create_dir_all(ws.path().join(".gmat-rebuild").join("runs")).expect("make runs");
    symlink(&elsewhere, run_dir(&ws, id)).expect("link run folder");
    assert!(matches!(
        store.load(id),
        Err(RunStoreError::SymbolicLink { .. })
    ));
    let mut record = store.create("mission.script").expect("create run").record;
    record.id = id.to_string();
    assert!(matches!(
        store.save(&record),
        Err(RunStoreError::SymbolicLink { .. })
    ));
    assert_eq!(fs::read_dir(&elsewhere).expect("read target").count(), 0);
}

#[test]
fn symlinked_record_file_is_refused() {
    let (ws, store) = workspace("link-record");
    let prepared = store.create("mission.script").expect("create run");
    let record_path = run_dir(&ws, &prepared.record.id).join("record.json");
    let target = ws.path().join("decoy.json");
    fs::write(
        &target,
        serde_json::to_vec(&prepared.record).expect("serialize"),
    )
    .expect("decoy");
    fs::remove_file(&record_path).expect("remove record");
    symlink(&target, &record_path).expect("link record");
    assert!(matches!(
        store.load(&prepared.record.id),
        Err(RunStoreError::SymbolicLink { .. })
    ));
    assert!(matches!(
        store.save(&prepared.record),
        Err(RunStoreError::SymbolicLink { .. })
    ));
}

#[test]
fn oversize_record_is_refused_on_load_and_save() {
    let (ws, store) = workspace("oversize");
    let prepared = store.create("mission.script").expect("create run");
    let record_path = run_dir(&ws, &prepared.record.id).join("record.json");
    fs::write(&record_path, vec![b' '; 2 * 1024 * 1024]).expect("write big record");
    assert!(matches!(
        store.load(&prepared.record.id),
        Err(RunStoreError::TooLarge { .. })
    ));

    let mut record = prepared.record;
    record.reason = Some("x".repeat(2 * 1024 * 1024));
    assert!(matches!(
        store.save(&record),
        Err(RunStoreError::TooLarge { .. })
    ));
}

#[test]
fn follow_without_end_ends_as_run_error() {
    let (_ws, store) = workspace("follow-closed");
    let prepared = store.create("mission.script").expect("create run");
    let id = prepared.record.id.clone();
    let tracker = Mutex::new(RunTracker::new(prepared.record, prepared.facts));
    let (mut tx, rx) = mpsc::channel(8);
    block_on(tx.send(RunEvent::RunState(RunStateFrame {
        state: HostState::Running,
    })))
    .expect("send");
    drop(tx);
    let record = follow(rx, &tracker, &store).expect("follow");
    assert_eq!(record.outcome, Some(RunOutcome::RunError));
    assert_eq!(
        store.load(&id).expect("load").outcome,
        Some(RunOutcome::RunError)
    );
}

#[test]
fn follow_saves_the_completed_record() {
    let (_ws, store) = workspace("follow-done");
    let prepared = store.create("mission.script").expect("create run");
    let id = prepared.record.id.clone();
    let tracker = Mutex::new(RunTracker::new(prepared.record, prepared.facts));
    let (mut tx, rx) = mpsc::channel(8);
    block_on(async {
        tx.send(RunEvent::RunState(RunStateFrame {
            state: HostState::Running,
        }))
        .await
        .expect("send");
        tx.send(RunEvent::Ended(RunEnd {
            status: EndStatus::Completed,
            engine_status: Some(1),
            plot_points_dropped: 0,
            reason: None,
        }))
        .await
        .expect("send end");
    });
    let record = follow(rx, &tracker, &store).expect("follow");
    assert_eq!(record.outcome, Some(RunOutcome::Completed));
    assert_eq!(store.load(&id).expect("load"), record);
}

fn finish_completed(
    store: &RunStore,
    prepared: app_core::run_store::PreparedRun,
) -> app_core::runs::RunRecord {
    let tracker = Mutex::new(RunTracker::new(prepared.record, prepared.facts));
    let (mut tx, rx) = mpsc::channel(2);
    block_on(tx.send(RunEvent::Ended(RunEnd {
        status: EndStatus::Completed,
        engine_status: Some(1),
        plot_points_dropped: 0,
        reason: None,
    })))
    .expect("send end");
    follow(rx, &tracker, store).expect("follow")
}

#[test]
fn changed_mission_is_unverified_at_end() {
    let (ws, store) = workspace("changed-mission");
    let prepared = store.create("mission.script").expect("create run");
    fs::write(ws.path().join("mission.script"), "BeginMissionSequence\n").expect("change script");
    let record = finish_completed(&store, prepared);
    assert_eq!(record.outcome, Some(RunOutcome::Unverified));
    assert!(
        record
            .reason
            .as_deref()
            .unwrap_or_default()
            .contains("mission script changed")
    );
    assert_eq!(store.load(&record.id).expect("load"), record);
}

#[test]
fn changed_include_is_unverified_at_end() {
    let (ws, store) = workspace("changed-include");
    fs::write(ws.path().join("body.script"), "Create Spacecraft Sat\n").expect("include");
    fs::write(
        ws.path().join("mission.script"),
        "#Include 'body.script'\nBeginMissionSequence\n",
    )
    .expect("script");
    let prepared = store.create("mission.script").expect("create run");
    fs::write(
        ws.path().join("body.script"),
        "Create GmatFunction Helper\n",
    )
    .expect("change include");
    let record = finish_completed(&store, prepared);
    assert_eq!(record.outcome, Some(RunOutcome::Unverified));
    assert!(
        record
            .reason
            .as_deref()
            .unwrap_or_default()
            .contains("included script changed")
    );
}

#[test]
fn follow_keeps_draining_after_a_save_failure() {
    let (ws, store) = workspace("follow-save-fail");
    let prepared = store.create("mission.script").expect("create run");
    fs::remove_dir_all(run_dir(&ws, &prepared.record.id)).expect("remove run folder");
    let tracker = Mutex::new(RunTracker::new(prepared.record, prepared.facts));
    let (mut tx, rx) = mpsc::channel(8);
    block_on(async {
        tx.send(RunEvent::RunState(RunStateFrame {
            state: HostState::Running,
        }))
        .await
        .expect("send");
        tx.send(RunEvent::Ended(RunEnd {
            status: EndStatus::Completed,
            engine_status: Some(1),
            plot_points_dropped: 0,
            reason: None,
        }))
        .await
        .expect("send end");
    });
    let result = follow(rx, &tracker, &store);
    assert!(result.is_err(), "the failed save must be reported");
    let guard = tracker.lock().expect("lock tracker");
    assert_eq!(
        guard.state(),
        RunState::Ended,
        "the drain must still reach the end"
    );
    assert_eq!(guard.record().outcome, Some(RunOutcome::Completed));
}

#[test]
fn stop_requested_while_follow_blocks() {
    let (_ws, store) = workspace("follow-stop");
    let prepared = store.create("mission.script").expect("create run");
    let id = prepared.record.id.clone();
    let tracker = Mutex::new(RunTracker::new(prepared.record, prepared.facts));
    let (mut tx, rx) = mpsc::channel(8);

    let record = thread::scope(|scope| {
        let worker = scope.spawn(|| follow(rx, &tracker, &store));
        // The stop comes from another thread while `follow` waits for events.
        tracker.lock().expect("lock tracker").request_stop();
        block_on(tx.send(RunEvent::RunState(RunStateFrame {
            state: HostState::Running,
        })))
        .expect("send late run-state");
        block_on(tx.send(RunEvent::Ended(RunEnd {
            status: EndStatus::Stopped,
            engine_status: Some(-1),
            plot_points_dropped: 0,
            reason: None,
        })))
        .expect("send end");
        drop(tx);
        worker.join().expect("worker thread").expect("follow")
    });

    assert_eq!(record.outcome, Some(RunOutcome::Stopped));
    assert_eq!(
        store.load(&id).expect("load").outcome,
        Some(RunOutcome::Stopped)
    );
}
