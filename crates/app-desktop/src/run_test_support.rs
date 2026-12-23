//! Shared temporary workspace, scripted fake launcher, and headless window
//! helpers for P1-04 live run tests.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use app_core::actions::MINIMAL_MISSION_SCRIPT;
use app_core::audit::{Actor, AuditLog, RotationConfig};
use app_core::run_registry::{LaunchedRun, RunControl, RunLaunchError, RunLauncher};
use engine_client::{CommandSummaries, LaunchConfig, RunEnd, RunEvent, SummaryError};
use engine_protocol::{
    CommandSummaryFrame, CommandSummaryRequest, EndStatus, LoadErrorFrame, ReadyFrame,
    RunState as HostRunState, RunStateFrame, SolverProgressFrame, SolverProgressGoal,
    SolverProgressState, SolverProgressVariable, SolverResultFrame, SolverSource, SolverStatus,
};
use futures::SinkExt;
use futures::channel::mpsc::{self, Sender};
use gpui_kit::{
    AppContext as _, Entity, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, TestAppContext,
    VisualTestContext, base::Root, px, size, test::TestWindowExt as _,
};

use crate::actions;
use crate::run_config::RunAppConfig;
use crate::shell::MainWindow;

static LIVE_TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

pub(crate) struct LiveEnv {
    root: PathBuf,
    pub(crate) mission_a: PathBuf,
    pub(crate) mission_b: PathBuf,
    pub(crate) mission_c: PathBuf,
    host: PathBuf,
    engine: PathBuf,
    audit_path: PathBuf,
}

impl LiveEnv {
    pub(crate) fn new(label: &str) -> Self {
        let id = LIVE_TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "gmat-desktop-live-{label}-{}-{id}",
            std::process::id()
        ));
        let ws_a = root.join("alpha");
        let ws_b = root.join("beta");
        let ws_c = root.join("gamma");
        let engine = root.join("engine");
        fs::create_dir_all(&ws_a).expect("create alpha workspace");
        fs::create_dir_all(&ws_b).expect("create beta workspace");
        fs::create_dir_all(&ws_c).expect("create gamma workspace");
        fs::create_dir_all(&engine).expect("create engine dir");
        let host = root.join("gmat-host");
        fs::write(&host, "fake-host").expect("create host file");
        let mission_a = ws_a.join("Alpha.script");
        let mission_b = ws_b.join("Beta.script");
        let mission_c = ws_c.join("Gamma.script");
        fs::write(&mission_a, MINIMAL_MISSION_SCRIPT).expect("write mission a");
        fs::write(&mission_b, MINIMAL_MISSION_SCRIPT).expect("write mission b");
        fs::write(&mission_c, MINIMAL_MISSION_SCRIPT).expect("write mission c");
        let audit_path = root.join("audit.jsonl");
        Self {
            root,
            mission_a,
            mission_b,
            mission_c,
            host,
            engine,
            audit_path,
        }
    }

    pub(crate) fn config(&self, mission: PathBuf, launcher: Arc<ScriptedLauncher>) -> RunAppConfig {
        self.config_with_launcher(mission, Some(launcher))
    }

    pub(crate) fn config_with_launcher(
        &self,
        mission: PathBuf,
        launcher: Option<Arc<dyn RunLauncher>>,
    ) -> RunAppConfig {
        RunAppConfig {
            initial_mission: Some(mission),
            host_env: Some(self.host.clone().into_os_string()),
            engine_env: Some(self.engine.clone().into_os_string()),
            audit_path: Ok(self.audit_path.clone()),
            launcher,
            run_checker: None,
        }
    }

    pub(crate) fn audit_actions(&self) -> Vec<(Actor, String)> {
        let log = AuditLog::open(&self.audit_path, RotationConfig::default()).expect("open audit");
        log.read_all()
            .expect("read audit")
            .entries
            .into_iter()
            .map(|entry| (entry.actor, entry.action))
            .collect()
    }
}

