//! Headless window tests for live mission runs using a real `ActionSession`
//! on temporary folders and a scripted fake `RunLauncher`.

use std::time::{Duration, Instant};

use app_core::audit::Actor;
use gpui_kit::{TestAppContext, component::ActiveTheme as _, test::TestWindowExt as _};
use ui::components::{RunOutcome, RunPhase};

use crate::run_config::MAX_MESSAGES_PER_RUN;
use crate::run_test_support::{
    FakePlan, LiveEnv, ScriptedLauncher, open_window, press_key, pump_until, settle,
    start_via_click, start_via_keyboard,
};

#[gpui_kit::test]
fn run_to_completed_shows_badge_messages_and_stops_polling(cx: &mut TestAppContext) {
    let env = LiveEnv::new("completed");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), launcher.clone()));

    start_via_click(cx);
    pump_until(cx, &shell, |view| {
        view.run_status().phase == RunPhase::Ended(RunOutcome::Completed)
    });

    cx.update(|window, cx| {
        let view = shell.read(cx);
        let runner = view.runner().expect("runner");
        assert!(!runner.is_polling(), "poll timer must stop when run ends");
        assert!(!runner.is_run_live());
        assert_eq!(
            window.find("sb-engine-version").label(),
            Some("GMAT R2026a-fake")
        );
        assert_eq!(window.find("sb-sync").label(), Some("Synchronized"));
        assert!(
            window
                .find("run-outcome-badge")
                .label()
                .unwrap_or("")
                .starts_with("Succeeded")
        );
        assert_eq!(window.find("tb-run").label(), Some("Run"));
        assert!(
            window
                .find("tb-stop")
                .label()
                .unwrap_or("")
                .contains("(disabled)")
        );
        assert!(
            window
                .find("message-row-2")
                .label()
                .unwrap_or("")
                .contains("Solver DC1: converged")
        );
        assert!(
            window
                .find("message-row-1")
                .label()
                .unwrap_or("")
                .contains("Run started.")
        );
    });
    assert_eq!(launcher.launches(), 1);
    assert!(launcher.all_sandboxed());
    assert!(
        env.audit_actions()
            .iter()
            .any(|(actor, action)| *actor == Actor::User && action == "run.start")
    );
}

#[gpui_kit::test]
fn not_converged_never_looks_completed_and_shows_reason(cx: &mut TestAppContext) {
    let env = LiveEnv::new("not-converged");
    let launcher = ScriptedLauncher::new(FakePlan::NotConverged);
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), launcher.clone()));

    start_via_keyboard(&shell, cx);
    pump_until(cx, &shell, |view| {
        view.run_status().phase == RunPhase::Ended(RunOutcome::NotConverged)
    });

    cx.update(|window, cx| {
        let theme = cx.theme();
        assert_ne!(RunOutcome::NotConverged.color(theme), theme.success);
        let badge = window.find("run-outcome-badge");
        let label = badge.label().expect("badge label");
        assert!(label.starts_with("Not converged"), "got: {label}");
        assert!(!label.contains("Succeeded"));
        assert!(
            window
                .find("run-toolbar-detail")
                .label()
                .unwrap_or("")
                .contains("DC1 missed apogee by 120 km")
        );
        assert!(
            window
                .find("message-row-2")
                .label()
                .unwrap_or("")
                .contains("Warning:")
        );
        assert!(!shell.read(cx).runner().expect("runner").is_polling());
    });
}

#[gpui_kit::test]
fn load_error_shows_line_numbers_and_escapes_engine_text(cx: &mut TestAppContext) {
    let env = LiveEnv::new("load-error");
    let launcher = ScriptedLauncher::new(FakePlan::LoadErrorWithLines);
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), launcher.clone()));

    start_via_click(cx);
    pump_until(cx, &shell, |view| {
        view.run_status().phase == RunPhase::Ended(RunOutcome::LoadError)
    });

    cx.update(|window, cx| {
        assert!(
            window
                .find("run-outcome-badge")
                .label()
                .unwrap_or("")
                .starts_with("Load error")
        );
        assert!(
            window
                .find("run-toolbar-detail")
                .label()
                .unwrap_or("")
                .contains("Script failed to load")
        );
        assert!(window.try_find("messages-escaped-notice").is_some());
        assert!(window.try_find("message-line-2").is_some());
        assert!(window.try_find("message-line-3").is_some());
        let row1 = window.find("message-row-2");
        let label1 = row1.label().expect("row 1 label");
        assert!(
            label1.contains("line 12") && label1.contains("\\u{202E}"),
            "got: {label1}"
        );
        assert!(!label1.contains('\u{202E}'));
        assert!(
            window
                .find("message-row-3")
                .label()
                .unwrap_or("")
                .contains("line 18")
        );
        assert!(!shell.read(cx).runner().expect("runner").is_polling());
    });
}

#[gpui_kit::test]
fn stop_by_keyboard_stops_live_run_and_audits_user(cx: &mut TestAppContext) {
    let env = LiveEnv::new("stop");
    let launcher = ScriptedLauncher::new(FakePlan::StayRunningUntilStop);
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), launcher.clone()));

    start_via_keyboard(&shell, cx);
    pump_until(cx, &shell, |view| {
        view.run_status().phase == RunPhase::Running
    });
    cx.update(|window, _| {
        assert!(
            window
                .find("run-toolbar-status")
                .label()
                .unwrap_or("")
                .starts_with("Running")
        );
        assert_eq!(window.find("tb-stop").label(), Some("Stop"));
    });

    press_key(cx, "cmd-.");
    pump_until(cx, &shell, |view| {
        view.run_status().phase == RunPhase::Ended(RunOutcome::Stopped)
    });

    assert_eq!(launcher.stops(), 1);
    assert!(
        env.audit_actions()
            .iter()
            .any(|(actor, action)| *actor == Actor::User && action == "run.stop")
    );
    cx.update(|window, cx| {
        assert!(
            window
                .find("run-outcome-badge")
                .label()
                .unwrap_or("")
                .starts_with("Stopped")
        );
        assert!(
            window
                .find("run-toolbar-detail")
                .label()
                .unwrap_or("")
                .contains("Stopped by user")
        );
        assert_eq!(window.find("tb-run").label(), Some("Run"));
        assert!(!shell.read(cx).runner().expect("runner").is_polling());
    });
}

