//! The buttons under the empty views run their step in a 960x640 window.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::{
    Entity, Modifiers, TestAppContext, VisualTestContext, px, size, test::TestWindowExt as _,
};

use crate::app_menu_tests::open_plain;
use crate::panels::work_area::WorkTab;
use crate::run_test_support::{FakePlan, LiveEnv, ScriptedLauncher, open_window, settle};
use crate::shell::MainWindow;

/// Opens a window on a mission, then makes it the smallest size the app must work in.
fn open_small<'a>(
    cx: &'a mut TestAppContext,
    env: &LiveEnv,
    launcher: Arc<ScriptedLauncher>,
) -> (Entity<MainWindow>, &'a mut VisualTestContext) {
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), launcher));
    cx.simulate_resize(size(px(960.0), px(640.0)));
    settle(cx);
    (shell, cx)
}

fn click(cx: &mut VisualTestContext, id: &'static str) {
    let at = cx.update(|window, _| window.find(id).bounds().center());
    cx.simulate_click(at, Modifiers::none());
    settle(cx);
}

/// Pumps frames until one run has started, or fails after five seconds.
fn wait_for_one_run(cx: &mut VisualTestContext, launcher: &ScriptedLauncher) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while launcher.launches() == 0 {
        assert!(Instant::now() < deadline, "no run started");
        settle(cx);
        cx.executor().advance_clock(Duration::from_millis(60));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(launcher.launches(), 1);
}

fn run_from_empty_view(cx: &mut TestAppContext, label: &str, tab: WorkTab, button: &'static str) {
    let env = LiveEnv::new(label);
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_small(cx, &env, launcher.clone());
    cx.update(|_, cx| shell.update(cx, |this, cx| this.set_active_tab(tab, cx)));
    settle(cx);

    click(cx, button);

    wait_for_one_run(cx, &launcher);
}

#[gpui_kit::test]
fn the_empty_report_runs_the_mission(cx: &mut TestAppContext) {
    run_from_empty_view(cx, "empty-report", WorkTab::Report, "work-area-run");
}

#[gpui_kit::test]
fn the_empty_plot_runs_the_mission(cx: &mut TestAppContext) {
    run_from_empty_view(cx, "empty-plot", WorkTab::Plot, "plot-run");
}

fn notice(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> Option<String> {
    cx.update(|_, cx| shell.read(cx).notice().map(str::to_owned))
}

#[gpui_kit::test]
fn with_no_mission_the_script_tab_offers_to_open_or_start_one(cx: &mut TestAppContext) {
    let (shell, cx) = open_plain(cx);
    cx.simulate_resize(size(px(960.0), px(640.0)));
    settle(cx);

    // With no engine set up each step says why it cannot run, which shows the button reached it.
    click(cx, "empty-new-mission");
    assert_eq!(
        notice(cx, &shell).as_deref(),
        Some("New mission is not available yet.")
    );

    click(cx, "empty-open-mission");
    assert_eq!(
        notice(cx, &shell).as_deref(),
        Some("Open mission is not available yet.")
    );
}
