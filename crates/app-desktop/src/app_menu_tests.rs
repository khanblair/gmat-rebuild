//! Tests for the menu bar and the actions behind it: each menu item reaches its handler, and
//! Cmd+N and Settings are refused while a dialog is open. The F1 and Cmd+S tests live in
//! `app_menu_focus_tests`, which reuses the window helpers defined here.

use std::{fs, time::Duration};

use gpui_kit::{
    AppContext as _, Entity, MenuItem, TestAppContext, VisualTestContext, base::Root, px, size,
};

use crate::app_menu::menus;
use crate::run_test_support::{
    FakePlan, LiveEnv, ScriptedLauncher, open_window, press_key, settle,
};
use crate::script_pane::PaneState;
use crate::{
    actions,
    actions::{NewMission, OpenMission, OpenSettings, RunMission, ShowScriptChanges, StopRun},
    shell::MainWindow,
};
use ui::components::ScriptComment;

pub(crate) const ORIGINAL: &str = "Create Spacecraft Sat;\nBeginMissionSequence;\n";
pub(crate) const EDITED: &str = "Create Spacecraft Sat;\nSat.SMA = 7000;\nBeginMissionSequence;\n";
const NO_MISSION_NOTICE: &str = "New mission is not available yet.";
const NO_OPEN_NOTICE: &str = "Open mission is not available yet.";

pub(crate) type Shell = Entity<MainWindow>;

/// A main window with no mission, as the app starts before the engine is set up.
pub(crate) fn open_plain(cx: &mut TestAppContext) -> (Shell, &mut VisualTestContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        ui::init_theme(cx).expect("embedded theme loads");
        actions::bind_keys(cx);
        cx.set_reduce_motion(true);
    });
    let mut shell: Option<Shell> = None;
    let (_, visual_cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| MainWindow::new(window, cx));
        shell = Some(view.clone());
        Root::new(view, window, cx)
    });
    visual_cx.simulate_resize(size(px(1280.0), px(800.0)));
    settle(visual_cx);
    (shell.expect("main window created"), visual_cx)
}

