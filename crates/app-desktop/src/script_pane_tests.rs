//! Headless window tests for the script pane in the main window: opening a mission
//! shows its script, saves go through the script action as the user, a file changed on
//! disk is never overwritten silently, and Sync and Run saves before it starts a run.

use std::fs;
use std::time::{Duration, Instant};

use app_core::audit::Actor;
use gpui_kit::{Modifiers, TestAppContext, VisualTestContext, test::TestWindowExt as _};

use crate::run_test_support::{FakePlan, LiveEnv, ScriptedLauncher, open_window, settle};
use crate::script_pane::{PaneState, SaveIntent, ScriptPane, ScriptPaneEvent};
use crate::shell::MainWindow;

const ORIGINAL: &str = "Create Spacecraft Sat;\nBeginMissionSequence;\n";
const EDITED: &str = "Create Spacecraft Sat;\nSat.SMA = 7000;\nBeginMissionSequence;\n";
const EXTERNAL: &str = "Create Spacecraft Other;\nBeginMissionSequence;\n";

/// Pumps frames until `check` is true, or fails after five seconds.
fn wait_until(cx: &mut VisualTestContext, mut check: impl FnMut(&mut VisualTestContext) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        settle(cx);
        if check(cx) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for the script pane"
        );
        cx.executor().advance_clock(Duration::from_millis(60));
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn pane_state(cx: &mut VisualTestContext, shell: &gpui_kit::Entity<MainWindow>) -> PaneState {
    cx.update(|_, cx| shell.read(cx).script_pane.read(cx).state().clone())
}

fn editor_text(cx: &mut VisualTestContext, shell: &gpui_kit::Entity<MainWindow>) -> String {
    cx.update(|_, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.read(cx).text(cx).to_string()
    })
}

fn set_editor_text(cx: &mut VisualTestContext, shell: &gpui_kit::Entity<MainWindow>, text: &str) {
    cx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.set_text(text, window, cx));
    });
}

/// Reads one value from the pane (the diff panel's state, for example).
fn pane_value<T>(
    cx: &mut VisualTestContext,
    shell: &gpui_kit::Entity<MainWindow>,
    read: impl FnOnce(&ScriptPane) -> T,
) -> T {
    cx.update(|_, cx| {
        let pane = shell.read(cx).script_pane.clone();
        read(pane.read(cx))
    })
}

/// Presses the "Show changes" toggle: opens or closes the panel.
fn toggle_diff(cx: &mut VisualTestContext, shell: &gpui_kit::Entity<MainWindow>) {
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.script_pane
                .update(cx, |pane, cx| pane.toggle_diff(window, cx));
        });
    });
}

fn send_event(
    cx: &mut VisualTestContext,
    shell: &gpui_kit::Entity<MainWindow>,
    event: ScriptPaneEvent,
) {
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.on_script_event(event, window, cx));
    });
}

fn open_mission<'a>(
    cx: &'a mut TestAppContext,
    env: &LiveEnv,
    launcher: std::sync::Arc<ScriptedLauncher>,
) -> (gpui_kit::Entity<MainWindow>, &'a mut VisualTestContext) {
    let config = env.config(env.mission_a.clone(), launcher);
    open_window(cx, config)
}

#[gpui_kit::test]
fn opening_a_mission_shows_its_script_in_the_editor(cx: &mut TestAppContext) {
    let env = LiveEnv::new("pane-open");
    fs::write(&env.mission_a, ORIGINAL).expect("write mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_mission(cx, &env, launcher);

    wait_until(cx, |cx| pane_state(cx, &shell) == PaneState::Ready);
    assert_eq!(editor_text(cx, &shell), ORIGINAL);
}

#[gpui_kit::test]
fn save_writes_the_editor_text_through_the_action_and_audits_it(cx: &mut TestAppContext) {
    let env = LiveEnv::new("pane-save");
    fs::write(&env.mission_a, ORIGINAL).expect("write mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_mission(cx, &env, launcher.clone());
    wait_until(cx, |cx| pane_state(cx, &shell) == PaneState::Ready);

    set_editor_text(cx, &shell, EDITED);
    send_event(cx, &shell, ScriptPaneEvent::SaveRequested(SaveIntent::Save));

    wait_until(cx, |_| {
        fs::read_to_string(&env.mission_a).unwrap_or_default() == EDITED
    });
    assert_eq!(launcher.launches(), 0, "a plain save starts no run");
    let audited = env
        .audit_actions()
        .iter()
        .any(|(actor, action)| matches!(actor, Actor::User) && action == "script.edit");
    assert!(audited, "the save is audited under the user's actor");
}

#[gpui_kit::test]
fn changed_file_is_not_overwritten_and_asks_which_text_to_keep(cx: &mut TestAppContext) {
    let env = LiveEnv::new("pane-conflict");
    fs::write(&env.mission_a, ORIGINAL).expect("write mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_mission(cx, &env, launcher);
    wait_until(cx, |cx| pane_state(cx, &shell) == PaneState::Ready);

    // Another program changes the file while the editor holds unsaved text.
    fs::write(&env.mission_a, EXTERNAL).expect("write external change");
    set_editor_text(cx, &shell, EDITED);
    send_event(cx, &shell, ScriptPaneEvent::SaveRequested(SaveIntent::Save));

    wait_until(cx, |cx| pane_state(cx, &shell) == PaneState::Unsynchronized);
    assert_eq!(fs::read_to_string(&env.mission_a).expect("read"), EXTERNAL);

    // The user keeps the editor text; the next save then replaces the file.
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.script_pane.update(cx, |pane, cx| {
                pane.keep_editor_text(window, cx);
            });
        });
    });
    assert_eq!(pane_state(cx, &shell), PaneState::Ready);
    send_event(cx, &shell, ScriptPaneEvent::SaveRequested(SaveIntent::Save));
    wait_until(cx, |_| {
        fs::read_to_string(&env.mission_a).unwrap_or_default() == EDITED
    });
}

