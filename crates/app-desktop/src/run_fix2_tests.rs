//! Regression tests for P1-04 fix run 2 findings 1 through 4:
//! quit hooks, in-flight `run.start` cancellation, chained stop waits, and
//! bounded close when stop errors or session drop blocks.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use app_core::audit::Actor;
use app_core::run_registry::{LaunchedRun, RunControl, RunLaunchError, RunLauncher};
use engine_client::{LaunchConfig, RunEnd, RunEvent};
use engine_protocol::{EndStatus, ReadyFrame, RunState as HostRunState, RunStateFrame};
use futures::SinkExt;
use futures::channel::mpsc::{self, Sender};
use gpui_kit::{AppContext as _, TestAppContext, test::TestWindowExt as _};
use ui::components::{RunOutcome, RunPhase};

use crate::run_test_support::{
    FakePlan, LiveEnv, ScriptedLauncher, open_window, press_key, pump_until, settle,
    start_via_click,
};

/// Launcher whose `start()` waits on a gate before returning, and whose
/// `stop()` can optionally wait on a second gate or return an error without
/// ending the channel (to simulate a stuck host).
struct GatedLauncher {
    start_entered: Arc<AtomicBool>,
    release_start: Arc<AtomicBool>,
    stop_entered: Arc<AtomicBool>,
    release_stop: Arc<AtomicBool>,
    stop_error_and_hang: bool,
    stops: Arc<AtomicUsize>,
    kept_senders: Arc<Mutex<Vec<Sender<RunEvent>>>>,
}

impl GatedLauncher {
    fn gated_start() -> Arc<Self> {
        Arc::new(Self {
            start_entered: Arc::new(AtomicBool::new(false)),
            release_start: Arc::new(AtomicBool::new(false)),
            stop_entered: Arc::new(AtomicBool::new(false)),
            release_stop: Arc::new(AtomicBool::new(true)),
            stop_error_and_hang: false,
            stops: Arc::new(AtomicUsize::new(0)),
            kept_senders: Arc::new(Mutex::new(Vec::new())),
        })
    }

    fn gated_stop() -> Arc<Self> {
        Arc::new(Self {
            start_entered: Arc::new(AtomicBool::new(false)),
            release_start: Arc::new(AtomicBool::new(true)),
            stop_entered: Arc::new(AtomicBool::new(false)),
            release_stop: Arc::new(AtomicBool::new(false)),
            stop_error_and_hang: false,
            stops: Arc::new(AtomicUsize::new(0)),
            kept_senders: Arc::new(Mutex::new(Vec::new())),
        })
    }

    fn stuck_stop_error() -> Arc<Self> {
        Arc::new(Self {
            start_entered: Arc::new(AtomicBool::new(false)),
            release_start: Arc::new(AtomicBool::new(true)),
            stop_entered: Arc::new(AtomicBool::new(false)),
            release_stop: Arc::new(AtomicBool::new(true)),
            stop_error_and_hang: true,
            stops: Arc::new(AtomicUsize::new(0)),
            kept_senders: Arc::new(Mutex::new(Vec::new())),
        })
    }

    fn wait_start_entered(&self) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !self.start_entered.load(Ordering::Acquire) {
            assert!(Instant::now() < deadline, "start was never entered");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn wait_stop_entered(&self, cx: &mut TestAppContext) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !self.stop_entered.load(Ordering::Acquire) {
            assert!(Instant::now() < deadline, "stop was never entered");
            cx.run_until_parked();
            cx.executor().advance_clock(Duration::from_millis(25));
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn release_start(&self) {
        self.release_start.store(true, Ordering::Release);
    }

    fn release_stop(&self) {
        self.release_stop.store(true, Ordering::Release);
    }

    fn stops(&self) -> usize {
        self.stops.load(Ordering::SeqCst)
    }

    /// Ends any stuck channels on teardown so background follow threads exit cleanly.
    fn unblock_stuck_channels(&self) {
        self.release_start.store(true, Ordering::Release);
        self.release_stop.store(true, Ordering::Release);
        self.kept_senders.lock().expect("lock senders").clear();
    }
}

struct GatedControl {
    launcher: Arc<GatedLauncher>,
    sender: Mutex<Option<Sender<RunEvent>>>,
}

impl RunControl for GatedControl {
    fn start(&self) -> Result<(), RunLaunchError> {
        self.launcher.start_entered.store(true, Ordering::Release);
        while !self.launcher.release_start.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(5));
        }
        if let Some(sender) = self.sender.lock().expect("lock sender").as_mut() {
            let _ = futures::executor::block_on(sender.send(RunEvent::Ready(ReadyFrame {
                version: "R2026a-gated".to_owned(),
            })));
            let _ = futures::executor::block_on(sender.send(RunEvent::RunState(RunStateFrame {
                state: HostRunState::Running,
            })));
        }
        Ok(())
    }

    fn stop(&self) -> Result<(), RunLaunchError> {
        self.launcher.stops.fetch_add(1, Ordering::SeqCst);
        self.launcher.stop_entered.store(true, Ordering::Release);
        while !self.launcher.release_stop.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(5));
        }
        if self.launcher.stop_error_and_hang {
            // Keep the sender open (and also saved in launcher for post-test cleanup)
            // so the follow thread stays blocked and `drop(session)` would hang.
            return Err(RunLaunchError::Message("simulated stop error".to_owned()));
        }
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