/// A main window with `ORIGINAL` open as the mission, loaded and ready.
pub(crate) fn open_mission<'a>(
    cx: &'a mut TestAppContext,
    env: &LiveEnv,
) -> (Shell, &'a mut VisualTestContext) {
    fs::write(&env.mission_a, ORIGINAL).expect("write mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), launcher));
    let ready = pump_until(cx, |cx| {
        cx.update(|_, cx| shell.read(cx).script_pane.read(cx).state().clone()) == PaneState::Ready
    });
    assert!(ready, "the script pane did not load");
    (shell, cx)
}

/// Lets the app run until `done` holds, for up to about twelve seconds of test time.
pub(crate) fn pump_until(
    cx: &mut VisualTestContext,
    done: impl Fn(&mut VisualTestContext) -> bool,
) -> bool {
    for _ in 0..200 {
        settle(cx);
        if done(cx) {
            return true;
        }
        cx.executor().advance_clock(Duration::from_millis(60));
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

/// The notice line the window shows, if any.
fn notice(cx: &mut VisualTestContext, shell: &Shell) -> Option<String> {
    cx.update(|_, cx| shell.read(cx).notice().map(str::to_owned))
}

/// Whether the provider settings overlay is open.
fn settings_open(cx: &mut VisualTestContext, shell: &Shell) -> bool {
    cx.update(|_, cx| shell.read(cx).provider_settings_open())
}

#[test]
fn menu_bar_names_every_toolbar_action() {
    let bar = menus(&[]);
    let names: Vec<String> = bar
        .iter()
        .flat_map(|menu| menu.items.iter())
        .filter_map(|item| match item {
            MenuItem::Action { name, .. } => Some(name.to_string()),
            _ => None,
        })
        .collect();
    for wanted in [
        "New Mission",
        "Open...",
        "Save",
        "Close Tab",
        "Run",
        "Pause or Resume",
        "Stop",
        "Settings...",
        "GMAT Help",
    ] {
        assert!(names.iter().any(|name| name == wanted), "missing {wanted}");
    }
}

#[test]
fn edit_menu_lists_the_tree_actions_after_a_separator() {
    let bar = menus(&[]);
    let edit = bar
        .iter()
        .find(|menu| menu.name == "Edit")
        .expect("Edit menu");
    let names: Vec<String> = edit
        .items
        .iter()
        .filter_map(|item| match item {
            MenuItem::Action { name, .. } => Some(name.to_string()),
            _ => None,
        })
        .collect();
    let wanted = [
        "Add Resource",
        "Clone Resource",
        "Rename Resource",
        "Delete Resource",
        "Append Command",
        "Insert Command Before",
        "Insert Command After",
        "Rename Command",
        "Delete Command",
        "Move Command Up",
        "Move Command Down",
        "Show Command Summary",
    ];
    for name in wanted {
        assert!(names.iter().any(|item| item == name), "missing {name}");
    }
    let first = edit
        .items
        .iter()
        .position(|item| matches!(item, MenuItem::Action { name, .. } if name == "Add Resource"))
        .expect("Add Resource item");
    assert!(
        matches!(edit.items[first - 1], MenuItem::Separator),
        "the tree actions follow a separator"
    );
}

#[test]
fn open_recent_lists_each_recent_mission_with_its_folder() {
    let bar = menus(&["/Users/me/Missions/Sat.script".to_owned()]);
    let file = bar
        .iter()
        .find(|menu| menu.name == "File")
        .expect("File menu");
    let recent = file
        .items
        .iter()
        .find_map(|item| match item {
            MenuItem::Submenu(menu) if menu.name == "Open Recent" => Some(menu),
            _ => None,
        })
        .expect("Open Recent submenu");
    let labels: Vec<String> = recent
        .items
        .iter()
        .filter_map(|item| match item {
            MenuItem::Action { name, .. } => Some(name.to_string()),
            _ => None,
        })
        .collect();
    assert_eq!(labels, vec!["Sat.script (Missions)".to_owned()]);
}

#[gpui_kit::test]
fn new_mission_and_open_menu_items_reach_their_handlers(cx: &mut TestAppContext) {
    let (shell, cx) = open_plain(cx);

    cx.dispatch_action(NewMission);
    assert_eq!(notice(cx, &shell).as_deref(), Some(NO_MISSION_NOTICE));

    cx.update(|_, cx| shell.update(cx, |this, cx| this.set_notice("", cx)));
    cx.dispatch_action(OpenMission);
    assert_eq!(notice(cx, &shell).as_deref(), Some(NO_OPEN_NOTICE));
}

#[gpui_kit::test]
fn settings_menu_item_opens_settings(cx: &mut TestAppContext) {
    let (shell, cx) = open_plain(cx);
    assert!(!settings_open(cx, &shell));

    cx.dispatch_action(OpenSettings);

    assert!(settings_open(cx, &shell));
}

#[gpui_kit::test]
fn settings_key_opens_settings(cx: &mut TestAppContext) {
    let (shell, cx) = open_plain(cx);

    press_key(cx, "cmd-,");

    assert!(settings_open(cx, &shell));
}

#[gpui_kit::test]
fn new_mission_key_does_nothing_while_settings_is_open(cx: &mut TestAppContext) {
    let (shell, cx) = open_plain(cx);
    press_key(cx, "cmd-,");
    assert!(settings_open(cx, &shell));

    press_key(cx, "cmd-n");

    assert_eq!(
        notice(cx, &shell),
        None,
        "settings is open, so nothing starts"
    );
}

#[gpui_kit::test]
fn new_mission_key_starts_new_mission_when_no_dialog_is_open(cx: &mut TestAppContext) {
    // Positive control for the test above: the same key does act when nothing is open.
    let (shell, cx) = open_plain(cx);

    press_key(cx, "cmd-n");

    assert_eq!(notice(cx, &shell).as_deref(), Some(NO_MISSION_NOTICE));
}

#[gpui_kit::test]
fn stop_menu_item_reaches_the_stop_handler(cx: &mut TestAppContext) {
    // With no engine there is no run to stop. The handler answers as the Stop control does.
    let (shell, cx) = open_plain(cx);

    cx.dispatch_action(StopRun);

    assert_eq!(
        notice(cx, &shell).as_deref(),
        Some("Stop run is not available yet.")
    );
}

#[gpui_kit::test]
fn run_menu_item_starts_one_run(cx: &mut TestAppContext) {
    let env = LiveEnv::new("menu-run");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    fs::write(&env.mission_a, ORIGINAL).expect("write mission");
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), launcher.clone()));
    let ready = pump_until(cx, |cx| {
        cx.update(|_, cx| shell.read(cx).script_pane.read(cx).state().clone()) == PaneState::Ready
    });
    assert!(ready, "the script pane did not load");

    cx.dispatch_action(RunMission);
    pump_until(cx, |_| launcher.launches() == 1);

    assert_eq!(launcher.launches(), 1);
}