impl Drop for LiveEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[derive(Clone, Copy)]
pub(crate) enum FakePlan {
    Complete,
    NotConverged,
    LoadErrorWithLines,
    StayRunningUntilStop,
    ManySolvers(usize),
    /// Three solver progress frames of "DC" ending in a converged final frame.
    SolverFrames,
    /// A completed run whose host keeps its command summaries (see `summary_frames`).
    Summarized,
}

/// The command summaries a `Summarized` host answers: the start entry the mission does not list,
/// then the two propagations of the mission in `summary_window_tests`.
pub(crate) fn summary_frames() -> Vec<CommandSummaryFrame> {
    let frame = |index, command_type: &str, summary: &str| CommandSummaryFrame {
        index,
        command_type: command_type.to_owned(),
        summary: summary.to_owned(),
        summary_truncated: false,
    };
    vec![
        frame(0, "BeginMissionSequence", "Mission start"),
        frame(1, "Propagate", "Sat.EarthMJ2000Eq.X = 6000 km"),
        frame(2, "Propagate", "Sat.EarthMJ2000Eq.X = 6100 km"),
    ]
}

pub(crate) struct ScriptedLauncher {
    plan: Mutex<FakePlan>,
    launches: AtomicUsize,
    stops: Arc<AtomicUsize>,
    sandboxes: Mutex<Vec<bool>>,
}

impl ScriptedLauncher {
    pub(crate) fn new(plan: FakePlan) -> Arc<Self> {
        Arc::new(Self {
            plan: Mutex::new(plan),
            launches: AtomicUsize::new(0),
            stops: Arc::new(AtomicUsize::new(0)),
            sandboxes: Mutex::new(Vec::new()),
        })
    }

    pub(crate) fn set_plan(&self, plan: FakePlan) {
        *self.plan.lock().expect("lock plan") = plan;
    }

    pub(crate) fn launches(&self) -> usize {
        self.launches.load(Ordering::SeqCst)
    }

    pub(crate) fn stops(&self) -> usize {
        self.stops.load(Ordering::SeqCst)
    }

    pub(crate) fn all_sandboxed(&self) -> bool {
        let flags = self.sandboxes.lock().expect("lock sandboxes");
        !flags.is_empty() && flags.iter().all(|&flag| flag)
    }
}

struct ScriptedControl {
    stops: Arc<AtomicUsize>,
    sender: Mutex<Option<Sender<RunEvent>>>,
    events: Option<Vec<RunEvent>>,
    /// The summaries the host answers with, or `None` when it keeps none.
    summary: Option<Vec<CommandSummaryFrame>>,
}

impl RunControl for ScriptedControl {
    fn start(&self) -> Result<(), RunLaunchError> {
        let mut guard = self.sender.lock().expect("lock sender");
        let Some(events) = self.events.clone() else {
            if let Some(sender) = guard.as_mut() {
                let _ = futures::executor::block_on(sender.send(RunEvent::Ready(ReadyFrame {
                    version: "R2026a-live".to_owned(),
                })));
                let _ =
                    futures::executor::block_on(sender.send(RunEvent::RunState(RunStateFrame {
                        state: HostRunState::Running,
                    })));
            }
            return Ok(());
        };
        let Some(mut sender) = guard.take() else {
            return Ok(());
        };
        for event in events {
            let _ = futures::executor::block_on(sender.send(event));
        }
        Ok(())
    }

    fn command_summaries(
        &self,
        _request: &CommandSummaryRequest,
        _timeout: Duration,
    ) -> Result<CommandSummaries, SummaryError> {
        let Some(commands) = self.summary.clone() else {
            return Err(SummaryError::HostFailed {
                reason: "this fake run host keeps no summaries".to_owned(),
            });
        };
        Ok(CommandSummaries {
            command_count: commands.len(),
            commands,
            commands_truncated: false,
        })
    }

    fn stop(&self) -> Result<(), RunLaunchError> {
        self.stops.fetch_add(1, Ordering::SeqCst);
        let Some(mut sender) = self.sender.lock().expect("lock sender").take() else {
            return Ok(());
        };
        let _ = futures::executor::block_on(sender.send(RunEvent::Ended(RunEnd {
            status: EndStatus::Stopped,
            engine_status: None,
            plot_points_dropped: 0,
            reason: Some("Stopped by user".to_owned()),
        })));
        Ok(())
    }
}

