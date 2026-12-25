//! Regression tests for P1-04 fix run 2 findings 5 through 10:
//! run-id checks on late stop/poll errors, non-live non-ended poll recovery,
//! startup focus shortcuts, session creation failure status, overlay/closing
//! guards, and error severity for no-outcome run records.

use app_core::run_log::RunMessages;
use app_core::runs::RunRecord;
use gpui_kit::{TestAppContext, test::TestWindowExt as _};
use ui::components::{MessageLevel, RunOutcome, RunPhase};

use crate::run_config::ResolvedMission;
use crate::run_controller::{OpenOutcome, PollOutcome};
use crate::run_test_support::{
    FakePlan, LiveEnv, ScriptedLauncher, open_window, press_key, pump_until, settle,
    start_via_click,
};

#[gpui_kit::test]
fn late_stop_and_poll_errors_from_prior_run_do_not_overwrite_next_run(cx: &mut TestAppContext) {
    let env = LiveEnv::new("late-run-id");
    let launcher = ScriptedLauncher::new(FakePlan::StayRunningUntilStop);
    let (shell, vcx) = open_window(cx, env.config(env.mission_a.clone(), launcher.clone()));

    start_via_click(vcx);
    pump_until(vcx, &shell, |view| {
        view.run_status().phase == RunPhase::Running
    });

    let (epoch, live_id) = vcx.update(|_, cx| {
        let runner = shell.read(cx).runner().expect("runner");
        (
            runner.generation,
            runner.active_run.as_ref().expect("active").id.clone(),
        )
    });
    assert_ne!(live_id, "stale-run-id");

    // Inject late stop error and late poll error for a different run id in the same epoch.
    vcx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.apply_stop_outcome(epoch, "stale-run-id", Err("stale stop err".to_owned()), cx);
            let keep = this.apply_poll_outcome(
                epoch,
                "stale-run-id",
                Err("stale poll err".to_owned()),
                cx,
            );
            assert!(!keep);
        });
    });
    settle(vcx);

    vcx.update(|window, cx| {
        let view = shell.read(cx);
        assert_eq!(view.run_status().phase, RunPhase::Running);
        assert_ne!(view.runner_message(), Some("stale stop err"));
        assert!(view.runner().expect("runner").is_polling());
        assert!(
            window
                .find("run-toolbar-status")
                .label()
                .unwrap_or("")
                .starts_with("Running")
        );
    });
}

fn make_record(id: &str, state: &str, outcome: Option<&str>, reason: Option<&str>) -> RunRecord {
    serde_json::from_value(serde_json::json!({
        "id": id,
        "mission": "Alpha.script",
        "script_sha256": "abc",
        "engine_version": "R2026a",
        "state": state,
        "outcome": outcome,
        "started": "2026-12-22T10:00:00Z",
        "ended": (state == "ended").then_some("2026-12-22T10:00:01Z"),
        "solver_results": [],
        "solver_results_dropped": 0,
        "load_errors": [],
        "reason": reason,
        "engine_status": null,
        "plot_points_dropped": 0
    }))
    .expect("valid run record json")
}