#[gpui_kit::test]
fn sync_and_run_does_not_start_a_run_when_the_save_fails(cx: &mut TestAppContext) {
    let env = LiveEnv::new("pane-sync-fail");
    fs::write(&env.mission_a, ORIGINAL).expect("write mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_mission(cx, &env, launcher.clone());
    wait_until(cx, |cx| pane_state(cx, &shell) == PaneState::Ready);

    fs::write(&env.mission_a, EXTERNAL).expect("write external change");
    set_editor_text(cx, &shell, EDITED);
    send_event(
        cx,
        &shell,
        ScriptPaneEvent::SaveRequested(SaveIntent::SyncAndRun),
    );
    settle(cx);
    crate::script_gate_tests::answer_save_and_run(cx);

    wait_until(cx, |cx| pane_state(cx, &shell) == PaneState::Unsynchronized);
    assert_eq!(launcher.launches(), 0, "a failed save must not start a run");
    assert_eq!(fs::read_to_string(&env.mission_a).expect("read"), EXTERNAL);
}

#[gpui_kit::test]
fn sync_and_run_saves_first_then_starts_one_run(cx: &mut TestAppContext) {
    let env = LiveEnv::new("pane-sync-run");
    fs::write(&env.mission_a, ORIGINAL).expect("write mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_mission(cx, &env, launcher.clone());
    wait_until(cx, |cx| pane_state(cx, &shell) == PaneState::Ready);

    set_editor_text(cx, &shell, EDITED);
    send_event(
        cx,
        &shell,
        ScriptPaneEvent::SaveRequested(SaveIntent::SyncAndRun),
    );
    settle(cx);
    crate::script_gate_tests::answer_save_and_run(cx);

    wait_until(cx, |_| launcher.launches() == 1);
    assert_eq!(fs::read_to_string(&env.mission_a).expect("read"), EDITED);
}

#[gpui_kit::test]
fn show_changes_says_so_when_the_editor_matches_the_file(cx: &mut TestAppContext) {
    let env = LiveEnv::new("pane-diff-same");
    fs::write(&env.mission_a, ORIGINAL).expect("write mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_mission(cx, &env, launcher);
    wait_until(cx, |cx| pane_state(cx, &shell) == PaneState::Ready);

    toggle_diff(cx, &shell);
    assert!(pane_value(cx, &shell, |pane| pane.diff_open()));
    wait_until(cx, |cx| pane_value(cx, &shell, |pane| pane.diff_ready()));
    assert!(!pane_value(cx, &shell, |pane| pane.diff_has_view()));
    let status = pane_value(cx, &shell, |pane| pane.diff_status_text());
    assert!(status.starts_with("No changes"), "{status}");

    toggle_diff(cx, &shell);
    assert!(!pane_value(cx, &shell, |pane| pane.diff_open()));
}

#[gpui_kit::test]
fn show_changes_shows_a_diff_when_the_editor_differs_from_the_file(cx: &mut TestAppContext) {
    let env = LiveEnv::new("pane-diff-changed");
    fs::write(&env.mission_a, ORIGINAL).expect("write mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_mission(cx, &env, launcher);
    wait_until(cx, |cx| pane_state(cx, &shell) == PaneState::Ready);

    set_editor_text(cx, &shell, EDITED);
    toggle_diff(cx, &shell);
    wait_until(cx, |cx| pane_value(cx, &shell, |pane| pane.diff_ready()));
    assert!(pane_value(cx, &shell, |pane| pane.diff_has_view()));
    let compared = pane_value(cx, &shell, |pane| pane.diff_compared_text());
    assert!(compared.contains("saved file"), "{compared}");
    // The file on disk is not touched by showing changes.
    assert_eq!(fs::read_to_string(&env.mission_a).expect("read"), ORIGINAL);
}

#[gpui_kit::test]
fn show_changes_names_both_texts_when_the_file_changed_on_disk(cx: &mut TestAppContext) {
    let env = LiveEnv::new("pane-diff-unsync");
    fs::write(&env.mission_a, ORIGINAL).expect("write mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_mission(cx, &env, launcher);
    wait_until(cx, |cx| pane_state(cx, &shell) == PaneState::Ready);

    fs::write(&env.mission_a, EXTERNAL).expect("write external change");
    set_editor_text(cx, &shell, EDITED);
    send_event(cx, &shell, ScriptPaneEvent::SaveRequested(SaveIntent::Save));
    wait_until(cx, |cx| pane_state(cx, &shell) == PaneState::Unsynchronized);

    toggle_diff(cx, &shell);
    wait_until(cx, |cx| pane_value(cx, &shell, |pane| pane.diff_ready()));
    assert!(pane_value(cx, &shell, |pane| pane.diff_has_view()));
    let compared = pane_value(cx, &shell, |pane| pane.diff_compared_text());
    assert!(compared.contains("file on disk"), "{compared}");
}

// ---- The one line above the text -------------------------------------------------------------

/// Whether a control with `id` is on the window.
fn shown(cx: &mut VisualTestContext, id: &'static str) -> bool {
    cx.update(|window, _| window.try_find(id).is_some())
}

/// Clicks the control with `id` at its centre, as the user does.
fn click(cx: &mut VisualTestContext, id: &'static str) {
    let center = cx.update(|window, _| window.find(id).bounds().center());
    cx.simulate_click(center, Modifiers::default());
    settle(cx);
}

#[gpui_kit::test]
fn nothing_pending_shows_no_line_above_the_text(cx: &mut TestAppContext) {
    let env = LiveEnv::new("pane-line-none");
    fs::write(&env.mission_a, ORIGINAL).expect("write mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_mission(cx, &env, launcher);
    wait_until(cx, |cx| pane_state(cx, &shell) == PaneState::Ready);

    assert!(!shown(cx, "script-keep-editor"), "no keep button");
    assert!(!shown(cx, "script-use-file"), "no use button");
    assert!(!shown(cx, "script-show-changes"), "no show-changes button");
}

#[gpui_kit::test]
fn a_changed_file_puts_one_line_with_its_choices_above_the_text(cx: &mut TestAppContext) {
    let env = LiveEnv::new("pane-line-conflict");
    fs::write(&env.mission_a, ORIGINAL).expect("write mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_mission(cx, &env, launcher);
    wait_until(cx, |cx| pane_state(cx, &shell) == PaneState::Ready);

    fs::write(&env.mission_a, EXTERNAL).expect("external change");
    set_editor_text(cx, &shell, EDITED);
    send_event(cx, &shell, ScriptPaneEvent::SaveRequested(SaveIntent::Save));
    wait_until(cx, |cx| pane_state(cx, &shell) == PaneState::Unsynchronized);

    let (keep, use_file, show, text_top) = cx.update(|window, cx| {
        let keep = window.find("script-keep-editor").bounds();
        let use_file = window.find("script-use-file").bounds();
        let show = window.find("script-show-changes").bounds();
        let text = shell
            .read(cx)
            .script_pane
            .read(cx)
            .editor()
            .read(cx)
            .text_area_bounds(cx);
        (keep, use_file, show, text.origin.y)
    });
    assert!(keep.bottom() <= text_top, "keep sits above the text");
    assert!(
        use_file.bottom() <= text_top,
        "use file sits above the text"
    );
    assert!(
        show.bottom() <= text_top,
        "show changes sits above the text"
    );
}

#[gpui_kit::test]
fn hide_changes_closes_the_comparison_from_the_line(cx: &mut TestAppContext) {
    let env = LiveEnv::new("pane-line-hide");
    fs::write(&env.mission_a, ORIGINAL).expect("write mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_mission(cx, &env, launcher);
    wait_until(cx, |cx| pane_state(cx, &shell) == PaneState::Ready);

    set_editor_text(cx, &shell, EDITED);
    toggle_diff(cx, &shell);
    settle(cx);
    assert!(
        shown(cx, "script-show-changes"),
        "Hide changes shows while open"
    );
    click(cx, "script-show-changes");
    assert!(
        !pane_value(cx, &shell, |pane| pane.diff_open()),
        "the same control closes the comparison"
    );
    assert!(!shown(cx, "script-show-changes"), "and the line goes away");
}

#[gpui_kit::test]
fn the_status_bar_shows_the_sync_state_while_a_script_is_open(cx: &mut TestAppContext) {
    let env = LiveEnv::new("pane-status-sync");
    fs::write(&env.mission_a, ORIGINAL).expect("write mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_mission(cx, &env, launcher);
    wait_until(cx, |cx| pane_state(cx, &shell) == PaneState::Ready);

    assert!(shown(cx, "sb-sync"), "the sync state is on the status bar");
}
