//! Engine messages kept per run, read through the action session, with a fake launcher (no engine).

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use app_core::actions::{
    ActionHandle, ActionOutput, ActionSession, CallOutcome, MINIMAL_MISSION_SCRIPT,
};
use app_core::audit::{AuditLog, RotationConfig};
use app_core::run_log::{MAX_LOG_BYTES, MAX_LOG_LINE_CHARS, MAX_LOG_LINES, RunMessages};
use app_core::run_registry::{LaunchedRun, RunControl, RunLaunchError, RunLauncher};
use engine_client::{LaunchConfig, RunEnd, RunEvent};
use engine_protocol::{
    EndStatus, LogFrame, SolverProgressFrame, SolverProgressState, SolverProgressVariable,
};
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
            "gmat-rebuild-run-messages-{label}-{}-{id}",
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

    fn audit(&self) -> Arc<AuditLog> {
        Arc::new(AuditLog::open(&self.audit_path, RotationConfig::default()).expect("audit"))
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Keeps the event sender of each launched run, so a test can feed events.
/// Stop sends an `Ended` event, as the engine host does.
#[derive(Default)]
struct FakeLauncher {
    senders: Arc<Mutex<Vec<Sender<RunEvent>>>>,
}

struct FakeControl {
    sender: Mutex<Option<Sender<RunEvent>>>,
}

impl RunControl for FakeControl {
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

impl RunLauncher for FakeLauncher {
    fn launch(&self, _config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError> {
        let (sender, receiver) = mpsc::channel(16);
        self.senders.lock().unwrap().push(sender.clone());
        Ok(LaunchedRun {
            control: Box::new(FakeControl {
                sender: Mutex::new(Some(sender)),
            }),
            events: receiver,
        })
    }
}

fn session(env: &TestEnv, launcher: &FakeLauncher) -> ActionSession {
    ActionSession::new(&env.workspace, env.audit())
        .expect("session")
        .with_engine_paths("host", "engine")
        .with_run_checker(Arc::new(app_core::run_check::CleanChecker))
        .with_run_launcher(Arc::new(FakeLauncher {
            senders: Arc::clone(&launcher.senders),
        }))
}

/// Requests a run start, approves it, and returns the run id.
fn start_run(session: &ActionSession, agent: &ActionHandle) -> String {
    let request = match agent
        .call("run.start", json!({ "path": "m.script" }))
        .expect("start call")
    {
        CallOutcome::Pending { request } => request.id,
        other => panic!("expected pending, got {other:?}"),
    };
    match session.approve(&request).expect("approve start") {
        ActionOutput::RunStart { run_id } => run_id,
        other => panic!("expected run start, got {other:?}"),
    }
}

fn send_event(launcher: &FakeLauncher, run_index: usize, event: RunEvent) {
    let mut sender = launcher.senders.lock().unwrap()[run_index].clone();
    futures::executor::block_on(sender.send(event)).expect("send event");
}

fn send_log(launcher: &FakeLauncher, run_index: usize, text: &str) {
    send_event(
        launcher,
        run_index,
        RunEvent::Log(LogFrame {
            text: text.to_string(),
        }),
    );
}

fn send_progress(launcher: &FakeLauncher, run_index: usize, iteration: u64) {
    send_event(
        launcher,
        run_index,
        RunEvent::SolverProgress(SolverProgressFrame {
            name: "DC".to_owned(),
            solver_type: "DifferentialCorrector".to_owned(),
            iteration,
            state: SolverProgressState::CheckingRun,
            is_final: false,
            status: None,
            variables: vec![SolverProgressVariable {
                name: "x".to_owned(),
                value: iteration as f64,
            }],
            goals: Vec::new(),
            objective: None,
            variables_truncated: false,
            goals_truncated: false,
            names_truncated: false,
            frames_dropped: false,
        }),
    );
}

fn end_run(launcher: &FakeLauncher, run_index: usize) {
    send_event(
        launcher,
        run_index,
        RunEvent::Ended(RunEnd {
            status: EndStatus::Completed,
            engine_status: Some(1),
            plot_points_dropped: 0,
            reason: None,
        }),
    );
}

fn status_live(agent: &ActionHandle, run_id: &str) -> bool {
    match agent
        .call("run.status", json!({ "run_id": run_id }))
        .expect("status")
    {
        CallOutcome::Completed {
            output: ActionOutput::RunStatus { live, .. },
        } => live,
        other => panic!("expected status, got {other:?}"),
    }
}

fn wait_until_ended(agent: &ActionHandle, run_id: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while status_live(agent, run_id) {
        assert!(Instant::now() < deadline, "run {run_id} did not end");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Polls until kept plus dropped messages reach `total`, then returns them.
fn wait_for_total(session: &ActionSession, run_id: &str, total: u64) -> RunMessages {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let read = session.run_messages(run_id, 0).expect("read messages");
        if read.dropped + read.messages.len() as u64 >= total {
            return read;
        }
        assert!(Instant::now() < deadline, "messages did not arrive");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn texts(read: &RunMessages) -> Vec<&str> {
    read.messages.iter().map(|m| m.text.as_str()).collect()
}

#[test]
fn messages_come_back_in_order_with_sequence_numbers() {
    let env = TestEnv::new("order");
    env.write_file_m();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    send_log(&launcher, 0, "one");
    send_log(&launcher, 0, "two");
    send_log(&launcher, 0, "three");
    let read = wait_for_total(&session, &run_id, 3);

    assert_eq!(texts(&read), ["one", "two", "three"]);
    let seqs: Vec<u64> = read.messages.iter().map(|m| m.seq).collect();
    assert_eq!(seqs, [1, 2, 3]);
    assert_eq!(read.dropped, 0);
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);
}

#[test]
fn poll_after_a_sequence_number_returns_only_newer_messages() {
    let env = TestEnv::new("poll");
    env.write_file_m();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    send_log(&launcher, 0, "a");
    send_log(&launcher, 0, "b");
    send_log(&launcher, 0, "c");
    wait_for_total(&session, &run_id, 3);

    let after_first = session.run_messages(&run_id, 1).expect("poll");
    assert_eq!(texts(&after_first), ["b", "c"]);
    let after_last = session.run_messages(&run_id, 3).expect("poll");
    assert!(after_last.messages.is_empty());
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);
}

#[test]
fn count_bound_drops_the_oldest_and_counts_them() {
    let env = TestEnv::new("count");
    env.write_file_m();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    let sent = MAX_LOG_LINES + 5;
    for i in 0..sent {
        send_log(&launcher, 0, &format!("m{i}"));
    }
    let read = wait_for_total(&session, &run_id, sent as u64);

    assert_eq!(read.dropped, 5);
    assert_eq!(read.messages.len(), MAX_LOG_LINES);
    assert_eq!(read.messages[0].seq, 6);
    assert_eq!(read.messages[0].text, "m5");
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);
}

#[test]
fn byte_bound_drops_the_oldest_and_counts_them() {
    let env = TestEnv::new("bytes");
    env.write_file_m();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    // Lines of exactly the per-message cap, so the byte bound decides the count.
    let line = "x".repeat(MAX_LOG_LINE_CHARS);
    let fits = MAX_LOG_BYTES / MAX_LOG_LINE_CHARS;
    let sent = fits + 6;
    for _ in 0..sent {
        send_log(&launcher, 0, &line);
    }
    let read = wait_for_total(&session, &run_id, sent as u64);

    assert_eq!(read.messages.len(), fits);
    assert_eq!(read.dropped, 6);
    let kept_bytes: usize = read.messages.iter().map(|m| m.text.len()).sum();
    assert!(kept_bytes <= MAX_LOG_BYTES);
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);
}

#[test]
fn oversized_line_is_cut_and_its_neighbours_are_kept() {
    let env = TestEnv::new("oversized");
    env.write_file_m();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    send_log(&launcher, 0, &"z".repeat(100_000));
    // Multi-byte text must be cut on a character boundary, not in the middle.
    send_log(&launcher, 0, &"é".repeat(100_000));
    send_log(&launcher, 0, "ok");
    let read = wait_for_total(&session, &run_id, 3);

    assert_eq!(read.messages[0].text.chars().count(), MAX_LOG_LINE_CHARS);
    assert_eq!(read.messages[1].text.chars().count(), MAX_LOG_LINE_CHARS);
    assert_eq!(read.messages[2].text, "ok");
    assert_eq!(read.dropped, 0);
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);
}

#[test]
fn unknown_run_id_is_an_error() {
    let env = TestEnv::new("unknown");
    env.write_file_m();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);

    assert!(session.run_messages("no-such-run", 0).is_err());
}

