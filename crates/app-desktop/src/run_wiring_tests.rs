//! Headless window tests for P1-04 configuration, audit, and launch failure
//! paths using a real `ActionSession` on temporary folders.
//!
//! Scripted live-run tests (completed, not converged, load error, stop, switch
//! while live, bounded messages, and close while live) live in `run_live_tests.rs`.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use app_core::actions::MINIMAL_MISSION_SCRIPT;
use app_core::audit::{Actor, AuditLog, RotationConfig};
use app_core::run_registry::{LaunchedRun, RunLaunchError, RunLauncher};
use engine_client::LaunchConfig;
use gpui_kit::{
    AppContext as _, Entity, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, TestAppContext,
    VisualTestContext, base::Root, px, size, test::TestWindowExt as _,
};
use ui::components::{RunOutcome, RunPhase};

use crate::actions;
use crate::run_config::RunAppConfig;
use crate::shell::MainWindow;

static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempEnv {
    root: PathBuf,
    mission_a: PathBuf,
    mission_b: PathBuf,
    host: PathBuf,
    engine: PathBuf,
    audit_path: PathBuf,
}

impl TempEnv {
    fn new(label: &str) -> Self {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "gmat-desktop-run-wire-{label}-{}-{id}",
            std::process::id()
        ));
        let workspace_a = root.join("alpha");
        let workspace_b = root.join("beta");
        let engine = root.join("engine");
        fs::create_dir_all(&workspace_a).expect("create workspace a");
        fs::create_dir_all(&workspace_b).expect("create workspace b");
        fs::create_dir_all(&engine).expect("create engine dir");
        let host = root.join("gmat-host");
        fs::write(&host, "fake-host").expect("create host file");
        let mission_a = workspace_a.join("Alpha.script");
        let mission_b = workspace_b.join("Beta.script");
        fs::write(&mission_a, MINIMAL_MISSION_SCRIPT).expect("write mission a");
        fs::write(&mission_b, MINIMAL_MISSION_SCRIPT).expect("write mission b");
        let audit_path = root.join("audit.jsonl");
        Self {
            root,
            mission_a,
            mission_b,
            host,
            engine,
            audit_path,
        }
    }

    fn config(
        &self,
        initial_mission: Option<PathBuf>,
        launcher: Option<Arc<dyn RunLauncher>>,
    ) -> RunAppConfig {
        RunAppConfig {
            initial_mission,
            host_env: Some(self.host.clone().into_os_string()),
            engine_env: Some(self.engine.clone().into_os_string()),
            audit_path: Ok(self.audit_path.clone()),
            launcher,
            run_checker: None,
            gmat_lookup: None,
        }
    }

    fn audit_actions(&self) -> Vec<(Actor, String)> {
        let log = AuditLog::open(&self.audit_path, RotationConfig::default()).expect("open audit");
        log.read_all()
            .expect("read audit")
            .entries
            .into_iter()
            .map(|entry| (entry.actor, entry.action))
            .collect()
    }
}

impl Drop for TempEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Fake launcher that records `sandbox` flags and fails cleanly before needing
/// a `futures::channel::mpsc::Receiver`.
struct FailingLauncher {
    launches: AtomicUsize,
    sandboxes: Mutex<Vec<bool>>,
    error_message: &'static str,
}

impl FailingLauncher {
    fn new(error_message: &'static str) -> Arc<Self> {
        Arc::new(Self {
            launches: AtomicUsize::new(0),
            sandboxes: Mutex::new(Vec::new()),
            error_message,
        })
    }

    fn launches(&self) -> usize {
        self.launches.load(Ordering::SeqCst)
    }

    fn all_sandboxed(&self) -> bool {
        let flags = self.sandboxes.lock().unwrap();
        !flags.is_empty() && flags.iter().all(|&flag| flag)
    }
}

