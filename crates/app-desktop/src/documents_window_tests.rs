//! Headless window tests for the work area's document tabs: one tab row below 1600 px, two
//! groups from 1600 px, resource preview tabs, renames and removals, and the close rules.

use std::fs;
use std::time::{Duration, Instant};

use gpui_kit::{
    Bounds, Entity, Pixels, TestAppContext, VisualTestContext, px, size,
    test::{TestQueryExt as _, TestWindowExt as _},
};

use crate::documents::DocKind;
use crate::panels::work_area::WorkTab;
use crate::resource_ops::WriteOp;
use crate::run_test_support::{FakePlan, LiveEnv, ScriptedLauncher, open_window, settle};
use crate::shell::MainWindow;
use crate::shell_documents::{MISSION_KEY, PLOT_KEY};
use crate::view_window_tests::{ramp_points, ramp_summary};

const ONE: &str = "Create Spacecraft Sat;\nBeginMissionSequence;\n";
const TWO: &str = "Create Spacecraft Sat;\nCreate Spacecraft Other;\nBeginMissionSequence;\n";
const HELPER_TEXT: &str = "print('edited')\n";

/// True when the tab labelled `label` sits inside `row`, to within a pixel: an underlined tab is
/// one pixel taller than its row. The label may also name a toolbar item, so every match is checked.
fn tab_in_row(window: &gpui_kit::Window, label: &str, row: Bounds<Pixels>) -> bool {
    const SLACK: f32 = 1.0;
    window.find_all_by_label(label).iter().any(|element| {
        let tab = element.bounds();
        f32::from(tab.origin.x) >= f32::from(row.origin.x) - SLACK
            && f32::from(tab.origin.y) >= f32::from(row.origin.y) - SLACK
            && f32::from(tab.right()) <= f32::from(row.right()) + SLACK
            && f32::from(tab.bottom()) <= f32::from(row.bottom()) + SLACK
    })
}