impl RunLauncher for GatedLauncher {
    fn launch(&self, _config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError> {
        let (sender, receiver) = mpsc::channel(64);
        if self.stop_error_and_hang {
            self.kept_senders
                .lock()
                .expect("lock senders")
                .push(sender.clone());
        }
        Ok(LaunchedRun {
            control: Box::new(GatedControl {
                launcher: Arc::new(Self {
                    start_entered: Arc::clone(&self.start_entered),
                    release_start: Arc::clone(&self.release_start),
                    stop_entered: Arc::clone(&self.stop_entered),
                    release_stop: Arc::clone(&self.release_stop),
                    stop_error_and_hang: self.stop_error_and_hang,
                    stops: Arc::clone(&self.stops),
                    kept_senders: Arc::clone(&self.kept_senders),
                }),
                sender: Mutex::new(Some(sender)),
            }),
            events: receiver,
        })
    }
}

fn wait_until_closed(cx: &mut TestAppContext, shell: &gpui_kit::Entity<crate::shell::MainWindow>) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let ready = cx.read(|cx| {
            shell
                .read(cx)
                .runner()
                .is_some_and(|r| r.can_close_immediately())
                && cx.windows().is_empty()
        });
        if ready {
            return;
        }
        assert!(Instant::now() < deadline, "window did not close in time");
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(50));
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[gpui_kit::test]
fn cmd_q_stops_live_run_before_closing_and_quitting(cx: &mut TestAppContext) {
    let env = LiveEnv::new("cmd-q");
    let launcher = ScriptedLauncher::new(FakePlan::StayRunningUntilStop);
    let (shell, vcx) = open_window(cx, env.config(env.mission_a.clone(), launcher.clone()));

    start_via_click(vcx);
    pump_until(vcx, &shell, |view| {
        view.run_status().phase == RunPhase::Running
    });

    press_key(vcx, "cmd-q");
    wait_until_closed(cx, &shell);

    assert_eq!(launcher.stops(), 1);
    assert!(
        env.audit_actions()
            .iter()
            .any(|(actor, action)| *actor == Actor::User && action == "run.stop")
    );
}

#[gpui_kit::test]
fn on_app_quit_hook_stops_live_run_even_without_quit_action(cx: &mut TestAppContext) {
    let env = LiveEnv::new("app-quit-hook");
    let launcher = ScriptedLauncher::new(FakePlan::StayRunningUntilStop);
    let (shell, vcx) = open_window(cx, env.config(env.mission_a.clone(), launcher.clone()));

    start_via_click(vcx);
    pump_until(vcx, &shell, |view| {
        view.run_status().phase == RunPhase::Running
    });

    let quit_task = cx.update(|cx| shell.update(cx, |this, cx| this.begin_app_quit(cx)));
    let deadline = Instant::now() + Duration::from_secs(5);
    while launcher.stops() == 0
        || !cx.read(|cx| {
            shell
                .read(cx)
                .runner()
                .is_some_and(|r| r.can_close_immediately())
        })
    {
        assert!(Instant::now() < deadline, "app quit hook did not stop run");
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(50));
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(quit_task);
    assert_eq!(launcher.stops(), 1);
}

#[gpui_kit::test]
fn stop_while_run_start_is_in_flight_stops_the_run(cx: &mut TestAppContext) {
    let env = LiveEnv::new("stop-while-starting");
    let launcher = GatedLauncher::gated_start();
    let (shell, vcx) = open_window(
        cx,
        env.config_with_launcher(env.mission_a.clone(), Some(launcher.clone())),
    );

    start_via_click(vcx);
    launcher.wait_start_entered();
    press_key(vcx, "cmd-.");
    vcx.update(|window, _| {
        assert_eq!(window.find("run-toolbar-status").label(), Some("Stopping"));
    });

    launcher.release_start();
    pump_until(vcx, &shell, |view| {
        view.run_status().phase == RunPhase::Ended(RunOutcome::Stopped)
    });
    assert_eq!(launcher.stops(), 1);
}

#[gpui_kit::test]
fn open_mission_while_run_start_is_in_flight_stops_it_first(cx: &mut TestAppContext) {
    let env = LiveEnv::new("open-while-starting");
    let launcher = GatedLauncher::gated_start();
    let (shell, vcx) = open_window(
        cx,
        env.config_with_launcher(env.mission_a.clone(), Some(launcher.clone())),
    );

    start_via_click(vcx);
    launcher.wait_start_entered();

    let mission_b = env.mission_b.clone();
    vcx.update(|_, cx| {
        shell.update(cx, |this, cx| this.open_mission(mission_b, cx));
    });
    settle(vcx);
    launcher.release_start();

    pump_until(vcx, &shell, |view| {
        view.mission_name() == Some("Beta.script") && view.run_status().phase == RunPhase::Idle
    });
    assert_eq!(launcher.stops(), 1);
}

