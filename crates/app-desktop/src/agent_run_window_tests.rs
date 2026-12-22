//! Window tests for runs the agent starts: the card risk, follow and stop, and the Messages
//! panel. The pre-run check is a fake (clean, or failing), so these tests do not wait for
//! the engine host.

use std::sync::Arc;
use std::time::{Duration, Instant};

use app_core::run_check::{CleanChecker, RunChecker};
use app_core::run_registry::{LaunchedRun, RunLaunchError, RunLauncher};
use engine_client::{CheckError, LaunchConfig};
use engine_protocol::CheckResultFrame;
use gpui_kit::TestAppContext;
use gpui_kit::{Entity, VisualTestContext};
use serde_json::json;
use ui::components::{
    AgentPanelEvent, AgentTurnState, ApprovalDecision, OutputTreeState, PermissionMode, RiskClass,
    TurnEnd,
};

use crate::agent_window_support::{
    Script, approval_card, call, decide, open_mission_window, open_mission_window_with_checker,
    reply, send,
};
use crate::agent_wiring::AgentProviderOverride;
use crate::run_test_support::{
    FakePlan, LiveEnv, ScriptedLauncher, open_window, pump_until, settle,
};
use crate::shell::MainWindow;

/// Fails the pre-run check, as an unreachable engine host would.
struct BrokenChecker;

impl RunChecker for BrokenChecker {
    fn check(
        &self,
        _config: LaunchConfig,
        _time_limit: Duration,
    ) -> Result<CheckResultFrame, CheckError> {
        Err(CheckError::LoadError {
            message: "check host unavailable".to_owned(),
            lines: Vec::new(),
        })
    }
}

fn run_start_provider() -> Arc<dyn providers::Provider> {
    Script::provider(vec![
        reply(
            "",
            vec![call("c1", "run_start", json!({ "path": "Alpha.script" }))],
        ),
        reply("Started.", Vec::new()),
    ])
}

#[gpui_kit::test]
fn agent_started_run_is_followed_and_stop_stops_it(cx: &mut TestAppContext) {
    let launcher = ScriptedLauncher::new(FakePlan::StayRunningUntilStop);
    let (_env, shell, cx) = open_mission_window(
        cx,
        "agent-run",
        Some(run_start_provider()),
        launcher.clone(),
    );
    send(&shell, cx, "run it");
    pump_until(cx, &shell, |this| this.agent.pending_id().is_some());
    cx.update(|_, cx| {
        let card = approval_card(shell.read(cx)).expect("run approval card");
        assert_eq!(
            card.risk,
            RiskClass::Edit,
            "a clean pre-run check gives Edit"
        );
    });
    let id = cx.update(|_, cx| shell.read(cx).agent.pending_id().unwrap().to_owned());
    decide(&shell, cx, &id, ApprovalDecision::Allow);
    pump_until(cx, &shell, |this| {
        this.runner().is_some_and(|runner| runner.is_run_live())
    });
    assert_eq!(launcher.launches(), 1, "the agent launched one run");
    cx.update(|_, cx| {
        let this = shell.read(cx);
        let run = this
            .runner()
            .and_then(|runner| runner.active_run.as_ref().map(|run| run.id.clone()));
        assert!(
            run.is_some_and(|id| !id.is_empty()),
            "the window follows the agent's run"
        );
    });
    cx.update(|_, cx| shell.update(cx, |this, cx| this.stop_run(cx)));
    pump_until(cx, &shell, |this| {
        this.runner().is_some_and(|runner| !runner.is_run_live())
    });
    assert_eq!(launcher.stops(), 1, "stop reached the agent's run");
    // The run start waits for the run to end, so the turn ends after the stop.
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Done)
    });
}

#[gpui_kit::test]
fn run_start_with_failed_check_shows_an_external_card(cx: &mut TestAppContext) {
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (_env, shell, cx) = open_mission_window_with_checker(
        cx,
        "agent-run-broken",
        Some(run_start_provider()),
        launcher.clone(),
        Arc::new(BrokenChecker),
    );
    send(&shell, cx, "run it");
    pump_until(cx, &shell, |this| this.agent.pending_id().is_some());
    cx.update(|_, cx| {
        let card = approval_card(shell.read(cx)).expect("run approval card");
        assert_eq!(card.risk, RiskClass::External, "a failed check is external");
    });
    let id = cx.update(|_, cx| shell.read(cx).agent.pending_id().unwrap().to_owned());
    decide(&shell, cx, &id, ApprovalDecision::Refuse);
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Done)
    });
    assert_eq!(launcher.launches(), 0, "a refused run does not start");
}

