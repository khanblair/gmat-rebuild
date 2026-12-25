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
            Some("Delete 1 run and the current chat?")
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
