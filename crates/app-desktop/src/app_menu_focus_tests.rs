//! Tests for F1 help and Cmd+S from the focused part: F1 opens the page of the focused tree,
//! panel or work-area tab, keeps the focus where it was, and Cmd+S saves once.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use app_core::audit::Actor;
use gpui_kit::{FocusHandle, TestAppContext, VisualTestContext};
use ui::components::{HelpView, MissionCommand, OutputTreeState, RunOutcome, RunRecord};

use crate::actions::FocusWorkArea;
use crate::app_menu_tests::{EDITED, Shell, open_mission, open_plain, pump_until};
use crate::panels::work_area::WorkTab;
use crate::run_test_support::{LiveEnv, press_key, settle};
use crate::shell::MainWindow;

/// Reads one focus handle from the window: the handle that `pick` returns.
fn focus_of(
    cx: &mut VisualTestContext,
    shell: &Shell,
    pick: impl Fn(&MainWindow, &gpui_kit::App) -> FocusHandle,
) -> FocusHandle {
    cx.update(|_, cx| pick(shell.read(cx), cx))
}

/// Moves the keyboard focus to `handle`, as a click on that part would.
fn focus_handle(cx: &mut VisualTestContext, handle: FocusHandle) {
    cx.update(|window, cx| handle.focus(window, cx));
    settle(cx);
}

/// Moves the focus to `handle`, presses F1, and returns the page the help overlay shows.
fn f1_from(cx: &mut VisualTestContext, shell: &Shell, handle: FocusHandle) -> Option<String> {
    focus_handle(cx, handle);
    press_key(cx, "f1");
    shown_page(cx, shell)
}

/// Gives the mission tree one command, so it is drawn with rows and can take focus.
fn give_mission_tree_a_command(cx: &mut VisualTestContext, shell: &Shell) {
    let tree = cx.update(|_, cx| shell.read(cx).mission_book.tree.clone());
    cx.update(|_, cx| {
        tree.update(cx, |tree, cx| {
            let command = MissionCommand::new("Propagate", "Prop", "Physics");
            tree.set_commands(vec![command], Vec::new(), cx);
        })
    });
    settle(cx);
}

/// Gives the output list one finished run, so it is drawn with rows and can take focus.
fn give_output_list_a_run(cx: &mut VisualTestContext, shell: &Shell) {
    let output = cx.update(|_, cx| shell.read(cx).output_tree().clone());
    let run = RunRecord {
        id: "new".to_owned(),
        mission_name: "Sat.script".to_owned(),
        started_at: "2026-12-22T11:00:00Z".to_owned(),
        outcome: RunOutcome::Completed,
        reason: None,
        files: vec![],
    };
    cx.update(|_, cx| {
        output.update(cx, |output, cx| {
            output.set_state(OutputTreeState::Filled(vec![run]), cx)
        })
    });
    settle(cx);
}

/// Writes the script editor text, as typing would.
fn type_into_editor(cx: &mut VisualTestContext, shell: &Shell, text: &str) {
    cx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.set_text(text, window, cx));
    });
    settle(cx);
}

/// A help folder with the pages the focus tests look for. Returns its path.
fn help_folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("gmat-app-menu-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp help folder");
    for page in [
        "index",
        "MissionTree",
        "ResourceTree",
        "Output",
        "ScriptEditor",
        "XYPlot",
        "Propagate",
    ] {
        let html =
            format!("<html><head><title>{page}</title></head><body><h1>{page}</h1></body></html>");
        fs::write(dir.join(format!("{page}.html")), html).expect("write help page");
    }
    dir
}

/// Points the help overlay at `dir` for this window.
fn use_help_folder(cx: &mut VisualTestContext, shell: &Shell, dir: &Path) {
    let folder = dir.to_path_buf();
    cx.update(|_, cx| shell.update(cx, |this, _| this.help.test_dir = Some(folder)));
}

/// The name of the page the help overlay shows, or None for any other view.
fn shown_page(cx: &mut VisualTestContext, shell: &Shell) -> Option<String> {
    let view = cx.update(|_, cx| shell.read(cx).help.panel.read(cx).view().clone());
    match view {
        HelpView::Page { name, .. } => Some(name),
        _ => None,
    }
}

