//! Headless window tests for the engine log lines in Messages. A fake launcher
//! sends log lines on demand, so each test decides when lines arrive and when
//! the run ends.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use app_core::run_log::{RunMessage, RunMessages};
use app_core::run_registry::{LaunchedRun, RunControl, RunLaunchError, RunLauncher};
use app_core::runs::RunRecord;
use engine_client::{LaunchConfig, RunEnd, RunEvent};
use engine_protocol::{EndStatus, LogFrame, ReadyFrame, RunState as HostRunState, RunStateFrame};
use futures::SinkExt;
use futures::channel::mpsc::{self, Sender};
use futures::executor::block_on;
use gpui_kit::{App, Entity, TestAppContext, VisualTestContext};
use ui::components::{MessageLevel, MessageListState, RunPhase};

use crate::run_controller::PollOutcome;
use crate::run_test_support::{LiveEnv, open_window, settle, start_via_click};
use crate::shell::MainWindow;

/// The sender of the live run. Set at launch, cleared when the run is stopped.
type Feed = Arc<Mutex<Option<Sender<RunEvent>>>>;

const LINE_PREFIX: &str = "engine line ";

struct LogLauncher {
    feed: Feed,
}

impl RunLauncher for LogLauncher {
    fn launch(&self, _config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError> {
        let (sender, receiver) = mpsc::channel(4096);
        *self.feed.lock().expect("lock feed") = Some(sender);
        Ok(LaunchedRun {
            control: Box::new(LogControl {
                feed: Arc::clone(&self.feed),
            }),
            events: receiver,
        })
    }
}

struct LogControl {
    feed: Feed,
}

impl RunControl for LogControl {
    fn start(&self) -> Result<(), RunLaunchError> {
        send(
            &self.feed,
            RunEvent::Ready(ReadyFrame {
                version: "R2026a-log".to_owned(),
            }),
        );
        send(
            &self.feed,
            RunEvent::RunState(RunStateFrame {
                state: HostRunState::Running,
            }),
        );
        Ok(())
    }

    fn stop(&self) -> Result<(), RunLaunchError> {
        let Some(mut sender) = self.feed.lock().expect("lock feed").take() else {
            return Ok(());
        };
        let _ = block_on(sender.send(RunEvent::Ended(RunEnd {
            status: EndStatus::Stopped,
            engine_status: None,
            plot_points_dropped: 0,
            reason: Some("Stopped by user".to_owned()),
        })));
        Ok(())
    }
}

fn send(feed: &Feed, event: RunEvent) {
    let mut guard = feed.lock().expect("lock feed");
    if let Some(sender) = guard.as_mut() {
        block_on(sender.send(event)).expect("send run event");
    }
}

/// Sends `count` log lines, numbered from `first`, to the live run.
fn push_lines(feed: &Feed, first: usize, count: usize) {
    for i in first..first + count {
        send(
            feed,
            RunEvent::Log(LogFrame {
                text: format!("{LINE_PREFIX}{i}"),
            }),
        );
    }
}

fn engine_lines(shell: &MainWindow, app: &App) -> Vec<String> {
    let state = shell.message_list().read(app).state();
    let runs = match state {
        MessageListState::Empty => return Vec::new(),
        MessageListState::Streaming(runs) | MessageListState::Filled(runs) => runs,
    };
    runs.iter()
        .flat_map(|run| run.messages.iter())
        .filter(|message| message.text.starts_with(LINE_PREFIX))
        .map(|message| message.text.clone())
        .collect()
}

fn lines_now(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> Vec<String> {
    cx.update(|_, app| engine_lines(shell.read(app), app))
}

/// Pumps the window until the list shows exactly `expected`, then checks that a
/// few more polls do not change it.
fn wait_for_lines(
    cx: &mut VisualTestContext,
    shell: &Entity<MainWindow>,
    expected: &[String],
) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        settle(cx);
        let lines = lines_now(cx, shell);
        if lines == expected {
            break;
        }
        assert!(
            lines.len() <= expected.len(),
            "more lines than expected: {lines:?}"
        );
        assert!(Instant::now() < deadline, "timed out; lines: {lines:?}");
        cx.executor().advance_clock(Duration::from_millis(60));
        std::thread::sleep(Duration::from_millis(5));
    }
    for _ in 0..5 {
        settle(cx);
        cx.executor().advance_clock(Duration::from_millis(60));
    }
    let lines = lines_now(cx, shell);
    assert_eq!(lines, expected, "lines changed after the poll settled");
    lines
}

fn numbered(first: usize, count: usize) -> Vec<String> {
    (first..first + count)
        .map(|i| format!("{LINE_PREFIX}{i}"))
        .collect()
}