#[gpui_kit::test]
fn poll_ending_with_non_ended_state_shows_run_error_and_follow_error(cx: &mut TestAppContext) {
    let env = LiveEnv::new("poll-non-ended");
    let launcher = ScriptedLauncher::new(FakePlan::StayRunningUntilStop);
    let (shell, vcx) = open_window(cx, env.config(env.mission_a.clone(), launcher.clone()));

    start_via_click(vcx);
    pump_until(vcx, &shell, |view| {
        view.run_status().phase == RunPhase::Running
    });

    let (epoch, live_id) = vcx.update(|_, cx| {
        let runner = shell.read(cx).runner().expect("runner");
        (
            runner.generation,
            runner.active_run.as_ref().expect("active").id.clone(),
        )
    });
    let stuck_record = make_record(&live_id, "running", None, None);

    vcx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            let keep = this.apply_poll_outcome(
                epoch,
                &live_id,
                Ok(PollOutcome {
                    record: stuck_record,
                    live: false,
                    follow_error: Some("follow thread failed to save record".to_owned()),
                    log: Ok(RunMessages::default()),
                }),
                cx,
            );
            assert!(!keep);
        });
    });
    settle(vcx);

    vcx.update(|window, cx| {
        assert_eq!(
            shell.read(cx).run_status().phase,
            RunPhase::Ended(RunOutcome::RunError)
        );
        assert!(
            window
                .find("run-outcome-badge")
                .label()
                .unwrap_or("")
                .starts_with("Run error")
        );
        assert!(
            window
                .find("run-toolbar-detail")
                .label()
                .unwrap_or("")
                .contains("follow thread failed to save record")
        );
        assert_eq!(window.find("tb-run").label(), Some("Run"));
        assert!(!shell.read(cx).runner().expect("runner").is_polling());
    });
}

#[gpui_kit::test]
fn shortcuts_work_at_startup_without_test_focusing_anything(cx: &mut TestAppContext) {
    let env = LiveEnv::new("startup-focus");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, vcx) = open_window(cx, env.config(env.mission_a.clone(), launcher.clone()));

    // Do NOT call .focus(...) anywhere in this test; press Cmd+R directly.
    press_key(vcx, "cmd-r");
    pump_until(vcx, &shell, |view| {
        view.run_status().phase == RunPhase::Ended(RunOutcome::Completed)
    });
    assert_eq!(launcher.launches(), 1);
}

#[gpui_kit::test]
fn resolved_mission_with_failed_session_does_not_say_opened(cx: &mut TestAppContext) {
    let env = LiveEnv::new("session-fail");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, vcx) = open_window(cx, env.config(env.mission_a.clone(), launcher.clone()));

    let epoch = vcx.update(|_, cx| shell.read(cx).runner().expect("runner").generation);
    vcx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.apply_open_outcome(
                epoch,
                OpenOutcome {
                    stopped_record: None,
                    audit: None,
                    engine: None,
                    install: None,
                    mission: Ok(ResolvedMission {
                        workspace: env.mission_b.parent().expect("parent").to_path_buf(),
                        relative_path: "Beta.script".to_owned(),
                        display_name: "Beta.script".to_owned(),
                    }),
                    session: Some(Err("Could not open workspace: too broad.".to_owned())),
                },
                cx,
            );
        });
    });
    settle(vcx);

    vcx.update(|window, cx| {
        let view = shell.read(cx);
        assert_eq!(view.mission_name(), None);
        assert!(
            !view.runner_message().unwrap_or("").starts_with("Opened"),
            "got: {:?}",
            view.runner_message()
        );
        assert_eq!(
            window.find("toolbar-mission-name").label(),
            Some("No mission open")
        );
        assert!(
            window
                .find("tb-run")
                .label()
                .unwrap_or("")
                .contains("(disabled)")
        );
        assert!(
            window
                .find("run-toolbar-detail")
                .label()
                .unwrap_or("")
                .contains("too broad")
        );
    });
}

