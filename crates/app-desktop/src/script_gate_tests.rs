//! Headless window tests for the unsaved-text guards in `Root`: the Save, Sync and Run keys
//! and buttons, the Cmd+R and toolbar runs, the prompt on open, close and quit, the rule that
//! a save in flight is never overtaken, the mission pairing, and the disk watcher.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui_kit::{Modifiers, TestAppContext, VisualTestContext, test::TestWindowExt as _};

use crate::run_test_support::{
    FakePlan, LiveEnv, ScriptedLauncher, open_window, press_key, settle,
};
use crate::script_pane::{PaneState, SaveIntent, ScriptPaneEvent};
use crate::shell::MainWindow;

mod run_prompt;
pub(crate) use run_prompt::answer_save_and_run;

const ORIGINAL: &str = "Create Spacecraft Sat;\nBeginMissionSequence;\n";
const EDITED: &str = "Create Spacecraft Sat;\nSat.SMA = 7000;\nBeginMissionSequence;\n";
const EXTERNAL: &str = "Create Spacecraft Other;\nBeginMissionSequence;\n";
const OTHER_MISSION: &str = "Create Spacecraft Beta;\nBeginMissionSequence;\n";

type Shell = gpui_kit::Entity<MainWindow>;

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

fn pane_state(cx: &mut VisualTestContext, shell: &Shell) -> PaneState {
    cx.update(|_, cx| shell.read(cx).script_pane.read(cx).state().clone())
}

fn save_error(cx: &mut VisualTestContext, shell: &Shell) -> Option<String> {
    cx.update(|_, cx| {
        shell
            .read(cx)
            .script_pane
            .read(cx)
            .save_error()
            .map(str::to_owned)
    })
}

fn editor_text(cx: &mut VisualTestContext, shell: &Shell) -> String {
    cx.update(|_, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.read(cx).text(cx).to_string()
    })
}

fn set_editor_text(cx: &mut VisualTestContext, shell: &Shell, text: &str) {
    cx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.set_text(text, window, cx));
    });
    settle(cx);
}

/// Focuses the script editor, so key presses reach it the way the user's do.
fn focus_editor(cx: &mut VisualTestContext, shell: &Shell) {
    cx.update(|window, cx| {
        let pane = shell.read(cx).script_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.focus_editor(window, cx));
    });
    settle(cx);
}

fn mission_name(cx: &mut VisualTestContext, shell: &Shell) -> Option<String> {
    cx.update(|_, cx| shell.read(cx).mission_name().map(str::to_owned))
}

/// Clicks the control with `id` at its centre, as the user does.
fn click(cx: &mut VisualTestContext, id: &'static str) {
    let center = cx.update(|window, _| window.find(id).bounds().center());
    cx.simulate_click(center, Modifiers::default());
    settle(cx);
}

/// Asks the window to open `path`, the way the Open dialog's answer does.
fn request_open(cx: &mut VisualTestContext, shell: &Shell, path: PathBuf) {
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.request_open_mission(path, window, cx));
    });
    settle(cx);
}

/// Opens a window on mission A (which holds `ORIGINAL`) and waits for its script.
fn open_a<'a>(
    cx: &'a mut TestAppContext,
    env: &LiveEnv,
    launcher: std::sync::Arc<ScriptedLauncher>,
) -> (Shell, &'a mut VisualTestContext) {
    fs::write(&env.mission_a, ORIGINAL).expect("write mission a");
    fs::write(&env.mission_b, OTHER_MISSION).expect("write mission b");
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), launcher));
    wait_until(cx, |cx| pane_state(cx, &shell) == PaneState::Ready);
    (shell, cx)
}

fn send_event(cx: &mut VisualTestContext, shell: &Shell, event: ScriptPaneEvent) {
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.on_script_event(event, window, cx));
    });
    settle(cx);
}

// ---- Run gate: Cmd+R and the Run control ----------------------------------------------

#[gpui_kit::test]
fn cmd_r_with_unsaved_text_saves_first_then_starts_one_run(cx: &mut TestAppContext) {
    let env = LiveEnv::new("gate-cmd-r");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_a(cx, &env, launcher.clone());

    set_editor_text(cx, &shell, EDITED);
    focus_editor(cx, &shell);
    press_key(cx, "cmd-r");
    answer_save_and_run(cx);

    wait_until(cx, |_| launcher.launches() == 1);
    assert_eq!(fs::read_to_string(&env.mission_a).expect("read"), EDITED);
    settle(cx);
    assert_eq!(launcher.launches(), 1, "one press starts at most one run");
}