#[test]
fn messages_stay_readable_after_the_run_ends() {
    let env = TestEnv::new("ended");
    env.write_file_m();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    send_log(&launcher, 0, "first");
    send_log(&launcher, 0, "second");
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);

    let read = session.run_messages(&run_id, 0).expect("read after end");
    assert_eq!(texts(&read), ["first", "second"]);
    assert_eq!(read.dropped, 0);
}

#[test]
fn only_the_newest_eight_ended_runs_keep_their_messages() {
    let env = TestEnv::new("kept-runs");
    env.write_file_m();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();

    // Nine runs, each ended before the next starts, so slots are free again.
    let mut run_ids = Vec::new();
    for index in 0..9 {
        let run_id = start_run(&session, &agent);
        send_log(&launcher, index, &format!("run {index}"));
        end_run(&launcher, index);
        wait_until_ended(&agent, &run_id);
        run_ids.push(run_id);
    }

    // The oldest run is no longer held: it answers with no messages, not an error.
    let oldest = session
        .run_messages(&run_ids[0], 0)
        .expect("oldest run is a known run, so no error");
    assert!(oldest.messages.is_empty());
    assert_eq!(oldest.dropped, 0);

    // The newest eight are still held and answer with their messages.
    for (index, run_id) in run_ids.iter().enumerate().skip(1) {
        let read = session.run_messages(run_id, 0).expect("kept run");
        let expected = format!("run {index}");
        assert_eq!(texts(&read), [expected.as_str()]);
    }
}

