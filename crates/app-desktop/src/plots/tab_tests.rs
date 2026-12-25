//! Window tests for the plot tabs: one tab per plot, the side by side tab, closing a tile,
//! and an earlier run shown in place of the open one.

use std::fs;

use app_core::run_plots::PlotSummary;
use gpui_kit::{Entity, TestAppContext, VisualTestContext, test::TestWindowExt as _};
use ui::components::RunOutcome;

use crate::documents::DocKind;
use crate::run_test_support::{FakePlan, LiveEnv, ScriptedLauncher, open_window, settle};
use crate::shell::MainWindow;
use crate::shell_documents::PLOT_KEY;
use crate::view_window_tests::{ramp_points, ramp_summary};

fn open<'a>(
    cx: &'a mut TestAppContext,
    env: &LiveEnv,
) -> (Entity<MainWindow>, &'a mut VisualTestContext) {
    fs::write(&env.mission_a, "BeginMissionSequence;\n").expect("write mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    open_window(cx, env.config(env.mission_a.clone(), launcher))
}

fn second_summary() -> PlotSummary {
    PlotSummary {
        id: 2,
        name: "Slope".to_owned(),
        ..ramp_summary()
    }
}

fn feed(shell: &Entity<MainWindow>, cx: &mut VisualTestContext, summary: PlotSummary) {
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.plot_workspace().update(cx, |plots, cx| {
                plots.inject_batch_for_test(summary, ramp_points(), cx);
            });
        });
    });
    settle(cx);
}

fn plot_keys(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) -> Vec<String> {
    cx.update(|_, cx| {
        let tabs = shell.read(cx).documents.tabs();
        tabs.iter()
            .filter(|tab| tab.kind == DocKind::Plot)
            .map(|tab| tab.key.clone())
            .collect()
    })
}

fn shows(cx: &mut VisualTestContext, id: &'static str) -> bool {
    cx.update(|window, _| window.try_find(id).is_some())
}

#[gpui_kit::test]
fn each_plot_has_a_tab_and_side_by_side_shows_them_together(cx: &mut TestAppContext) {
    let env = LiveEnv::new("plot-tabs-each");
    let (shell, cx) = open(cx, &env);
    feed(&shell, cx, ramp_summary());
    feed(&shell, cx, second_summary());
    assert_eq!(plot_keys(&shell, cx), ["Ramp", "Slope"]);

    cx.update(|_, cx| shell.update(cx, |this, cx| this.show_plot_tab("Slope", cx)));
    settle(cx);
    assert!(shows(cx, "xy-plot"), "one plot fills its tab");
    assert!(!shows(cx, "view-area"));

    cx.update(|window, cx| window.click("plots-side-by-side", cx));
    settle(cx);
    assert!(shows(cx, "view-area"), "every plot is side by side");
    assert_eq!(plot_keys(&shell, cx), ["Ramp", "Slope", PLOT_KEY]);
}

#[gpui_kit::test]
fn closing_a_tile_closes_the_tab_of_that_plot(cx: &mut TestAppContext) {
    let env = LiveEnv::new("plot-tabs-tile");
    let (shell, cx) = open(cx, &env);
    feed(&shell, cx, ramp_summary());
    feed(&shell, cx, second_summary());
    cx.update(|_, cx| shell.update(cx, |this, cx| this.show_plot_tab(PLOT_KEY, cx)));
    settle(cx);

    cx.update(|window, cx| window.click("view-area-close-0", cx));
    settle(cx);
    assert_eq!(plot_keys(&shell, cx), ["Slope", PLOT_KEY]);
}

#[gpui_kit::test]
fn an_earlier_run_is_shown_without_replacing_the_open_runs_plots(cx: &mut TestAppContext) {
    let env = LiveEnv::new("plot-tabs-past");
    let (shell, cx) = open(cx, &env);
    feed(&shell, cx, ramp_summary());

    cx.update(|_, cx| {
        shell.update(cx, |this, cx| this.open_run_plot("no-such-run", "Ramp", cx));
    });
    settle(cx);
    cx.update(|_, cx| {
        let plots = shell.read(cx).plot_workspace().read(cx);
        assert_eq!(plots.plot_names(), ["Ramp"], "the open run keeps its plots");
        assert!(plots.past().is_some());
    });
    assert!(shows(cx, "plot-empty"), "the earlier run has no data");

    cx.update(|_, cx| {
        let plots = shell.read(cx).plot_workspace().clone();
        plots.update(cx, |plots, cx| plots.show_current(cx));
    });
    settle(cx);
    assert!(shows(cx, "xy-plot"), "the open run's plot is back");
}

#[test]
fn a_run_that_succeeded_is_not_blamed_for_a_plot_with_no_data() {
    let text = super::pane::no_data_text(Some(RunOutcome::Completed));
    assert_eq!(
        text,
        "It sent no data for this plot. Run the mission again."
    );
    let text = super::pane::no_data_text(Some(RunOutcome::LoadError));
    assert_eq!(text, "It ended as load error. Fix the cause and run again.");
}