#[gpui_kit::test]
fn cmd_r_from_the_window_with_unsaved_text_saves_then_runs(cx: &mut TestAppContext) {
    let env = LiveEnv::new("gate-cmd-r-window");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_a(cx, &env, launcher.clone());

    set_editor_text(cx, &shell, EDITED);
    cx.update(|window, cx| {
        let focus = shell.read(cx).work_focus().clone();
        focus.focus(window, cx);
    });
    press_key(cx, "cmd-r");
    answer_save_and_run(cx);

    wait_until(cx, |_| launcher.launches() == 1);
    assert_eq!(fs::read_to_string(&env.mission_a).expect("read"), EDITED);
}

#[gpui_kit::test]
fn run_button_with_unsaved_text_saves_then_runs_once(cx: &mut TestAppContext) {
    let env = LiveEnv::new("gate-run-button");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_a(cx, &env, launcher.clone());

    set_editor_text(cx, &shell, EDITED);
    click(cx, "tb-run");
    answer_save_and_run(cx);

    wait_until(cx, |_| launcher.launches() == 1);
    assert_eq!(fs::read_to_string(&env.mission_a).expect("read"), EDITED);
    settle(cx);
    assert_eq!(launcher.launches(), 1);
}

#[gpui_kit::test]
fn run_button_with_unsaved_text_that_cannot_save_does_not_run(cx: &mut TestAppContext) {
    let env = LiveEnv::new("gate-run-fail");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_a(cx, &env, launcher.clone());

    fs::remove_file(&env.mission_a).expect("remove mission");
    set_editor_text(cx, &shell, EDITED);
    click(cx, "tb-run");
    answer_save_and_run(cx);

    wait_until(cx, |cx| save_error(cx, &shell).is_some());
    settle(cx);
    assert_eq!(launcher.launches(), 0, "a failed save must not start a run");
    assert_eq!(editor_text(cx, &shell), EDITED, "the text is kept");
}

// ---- Save and Sync keys ------------------------------------------------------------------

#[gpui_kit::test]
fn save_key_writes_the_editor_text(cx: &mut TestAppContext) {
    let env = LiveEnv::new("gate-save-key");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_a(cx, &env, launcher.clone());

    set_editor_text(cx, &shell, EDITED);
    focus_editor(cx, &shell);
    press_key(cx, "cmd-s");

    wait_until(cx, |_| {
        fs::read_to_string(&env.mission_a).unwrap_or_default() == EDITED
    });
    assert_eq!(launcher.launches(), 0, "Save starts no run");
}

#[gpui_kit::test]
fn save_and_sync_key_writes_the_editor_text(cx: &mut TestAppContext) {
    let env = LiveEnv::new("gate-sync-key");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_a(cx, &env, launcher.clone());

    set_editor_text(cx, &shell, EDITED);
    focus_editor(cx, &shell);
    press_key(cx, "cmd-shift-s");

    wait_until(cx, |_| {
        fs::read_to_string(&env.mission_a).unwrap_or_default() == EDITED
    });
    assert_eq!(launcher.launches(), 0);
}

// ---- Failed save keeps the text editable ------------------------------------------------

#[gpui_kit::test]
fn failed_save_keeps_text_editable_and_a_retry_writes(cx: &mut TestAppContext) {
    let env = LiveEnv::new("gate-retry");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_a(cx, &env, launcher.clone());

    fs::remove_file(&env.mission_a).expect("remove mission");
    set_editor_text(cx, &shell, EDITED);
    send_event(cx, &shell, ScriptPaneEvent::SaveRequested(SaveIntent::Save));
    wait_until(cx, |cx| save_error(cx, &shell).is_some());
    assert_eq!(
        pane_state(cx, &shell),
        PaneState::Ready,
        "a failed save is not a failed load"
    );
    assert_eq!(editor_text(cx, &shell), EDITED);

    fs::write(&env.mission_a, ORIGINAL).expect("restore mission");
    send_event(cx, &shell, ScriptPaneEvent::SaveRequested(SaveIntent::Save));
    wait_until(cx, |_| {
        fs::read_to_string(&env.mission_a).unwrap_or_default() == EDITED
    });
    assert_eq!(
        save_error(cx, &shell),
        None,
        "a good save clears the message"
    );
}