fn events_for_plan(plan: FakePlan) -> Option<Vec<RunEvent>> {
    match plan {
        FakePlan::Complete | FakePlan::Summarized => Some(vec![
            RunEvent::Ready(ReadyFrame {
                version: "R2026a-fake".to_owned(),
            }),
            RunEvent::RunState(RunStateFrame {
                state: HostRunState::Running,
            }),
            RunEvent::SolverResult(SolverResultFrame {
                name: "DC1".to_owned(),
                status: SolverStatus::Converged,
                source: SolverSource::EngineStatus,
            }),
            RunEvent::Ended(RunEnd {
                status: EndStatus::Completed,
                engine_status: Some(1),
                plot_points_dropped: 0,
                reason: None,
            }),
        ]),
        FakePlan::NotConverged => Some(vec![
            RunEvent::Ready(ReadyFrame {
                version: "R2026a-fake".to_owned(),
            }),
            RunEvent::SolverResult(SolverResultFrame {
                name: "DC1".to_owned(),
                status: SolverStatus::NotConverged,
                source: SolverSource::EngineStatus,
            }),
            RunEvent::Ended(RunEnd {
                status: EndStatus::Completed,
                engine_status: Some(1),
                plot_points_dropped: 0,
                reason: Some("DC1 missed apogee by 120 km".to_owned()),
            }),
        ]),
        FakePlan::LoadErrorWithLines => Some(vec![
            RunEvent::LoadError(LoadErrorFrame {
                message: "Unknown object Sat\u{202E}".to_owned(),
                lines: vec![12, 18],
            }),
            RunEvent::Ended(RunEnd {
                status: EndStatus::LoadError,
                engine_status: Some(0),
                plot_points_dropped: 0,
                reason: Some("Script failed to load".to_owned()),
            }),
        ]),
        FakePlan::StayRunningUntilStop => None,
        FakePlan::ManySolvers(count) => Some(many_solver_events(count)),
        FakePlan::SolverFrames => Some(solver_frame_events()),
    }
}

/// One solver progress frame of the sample solver "DC" with one variable and one goal.
pub(crate) fn solver_frame(
    name: &str,
    iteration: u64,
    is_final: bool,
    status: Option<SolverStatus>,
    value: f64,
) -> SolverProgressFrame {
    SolverProgressFrame {
        name: name.to_owned(),
        solver_type: "DifferentialCorrector".to_owned(),
        iteration,
        state: if is_final {
            SolverProgressState::Finished
        } else {
            SolverProgressState::CheckingRun
        },
        is_final,
        status,
        variables: vec![SolverProgressVariable {
            name: "TOI.Element1".to_owned(),
            value,
        }],
        goals: vec![SolverProgressGoal {
            name: "Sat.Earth.RMAG".to_owned(),
            desired: 42165.0,
            achieved: value,
            condition: 0,
        }],
        objective: None,
        variables_truncated: false,
        goals_truncated: false,
        names_truncated: false,
        frames_dropped: false,
    }
}

fn solver_frame_events() -> Vec<RunEvent> {
    vec![
        RunEvent::Ready(ReadyFrame {
            version: "R2026a-fake".to_owned(),
        }),
        RunEvent::RunState(RunStateFrame {
            state: HostRunState::Running,
        }),
        RunEvent::SolverProgress(solver_frame("DC", 1, false, None, 0.5)),
        RunEvent::SolverProgress(solver_frame("DC", 2, false, None, 0.8)),
        RunEvent::SolverProgress(solver_frame(
            "DC",
            3,
            true,
            Some(SolverStatus::Converged),
            1.0,
        )),
        RunEvent::SolverResult(SolverResultFrame {
            name: "DC".to_owned(),
            status: SolverStatus::Converged,
            source: SolverSource::EngineStatus,
        }),
        RunEvent::Ended(RunEnd {
            status: EndStatus::Completed,
            engine_status: Some(1),
            plot_points_dropped: 0,
            reason: None,
        }),
    ]
}