fn wait_until_running(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        settle(cx);
        let running = cx.update(|_, app| shell.read(app).run_status().phase == RunPhase::Running);
        if running {
            return;
        }
        assert!(Instant::now() < deadline, "run did not reach Running");
        cx.executor().advance_clock(Duration::from_millis(60));
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn stop(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) {
    cx.update(|_, app| {
        shell.update(app, |this, cx| this.stop_run(cx));
    });
}

fn wait_until_ended(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        settle(cx);
        let ended = cx.update(|_, app| !shell.read(app).runner().expect("runner").is_run_live());
        if ended {
            settle(cx);
            return;
        }
        assert!(Instant::now() < deadline, "run did not end");
        cx.executor().advance_clock(Duration::from_millis(60));
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn record(id: &str, state: &str) -> RunRecord {
    serde_json::from_value(serde_json::json!({
        "id": id,
        "mission": "Alpha.script",
        "script_sha256": "abc",
        "engine_version": "R2026a",
        "state": state,
        "outcome": null,
        "started": "2026-12-22T10:00:00Z",
        "ended": null,
        "solver_results": [],
        "solver_results_dropped": 0,
        "load_errors": [],
        "reason": null,
        "engine_status": null,
        "plot_points_dropped": 0
    }))
    .expect("valid run record json")
}

/// Opens the window with the log launcher and starts a run. Returns the feed.
fn start_log_run<'a>(
    cx: &'a mut TestAppContext,
    env: &LiveEnv,
) -> (Entity<MainWindow>, &'a mut VisualTestContext, Feed) {
    let feed: Feed = Arc::new(Mutex::new(None));
    let launcher: Arc<dyn RunLauncher> = Arc::new(LogLauncher {
        feed: Arc::clone(&feed),
    });
    let (shell, vcx) = open_window(
        cx,
        env.config_with_launcher(env.mission_a.clone(), Some(launcher)),
    );
    start_via_click(vcx);
    wait_until_running(vcx, &shell);
    (shell, vcx, feed)
}

#[gpui_kit::test]
fn log_lines_appear_while_the_run_is_live(cx: &mut TestAppContext) {
    let env = LiveEnv::new("log-live");
    let (shell, vcx, feed) = start_log_run(cx, &env);

    push_lines(&feed, 0, 3);
    wait_for_lines(vcx, &shell, &numbered(0, 3));

    vcx.update(|_, cx| {
        assert!(shell.read(cx).runner().expect("runner").is_run_live());
    });
}

#[gpui_kit::test]
fn log_lines_are_not_shown_twice_across_polls(cx: &mut TestAppContext) {
    let env = LiveEnv::new("log-no-dup");
    let (shell, vcx, feed) = start_log_run(cx, &env);

    push_lines(&feed, 0, 3);
    wait_for_lines(vcx, &shell, &numbered(0, 3));
    push_lines(&feed, 3, 3);
    wait_for_lines(vcx, &shell, &numbered(0, 6));

    stop(vcx, &shell);
    wait_until_ended(vcx, &shell);
    wait_for_lines(vcx, &shell, &numbered(0, 6));
}

#[gpui_kit::test]
fn lines_sent_just_before_the_end_are_all_kept(cx: &mut TestAppContext) {
    let env = LiveEnv::new("log-before-end");
    let (shell, vcx, feed) = start_log_run(cx, &env);

    push_lines(&feed, 0, 6);
    wait_for_lines(vcx, &shell, &numbered(0, 6));
    push_lines(&feed, 6, 2);
    stop(vcx, &shell);

    wait_until_ended(vcx, &shell);
    wait_for_lines(vcx, &shell, &numbered(0, 8));
}

#[gpui_kit::test]
fn dropped_lines_are_counted_in_a_notice(cx: &mut TestAppContext) {
    let env = LiveEnv::new("log-dropped");
    let (shell, vcx, feed) = start_log_run(cx, &env);

    push_lines(&feed, 0, 2100);
    stop(vcx, &shell);
    wait_until_ended(vcx, &shell);

    let lines = wait_for_lines(vcx, &shell, &numbered(100, 2000));
    assert_eq!(lines.first().map(String::as_str), Some("engine line 100"));

    vcx.update(|_, cx| {
        let state = shell.read(cx).message_list().read(cx).state();
        let MessageListState::Filled(runs) = state else {
            panic!("list is not filled");
        };
        let notices: Vec<_> = runs
            .iter()
            .flat_map(|run| run.messages.iter())
            .filter(|message| message.level == MessageLevel::Warning)
            .filter(|message| message.text.contains("earlier engine messages"))
            .collect();
        assert_eq!(notices.len(), 1, "one notice for the run");
        assert!(
            notices[0].text.starts_with("100 earlier engine messages"),
            "got: {}",
            notices[0].text
        );
    });
}

#[gpui_kit::test]
fn a_late_poll_result_after_a_mission_switch_is_dropped(cx: &mut TestAppContext) {
    let env = LiveEnv::new("log-late");
    let (shell, vcx, feed) = start_log_run(cx, &env);
    push_lines(&feed, 0, 2);
    wait_for_lines(vcx, &shell, &numbered(0, 2));

    let (epoch, live_id) = vcx.update(|_, cx| {
        let runner = shell.read(cx).runner().expect("runner");
        (
            runner.generation,
            runner.active_run.as_ref().expect("active").id.clone(),
        )
    });

    let mission_b = env.mission_b.clone();
    vcx.update(|_, cx| {
        shell.update(cx, |this, cx| this.open_mission(mission_b, cx));
    });
    vcx.update(|_, cx| {
        let view = shell.read(cx);
        assert!(view.runner().expect("runner").generation != epoch);
    });

    // A poll that started before the switch must not add its lines to mission B.
    let late = PollOutcome {
        record: record(&live_id, "running"),
        live: true,
        follow_error: None,
        log: Ok(RunMessages {
            dropped: 0,
            messages: vec![RunMessage {
                seq: 3,
                text: format!("{LINE_PREFIX}late"),
                received: String::new(),
            }],
        }),
    };
    vcx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            let kept = this.apply_poll_outcome(epoch, &live_id, Ok(late), cx);
            assert!(!kept);
        });
    });
    settle(vcx);

    let lines = lines_now(vcx, &shell);
    assert!(
        !lines.iter().any(|line| line.ends_with("late")),
        "late lines shown: {lines:?}"
    );
}