#[test]
fn progress_is_available_from_the_panel_read_and_run_status() {
    let env = TestEnv::new("progress-read");
    env.write_file_m();
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);

    send_progress(&launcher, 0, 1);
    send_progress(&launcher, 0, 2);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let read = session.run_progress(&run_id).expect("read progress");
        if read
            .solvers
            .first()
            .is_some_and(|solver| solver.frames.len() == 2)
        {
            assert_eq!(read.solvers[0].frames[1].iteration, 2);
            break;
        }
        assert!(Instant::now() < deadline, "progress did not arrive");
        std::thread::sleep(Duration::from_millis(5));
    }

    let CallOutcome::Completed {
        output: ActionOutput::RunStatus { record, .. },
    } = agent
        .call("run.status", json!({ "run_id": run_id }))
        .expect("status")
    else {
        panic!("expected run status");
    };
    assert!(record.solver_progress.solvers.is_empty());
    assert_eq!(record.solver_progress_summary[0].frames_kept, 2);
    let CallOutcome::Completed {
        output: ActionOutput::RunList(list),
    } = agent.call("run.list", json!({})).expect("run list")
    else {
        panic!("expected run list");
    };
    assert_eq!(list.runs[0].solver_progress[0].frames_kept, 2);
    let progress = read_progress_pages(&agent, &run_id);
    assert_eq!(progress.solvers[0].frames.len(), 2);
    assert!(
        agent
            .call("results.progress", json!({"run_id": run_id, "limit": 0}))
            .is_err()
    );
    let over = 256 * 1024 + 1;
    assert!(
        agent
            .call("results.progress", json!({"run_id": run_id, "limit": over}))
            .is_err()
    );
    let audit = std::fs::read_to_string(&env.audit_path).expect("audit log");
    assert!(audit.contains("results.progress"));
    end_run(&launcher, 0);
    wait_until_ended(&agent, &run_id);
}

fn read_progress_pages(agent: &ActionHandle, run_id: &str) -> app_core::run_progress::RunProgress {
    let mut offset = 0;
    let mut text = String::new();
    loop {
        let CallOutcome::Completed {
            output: ActionOutput::ResultsProgress(page),
        } = agent
            .call(
                "results.progress",
                json!({ "run_id": run_id, "limit": 20, "offset": offset }),
            )
            .expect("progress page")
        else {
            panic!("expected progress page");
        };
        assert!(page.text.len() <= 20);
        text.push_str(&page.text);
        match page.next_offset {
            Some(next) => {
                assert!(next > offset);
                offset = next;
            }
            None => break,
        }
    }
    serde_json::from_str(&text).expect("JSON pages join")
}

impl TestEnv {
    fn write_file_m(&self) {
        fs::write(self.workspace.join("m.script"), MINIMAL_MISSION_SCRIPT).expect("write mission");
    }
}
