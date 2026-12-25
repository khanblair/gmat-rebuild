//! Window tests: the solver progress list appears in the Messages panel, follows
//! new frames, and is cleared when a new run starts.

use app_core::run_progress::RunProgress;
use gpui_kit::{TestAppContext, test::TestWindowExt as _};
use ui::components::{RunOutcome, RunPhase};

use super::tests::sample_progress;
use crate::run_test_support::{
    FakePlan, LiveEnv, ScriptedLauncher, open_window, pump_until, settle, start_via_click,
};

#[gpui_kit::test]
fn solver_frames_of_a_run_show_the_latest_iteration_and_status(cx: &mut TestAppContext) {
    let env = LiveEnv::new("progress-shown");
    let launcher = ScriptedLauncher::new(FakePlan::SolverFrames);
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), launcher.clone()));

    start_via_click(cx);
    pump_until(cx, &shell, |view| {
        view.run_status().phase == RunPhase::Ended(RunOutcome::Completed)
    });
    settle(cx);

    cx.update(|window, cx| {
        let view = shell.read(cx);
        let runner = view.runner().expect("runner");
        let progress = runner.solver_progress.as_ref().expect("progress is kept");
        assert_eq!(progress.solvers.len(), 1);
        assert_eq!(
            window.find("solver-progress").label(),
            Some("Solver progress: 1 solver")
        );
        assert_eq!(
            window.find("solver-progress-0-head-0").label(),
            Some("DC (DifferentialCorrector), iteration 3")
        );
        assert_eq!(
            window.find("solver-progress-0-status-0").label(),
            Some("Status: Converged")
        );
    });
    // The values are behind the strip's chevron.
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.panel_state.solver_details_open = true;
            cx.notify();
        });
    });
    settle(cx);
    cx.update(|window, _| {
        assert_eq!(
            window.find("solver-progress-0-variables-1").label(),
            Some("TOI.Element1 = 1")
        );
    });
    assert_eq!(launcher.launches(), 1);
}

#[gpui_kit::test]
fn a_newer_frame_updates_the_drawn_list(cx: &mut TestAppContext) {
    let env = LiveEnv::new("progress-update");
    let launcher = ScriptedLauncher::new(FakePlan::SolverFrames);
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), launcher.clone()));

    start_via_click(cx);
    pump_until(cx, &shell, |view| {
        view.run_status().phase == RunPhase::Ended(RunOutcome::Completed)
    });

    let newer: RunProgress = sample_progress("DC", 7);
    cx.update(|_, app| {
        shell.update(app, |view, cx| {
            let runner = view.runner.as_mut().expect("runner");
            assert!(runner.apply_solver_progress(newer.clone()));
            cx.notify();
        });
    });
    settle(cx);

    cx.update(|window, _| {
        assert_eq!(
            window.find("solver-progress-0-head-0").label(),
            Some("DC (DifferentialCorrector), iteration 7")
        );
    });
}

#[gpui_kit::test]
fn a_new_run_clears_the_old_solver_progress(cx: &mut TestAppContext) {
    let env = LiveEnv::new("progress-clear");
    let launcher = ScriptedLauncher::new(FakePlan::SolverFrames);
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), launcher.clone()));

    start_via_click(cx);
    pump_until(cx, &shell, |view| {
        view.run_status().phase == RunPhase::Ended(RunOutcome::Completed)
    });
    cx.update(|_, cx| {
        assert!(
            shell
                .read(cx)
                .runner()
                .expect("runner")
                .solver_progress
                .is_some()
        );
    });

    launcher.set_plan(FakePlan::Complete);
    start_via_click(cx);
    pump_until(cx, &shell, |view| {
        view.run_status().phase == RunPhase::Ended(RunOutcome::Completed)
    });
    settle(cx);

    cx.update(|_, cx| {
        assert!(
            shell
                .read(cx)
                .runner()
                .expect("runner")
                .solver_progress
                .is_none()
        );
    });
}
