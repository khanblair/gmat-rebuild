//! Window tests of the Data section: deleting a temporary workspace's runs clears them and the
//! chat from the window, and nothing is deleted while a run is going.

use gpui_kit::{Entity, Modifiers, VisualTestContext, test::TestWindowExt as _};

use super::*;
use crate::panels::settings_overlay::SettingsSection;
use crate::run_test_support::{
    FakePlan, LiveEnv, ScriptedLauncher, open_window, pump_until, settle, start_via_click,
};

fn click(cx: &mut VisualTestContext, id: &'static str) {
    let at = cx.update(|window, _| window.find(id).bounds().center());
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

fn open_data(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |this, window, cx| {
        this.open_settings_dialog(SettingsSection::Data, window, cx);
    });
    settle(cx);
}

fn run_folders(mission: &std::path::Path) -> usize {
    let folder = mission.parent().expect("workspace").join(RUNS_FOLDER);
    std::fs::read_dir(folder).map_or(0, |entries| entries.count())
}

#[gpui_kit::test]
fn delete_asks_first_then_clears_the_runs_and_the_chat(cx: &mut gpui_kit::TestAppContext) {
    let env = LiveEnv::new("delete-data");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), launcher));
    start_via_click(cx);
    pump_until(cx, &shell, |view| {
        view.runner()
            .is_some_and(|runner| !runner.has_busy_run() && !runner.message_runs.is_empty())
    });
    shell.update(cx, |this, _| this.agent.notice("kept until the delete"));
    assert_eq!(run_folders(&env.mission_a), 1);

    open_data(&shell, cx);
    pump_until(cx, &shell, |view| view.settings.data.runs == Some(Ok(1)));
    click(cx, "settings-delete-data");
    // The first click only asks.
    assert_eq!(run_folders(&env.mission_a), 1);
    cx.update(|window, _| {
        let question = window
            .find("settings-delete-confirm")
            .label()
            .map(str::to_owned);
        assert_eq!(
            question.as_deref(),
            Some("Delete 1 run of this workspace and the current chat?")
        );
    });
    click(cx, "settings-delete-cancel");
    assert_eq!(run_folders(&env.mission_a), 1);

    click(cx, "settings-delete-data");
    click(cx, "settings-delete-confirm-button");
    pump_until(cx, &shell, |view| view.settings.data.note.is_some());
    assert_eq!(run_folders(&env.mission_a), 0);
    cx.update(|_, app| {
        let this = shell.read(app);
        assert_eq!(
            this.settings.data.note,
            Some(Ok("Deleted 1 run and cleared the chat.".to_owned()))
        );
        assert!(this.runner().expect("runner").message_runs.is_empty());
        assert_eq!(this.runner_message(), None, "the status bar is cleared");
        assert!(this.agent.items.is_empty(), "the chat is cleared");
    });
    assert!(env.mission_a.is_file(), "the mission stays");
}

#[gpui_kit::test]
fn nothing_is_deleted_while_a_run_is_going(cx: &mut gpui_kit::TestAppContext) {
    let env = LiveEnv::new("delete-busy");
    let launcher = ScriptedLauncher::new(FakePlan::StayRunningUntilStop);
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), launcher));
    start_via_click(cx);
    pump_until(cx, &shell, |view| {
        view.runner().is_some_and(|runner| runner.is_run_live())
    });
    open_data(&shell, cx);
    cx.update(|_, app| {
        let reason = shell.read(app).engine_change_block().expect("blocked");
        assert!(reason.contains("while a run is going"), "{reason}");
    });
    shell.update_in(cx, |this, window, cx| this.delete_data(window, cx));
    settle(cx);
    cx.update(|_, app| {
        let note = shell.read(app).settings.data.note.clone();
        assert_eq!(
            note,
            Some(Err("Stop the run first. Nothing was deleted.".to_owned()))
        );
    });
    assert_eq!(run_folders(&env.mission_a), 1);
    // The run controls are blocked under the screen, so it closes before the stop.
    shell.update_in(cx, |this, window, cx| {
        this.close_provider_settings(window, cx);
        this.stop_run(cx);
    });
    pump_until(cx, &shell, |view| {
        view.runner().is_some_and(|runner| !runner.has_busy_run())
    });
}

#[gpui_kit::test]
fn a_delete_that_stops_part_way_clears_the_run_views_and_keeps_the_chat(
    cx: &mut gpui_kit::TestAppContext,
) {
    use std::os::unix::fs::PermissionsExt as _;

    let env = LiveEnv::new("delete-partial");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), launcher));
    start_via_click(cx);
    pump_until(cx, &shell, |view| {
        view.runner()
            .is_some_and(|runner| !runner.has_busy_run() && !runner.message_runs.is_empty())
    });
    // A later run folder that cannot be emptied.
    let runs = env.mission_a.parent().expect("workspace").join(RUNS_FOLDER);
    let locked = runs.join("29990101000000-0001/locked");
    std::fs::create_dir_all(&locked).expect("folder");
    std::fs::write(locked.join("held"), "x").expect("file");
    let lock = |mode| {
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(mode)).expect("mode");
    };
    lock(0o500);
    shell.update(cx, |this, _| this.agent.notice("kept"));

    shell.update_in(cx, |this, window, cx| this.delete_data(window, cx));
    pump_until(cx, &shell, |view| {
        view.settings.data.note.is_some() && view.settings.data.runs == Some(Ok(1))
    });
    lock(0o700);
    cx.update(|_, app| {
        let this = shell.read(app);
        let note = this.settings.data.note.clone().expect("note");
        let text = note.expect_err("a failure");
        assert!(text.starts_with("Removed 1 of 2 runs"), "{text}");
        assert!(this.runner().expect("runner").message_runs.is_empty());
        assert!(!this.agent.items.is_empty(), "the chat stays");
    });
}

#[gpui_kit::test]
fn a_delete_that_ends_after_another_mission_opened_leaves_its_chat(
    cx: &mut gpui_kit::TestAppContext,
) {
    let env = LiveEnv::new("delete-switch");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), launcher));
    start_via_click(cx);
    pump_until(cx, &shell, |view| {
        view.runner()
            .is_some_and(|runner| !runner.has_busy_run() && !runner.message_runs.is_empty())
    });
    let other = env.mission_b.clone();
    shell.update_in(cx, |this, window, cx| {
        this.delete_data(window, cx);
        this.open_mission(other, cx);
        this.agent.notice("the other mission's chat");
    });
    pump_until(cx, &shell, |view| {
        !view.settings.data.deleting && view.runner().is_some_and(|runner| runner.op_task.is_none())
    });
    settle(cx);
    assert_eq!(run_folders(&env.mission_a), 0, "the delete still happened");
    cx.update(|_, app| {
        assert!(!shell.read(app).agent.items.is_empty(), "its chat stays");
    });
}