// ---- Save in flight is never overtaken -----------------------------------------------------

#[gpui_kit::test]
fn a_run_asked_during_a_save_waits_for_it_and_starts_one_run(cx: &mut TestAppContext) {
    let env = LiveEnv::new("gate-in-flight");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_a(cx, &env, launcher.clone());

    set_editor_text(cx, &shell, EDITED);
    // Both requests arrive before the first write has finished.
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.script_pane.update(cx, |pane, cx| {
                pane.save(SaveIntent::Save, window, cx);
            });
        });
    });
    send_event(
        cx,
        &shell,
        ScriptPaneEvent::SaveRequested(SaveIntent::SyncAndRun),
    );

    wait_until(cx, |_| launcher.launches() == 1);
    assert_eq!(fs::read_to_string(&env.mission_a).expect("read"), EDITED);
    settle(cx);
    assert_eq!(launcher.launches(), 1);
    assert_eq!(
        pane_state(cx, &shell),
        PaneState::Ready,
        "our own write is not a change on disk"
    );
}

// ---- Prompt on open, close and quit ------------------------------------------------------

#[gpui_kit::test]
fn opening_another_mission_with_unsaved_text_cancel_changes_nothing(cx: &mut TestAppContext) {
    let env = LiveEnv::new("gate-open-cancel");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_a(cx, &env, launcher);
    let before = mission_name(cx, &shell);

    set_editor_text(cx, &shell, EDITED);
    request_open(cx, &shell, env.mission_b.clone());
    assert!(
        cx.has_pending_prompt(),
        "the window asks before it leaves the mission"
    );
    cx.simulate_prompt_answer("Cancel");
    settle(cx);

    assert_eq!(mission_name(cx, &shell), before);
    assert_eq!(editor_text(cx, &shell), EDITED, "the text is kept");
    assert_eq!(fs::read_to_string(&env.mission_a).expect("read"), ORIGINAL);
}

#[gpui_kit::test]
fn opening_another_mission_save_writes_the_first_mission_only(cx: &mut TestAppContext) {
    // Two workspaces: the save must go to mission A's file through A's session, never to B.
    let env = LiveEnv::new("gate-open-save");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_a(cx, &env, launcher);

    set_editor_text(cx, &shell, EDITED);
    request_open(cx, &shell, env.mission_b.clone());
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Save");

    wait_until(cx, |cx| editor_text(cx, &shell) == OTHER_MISSION);
    assert_eq!(fs::read_to_string(&env.mission_a).expect("read a"), EDITED);
    assert_eq!(
        fs::read_to_string(&env.mission_b).expect("read b"),
        OTHER_MISSION
    );
}

#[gpui_kit::test]
fn opening_another_mission_discard_drops_the_text_and_opens(cx: &mut TestAppContext) {
    let env = LiveEnv::new("gate-open-discard");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_a(cx, &env, launcher);

    set_editor_text(cx, &shell, EDITED);
    request_open(cx, &shell, env.mission_b.clone());
    cx.simulate_prompt_answer("Discard");

    wait_until(cx, |cx| editor_text(cx, &shell) == OTHER_MISSION);
    assert_eq!(
        fs::read_to_string(&env.mission_a).expect("read a"),
        ORIGINAL
    );
}

#[gpui_kit::test]
fn a_failed_save_in_the_open_prompt_keeps_the_text_and_stays(cx: &mut TestAppContext) {
    let env = LiveEnv::new("gate-open-fail");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_a(cx, &env, launcher);
    let before = mission_name(cx, &shell);

    fs::remove_file(&env.mission_a).expect("remove mission a");
    set_editor_text(cx, &shell, EDITED);
    request_open(cx, &shell, env.mission_b.clone());
    cx.simulate_prompt_answer("Save");

    wait_until(cx, |cx| save_error(cx, &shell).is_some());
    settle(cx);
    assert_eq!(
        mission_name(cx, &shell),
        before,
        "the window stays on mission A"
    );
    assert_eq!(editor_text(cx, &shell), EDITED, "the text is kept");
}

