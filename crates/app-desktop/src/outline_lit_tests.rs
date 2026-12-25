//! Window tests: the outline fills the row of the front document only, and a click on a command
//! brings its summary to the front.

use std::{fs, sync::Arc};

use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext, test::TestWindowExt as _};

use crate::documents::DocKind;
use crate::panels::work_area::WorkTab;
use crate::run_test_support::{
    FakePlan, LiveEnv, ScriptedLauncher, open_window, press_key, pump_until, settle,
};
use crate::shell::MainWindow;

const MISSION: &str = "Create Spacecraft Sat;\nCreate Propagator Prop;\nBeginMissionSequence;\nPropagate P1(Sat) {Sat.ElapsedSecs = 60};\nPropagate P2(Sat) {Sat.ElapsedSecs = 120};\n";

fn open<'a>(
    cx: &'a mut TestAppContext,
    env: &LiveEnv,
) -> (Entity<MainWindow>, &'a mut VisualTestContext) {
    fs::write(&env.mission_a, MISSION).expect("mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), Arc::clone(&launcher)));
    pump_until(cx, &shell, |view| {
        view.mission_book.listing.commands.len() == 2 && view.resource_book.records.len() == 2
    });
    settle(cx);
    (shell, cx)
}

/// The filled rows: the resource's name, the command's path, and whether a runs row is filled.
fn lit(
    cx: &mut VisualTestContext,
    shell: &Entity<MainWindow>,
) -> (Option<String>, Option<Vec<usize>>, bool) {
    settle(cx);
    cx.update(|_, cx| {
        let view = shell.read(cx);
        (
            view.resource_book.tree.read(cx).lit().cloned(),
            view.mission_book.tree.read(cx).lit().cloned(),
            view.output_tree.read(cx).lit().is_some(),
        )
    })
}

fn click(cx: &mut VisualTestContext, id: &'static str) {
    let center = cx.update(|window, _| window.find(id).bounds().center());
    cx.simulate_click(center, Modifiers::default());
    settle(cx);
}

fn front_kind(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> Option<DocKind> {
    cx.update(|_, cx| shell.read(cx).documents.focused().map(|tab| tab.kind))
}

#[gpui_kit::test]
fn only_the_row_of_the_front_tab_is_filled(cx: &mut TestAppContext) {
    let env = LiveEnv::new("outline-lit");
    let (shell, cx) = open(cx, &env);
    assert_eq!(
        lit(cx, &shell),
        (None, None, false),
        "the script is in front"
    );

    cx.update(|_, cx| {
        let tree = shell.read(cx).resource_book.tree.clone();
        tree.update(cx, |tree, cx| tree.select("Sat", cx));
    });
    assert_eq!(lit(cx, &shell), (Some("Sat".to_owned()), None, false));

    cx.update(|_, cx| shell.update(cx, |view, cx| view.set_active_tab(WorkTab::Script, cx)));
    assert_eq!(lit(cx, &shell), (None, None, false), "the form is behind");
    let selected = cx.update(|_, cx| {
        let tree = shell.read(cx).resource_book.tree.clone();
        tree.read(cx).selected().map(str::to_owned)
    });
    assert_eq!(
        selected.as_deref(),
        Some("Sat"),
        "the form keeps its resource"
    );

    click(cx, "mission-row-1");
    assert_eq!(front_kind(cx, &shell), Some(DocKind::Command));
    assert_eq!(lit(cx, &shell), (None, Some(vec![1]), false));

    cx.update(|_, cx| shell.update(cx, |view, cx| view.set_active_tab(WorkTab::Script, cx)));
    assert_eq!(lit(cx, &shell), (None, None, false));
}

#[gpui_kit::test]
fn a_click_on_a_command_opens_its_summary_and_its_panel(cx: &mut TestAppContext) {
    let env = LiveEnv::new("outline-summary");
    let (shell, cx) = open(cx, &env);

    click(cx, "mission-row-0");

    assert_eq!(front_kind(cx, &shell), Some(DocKind::Command));
    cx.update(|window, cx| {
        assert_eq!(shell.read(cx).mission_book.summary.selected, Some(vec![0]));
        assert!(window.try_find("command-panel").is_some());
    });

    // The arrow keys move the selection and leave the front tab alone.
    cx.update(|_, cx| shell.update(cx, |view, cx| view.set_active_tab(WorkTab::Script, cx)));
    settle(cx);
    let tree = cx.update(|_, cx| shell.read(cx).mission_book.tree.clone());
    cx.update(|window, cx| tree.read(cx).focus_handle().clone().focus(window, cx));
    press_key(cx, "down");
    settle(cx);
    assert_eq!(front_kind(cx, &shell), Some(DocKind::Script));
}
