//! `run.list`, `results.list` and `results.read` through the action session.
//! Link, path and pipe refusals are in `results_links.rs`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use app_core::actions::{
    ActionError, ActionHandle, ActionOutput, ActionSession, CallOutcome, MINIMAL_MISSION_SCRIPT,
};
use app_core::audit::{AuditLog, RotationConfig};
use app_core::permissions::PermissionMode;
use app_core::run_registry::{LaunchedRun, RunControl, RunLaunchError, RunLauncher};
use app_core::run_store::RunStore;
use app_core::runs::{RunOutcome, RunState};
use engine_client::{LaunchConfig, RunEnd, RunEvent};
use engine_protocol::EndStatus;
use futures::SinkExt;
use futures::channel::mpsc::{self, Sender};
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
            "gmat-rebuild-results-{label}-{}-{id}",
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

#[test]
fn all_three_reads_work_in_read_only_mode() {
    let env = TestEnv::new("read-only");
    let (id, output) = env.finished_run(RunOutcome::Completed);
    put(&output, "a.txt", b"hello");
    let session = env.session();
    session
        .set_mode(PermissionMode::ReadOnly)
        .expect("read-only");
    let agent = session.agent_handle();

    assert!(matches!(
        call(&agent, "run.list", json!({})),
        ActionOutput::RunList(_)
    ));
    assert!(matches!(
        call(&agent, "results.list", json!({ "run_id": id })),
        ActionOutput::ResultsList(_)
    ));
    assert!(matches!(
        call(
            &agent,
            "results_read",
            json!({ "run_id": id, "path": "a.txt" })
        ),
        ActionOutput::ResultsRead(_)
    ));
    // The user's own path reads the same way.
    assert!(
        session
            .run_as_user("run.list", json!({ "limit": 5 }))
            .is_ok()
    );
}

#[test]
fn run_list_is_newest_first_with_limit_and_truncated_flag() {
    let env = TestEnv::new("run-list");
    let (first, _) = env.finished_run(RunOutcome::Completed);
    let (second, _) = env.finished_run(RunOutcome::NotConverged);
    let (third, _) = env.finished_run(RunOutcome::RunError);
    let session = env.session();
    let agent = session.agent_handle();

    let ActionOutput::RunList(all) = call(&agent, "run.list", json!({})) else {
        panic!("expected run list");
    };
    let ids: Vec<&str> = all.runs.iter().map(|run| run.id.as_str()).collect();
    assert_eq!(ids, [third.as_str(), second.as_str(), first.as_str()]);
    assert!(!all.truncated);

    let ActionOutput::RunList(two) = call(&agent, "run.list", json!({ "limit": 2 })) else {
        panic!("expected run list");
    };
    assert_eq!(two.runs.len(), 2);
    assert!(two.truncated);
    assert_eq!(two.runs[0].id, third);
    assert_eq!(two.runs[0].state, RunState::Ended);
    assert_eq!(two.runs[0].outcome, Some(RunOutcome::RunError));
    assert!(two.runs[0].ended.is_some());
    assert!(!two.runs[0].live);

    for args in [json!({ "limit": 0 }), json!({ "limit": 201 })] {
        assert!(matches!(
            agent.call("run.list", args),
            Err(ActionError::InvalidArguments { .. })
        ));
    }
}

#[test]
fn unknown_run_id_is_refused_by_both_results_actions() {
    let env = TestEnv::new("unknown");
    env.finished_run(RunOutcome::Completed);
    let agent = env.session().agent_handle();

    assert!(matches!(
        agent.call("results.list", json!({ "run_id": "19990101-000000-0001" })),
        Err(ActionError::Run(_))
    ));
    assert!(matches!(
        agent.call(
            "results.read",
            json!({ "run_id": "19990101-000000-0001", "path": "a.txt" })
        ),
        Err(ActionError::Run(_))
    ));
}

#[test]
fn results_list_gives_regular_files_sorted_with_sizes() {
    let env = TestEnv::new("list");
    let (id, output) = env.finished_run(RunOutcome::Completed);
    put(&output, "b.txt", b"12345");
    put(&output, "sub/c.txt", b"123");
    let agent = env.session().agent_handle();

    let ActionOutput::ResultsList(list) = call(&agent, "results.list", json!({ "run_id": id }))
    else {
        panic!("expected results list");
    };
    let files: Vec<(&str, u64)> = list
        .files
        .iter()
        .map(|file| (file.path.as_str(), file.size_bytes))
        .collect();
    assert_eq!(files, [("b.txt", 5), ("sub/c.txt", 3)]);
    assert_eq!(list.outcome, Some(RunOutcome::Completed));
    assert!(!list.live);
    assert!(!list.truncated);
}

#[test]
fn results_list_caps_entries_and_depth_and_sets_truncated() {
    let env = TestEnv::new("caps");
    let (wide, wide_output) = env.finished_run(RunOutcome::Completed);
    for i in 0..201 {
        put(&wide_output, &format!("f{i:03}.txt"), b"x");
    }
    let (deep, deep_output) = env.finished_run(RunOutcome::Completed);
    let mut nested = deep_output;
    for depth in 0..10 {
        nested = nested.join(format!("d{depth}"));
    }
    put(&nested, "deep.txt", b"x");
    let agent = env.session().agent_handle();

    let ActionOutput::ResultsList(wide_list) =
        call(&agent, "results.list", json!({ "run_id": wide }))
    else {
        panic!("expected results list");
    };
    assert_eq!(wide_list.files.len(), 200);
    assert!(wide_list.truncated);

    let ActionOutput::ResultsList(deep_list) =
        call(&agent, "results.list", json!({ "run_id": deep }))
    else {
        panic!("expected results list");
    };
    assert!(deep_list.files.is_empty());
    assert!(deep_list.truncated);
}