#[gpui_kit::test]
fn open_run_and_stop_do_nothing_while_provider_settings_overlay_is_open(cx: &mut TestAppContext) {
    let env = LiveEnv::new("overlay-blocks");
    let launcher = ScriptedLauncher::new(FakePlan::StayRunningUntilStop);
    let (shell, vcx) = open_window(cx, env.config(env.mission_a.clone(), launcher.clone()));

    vcx.update(|window, cx| {
        shell.update(cx, |this, cx| this.open_provider_settings(window, cx));
    });
    settle(vcx);

    // Run and Open must do nothing while settings overlay is open.
    press_key(vcx, "cmd-r");
    let mission_b = env.mission_b.clone();
    vcx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.start_run(cx);
            this.open_mission(mission_b, cx);
        });
    });
    settle(vcx);
    assert_eq!(launcher.launches(), 0);
    assert_eq!(
        vcx.update(|_, cx| shell.read(cx).mission_name().map(str::to_owned)),
        Some("Alpha.script".to_owned())
    );

    // Close settings, start a run, re-open settings, verify Stop and Open do nothing.
    vcx.update(|window, cx| {
        shell.update(cx, |this, cx| this.close_provider_settings(window, cx));
    });
    settle(vcx);
    start_via_click(vcx);
    pump_until(vcx, &shell, |view| {
        view.run_status().phase == RunPhase::Running
    });

    vcx.update(|window, cx| {
        shell.update(cx, |this, cx| this.open_provider_settings(window, cx));
    });
    settle(vcx);
    let mission_b2 = env.mission_b.clone();
    vcx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.stop_run(cx);
            this.open_mission(mission_b2, cx);
        });
    });
    settle(vcx);
    assert_eq!(launcher.stops(), 0);
    assert_eq!(
        vcx.update(|_, cx| shell.read(cx).run_status().phase),
        RunPhase::Running
    );
}

#[gpui_kit::test]
fn open_run_and_stop_do_nothing_while_window_is_closing(cx: &mut TestAppContext) {
    let env = LiveEnv::new("closing-blocks");
    let launcher = ScriptedLauncher::new(FakePlan::StayRunningUntilStop);
    let (shell, vcx) = open_window(cx, env.config(env.mission_a.clone(), launcher.clone()));

    start_via_click(vcx);
    pump_until(vcx, &shell, |view| {
        view.run_status().phase == RunPhase::Running
    });

    let allow = vcx.update(|window, cx| {
        shell.update(cx, |this, cx| this.handle_window_should_close(window, cx))
    });
    assert!(!allow);

    let mission_b = env.mission_b.clone();
    vcx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.open_mission(mission_b, cx);
            this.start_run(cx);
            this.stop_run(cx);
        });
    });
    assert_eq!(launcher.launches(), 1);
    assert_eq!(
        vcx.update(|_, cx| shell.read(cx).mission_name().map(str::to_owned)),
        Some("Alpha.script".to_owned())
    );
}

#[gpui_kit::test]
fn ended_record_without_outcome_shows_reason_as_error_in_messages_panel(cx: &mut TestAppContext) {
    let env = LiveEnv::new("no-outcome-error");
    let launcher = ScriptedLauncher::new(FakePlan::StayRunningUntilStop);
    let (shell, vcx) = open_window(cx, env.config(env.mission_a.clone(), launcher.clone()));

    start_via_click(vcx);
    pump_until(vcx, &shell, |view| {
        view.run_status().phase == RunPhase::Running
    });
    let (epoch, live_id) = vcx.update(|_, cx| {
        let runner = shell.read(cx).runner().expect("runner");
        (
            runner.generation,
            runner.active_run.as_ref().expect("active").id.clone(),
        )
    });
    let ended_no_outcome = make_record(
        &live_id,
        "ended",
        None,
        Some("Host terminated unexpectedly"),
    );

    vcx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            let _ = this.apply_poll_outcome(
                epoch,
                &live_id,
                Ok(PollOutcome {
                    record: ended_no_outcome,
                    live: false,
                    follow_error: None,
                    log: Ok(RunMessages::default()),
                }),
                cx,
            );
        });
    });
    settle(vcx);

    vcx.update(|window, cx| {
        assert_eq!(
            shell.read(cx).run_status().phase,
            RunPhase::Ended(RunOutcome::RunError)
        );
        let counts = shell.read(cx).message_list().read(cx).total_counts();
        assert_eq!(counts.errors, 1);
        // "Run started." and "Run finished" frame the run.
        assert_eq!(counts.info, 2);
        let msg = window.find("message-row-1");
        assert!(msg.label().unwrap_or("").starts_with(&format!(
            "{}: Host terminated unexpectedly",
            MessageLevel::Error.label()
        )));
    });
}