/// Opens a window on a mission whose text is `text`.
fn open_mission<'a>(
    cx: &'a mut TestAppContext,
    env: &LiveEnv,
    text: &str,
) -> (Entity<MainWindow>, &'a mut VisualTestContext) {
    fs::write(&env.mission_a, text).expect("write mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    open_window(cx, env.config(env.mission_a.clone(), launcher))
}

/// Pumps frames until `check` is true, or fails after five seconds.
fn wait_until(cx: &mut VisualTestContext, mut check: impl FnMut(&mut VisualTestContext) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        settle(cx);
        if check(cx) {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for the tabs");
        cx.executor().advance_clock(Duration::from_millis(60));
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The open tabs, in order, as (kind, key).
fn tab_keys(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> Vec<(DocKind, String)> {
    cx.update(|_, cx| {
        shell
            .read(cx)
            .documents
            .tabs()
            .iter()
            .map(|tab| (tab.kind, tab.key.clone()))
            .collect()
    })
}

/// The keys of the open resource tabs, in order.
fn resource_keys(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> Vec<String> {
    tab_keys(cx, shell)
        .into_iter()
        .filter(|(kind, _)| *kind == DocKind::Resource)
        .map(|(_, key)| key)
        .collect()
}

/// The key of the focused tab.
fn focused_key(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> Option<String> {
    cx.update(|_, cx| {
        shell
            .read(cx)
            .documents
            .focused()
            .map(|tab| tab.key.clone())
    })
}

/// The resource the property panel shows.
fn panel_resource(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> String {
    cx.update(|_, cx| {
        shell
            .read(cx)
            .resource_book
            .panel
            .read(cx)
            .form()
            .resource()
            .to_owned()
    })
}

/// The mission's script file name, as its tab shows it.
fn mission_label(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> String {
    cx.update(|_, cx| {
        shell
            .read(cx)
            .mission_pane
            .read(cx)
            .open_path()
            .unwrap_or("No mission")
            .to_owned()
    })
}

fn select_in_tree(cx: &mut VisualTestContext, shell: &Entity<MainWindow>, name: &str) {
    cx.update(|_, cx| {
        let tree = shell.read(cx).resource_book.tree.clone();
        tree.update(cx, |tree, cx| tree.select(name, cx));
    });
}

#[gpui_kit::test]
fn at_960_one_tab_row_holds_the_mission_script(cx: &mut TestAppContext) {
    let env = LiveEnv::new("doc-tabs-narrow");
    let (shell, cx) = open_mission(cx, &env, ONE);
    cx.simulate_resize(size(px(960.0), px(640.0)));
    settle(cx);
    let label = mission_label(cx, &shell);

    cx.update(|window, _| {
        assert!(
            window.try_find("doc-tabs-left").is_none(),
            "one row, not two"
        );
        assert!(
            window.try_find("doc-tabs-right").is_none(),
            "one row, not two"
        );
        assert!(
            window.try_find("script-file-tabs").is_none(),
            "no second row"
        );
        let row = window.find("doc-tabs").bounds();
        assert!(
            tab_in_row(window, &label, row),
            "the mission's script tab sits in the one row"
        );
    });
}

#[gpui_kit::test]
fn a_tab_that_gets_the_focus_is_scrolled_into_the_row(cx: &mut TestAppContext) {
    let env = LiveEnv::new("doc-tabs-overflow");
    let (shell, cx) = open_mission(cx, &env, ONE);
    cx.simulate_resize(size(px(960.0), px(640.0)));
    settle(cx);
    let names: Vec<String> = (1..=12).map(|n| format!("LongPlotName{n:02}")).collect();
    for name in &names {
        cx.update(|_, cx| {
            shell.update(cx, |this, cx| {
                this.documents.open(DocKind::Plot, name, name);
                cx.notify();
            });
        });
        settle(cx);
    }
    let last = names.last().expect("a name");
    wait_until(cx, |cx| {
        cx.update(|window, _| tab_in_row(window, last, window.find("doc-tabs").bounds()))
    });
}

#[gpui_kit::test]
fn at_1600_the_two_groups_show_side_by_side(cx: &mut TestAppContext) {
    let env = LiveEnv::new("doc-tabs-wide");
    let (shell, cx) = open_mission(cx, &env, ONE);
    cx.simulate_resize(size(px(1600.0), px(900.0)));
    cx.update(|_, cx| shell.update(cx, |this, cx| this.set_active_tab(WorkTab::Plot, cx)));
    settle(cx);
    let label = mission_label(cx, &shell);

    cx.update(|window, _| {
        assert!(window.try_find("doc-tabs").is_none(), "two rows, not one");
        let left = window.find("doc-tabs-left").bounds();
        let right = window.find("doc-tabs-right").bounds();
        assert!(
            f32::from(right.origin.x) >= f32::from(left.right()) - 1.0,
            "the right group starts where the left group ends"
        );
        assert!(
            (f32::from(right.origin.y) - f32::from(left.origin.y)).abs() < 1.0,
            "both groups start on one line"
        );
        assert!(
            tab_in_row(window, &label, left),
            "the script tab is on the left"
        );
        assert!(
            tab_in_row(window, "Plot", right),
            "the plot tab is on the right"
        );
    });
}

#[gpui_kit::test]
fn a_resource_click_shows_a_preview_and_the_next_selection_replaces_it(cx: &mut TestAppContext) {
    let env = LiveEnv::new("doc-tabs-preview");
    let (shell, cx) = open_mission(cx, &env, TWO);
    wait_until(cx, |cx| {
        cx.update(|_, cx| shell.read(cx).resource_book.records.len() == 2)
    });

    select_in_tree(cx, &shell, "Sat");
    wait_until(cx, |cx| panel_resource(cx, &shell) == "Sat");
    assert_eq!(
        resource_keys(cx, &shell),
        ["Sat"],
        "one preview tab for Sat"
    );
    assert_eq!(focused_key(cx, &shell).as_deref(), Some("Sat"));

    select_in_tree(cx, &shell, "Other");
    wait_until(cx, |cx| panel_resource(cx, &shell) == "Other");
    assert_eq!(
        resource_keys(cx, &shell),
        ["Other"],
        "the preview was replaced"
    );

    // A double click keeps the tab, so the next preview does not replace it.
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.doc_clicked(DocKind::Resource, "Other", 2, cx)
        })
    });
    select_in_tree(cx, &shell, "Sat");
    wait_until(cx, |cx| panel_resource(cx, &shell) == "Sat");
    assert_eq!(
        resource_keys(cx, &shell),
        ["Other", "Sat"],
        "the kept tab stays and Sat opens as a preview"
    );

    // A click on a resource tab selects its resource in the tree.
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.doc_clicked(DocKind::Resource, "Other", 1, cx)
        })
    });
    wait_until(cx, |cx| panel_resource(cx, &shell) == "Other");
    assert_eq!(focused_key(cx, &shell).as_deref(), Some("Other"));
}

