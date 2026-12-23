//! Shared helpers for the plot tests: a temp workspace, a fake launcher (no engine) and plot frames.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use app_core::actions::{
    ActionHandle, ActionOutput, ActionSession, CallOutcome, MINIMAL_MISSION_SCRIPT,
};
use app_core::audit::{AuditLog, RotationConfig};
use app_core::run_plots::{PlotPoint, PlotSample, PlotSummary};
use app_core::run_registry::{LaunchedRun, RunControl, RunLaunchError, RunLauncher};
use engine_client::{LaunchConfig, RunEnd, RunEvent};
use engine_protocol::{EndStatus, PlotEndFrame, PlotKind, PlotOpenFrame, PlotPointsFrame, XyPoint};
use futures::SinkExt;
use futures::channel::mpsc::{self, Sender};
use serde_json::json;

static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

pub struct TestEnv {
    root: PathBuf,
    pub workspace: PathBuf,
    audit_path: PathBuf,
}

impl TestEnv {
    pub fn new(label: &str) -> Self {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "gmat-rebuild-run-plots-{label}-{}-{id}",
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

    pub fn write_mission(&self) {
        fs::write(self.workspace.join("m.script"), MINIMAL_MISSION_SCRIPT).expect("write mission");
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
pub struct FakeLauncher {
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

pub fn session(env: &TestEnv, launcher: &FakeLauncher) -> ActionSession {
    ActionSession::new(&env.workspace, env.audit())
        .expect("session")
        .with_engine_paths("host", "engine")
        .with_run_checker(Arc::new(app_core::run_check::CleanChecker))
        .with_run_launcher(Arc::new(FakeLauncher {
            senders: Arc::clone(&launcher.senders),
        }))
}

/// Requests a run start, approves it, and returns the run id.
pub fn start_run(session: &ActionSession, agent: &ActionHandle) -> String {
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

pub fn send_event(launcher: &FakeLauncher, run_index: usize, event: RunEvent) {
    let mut sender = launcher.senders.lock().unwrap()[run_index].clone();
    futures::executor::block_on(sender.send(event)).expect("send event");
}

pub fn end_run(launcher: &FakeLauncher, run_index: usize) {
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

pub fn wait_until_ended(agent: &ActionHandle, run_id: &str) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while status_live(agent, run_id) {
        assert!(Instant::now() < deadline, "run {run_id} did not end");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// An XY open with two curves, time on x and position on y.
pub fn open_xy(name: &str) -> RunEvent {
    RunEvent::PlotOpen(PlotOpenFrame {
        central_body: None,
        view: None,
        satellites: 0,
        max_rows: 0,
        max_cols: 0,
        name: name.to_string(),
        kind: PlotKind::Xy,
        curves: vec!["Sat.X".to_string(), "Sat.Y".to_string()],
        objects: Vec::new(),
        x_axis: "Time".to_string(),
        y_axis: "Position".to_string(),
    })
}

/// An XY frame of `count` points, numbered from `first_x`, each with `curves` y values.
pub fn xy_points(name: &str, first_x: usize, count: usize, curves: usize) -> RunEvent {
    let points = (first_x..first_x + count)
        .map(|i| XyPoint {
            x: i as f64,
            y: vec![i as f64; curves],
        })
        .collect();
    RunEvent::PlotPoints(PlotPointsFrame::Xy {
        name: name.to_string(),
        points,
    })
}

pub fn plot_end(name: &str) -> RunEvent {
    RunEvent::PlotEnd(PlotEndFrame {
        dropped_satellites: 0,
        dropped_cells: 0,
        name: name.to_string(),
        kind: PlotKind::Xy,
        dropped_points: 0,
    })
}

/// The summary of the newest plot with this name, once the follower has listed it.
pub fn try_plot(session: &ActionSession, run_id: &str, name: &str) -> Option<PlotSummary> {
    session
        .run_plots(run_id)
        .expect("list plots")
        .plots
        .into_iter()
        .rev()
        .find(|plot| plot.name == name)
}

pub fn find_plot(session: &ActionSession, run_id: &str, name: &str) -> PlotSummary {
    try_plot(session, run_id, name).unwrap_or_else(|| panic!("plot {name} not listed"))
}

/// Polls until the plot is listed and has accepted at least `last` points.
pub fn wait_for_last_point(
    session: &ActionSession,
    run_id: &str,
    name: &str,
    last: u64,
) -> PlotSummary {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(plot) = try_plot(session, run_id, name)
            && plot.last_point >= last
        {
            return plot;
        }
        assert!(
            Instant::now() < deadline,
            "points did not arrive for {name}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn numbers(points: &[PlotPoint]) -> Vec<u64> {
    points.iter().map(|point| point.number).collect()
}

pub fn xs(points: &[PlotPoint]) -> Vec<f64> {
    points
        .iter()
        .map(|point| match &point.sample {
            PlotSample::Xy(xy) => xy.x,
            _ => panic!("expected an XY point"),
        })
        .collect()
}
