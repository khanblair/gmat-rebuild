//! Tests for `drop_session_detached`: a dropped session closes its kept run host.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use app_core::actions::{ActionOutput, ActionSession, MINIMAL_MISSION_SCRIPT};
use app_core::audit::{AuditLog, RotationConfig};
use app_core::run_check::CleanChecker;
use app_core::run_registry::{LaunchedRun, RunControl, RunLaunchError, RunLauncher};
use engine_client::{LaunchConfig, RunEnd, RunEvent};
use engine_protocol::EndStatus;
use futures::SinkExt;
use futures::channel::mpsc::{self, Sender};

use super::{drop_session_detached, run_start_blocking};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Sets its flag when the host handle drops, so the test sees the host close.
struct FlagControl(Arc<AtomicBool>);

impl Drop for FlagControl {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

impl RunControl for FlagControl {
    fn start(&self) -> Result<(), RunLaunchError> {
        Ok(())
    }

    fn stop(&self) -> Result<(), RunLaunchError> {
        Ok(())
    }
}

#[derive(Clone, Default)]
struct FlagLauncher {
    senders: Arc<Mutex<Vec<Sender<RunEvent>>>>,
    flags: Arc<Mutex<Vec<Arc<AtomicBool>>>>,
}

impl RunLauncher for FlagLauncher {
    fn launch(&self, _config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError> {
        let (sender, events) = mpsc::channel(16);
        let flag = Arc::new(AtomicBool::new(false));
        self.senders.lock().unwrap().push(sender);
        self.flags.lock().unwrap().push(Arc::clone(&flag));
        Ok(LaunchedRun {
            control: Box::new(FlagControl(flag)),
            events,
        })
    }
}

fn wait_until(what: &str, condition: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn dropping_a_session_closes_its_kept_host_while_a_handle_remains() {
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let root: PathBuf = std::env::temp_dir().join(format!(
        "app-desktop-session-close-{}-{id}",
        std::process::id()
    ));
    let workspace = root.join("workspace");
    fs::create_dir_all(&workspace).expect("workspace");
    fs::write(workspace.join("m.script"), MINIMAL_MISSION_SCRIPT).expect("mission");
    let audit = Arc::new(
        AuditLog::open(root.join("audit.jsonl"), RotationConfig::default()).expect("audit"),
    );
    let launcher = FlagLauncher::default();
    let session = Arc::new(
        ActionSession::new(&workspace, audit)
            .expect("session")
            .with_engine_paths("host", "engine")
            .with_run_checker(Arc::new(CleanChecker))
            .with_run_launcher(Arc::new(launcher.clone())),
    );
    let agent = session.agent_handle();
    let run_id = run_start_blocking(&session, "m.script").expect("start run");
    let sender = launcher.senders.lock().unwrap()[0].clone();
    futures::executor::block_on(sender.clone().send(RunEvent::Ended(RunEnd {
        status: EndStatus::Completed,
        engine_status: Some(1),
        plot_points_dropped: 0,
        reason: None,
    })))
    .expect("send end");
    wait_until("the run to end", || {
        matches!(
            agent.run_status_quiet(&run_id),
            Ok(ActionOutput::RunStatus { live: false, .. })
        )
    });
    let flag = Arc::clone(&launcher.flags.lock().unwrap()[0]);
    assert!(!flag.load(Ordering::SeqCst), "host is kept after the end");

    // `session` and `agent` still hold the registry, so only the explicit close can close it.
    drop_session_detached(Arc::clone(&session));
    wait_until("the kept host to close", || flag.load(Ordering::SeqCst));

    drop(agent);
    drop(session);
    let _ = fs::remove_dir_all(&root);
}