#[gpui_kit::test]
fn a_renamed_resource_keeps_its_tab_and_a_removed_one_loses_it(cx: &mut TestAppContext) {
    let env = LiveEnv::new("doc-tabs-rename");
    let (shell, cx) = open_mission(cx, &env, TWO);
    wait_until(cx, |cx| {
        cx.update(|_, cx| shell.read(cx).resource_book.records.len() == 2)
    });
    select_in_tree(cx, &shell, "Sat");
    wait_until(cx, |cx| panel_resource(cx, &shell) == "Sat");

    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.sync_resource_tabs(&[WriteOp::Rename {
                name: "Sat".to_owned(),
                new_name: "Sat2".to_owned(),
            }]);
            cx.notify();
        })
    });
    assert_eq!(
        resource_keys(cx, &shell),
        ["Sat2"],
        "the tab follows the rename"
    );

    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.sync_resource_tabs(&[WriteOp::Remove {
                name: "Sat2".to_owned(),
            }]);
            cx.notify();
        })
    });
    assert!(
        resource_keys(cx, &shell).is_empty(),
        "the removed tab is gone"
    );
}

#[gpui_kit::test]
fn closing_a_dirty_file_tab_asks_first_and_cancel_keeps_it(cx: &mut TestAppContext) {
    let env = LiveEnv::new("doc-tabs-dirty");
    let folder = env
        .mission_a
        .parent()
        .expect("mission folder")
        .to_path_buf();
    fs::write(folder.join("helper.py"), "print('one')\n").expect("write helper");
    let (shell, cx) = open_mission(cx, &env, ONE);
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.open_listed_file("helper.py".to_owned(), window, cx)
        });
    });
    settle(cx);
    let key = cx.update(|_, cx| {
        shell
            .read(cx)
            .documents
            .tabs()
            .iter()
            .find(|tab| tab.kind == DocKind::Script && tab.key != MISSION_KEY)
            .map(|tab| tab.key.clone())
            .expect("the file has a tab")
    });
    let pane = cx.update(|_, cx| shell.read(cx).script_pane.clone());
    cx.update(|window, cx| {
        let editor = pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.set_text(HELPER_TEXT, window, cx));
    });
    settle(cx);

    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.close_doc(DocKind::Script, &key, window, cx)
        });
    });
    settle(cx);
    assert!(
        cx.has_pending_prompt(),
        "the window asks before it closes the tab"
    );
    cx.simulate_prompt_answer("Cancel");
    settle(cx);
    assert!(
        tab_keys(cx, &shell).iter().any(|(_, open)| *open == key),
        "Cancel keeps the tab open"
    );
    cx.update(|window, _| {
        assert!(
            window.try_find_by_label("helper.py *").is_some(),
            "the dirty tab keeps its mark"
        );
    });
}

#[gpui_kit::test]
fn plot_and_report_are_one_tab_each_and_closable(cx: &mut TestAppContext) {
    let env = LiveEnv::new("doc-tabs-plot-report");
    let (shell, cx) = open_mission(cx, &env, ONE);
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.set_active_tab(WorkTab::Plot, cx);
            this.set_active_tab(WorkTab::Plot, cx);
            this.set_active_tab(WorkTab::Report, cx);
        })
    });
    settle(cx);
    let kinds: Vec<DocKind> = tab_keys(cx, &shell)
        .into_iter()
        .map(|(kind, _)| kind)
        .collect();
    assert_eq!(kinds, [DocKind::Script, DocKind::Plot, DocKind::Report]);
    assert_eq!(focused_key(cx, &shell).as_deref(), Some("report"));

    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.close_doc(DocKind::Plot, PLOT_KEY, window, cx)
        });
    });
    settle(cx);
    let kinds: Vec<DocKind> = tab_keys(cx, &shell)
        .into_iter()
        .map(|(kind, _)| kind)
        .collect();
    assert_eq!(kinds, [DocKind::Script, DocKind::Report]);
    assert_eq!(
        cx.update(|_, cx| shell.read(cx).documents.tabs()[0].key.clone()),
        MISSION_KEY
    );
}