/// How many saves of the script the audit log holds, made by the user.
fn saves_audited(env: &LiveEnv) -> usize {
    env.audit_actions()
        .iter()
        .filter(|(actor, action)| matches!(actor, Actor::User) && action == "script.edit")
        .count()
}

#[gpui_kit::test]
fn f1_opens_the_page_of_the_focused_mission_tree(cx: &mut TestAppContext) {
    let dir = help_folder("mission-tree");
    let env = LiveEnv::new("menu-f1-mission");
    let (shell, cx) = open_mission(cx, &env);
    use_help_folder(cx, &shell, &dir);
    give_mission_tree_a_command(cx, &shell);

    let target = focus_of(cx, &shell, |shell, cx| {
        shell.mission_book.tree.read(cx).focus_handle().clone()
    });
    assert_eq!(f1_from(cx, &shell, target).as_deref(), Some("MissionTree"));
    let _ = fs::remove_dir_all(&dir);
}

#[gpui_kit::test]
fn f1_opens_the_page_of_the_focused_output_list(cx: &mut TestAppContext) {
    let dir = help_folder("output-list");
    let env = LiveEnv::new("menu-f1-output");
    let (shell, cx) = open_mission(cx, &env);
    use_help_folder(cx, &shell, &dir);
    give_output_list_a_run(cx, &shell);

    let target = focus_of(cx, &shell, |shell, cx| {
        shell.output_tree().read(cx).focus_handle().clone()
    });
    assert_eq!(f1_from(cx, &shell, target).as_deref(), Some("Output"));
    let _ = fs::remove_dir_all(&dir);
}

#[gpui_kit::test]
fn f1_in_the_command_panel_opens_the_command_type_page(cx: &mut TestAppContext) {
    let dir = help_folder("command-panel");
    let env = LiveEnv::new("menu-f1-command");
    let (shell, cx) = open_mission(cx, &env);
    use_help_folder(cx, &shell, &dir);
    let panel = cx.update(|_, cx| shell.read(cx).mission_book.panel.clone());
    cx.update(|_, cx| {
        panel.update(cx, |panel, cx| {
            panel.set_command("Propagate", "Propagate Prop;", cx)
        })
    });
    settle(cx);

    let target = focus_of(cx, &shell, |shell, cx| {
        shell.mission_book.panel.read(cx).focus_handle().clone()
    });
    assert_eq!(f1_from(cx, &shell, target).as_deref(), Some("Propagate"));
    let _ = fs::remove_dir_all(&dir);
}

#[gpui_kit::test]
fn f1_moves_the_keyboard_to_the_help_search(cx: &mut TestAppContext) {
    let dir = help_folder("keyboard-to-search");
    let env = LiveEnv::new("menu-f1-keyboard");
    let (shell, cx) = open_mission(cx, &env);
    use_help_folder(cx, &shell, &dir);
    cx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.focus_editor(window, cx));
    });
    settle(cx);

    press_key(cx, "f1");
    cx.simulate_input("targets value");
    settle(cx);

    let dirty = cx.update(|_, cx| shell.read(cx).script_pane.read(cx).is_dirty(cx));
    assert!(
        !dirty,
        "typing after F1 edited the script behind the help overlay"
    );
    let searching = cx.update(|window, cx| {
        let panel = shell.read(cx).help.panel.clone();
        panel.read(cx).search_focus(cx).is_focused(window)
    });
    assert!(searching, "typing after F1 must go to the help search");
    let _ = fs::remove_dir_all(&dir);
}

#[gpui_kit::test]
fn f1_in_the_script_editor_opens_the_script_editor_page(cx: &mut TestAppContext) {
    let dir = help_folder("editor-page");
    let env = LiveEnv::new("menu-f1-editor");
    let (shell, cx) = open_mission(cx, &env);
    use_help_folder(cx, &shell, &dir);
    cx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.focus_editor(window, cx));
    });
    settle(cx);

    press_key(cx, "f1");

    assert_eq!(shown_page(cx, &shell).as_deref(), Some("ScriptEditor"));
    let _ = fs::remove_dir_all(&dir);
}