#[gpui_kit::test]
fn closing_with_unsaved_text_asks_and_cancel_keeps_the_window(cx: &mut TestAppContext) {
    let env = LiveEnv::new("gate-close");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_a(cx, &env, launcher);

    set_editor_text(cx, &shell, EDITED);
    let closed = cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.handle_window_should_close(window, cx))
    });
    assert!(!closed, "the window does not close with unsaved text");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    settle(cx);
    assert_eq!(editor_text(cx, &shell), EDITED);
    assert_eq!(fs::read_to_string(&env.mission_a).expect("read"), ORIGINAL);
}

#[gpui_kit::test]
fn quitting_with_unsaved_text_asks_and_cancel_keeps_the_mission(cx: &mut TestAppContext) {
    let env = LiveEnv::new("gate-quit");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_a(cx, &env, launcher);

    set_editor_text(cx, &shell, EDITED);
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.request_quit(window, cx));
    });
    settle(cx);
    assert!(cx.has_pending_prompt(), "Cmd+Q asks before it quits");
    cx.simulate_prompt_answer("Cancel");
    settle(cx);
    assert_eq!(editor_text(cx, &shell), EDITED);
    assert_eq!(fs::read_to_string(&env.mission_a).expect("read"), ORIGINAL);
}

// ---- Disk watcher ----------------------------------------------------------------------------

#[gpui_kit::test]
fn an_unmodified_editor_reloads_a_file_changed_on_disk(cx: &mut TestAppContext) {
    let env = LiveEnv::new("gate-watch-reload");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_a(cx, &env, launcher);

    fs::write(&env.mission_a, EXTERNAL).expect("external change");
    wait_until(cx, |cx| editor_text(cx, &shell) == EXTERNAL);
    assert_eq!(pane_state(cx, &shell), PaneState::Ready);
}

#[gpui_kit::test]
fn a_modified_editor_shows_the_unsynchronized_state_and_both_buttons_work(cx: &mut TestAppContext) {
    let env = LiveEnv::new("gate-watch-conflict");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_a(cx, &env, launcher);

    set_editor_text(cx, &shell, EDITED);
    fs::write(&env.mission_a, EXTERNAL).expect("external change");
    wait_until(cx, |cx| pane_state(cx, &shell) == PaneState::Unsynchronized);
    assert_eq!(
        editor_text(cx, &shell),
        EDITED,
        "the editor is not overwritten"
    );
    assert_eq!(fs::read_to_string(&env.mission_a).expect("read"), EXTERNAL);

    click(cx, "script-keep-editor");
    assert_eq!(pane_state(cx, &shell), PaneState::Ready);
    assert_eq!(editor_text(cx, &shell), EDITED);
    send_event(cx, &shell, ScriptPaneEvent::SaveRequested(SaveIntent::Save));
    wait_until(cx, |_| {
        fs::read_to_string(&env.mission_a).unwrap_or_default() == EDITED
    });
}

#[gpui_kit::test]
fn use_file_text_button_drops_the_editor_text(cx: &mut TestAppContext) {
    let env = LiveEnv::new("gate-watch-use-file");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_a(cx, &env, launcher);

    set_editor_text(cx, &shell, EDITED);
    fs::write(&env.mission_a, EXTERNAL).expect("external change");
    wait_until(cx, |cx| pane_state(cx, &shell) == PaneState::Unsynchronized);

    click(cx, "script-use-file");
    assert_eq!(pane_state(cx, &shell), PaneState::Ready);
    assert_eq!(editor_text(cx, &shell), EXTERNAL);
    assert_eq!(fs::read_to_string(&env.mission_a).expect("read"), EXTERNAL);
}

#[gpui_kit::test]
fn our_own_save_is_not_reported_as_a_change(cx: &mut TestAppContext) {
    let env = LiveEnv::new("gate-watch-own");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_a(cx, &env, launcher);

    set_editor_text(cx, &shell, EDITED);
    send_event(cx, &shell, ScriptPaneEvent::SaveRequested(SaveIntent::Save));
    wait_until(cx, |_| {
        fs::read_to_string(&env.mission_a).unwrap_or_default() == EDITED
    });
    for _ in 0..3 {
        cx.executor().advance_clock(Duration::from_secs(1));
        settle(cx);
    }
    assert_eq!(pane_state(cx, &shell), PaneState::Ready);
    assert_eq!(editor_text(cx, &shell), EDITED);
}