#[gpui_kit::test]
fn the_tab_shortcut_to_a_resource_tab_shows_its_form(cx: &mut TestAppContext) {
    let env = LiveEnv::new("doc-tabs-step");
    let (shell, cx) = open_mission(cx, &env, TWO);
    wait_until(cx, |cx| {
        cx.update(|_, cx| shell.read(cx).resource_book.records.len() == 2)
    });
    select_in_tree(cx, &shell, "Sat");
    wait_until(cx, |cx| panel_resource(cx, &shell) == "Sat");
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.doc_clicked(DocKind::Resource, "Sat", 2, cx)
        })
    });
    select_in_tree(cx, &shell, "Other");
    wait_until(cx, |cx| panel_resource(cx, &shell) == "Other");

    cx.update(|_, cx| shell.update(cx, |this, cx| this.step_doc(false, cx)));
    wait_until(cx, |cx| panel_resource(cx, &shell) == "Sat");
    assert_eq!(focused_key(cx, &shell).as_deref(), Some("Sat"));
}

fn feed_a_plot(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.plot_workspace().update(cx, |plots, cx| {
                plots.inject_batch_for_test(ramp_summary(), ramp_points(), cx);
            });
        });
    });
    settle(cx);
}

fn plot_tabs(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) -> usize {
    cx.update(|_, cx| {
        let tabs = shell.read(cx).documents.tabs();
        tabs.iter().filter(|tab| tab.kind == DocKind::Plot).count()
    })
}

#[gpui_kit::test]
fn the_first_plot_of_a_run_adds_a_plot_tab_without_taking_the_focus(cx: &mut TestAppContext) {
    let env = LiveEnv::new("tabs-plot-offered");
    let (shell, cx) = open_mission(cx, &env, "BeginMissionSequence;\n");
    assert_eq!(plot_tabs(&shell, cx), 0);
    feed_a_plot(&shell, cx);
    assert_eq!(plot_tabs(&shell, cx), 1);
    cx.update(|_, cx| assert_eq!(shell.read(cx).active_tab(), WorkTab::Script));
}

#[gpui_kit::test]
fn a_closed_plot_tab_stays_closed_until_the_plots_are_cleared(cx: &mut TestAppContext) {
    let env = LiveEnv::new("tabs-plot-closed");
    let (shell, cx) = open_mission(cx, &env, "BeginMissionSequence;\n");
    feed_a_plot(&shell, cx);
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.close_doc(DocKind::Plot, "Ramp", window, cx)
        });
    });
    feed_a_plot(&shell, cx);
    assert_eq!(plot_tabs(&shell, cx), 0, "a closed tab came back");
    cx.update(|_, cx| shell.update(cx, |this, cx| this.clear_plots(cx)));
    settle(cx);
    feed_a_plot(&shell, cx);
    assert_eq!(plot_tabs(&shell, cx), 1, "the next run shows its plots");
}

#[gpui_kit::test]
fn a_wide_window_keeps_the_plot_view_on_the_right_with_no_plot_tab(cx: &mut TestAppContext) {
    let env = LiveEnv::new("tabs-wide-plot");
    let (_shell, cx) = open_mission(cx, &env, "BeginMissionSequence;\n");
    cx.simulate_resize(size(px(1680.0), px(900.0)));
    settle(cx);
    cx.update(|window, _| {
        assert!(window.try_find("doc-body-plot").is_some());
    });
}

#[gpui_kit::test]
fn cmd_w_closes_the_focused_tab(cx: &mut TestAppContext) {
    let env = LiveEnv::new("tabs-cmd-w");
    let (shell, cx) = open_mission(cx, &env, "BeginMissionSequence;\n");
    feed_a_plot(&shell, cx);
    cx.update(|_, cx| shell.update(cx, |this, cx| this.set_active_tab(WorkTab::Plot, cx)));
    cx.update(|window, cx| {
        let work = shell.read(cx).work_focus().clone();
        work.focus(window, cx);
    });
    settle(cx);
    cx.simulate_keystrokes("cmd-w");
    settle(cx);
    assert_eq!(plot_tabs(&shell, cx), 0, "Cmd+W did not close the tab");
}

mod closing;