#[gpui_kit::test]
fn f1_on_the_work_area_opens_the_active_tab_page(cx: &mut TestAppContext) {
    let dir = help_folder("work-area-tabs");
    let env = LiveEnv::new("menu-f1-tabs");
    let (shell, cx) = open_mission(cx, &env);
    use_help_folder(cx, &shell, &dir);

    // Cmd+2 puts the focus on the work area itself, not on a child of it.
    cx.dispatch_action(FocusWorkArea);
    settle(cx);
    press_key(cx, "f1");
    assert_eq!(shown_page(cx, &shell).as_deref(), Some("ScriptEditor"));
    press_key(cx, "escape");

    cx.update(|_, cx| shell.update(cx, |this, cx| this.set_active_tab(WorkTab::Plot, cx)));
    settle(cx);
    cx.dispatch_action(FocusWorkArea);
    settle(cx);
    press_key(cx, "f1");
    assert_eq!(shown_page(cx, &shell).as_deref(), Some("XYPlot"));
    press_key(cx, "escape");

    cx.update(|_, cx| shell.update(cx, |this, cx| this.set_active_tab(WorkTab::Report, cx)));
    settle(cx);
    cx.dispatch_action(FocusWorkArea);
    settle(cx);
    press_key(cx, "f1");
    assert_eq!(shown_page(cx, &shell).as_deref(), Some("Output"));
    let _ = fs::remove_dir_all(&dir);
}

#[gpui_kit::test]
fn f1_on_the_work_area_without_a_mission_opens_the_index(cx: &mut TestAppContext) {
    let dir = help_folder("work-area-no-mission");
    let (shell, cx) = open_plain(cx);
    use_help_folder(cx, &shell, &dir);

    cx.dispatch_action(FocusWorkArea);
    settle(cx);
    press_key(cx, "f1");

    assert_eq!(shown_page(cx, &shell).as_deref(), Some("index"));
    let _ = fs::remove_dir_all(&dir);
}

#[gpui_kit::test]
fn cmd_s_with_focus_in_the_left_panel_saves_the_open_script(cx: &mut TestAppContext) {
    let env = LiveEnv::new("menu-save-left");
    let (shell, cx) = open_mission(cx, &env);
    type_into_editor(cx, &shell, EDITED);
    let left = cx.update(|_, cx| shell.read(cx).left_focus().clone());
    focus_handle(cx, left);

    press_key(cx, "cmd-s");

    let written = pump_until(cx, |_| {
        fs::read_to_string(&env.mission_a).unwrap_or_default() == EDITED
    });
    assert!(written, "Cmd+S from the left panel writes the script");
}

#[gpui_kit::test]
fn one_cmd_s_with_the_editor_focused_saves_exactly_once(cx: &mut TestAppContext) {
    let env = LiveEnv::new("menu-cmd-s-once");
    let (shell, cx) = open_mission(cx, &env);
    type_into_editor(cx, &shell, EDITED);
    cx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.focus_editor(window, cx));
    });
    settle(cx);
    let before = saves_audited(&env);

    press_key(cx, "cmd-s");
    let saved = pump_until(cx, |_| saves_audited(&env) > before);
    assert!(saved, "Cmd+S writes the script and audits the save");
    // Let a second save, if one were queued, run and write its own audit entry.
    for _ in 0..20 {
        settle(cx);
        cx.executor().advance_clock(Duration::from_millis(60));
        std::thread::sleep(Duration::from_millis(5));
    }

    assert_eq!(
        saves_audited(&env),
        before + 1,
        "one press of Cmd+S writes the script once"
    );
}

#[gpui_kit::test]
fn resource_tree_focus_still_opens_its_page(cx: &mut TestAppContext) {
    let dir = help_folder("resource-tree");
    let env = LiveEnv::new("menu-f1-resource");
    let (shell, cx) = open_mission(cx, &env);
    use_help_folder(cx, &shell, &dir);

    let target = focus_of(cx, &shell, |shell, cx| {
        shell.resource_book.tree.read(cx).focus_handle().clone()
    });
    assert_eq!(f1_from(cx, &shell, target).as_deref(), Some("ResourceTree"));
    let _ = fs::remove_dir_all(&dir);
}