impl RunLauncher for FailingLauncher {
    fn launch(&self, config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError> {
        self.launches.fetch_add(1, Ordering::SeqCst);
        self.sandboxes.lock().unwrap().push(config.sandbox);
        Err(RunLaunchError::Message(self.error_message.to_owned()))
    }
}

fn open_wired_window(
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
    (shell.expect("main window created"), visual_cx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

fn pump_until(
    cx: &mut VisualTestContext,
    shell: &Entity<MainWindow>,
    mut predicate: impl FnMut(&MainWindow) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        settle(cx);
        let done = cx.update(|_, cx| predicate(shell.read(cx)));
        if done {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for state");
        cx.executor().advance_clock(Duration::from_millis(60));
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn press_key(cx: &mut VisualTestContext, key: &'static str) {
    let keystroke = Keystroke::parse(key).expect("valid keystroke");
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(KeyUpEvent { keystroke });
    settle(cx);
}

#[gpui_kit::test]
fn no_mission_keeps_empty_state_and_run_disabled(cx: &mut TestAppContext) {
    let env = TempEnv::new("no-mission");
    let launcher = FailingLauncher::new("should not run");
    let (shell, cx) = open_wired_window(cx, env.config(None, Some(launcher.clone())));

    pump_until(cx, &shell, |view| {
        view.run_status()
            .cleaned_run_blocked_reason()
            .is_some_and(|reason| reason.contains("Open a mission"))
    });

    let run_center = cx.update(|window, _| {
        let node = window.find("tb-run");
        let label = node.label().expect("run label");
        assert!(label.contains("(disabled)"), "got: {label}");
        assert!(label.contains("Open a mission"));
        assert!(window.try_find("messages-empty").is_some());
        node.bounds().center()
    });
    cx.simulate_click(run_center, Modifiers::default());
    press_key(cx, "cmd-r");
    settle(cx);
    assert_eq!(launcher.launches(), 0);
}

#[gpui_kit::test]
fn missing_or_wrong_engine_setting_says_which_and_disables_run(cx: &mut TestAppContext) {
    let env = TempEnv::new("missing-engine");
    let launcher = FailingLauncher::new("should not run");
    let mut cfg = env.config(Some(env.mission_a.clone()), Some(launcher.clone()));
    cfg.host_env = None;
    let (shell, cx) = open_wired_window(cx, cfg);

    pump_until(cx, &shell, |view| {
        view.run_status()
            .cleaned_run_blocked_reason()
            .is_some_and(|r| r.contains("GMAT_HOST"))
    });

    let run_center = cx.update(|window, _| {
        let detail_node = window.find("run-toolbar-detail");
        let detail = detail_node.label().expect("detail");
        assert!(detail.contains("GMAT_HOST"), "got: {detail}");
        let run_node = window.find("tb-run");
        let label = run_node.label().expect("run label");
        assert!(label.contains("(disabled)"));
        run_node.bounds().center()
    });
    cx.simulate_click(run_center, Modifiers::default());
    settle(cx);
    assert_eq!(launcher.launches(), 0);
}

#[gpui_kit::test]
fn unwritable_audit_log_explains_and_disables_run(cx: &mut TestAppContext) {
    let env = TempEnv::new("bad-audit");
    let launcher = FailingLauncher::new("should not run");
    let bad_audit = env.root.join("audit-is-a-folder");
    fs::create_dir_all(&bad_audit).expect("create dir at audit path");
    let mut cfg = env.config(Some(env.mission_a.clone()), Some(launcher.clone()));
    cfg.audit_path = Ok(bad_audit);
    let (shell, cx) = open_wired_window(cx, cfg);

    pump_until(cx, &shell, |view| {
        view.run_status()
            .cleaned_run_blocked_reason()
            .is_some_and(|r| r.contains("audit log"))
    });

    cx.update(|window, _| {
        let detail_node = window.find("run-toolbar-detail");
        let detail = detail_node.label().expect("detail");
        assert!(detail.contains("audit log"), "got: {detail}");
        let run_node = window.find("tb-run");
        assert!(run_node.label().unwrap_or("").contains("(disabled)"));
    });
    assert_eq!(launcher.launches(), 0);
}

#[gpui_kit::test]
fn run_by_keyboard_uses_sandbox_audits_user_and_shows_error_outcome(cx: &mut TestAppContext) {
    let env = TempEnv::new("launch-err");
    let launcher = FailingLauncher::new("simulated launch failure");
    let (shell, cx) = open_wired_window(
        cx,
        env.config(Some(env.mission_a.clone()), Some(launcher.clone())),
    );

    pump_until(cx, &shell, |view| {
        view.mission_name() == Some("Alpha.script")
            && view.run_status().cleaned_run_blocked_reason().is_none()
    });
    cx.update(|window, cx| {
        let focus = shell.read(cx).work_focus().clone();
        focus.focus(window, cx);
    });
    press_key(cx, "cmd-r");

    pump_until(cx, &shell, |view| {
        view.run_status().phase == RunPhase::Ended(RunOutcome::RunError)
    });

    assert_eq!(launcher.launches(), 1);
    assert!(launcher.all_sandboxed());
    assert!(
        env.audit_actions()
            .iter()
            .any(|(actor, action)| *actor == Actor::User && action == "run.start")
    );
    cx.update(|window, cx| {
        let badge = window.find("run-outcome-badge");
        assert!(badge.label().unwrap_or("").starts_with("Run error"));
        let detail_node = window.find("run-toolbar-detail");
        let detail = detail_node.label().expect("detail");
        assert!(detail.contains("simulated launch failure"), "got: {detail}");
        assert!(!shell.read(cx).runner().expect("runner").is_polling());
    });
}

#[gpui_kit::test]
fn opening_second_mission_switches_workspace(cx: &mut TestAppContext) {
    let env = TempEnv::new("switch-mission");
    let launcher = FailingLauncher::new("should not run");
    let (shell, cx) = open_wired_window(
        cx,
        env.config(Some(env.mission_a.clone()), Some(launcher.clone())),
    );

    pump_until(cx, &shell, |view| {
        view.mission_name() == Some("Alpha.script")
            && view.run_status().cleaned_run_blocked_reason().is_none()
    });

    let mission_b = env.mission_b.clone();
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| this.open_mission(mission_b, cx));
    });
    pump_until(cx, &shell, |view| {
        view.mission_name() == Some("Beta.script") && view.run_status().phase == RunPhase::Idle
    });

    cx.update(|window, cx| {
        let runner = shell.read(cx).runner().expect("runner");
        assert!(runner.active_session().is_some());
        assert_eq!(
            window.find("toolbar-mission-name").label(),
            Some("Beta.script")
        );
    });
}
