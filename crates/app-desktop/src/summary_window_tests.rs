//! Window tests for the command summary panel: what it shows before any run has finished, what it
//! shows for a finished run, and that selecting another command moves the panel while it is open.

use std::{
    fs,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use ui::components::CommandSummaryState;

use crate::{
    run_test_support::{
        FakePlan, LiveEnv, ScriptedLauncher, open_window, pump_until, settle, start_via_click,
    },
    shell::MainWindow,
    summary_ops::{NO_RUN, STILL_RUNNING},
};

const MISSION: &str = "Create Spacecraft Sat;\nCreate Propagator Prop;\nBeginMissionSequence;\nPropagate P1(Sat) {Sat.ElapsedSecs = 60};\nPropagate P2(Sat) {Sat.ElapsedSecs = 120};\n";

fn open<'a>(
    cx: &'a mut TestAppContext,
    env: &LiveEnv,
    plan: FakePlan,
) -> (Entity<MainWindow>, &'a mut VisualTestContext) {
    fs::write(&env.mission_a, MISSION).expect("mission");
    let launcher = ScriptedLauncher::new(plan);
    open_window(cx, env.config(env.mission_a.clone(), Arc::clone(&launcher)))
}

fn wait(cx: &mut VisualTestContext, mut check: impl FnMut(&mut VisualTestContext) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        settle(cx);
        if check(cx) {
            return;
        }
        assert!(Instant::now() < deadline, "summary window timed out");
        cx.executor().advance_clock(Duration::from_millis(60));
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The mission is listed and no open is still running. A second open replaces the session, and
/// dropping the old session closes the host that kept the run's summary.
fn ready(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) {
    wait(cx, |cx| {
        cx.update(|_, cx| {
            let view = shell.read(cx);
            view.mission_book.listing.commands.len() == 2
                && view
                    .runner
                    .as_ref()
                    .is_some_and(|runner| runner.op_task.is_none())
        })
    });
}

/// Runs the mission and waits until the run has ended.
fn run_to_end(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) {
    start_via_click(cx);
    pump_until(cx, shell, |view| {
        view.runner
            .as_ref()
            .is_some_and(|runner| !runner.is_run_live() && !runner.message_runs.is_empty())
    });
}

fn open_summary(cx: &mut VisualTestContext, shell: &Entity<MainWindow>, path: Vec<usize>) {
    cx.update(|window, cx| shell.update(cx, |this, cx| this.summary_open(Some(path), window, cx)));
}

fn select_summary(cx: &mut VisualTestContext, shell: &Entity<MainWindow>, path: Vec<usize>) {
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.summary_select(Some(path), window, cx))
    });
}

fn view_state(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> CommandSummaryState {
    cx.update(|_, cx| {
        shell
            .read(cx)
            .mission_book
            .summary
            .view
            .read(cx)
            .state()
            .clone()
    })
}

fn is_open(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> bool {
    cx.update(|_, cx| shell.read(cx).mission_book.summary.open)
}

#[gpui_kit::test]
fn no_run_says_so_and_selecting_another_command_keeps_the_panel(cx: &mut TestAppContext) {
    let env = LiveEnv::new("summary-no-run");
    let (shell, cx) = open(cx, &env, FakePlan::Complete);
    ready(cx, &shell);
    open_summary(cx, &shell, vec![0]);
    assert!(is_open(cx, &shell));
    wait(cx, |cx| {
        view_state(cx, &shell) == CommandSummaryState::Error(NO_RUN.to_string())
    });
    select_summary(cx, &shell, vec![1]);
    wait(cx, |cx| {
        view_state(cx, &shell) == CommandSummaryState::Error(NO_RUN.to_string())
    });
    assert!(is_open(cx, &shell));
}

#[gpui_kit::test]
fn a_finished_run_shows_the_summary_of_each_selected_command(cx: &mut TestAppContext) {
    let env = LiveEnv::new("summary-run");
    let (shell, cx) = open(cx, &env, FakePlan::Summarized);
    ready(cx, &shell);
    run_to_end(cx, &shell);
    open_summary(cx, &shell, vec![0]);
    wait(cx, |cx| {
        view_state(cx, &shell)
            == CommandSummaryState::Filled("Sat.EarthMJ2000Eq.X = 6000 km".to_string())
    });
    select_summary(cx, &shell, vec![1]);
    wait(cx, |cx| {
        view_state(cx, &shell)
            == CommandSummaryState::Filled("Sat.EarthMJ2000Eq.X = 6100 km".to_string())
    });
}

#[gpui_kit::test]
fn open_panel_follows_the_next_run_without_a_click(cx: &mut TestAppContext) {
    let env = LiveEnv::new("summary-next-run");
    fs::write(&env.mission_a, MISSION).expect("mission");
    let launcher = ScriptedLauncher::new(FakePlan::Summarized);
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), Arc::clone(&launcher)));
    ready(cx, &shell);
    run_to_end(cx, &shell);
    open_summary(cx, &shell, vec![0]);
    wait(cx, |cx| {
        view_state(cx, &shell)
            == CommandSummaryState::Filled("Sat.EarthMJ2000Eq.X = 6000 km".to_string())
    });
    launcher.set_plan(FakePlan::SummarizedSecond);
    run_to_end(cx, &shell);
    wait(cx, |cx| {
        view_state(cx, &shell)
            == CommandSummaryState::Filled("Sat.EarthMJ2000Eq.X = 7000 km".to_string())
    });
}

#[gpui_kit::test]
fn open_panel_shows_a_live_followed_run(cx: &mut TestAppContext) {
    let env = LiveEnv::new("summary-live-run");
    fs::write(&env.mission_a, MISSION).expect("mission");
    let launcher = ScriptedLauncher::new(FakePlan::Summarized);
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), Arc::clone(&launcher)));
    ready(cx, &shell);
    run_to_end(cx, &shell);
    open_summary(cx, &shell, vec![0]);
    wait(cx, |cx| {
        matches!(view_state(cx, &shell), CommandSummaryState::Filled(_))
    });
    launcher.set_plan(FakePlan::StayRunningUntilStop);
    start_via_click(cx);
    pump_until(cx, &shell, |view| {
        view.runner
            .as_ref()
            .is_some_and(|runner| runner.is_run_live())
    });
    wait(cx, |cx| {
        view_state(cx, &shell) == CommandSummaryState::Error(STILL_RUNNING.to_string())
    });
}

#[gpui_kit::test]
fn mission_switch_clears_the_open_summary_and_selection(cx: &mut TestAppContext) {
    let env = LiveEnv::new("summary-switch");
    let (shell, cx) = open(cx, &env, FakePlan::Summarized);
    ready(cx, &shell);
    run_to_end(cx, &shell);
    open_summary(cx, &shell, vec![0]);
    wait(cx, |cx| {
        matches!(view_state(cx, &shell), CommandSummaryState::Filled(_))
    });
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.request_open_mission(env.mission_b.clone(), window, cx)
        });
    });
    wait(cx, |cx| {
        view_state(cx, &shell) == CommandSummaryState::Empty
            && cx.update(|_, cx| shell.read(cx).mission_book.summary.selected.is_none())
    });
    assert!(is_open(cx, &shell));
}

#[gpui_kit::test]
fn closing_the_panel_hides_it(cx: &mut TestAppContext) {
    let env = LiveEnv::new("summary-close");
    let (shell, cx) = open(cx, &env, FakePlan::Complete);
    ready(cx, &shell);
    open_summary(cx, &shell, vec![0]);
    cx.update(|_, cx| shell.update(cx, |this, _| this.summary_close()));
    settle(cx);
    assert!(!is_open(cx, &shell));
}