#[gpui_kit::test]
fn opening_second_mission_while_run_is_live_stops_it_first(cx: &mut TestAppContext) {
    let env = LiveEnv::new("switch-live");
    let launcher = ScriptedLauncher::new(FakePlan::StayRunningUntilStop);
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), launcher.clone()));

    start_via_click(cx);
    pump_until(cx, &shell, |view| {
        view.run_status().phase == RunPhase::Running
    });

    launcher.set_plan(FakePlan::Complete);
    let mission_b = env.mission_b.clone();
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| this.open_mission(mission_b, cx));
    });
    pump_until(cx, &shell, |view| {
        view.mission_name() == Some("Beta.script") && view.run_status().phase == RunPhase::Idle
    });

    assert_eq!(launcher.stops(), 1);
    assert!(
        env.audit_actions()
            .iter()
            .any(|(actor, action)| *actor == Actor::User && action == "run.stop")
    );
    cx.update(|window, cx| {
        assert_eq!(
            window.find("toolbar-mission-name").label(),
            Some("Beta.script")
        );
        assert_eq!(window.find("run-toolbar-status").label(), Some("Idle"));
        assert_eq!(window.find("tb-run").label(), Some("Run"));
        assert!(window.try_find("message-row-0").is_some());
        let runner = shell.read(cx).runner().expect("runner");
        assert!(!runner.is_run_live());
        assert!(!runner.is_polling());
    });

    // Running the newly opened mission uses its own workspace session cleanly.
    start_via_click(cx);
    pump_until(cx, &shell, |view| {
        view.run_status().phase == RunPhase::Ended(RunOutcome::Completed)
    });
    assert_eq!(launcher.launches(), 2);
}

#[gpui_kit::test]
fn messages_stay_bounded_and_keep_load_errors_visible(cx: &mut TestAppContext) {
    let env = LiveEnv::new("bounded");
    let launcher = ScriptedLauncher::new(FakePlan::ManySolvers(350));
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), launcher.clone()));

    start_via_click(cx);
    pump_until(cx, &shell, |view| {
        view.run_status().phase == RunPhase::Ended(RunOutcome::LoadError)
    });

    cx.update(|window, cx| {
        let list = shell.read(cx).message_list().read(cx);
        assert_eq!(list.total_counts().total, MAX_MESSAGES_PER_RUN);
        assert!(
            window
                .find("message-row-2")
                .label()
                .unwrap_or("")
                .contains("line 7")
        );
        let has_summary = list
            .rows()
            .iter()
            .any(|row| row.accessibility_label().contains("omitted"));
        assert!(has_summary, "expected truncation summary in message list");
    });
}

#[gpui_kit::test]
fn closing_window_while_run_is_live_stops_run_before_closing(cx: &mut TestAppContext) {
    let env = LiveEnv::new("close-live");
    let launcher = ScriptedLauncher::new(FakePlan::StayRunningUntilStop);
    let (shell, vcx) = open_window(cx, env.config(env.mission_a.clone(), launcher.clone()));

    start_via_click(vcx);
    pump_until(vcx, &shell, |view| {
        view.run_status().phase == RunPhase::Running
    });

    let allow_now = vcx.update(|window, cx| {
        shell.update(cx, |this, cx| this.handle_window_should_close(window, cx))
    });
    assert!(!allow_now, "window must wait for live run to stop");
    // A second close attempt while stopping must still wait without double-stopping.
    let allow_again = vcx.update(|window, cx| {
        shell.update(cx, |this, cx| this.handle_window_should_close(window, cx))
    });
    assert!(!allow_again);
    settle(vcx);
    vcx.update(|window, _| {
        assert!(
            window
                .find("run-toolbar-detail")
                .label()
                .unwrap_or("")
                .contains("Stopping run before closing")
        );
    });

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
            break;
        }
        assert!(Instant::now() < deadline, "window did not close after stop");
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(30));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(launcher.stops(), 1);
    assert!(
        env.audit_actions()
            .iter()
            .any(|(actor, action)| *actor == Actor::User && action == "run.stop")
    );
}

#[gpui_kit::test]
fn a_paused_run_says_paused_in_the_footer_and_takes_it_back(cx: &mut TestAppContext) {
    let env = LiveEnv::new("paused");
    let launcher = ScriptedLauncher::new(FakePlan::StayRunningUntilStop);
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), launcher));
    start_via_click(cx);
    pump_until(cx, &shell, |view| {
        view.run_status().phase == RunPhase::Running
    });

    for (pause, phase) in [(true, RunPhase::Paused), (false, RunPhase::Running)] {
        cx.update(|_, app| shell.update(app, |view, cx| view.pause_or_resume_run(pause, cx)));
        pump_until(cx, &shell, |view| view.run_status().phase == phase);
        cx.update(|_, app| {
            let view = shell.read(app);
            let runner = view.runner().expect("runner");
            assert_eq!(runner.status_message(), Some(phase.label()));
        });
    }
}