#[test]
fn edit_menu_lists_the_script_editor_commands_after_a_separator() {
    let bar = menus(&[]);
    let edit = bar
        .iter()
        .find(|menu| menu.name == "Edit")
        .expect("Edit menu");
    let names: Vec<String> = edit
        .items
        .iter()
        .filter_map(|item| match item {
            MenuItem::Action { name, .. } => Some(name.to_string()),
            _ => None,
        })
        .collect();
    let wanted = [
        "Find...",
        "Go to Line...",
        "Comment or Uncomment",
        "Indent",
        "Outdent",
        "Complete",
        "Next Problem",
        "Save and Sync",
        "Show Changes",
    ];
    for name in wanted {
        assert!(names.iter().any(|item| item == name), "missing {name}");
    }
    let first = edit
        .items
        .iter()
        .position(|item| matches!(item, MenuItem::Action { name, .. } if name == "Find..."))
        .expect("Find item");
    assert!(
        matches!(edit.items[first - 1], MenuItem::Separator),
        "the script commands follow a separator"
    );
}

/// Whether the shown script pane has its "Show changes" comparison open.
fn diff_open(cx: &mut VisualTestContext, shell: &Shell) -> bool {
    cx.update(|_, cx| shell.read(cx).script_pane.read(cx).diff_open())
}

#[gpui_kit::test]
fn show_changes_menu_item_opens_the_comparison_and_does_not_close_it(cx: &mut TestAppContext) {
    let env = LiveEnv::new("menu-show-changes");
    let (shell, cx) = open_mission(cx, &env);
    assert!(!diff_open(cx, &shell));

    cx.dispatch_action(ShowScriptChanges);
    settle(cx);
    assert!(diff_open(cx, &shell), "Show Changes opens the comparison");

    cx.dispatch_action(ShowScriptChanges);
    settle(cx);
    assert!(
        diff_open(cx, &shell),
        "a second Show Changes leaves it open"
    );
}

#[gpui_kit::test]
fn show_changes_menu_item_does_nothing_without_a_script(cx: &mut TestAppContext) {
    let (shell, cx) = open_plain(cx);
    cx.dispatch_action(ShowScriptChanges);
    settle(cx);
    assert!(!diff_open(cx, &shell), "no script, nothing to compare");
}

/// The text the shown script editor holds.
fn shown_script_text(cx: &mut VisualTestContext, shell: &Shell) -> String {
    cx.update(|_, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.read(cx).text(cx).to_string()
    })
}

#[gpui_kit::test]
fn script_menu_item_acts_on_the_shown_editor(cx: &mut TestAppContext) {
    let env = LiveEnv::new("menu-script-comment");
    let (shell, cx) = open_mission(cx, &env);
    let before = shown_script_text(cx, &shell);

    cx.dispatch_action(ScriptComment);
    settle(cx);

    let after = shown_script_text(cx, &shell);
    assert_ne!(after, before, "Comment changed the shown script");
    assert!(
        after.contains("%Create Spacecraft Sat;"),
        "line 1 is commented"
    );
}

#[gpui_kit::test]
fn script_menu_item_does_nothing_while_settings_is_open(cx: &mut TestAppContext) {
    let env = LiveEnv::new("menu-script-dialog");
    let (shell, cx) = open_mission(cx, &env);
    cx.dispatch_action(OpenSettings);
    assert!(settings_open(cx, &shell));
    let before = shown_script_text(cx, &shell);

    cx.dispatch_action(ScriptComment);
    settle(cx);

    assert_eq!(
        shown_script_text(cx, &shell),
        before,
        "a dialog blocks the command"
    );
}