#[gpui_kit::test]
fn close_and_quit_while_run_start_is_in_flight_stop_it_before_closing(cx: &mut TestAppContext) {
    let env = LiveEnv::new("close-while-starting");
    let launcher = GatedLauncher::gated_start();
    let (shell, vcx) = open_window(
        cx,
        env.config_with_launcher(env.mission_a.clone(), Some(launcher.clone())),
    );

    start_via_click(vcx);
    launcher.wait_start_entered();

    let allow = vcx.update(|window, cx| {
        shell.update(cx, |this, cx| this.handle_window_should_close(window, cx))
    });
    assert!(!allow, "close must wait while run.start is in flight");
    launcher.release_start();

    wait_until_closed(cx, &shell);
    assert_eq!(launcher.stops(), 1);
}

#[gpui_kit::test]
fn close_while_open_mission_is_stopping_waits_for_stop(cx: &mut TestAppContext) {
    let env = LiveEnv::new("close-during-open-stop");
    let launcher = GatedLauncher::gated_stop();
    let (shell, vcx) = open_window(
        cx,
        env.config_with_launcher(env.mission_a.clone(), Some(launcher.clone())),
    );

    start_via_click(vcx);
    pump_until(vcx, &shell, |view| {
        view.run_status().phase == RunPhase::Running
    });

    let mission_b = env.mission_b.clone();
    vcx.update(|_, cx| {
        shell.update(cx, |this, cx| this.open_mission(mission_b, cx));
    });
    launcher.wait_stop_entered(cx);

    let allow = cx.update(|cx| {
        let win = cx.windows()[0];
        cx.update_window(win, |_, window, cx| {
            shell.update(cx, |this, cx| this.handle_window_should_close(window, cx))
        })
        .expect("update window")
    });
    assert!(!allow, "close must wait for in-progress open_mission stop");
    assert!(!cx.read(|cx| cx.windows().is_empty()));

    launcher.release_stop();
    wait_until_closed(cx, &shell);
    assert_eq!(launcher.stops(), 1);
}

#[gpui_kit::test]
fn second_open_mission_waits_for_first_stop_without_cancelling_it(cx: &mut TestAppContext) {
    let env = LiveEnv::new("second-open-stop");
    let launcher = GatedLauncher::gated_stop();
    let (shell, vcx) = open_window(
        cx,
        env.config_with_launcher(env.mission_a.clone(), Some(launcher.clone())),
    );

    start_via_click(vcx);
    pump_until(vcx, &shell, |view| {
        view.run_status().phase == RunPhase::Running
    });

    let mission_b = env.mission_b.clone();
    let mission_c = env.mission_c.clone();
    vcx.update(|_, cx| {
        shell.update(cx, |this, cx| this.open_mission(mission_b, cx));
    });
    launcher.wait_stop_entered(cx);

    cx.update(|cx| {
        shell.update(cx, |this, cx| this.open_mission(mission_c, cx));
    });
    cx.run_until_parked();
    assert_ne!(
        cx.read(|cx| shell.read(cx).mission_name().map(str::to_owned)),
        Some("Gamma.script".to_owned()),
        "second open must wait until prior stop finishes"
    );

    launcher.release_stop();
    let deadline = Instant::now() + Duration::from_secs(5);
    while cx.read(|cx| shell.read(cx).mission_name() != Some("Gamma.script")) {
        assert!(Instant::now() < deadline, "did not switch to Gamma.script");
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(50));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(launcher.stops(), 1);
}

#[gpui_kit::test]
fn cmd_q_while_run_start_is_in_flight_stops_it_before_quitting(cx: &mut TestAppContext) {
    let env = LiveEnv::new("quit-while-starting");
    let launcher = GatedLauncher::gated_start();
    let (shell, vcx) = open_window(
        cx,
        env.config_with_launcher(env.mission_a.clone(), Some(launcher.clone())),
    );

    start_via_click(vcx);
    launcher.wait_start_entered();
    press_key(vcx, "cmd-q");
    assert!(!cx.read(|cx| cx.windows().is_empty()));

    launcher.release_start();
    wait_until_closed(cx, &shell);
    assert_eq!(launcher.stops(), 1);
}

#[gpui_kit::test]
fn close_finishes_within_bound_when_stop_errors_and_drop_blocks(cx: &mut TestAppContext) {
    let env = LiveEnv::new("bounded-close-err");
    let launcher = GatedLauncher::stuck_stop_error();
    let (shell, vcx) = open_window(
        cx,
        env.config_with_launcher(env.mission_a.clone(), Some(launcher.clone())),
    );

    start_via_click(vcx);
    pump_until(vcx, &shell, |view| {
        view.run_status().phase == RunPhase::Running
    });

    let allow = vcx.update(|window, cx| {
        shell.update(cx, |this, cx| this.handle_window_should_close(window, cx))
    });
    assert!(!allow);

    wait_until_closed(cx, &shell);
    assert!(launcher.stops() >= 1);
    assert!(
        env.audit_actions()
            .iter()
            .any(|(actor, action)| *actor == Actor::User && action == "run.stop")
    );
    launcher.unblock_stuck_channels();
}