#[test]
fn results_read_pages_split_characters_and_concatenate() {
    let env = TestEnv::new("pages");
    let (id, output) = env.finished_run(RunOutcome::Completed);
    let text = "aé€b".repeat(3);
    put(&output, "text.txt", text.as_bytes());
    let agent = env.session().agent_handle();

    let mut collected = String::new();
    let mut offset = 0_u64;
    let mut pages = 0;
    loop {
        let ActionOutput::ResultsRead(page) = call(
            &agent,
            "results.read",
            json!({ "run_id": id, "path": "text.txt", "offset": offset, "limit": 3 }),
        ) else {
            panic!("expected results read");
        };
        assert!(!page.replaced_invalid_utf8);
        assert_eq!(page.size_bytes, text.len() as u64);
        collected.push_str(&page.text);
        pages += 1;
        assert!(pages < 100, "paging did not finish");
        match page.next_offset {
            Some(next) => {
                assert!(page.truncated);
                assert!(next > offset, "paging must make progress");
                offset = next;
            }
            None => {
                assert!(!page.truncated);
                break;
            }
        }
    }
    assert_eq!(collected, text);
    assert!(pages > 2);
}

#[test]
fn results_read_reports_invalid_utf8_and_past_end_offsets() {
    let env = TestEnv::new("utf8");
    let (id, output) = env.finished_run(RunOutcome::Completed);
    put(&output, "bad.bin", &[0xff, b'a']);
    put(&output, "short.txt", b"abc");
    let agent = env.session().agent_handle();

    let ActionOutput::ResultsRead(bad) = call(
        &agent,
        "results.read",
        json!({ "run_id": id, "path": "bad.bin" }),
    ) else {
        panic!("expected results read");
    };
    assert!(bad.replaced_invalid_utf8);
    assert!(bad.text.contains('\u{fffd}'));
    assert_eq!(bad.next_offset, None);

    let ActionOutput::ResultsRead(past) = call(
        &agent,
        "results.read",
        json!({ "run_id": id, "path": "short.txt", "offset": 50 }),
    ) else {
        panic!("expected results read");
    };
    assert_eq!(past.text, "");
    assert_eq!(past.next_offset, None);
    assert!(!past.truncated);
}

#[test]
fn results_read_refuses_bad_limits() {
    let env = TestEnv::new("limits");
    let (id, output) = env.finished_run(RunOutcome::Completed);
    put(&output, "a.txt", b"a");
    let agent = env.session().agent_handle();

    for limit in [0, 262_145] {
        assert!(matches!(
            agent.call(
                "results.read",
                json!({ "run_id": id, "path": "a.txt", "limit": limit })
            ),
            Err(ActionError::InvalidArguments { .. })
        ));
    }
}

#[test]
fn not_converged_outcome_is_shown_by_both_results_actions() {
    let env = TestEnv::new("not-converged");
    let (id, output) = env.finished_run(RunOutcome::NotConverged);
    put(&output, "a.txt", b"a");
    let agent = env.session().agent_handle();

    let ActionOutput::ResultsList(list) = call(&agent, "results.list", json!({ "run_id": id }))
    else {
        panic!("expected results list");
    };
    assert_eq!(list.outcome, Some(RunOutcome::NotConverged));
    let ActionOutput::ResultsRead(read) = call(
        &agent,
        "results.read",
        json!({ "run_id": id, "path": "a.txt" }),
    ) else {
        panic!("expected results read");
    };
    assert_eq!(read.outcome, Some(RunOutcome::NotConverged));
    assert!(!read.live);
}

/// Keeps a run live until it is stopped. Stop sends the end event the engine host sends.
struct HeldControl {
    sender: Mutex<Option<Sender<RunEvent>>>,
}

impl RunControl for HeldControl {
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
            reason: Some("test stop".to_string()),
        })))
        .map_err(|_| RunLaunchError::Message("receiver closed".to_string()))
    }
}

struct HeldLauncher;

impl RunLauncher for HeldLauncher {
    fn launch(&self, _config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError> {
        let (sender, receiver) = mpsc::channel(16);
        Ok(LaunchedRun {
            control: Box::new(HeldControl {
                sender: Mutex::new(Some(sender)),
            }),
            events: receiver,
        })
    }
}

#[test]
fn live_run_is_marked_live_and_has_no_outcome_yet() {
    let env = TestEnv::new("live");
    put(
        &env.workspace,
        "m.script",
        MINIMAL_MISSION_SCRIPT.as_bytes(),
    );
    let session = env
        .session()
        .with_engine_paths("host", "engine")
        .with_run_checker(Arc::new(app_core::run_check::CleanChecker))
        .with_run_launcher(Arc::new(HeldLauncher));
    session.set_mode(PermissionMode::Ask).expect("ask");
    let agent = session.agent_handle();
    let request = match agent
        .call("run.start", json!({ "path": "m.script" }))
        .expect("start asks")
    {
        CallOutcome::Pending { request } => request.id,
        other => panic!("expected pending, got {other:?}"),
    };
    let run_id = match session.approve(&request).expect("approve start") {
        ActionOutput::RunStart { run_id } => run_id,
        other => panic!("expected run start, got {other:?}"),
    };

    let ActionOutput::ResultsList(list) = call(&agent, "results.list", json!({ "run_id": run_id }))
    else {
        panic!("expected results list");
    };
    assert!(list.live);
    assert_eq!(list.outcome, None);

    let ActionOutput::RunList(runs) = call(&agent, "run.list", json!({ "limit": 1 })) else {
        panic!("expected run list");
    };
    assert_eq!(runs.runs[0].id, run_id);
    assert!(runs.runs[0].live);
    assert_eq!(runs.runs[0].outcome, None);
}