/// Writes one report into the run's output folder, then runs the scripted plan.
struct ReportingLauncher {
    inner: Arc<ScriptedLauncher>,
}

impl RunLauncher for ReportingLauncher {
    fn launch(&self, config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError> {
        let output = config.run_dir.join("output");
        std::fs::create_dir_all(&output).expect("create output folder");
        std::fs::write(output.join("Agent.txt"), b"agent report").expect("write report");
        self.inner.launch(config)
    }
}

#[gpui_kit::test]
fn output_panel_lists_the_files_of_an_agent_started_run(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let env = LiveEnv::new("agent-run-output");
    cx.update(|cx| cx.set_global(AgentProviderOverride(run_start_provider())));
    let launcher: Arc<dyn RunLauncher> = Arc::new(ReportingLauncher {
        inner: ScriptedLauncher::new(FakePlan::Complete),
    });
    let mut config = env.config_with_launcher(env.mission_a.clone(), Some(launcher));
    config.run_checker = Some(Arc::new(CleanChecker));
    let (shell, cx) = open_window(cx, config);
    send(&shell, cx, "run it");
    pump_until(cx, &shell, |this| this.agent.pending_id().is_some());
    let id = cx.update(|_, cx| shell.read(cx).agent.pending_id().unwrap().to_owned());
    decide(&shell, cx, &id, ApprovalDecision::Allow);
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Done)
    });
    wait_for_listed_files(cx, &shell);
}

/// A run whose turn ends before the watcher's first check is still followed. The turn is
/// waited for without advancing the fake clock, so the first check is still pending when
/// the turn has ended.
#[gpui_kit::test]
fn run_that_ends_before_the_first_check_is_still_followed(cx: &mut TestAppContext) {
    let (_env, shell, cx) = open_mission_window(
        cx,
        "agent-run-early-end",
        Some(run_start_provider()),
        ScriptedLauncher::new(FakePlan::LoadErrorWithLines),
    );
    send(&shell, cx, "run it");
    pump_until(cx, &shell, |this| this.agent.pending_id().is_some());
    let id = cx.update(|_, cx| shell.read(cx).agent.pending_id().unwrap().to_owned());
    decide(&shell, cx, &id, ApprovalDecision::Allow);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        settle(cx);
        let done =
            cx.update(|_, cx| shell.read(cx).agent.turn == AgentTurnState::Ended(TurnEnd::Done));
        if done {
            break;
        }
        assert!(Instant::now() < deadline, "the turn ends");
        std::thread::sleep(Duration::from_millis(5));
    }
    pump_until(cx, &shell, |this| {
        this.runner().is_some_and(|runner| {
            runner
                .message_runs
                .iter()
                .any(|run| !run.messages.is_empty())
        })
    });
}

