//! The question a run asks when the mission's script has unsaved text.

use std::fs;
use std::sync::Arc;

use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::*;

/// True while the question box is drawn.
fn run_question_shown(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.try_find("confirm-choice-1").is_some())
}

/// Answers "Save and run" on the question a run with unsaved text opens.
pub(crate) fn answer_save_and_run(cx: &mut VisualTestContext) {
    settle(cx);
    assert!(run_question_shown(cx), "a run with unsaved text asks first");
    click(cx, "confirm-choice-1");
    settle(cx);
}

/// A run asked with unsaved text, up to the question box.
fn ask_to_run<'a>(
    cx: &'a mut TestAppContext,
    env: &LiveEnv,
    launcher: Arc<ScriptedLauncher>,
) -> (Entity<MainWindow>, &'a mut VisualTestContext) {
    let (shell, cx) = open_a(cx, env, launcher);
    set_editor_text(cx, &shell, EDITED);
    click(cx, "tb-run");
    settle(cx);
    assert!(run_question_shown(cx));
    assert!(!cx.has_pending_prompt(), "the question is the app's own");
    (shell, cx)
}

/// Nothing ran, the file is as it was and the typed text stays.
fn assert_nothing_happened(
    cx: &mut VisualTestContext,
    shell: &Entity<MainWindow>,
    env: &LiveEnv,
    launcher: &ScriptedLauncher,
    before: &str,
) {
    assert_eq!(launcher.launches(), 0);
    assert_eq!(fs::read_to_string(&env.mission_a).expect("read"), before);
    assert_eq!(editor_text(cx, shell), EDITED);
}

#[gpui_kit::test]
fn a_cancelled_run_question_keeps_the_text_and_does_not_run(cx: &mut TestAppContext) {
    let env = LiveEnv::new("gate-run-cancel");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let before = fs::read_to_string(&env.mission_a).expect("read");
    let (shell, cx) = ask_to_run(cx, &env, launcher.clone());

    click(cx, "confirm-choice-0");
    settle(cx);

    assert!(!run_question_shown(cx));
    assert_nothing_happened(cx, &shell, &env, &launcher, &before);
}

#[gpui_kit::test]
fn escape_and_return_on_the_run_question_do_not_run(cx: &mut TestAppContext) {
    let env = LiveEnv::new("gate-run-keys");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let before = fs::read_to_string(&env.mission_a).expect("read");
    let (shell, cx) = ask_to_run(cx, &env, launcher.clone());

    // The run key is behind the box and does nothing.
    cx.simulate_keystrokes("cmd-r");
    settle(cx);
    assert_eq!(launcher.launches(), 0, "cmd-r behind the box");

    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!run_question_shown(cx), "Escape closes the box");
    assert!(!cx.update(|_, app| shell.read(app).script_prompt_open));
    assert_nothing_happened(cx, &shell, &env, &launcher, &before);

    // Return as the box opens presses at most Cancel, which has the focus.
    click(cx, "tb-run");
    settle(cx);
    press_key(cx, "enter");
    settle(cx);
    assert!(!run_question_shown(cx), "Return pressed Cancel");
    assert_nothing_happened(cx, &shell, &env, &launcher, &before);
}

#[gpui_kit::test]
fn tab_and_return_choose_save_and_run(cx: &mut TestAppContext) {
    let env = LiveEnv::new("gate-run-tab");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (_shell, cx) = ask_to_run(cx, &env, launcher.clone());

    press_key(cx, "tab");
    settle(cx);
    press_key(cx, "enter");
    settle(cx);

    wait_until(cx, |_| launcher.launches() == 1);
    assert_eq!(fs::read_to_string(&env.mission_a).expect("read"), EDITED);
}