fn many_solver_events(count: usize) -> Vec<RunEvent> {
    let mut events = Vec::with_capacity(count + 2);
    events.push(RunEvent::LoadError(LoadErrorFrame {
        message: "Missing include".to_owned(),
        lines: vec![7],
    }));
    for i in 0..count {
        events.push(RunEvent::SolverResult(SolverResultFrame {
            name: format!("Solver{i}"),
            status: SolverStatus::Converged,
            source: SolverSource::EngineStatus,
        }));
    }
    events.push(RunEvent::Ended(RunEnd {
        status: EndStatus::LoadError,
        engine_status: Some(0),
        plot_points_dropped: 0,
        reason: None,
    }));
    events
}

impl RunLauncher for ScriptedLauncher {
    fn launch(&self, config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError> {
        self.sandboxes
            .lock()
            .expect("lock sandboxes")
            .push(config.sandbox);
        self.launches.fetch_add(1, Ordering::SeqCst);
        let plan = *self.plan.lock().expect("lock plan");
        let (sender, receiver) = mpsc::channel(4096);
        Ok(LaunchedRun {
            control: Box::new(ScriptedControl {
                stops: Arc::clone(&self.stops),
                sender: Mutex::new(Some(sender)),
                events: events_for_plan(plan),
                summary: matches!(plan, FakePlan::Summarized).then(summary_frames),
            }),
            events: receiver,
        })
    }
}

pub(crate) fn open_window(
    cx: &mut TestAppContext,
    config: RunAppConfig,
) -> (Entity<MainWindow>, &mut VisualTestContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        ui::init_theme(cx).expect("embedded theme loads");
        actions::bind_keys(cx);
        cx.set_reduce_motion(true);
    });
    let mut shell: Option<Entity<MainWindow>> = None;
    let (_, visual_cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| MainWindow::new_with_config(config, window, cx));
        shell = Some(view.clone());
        Root::new(view, window, cx)
    });
    visual_cx.simulate_resize(size(px(1280.0), px(800.0)));
    settle(visual_cx);
    let shell = shell.expect("main window created");
    pump_until(visual_cx, &shell, |view| {
        view.mission_name().is_some() && view.run_status().cleaned_run_blocked_reason().is_none()
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    while visual_cx.update(|_, cx| {
        shell.read(cx).script_pane.read(cx).state() != &crate::script_pane::PaneState::Ready
    }) && !visual_cx.has_pending_prompt()
    {
        assert!(Instant::now() < deadline, "script did not load");
        settle(visual_cx);
        visual_cx
            .executor()
            .advance_clock(Duration::from_millis(50));
        std::thread::sleep(Duration::from_millis(5));
    }
    (shell, visual_cx)
}

pub(crate) fn settle(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

pub(crate) fn pump_until(
    cx: &mut VisualTestContext,
    shell: &Entity<MainWindow>,
    predicate: impl FnMut(&MainWindow) -> bool,
) {
    pump_until_with_timeout(cx, shell, Duration::from_secs(5), predicate);
}

pub(crate) fn pump_until_with_timeout(
    cx: &mut VisualTestContext,
    shell: &Entity<MainWindow>,
    timeout: Duration,
    mut predicate: impl FnMut(&MainWindow) -> bool,
) {
    let deadline = Instant::now() + timeout;
    loop {
        settle(cx);
        if cx.update(|_, cx| predicate(shell.read(cx))) {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for state");
        cx.executor().advance_clock(Duration::from_millis(60));
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub(crate) fn press_key(cx: &mut VisualTestContext, key: &'static str) {
    let keystroke = Keystroke::parse(key).expect("valid keystroke");
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(KeyUpEvent { keystroke });
    settle(cx);
}

pub(crate) fn start_via_click(cx: &mut VisualTestContext) {
    let center = cx.update(|window, _| window.find("tb-run").bounds().center());
    cx.simulate_click(center, Modifiers::default());
}

pub(crate) fn start_via_keyboard(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        let focus = shell.read(cx).work_focus().clone();
        focus.focus(window, cx);
    });
    press_key(cx, "cmd-r");
}