/// Waits until the Output tree lists a run with files. The listing is read in the background,
/// so the fake clock is advanced while waiting, as the output tests do.
fn wait_for_listed_files(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        settle(cx);
        let listed = cx.update(
            |_, app| match shell.read(app).output_tree().read(app).state() {
                OutputTreeState::Filled(runs) => runs.iter().any(|run| !run.files.is_empty()),
                _ => false,
            },
        );
        if listed {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "the Output panel lists the agent's run files"
        );
        cx.executor().advance_clock(Duration::from_millis(60));
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[gpui_kit::test]
fn messages_panel_gets_the_contents_of_an_agent_started_run(cx: &mut TestAppContext) {
    let launcher = ScriptedLauncher::new(FakePlan::LoadErrorWithLines);
    let (_env, shell, cx) = open_mission_window(
        cx,
        "agent-run-messages",
        Some(run_start_provider()),
        launcher,
    );
    send(&shell, cx, "run it");
    pump_until(cx, &shell, |this| this.agent.pending_id().is_some());
    let id = cx.update(|_, cx| shell.read(cx).agent.pending_id().unwrap().to_owned());
    decide(&shell, cx, &id, ApprovalDecision::Allow);
    pump_until(cx, &shell, |this| {
        this.runner().is_some_and(|runner| {
            runner
                .message_runs
                .iter()
                .any(|run| !run.messages.is_empty())
        })
    });
    cx.update(|_, cx| {
        let this = shell.read(cx);
        let runner = this.runner().expect("runner");
        let run = runner
            .message_runs
            .iter()
            .find(|run| !run.messages.is_empty())
            .expect("messages for the agent's run");
        assert!(
            run.messages.iter().any(|message| !message.text.is_empty()),
            "the Messages panel holds the run's text"
        );
    });
}

/// True once the Messages panel holds messages for some run.
fn messages_listed(this: &MainWindow) -> bool {
    this.runner().is_some_and(|runner| {
        runner
            .message_runs
            .iter()
            .any(|run| !run.messages.is_empty())
    })
}

fn set_auto_mode(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.on_agent_panel_event(
                &AgentPanelEvent::ModeChanged {
                    mode: PermissionMode::Auto,
                },
                cx,
            );
        });
    });
    pump_until(cx, shell, |this| this.agent.mode == PermissionMode::Auto);
}

/// A run the agent starts without an approval (auto mode) is still followed in the window.
#[gpui_kit::test]
fn auto_mode_run_without_approval_is_followed(cx: &mut TestAppContext) {
    let launcher = ScriptedLauncher::new(FakePlan::LoadErrorWithLines);
    let (_env, shell, cx) = open_mission_window(
        cx,
        "agent-run-auto",
        Some(run_start_provider()),
        launcher.clone(),
    );
    set_auto_mode(&shell, cx);
    send(&shell, cx, "run it");
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Done)
    });
    cx.update(|_, cx| {
        assert!(
            approval_card(shell.read(cx)).is_none(),
            "no approval was asked"
        );
    });
    assert_eq!(launcher.launches(), 1, "the agent started one run");
    pump_until(cx, &shell, messages_listed);
}

/// A run the session starts after a long approval wait (more than two minutes of time) is still
/// followed. The approval is pending while the fake clock advances in 250 ms steps.
#[gpui_kit::test]
fn run_started_after_a_long_wait_is_still_followed(cx: &mut TestAppContext) {
    let launcher = ScriptedLauncher::new(FakePlan::LoadErrorWithLines);
    let (_env, shell, cx) = open_mission_window(
        cx,
        "agent-run-long-wait",
        Some(run_start_provider()),
        launcher.clone(),
    );
    send(&shell, cx, "run it");
    pump_until(cx, &shell, |this| this.agent.pending_id().is_some());
    for _ in 0..600 {
        cx.executor().advance_clock(Duration::from_millis(250));
        settle(cx);
    }
    let id = cx.update(|_, cx| shell.read(cx).agent.pending_id().unwrap().to_owned());
    decide(&shell, cx, &id, ApprovalDecision::Allow);
    pump_until(cx, &shell, messages_listed);
    assert_eq!(launcher.launches(), 1, "the agent started its run");
}

/// Every run a session starts is followed, not only the first.
#[gpui_kit::test]
fn every_run_a_session_starts_is_followed(cx: &mut TestAppContext) {
    let launcher = ScriptedLauncher::new(FakePlan::LoadErrorWithLines);
    let provider = Script::provider(vec![
        reply(
            "",
            vec![call("c1", "run_start", json!({ "path": "Alpha.script" }))],
        ),
        reply(
            "",
            vec![call("c2", "run_start", json!({ "path": "Alpha.script" }))],
        ),
        reply("Both started.", Vec::new()),
    ]);
    let (_env, shell, cx) =
        open_mission_window(cx, "agent-run-two", Some(provider), launcher.clone());
    set_auto_mode(&shell, cx);
    send(&shell, cx, "run twice");
    pump_until(cx, &shell, |this| {
        this.agent.turn == AgentTurnState::Ended(TurnEnd::Done)
    });
    assert_eq!(launcher.launches(), 2, "the agent started two runs");
    pump_until(cx, &shell, |this| {
        this.runner().is_some_and(|runner| {
            runner
                .message_runs
                .iter()
                .filter(|run| !run.messages.is_empty())
                .count()
                >= 2
        })
    });
}
