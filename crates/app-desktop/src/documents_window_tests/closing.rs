//! Closing the mission script's tab: it can close, it never drops unsaved text without an
//! answer, and it comes back when the script is asked for.

use std::fs;

use gpui_kit::{Modifiers, TestAppContext, VisualTestContext};

use super::*;

const EDITED: &str = "Create Spacecraft Sat;\nSat.SMA = 7000;\nBeginMissionSequence;\n";

fn click(cx: &mut VisualTestContext, id: &'static str) {
    let center = cx.update(|window, _| window.find(id).bounds().center());
    cx.simulate_click(center, Modifiers::default());
    settle(cx);
}

fn asked(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.try_find("confirm-choice-2").is_some())
}

fn close_mission(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) {
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.close_doc(DocKind::Script, MISSION_KEY, window, cx)
        });
    });
    settle(cx);
}

fn show_script(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) {
    cx.update(|_, cx| shell.update(cx, |this, cx| this.set_active_tab(WorkTab::Script, cx)));
    settle(cx);
}

fn editor_text(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> String {
    cx.update(|_, app| {
        let pane = shell.read(app).mission_pane.clone();
        pane.read(app).editor().read(app).text(app).to_string()
    })
}

fn type_in_editor(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) {
    wait_until(cx, |cx| editor_text(cx, shell) == ONE);
    cx.update(|window, cx| {
        let pane = shell.read(cx).mission_pane.clone();
        let editor = pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.set_text(EDITED, window, cx));
    });
    settle(cx);
}

#[gpui_kit::test]
fn a_clean_mission_tab_closes_with_no_question_and_reopens(cx: &mut TestAppContext) {
    let env = LiveEnv::new("doc-tabs-close-clean");
    let (shell, cx) = open_mission(cx, &env, ONE);
    wait_until(cx, |cx| editor_text(cx, &shell) == ONE);

    cx.update(|window, cx| {
        let work = shell.read(cx).work_focus().clone();
        work.focus(window, cx);
    });
    settle(cx);
    cx.simulate_keystrokes("cmd-w");
    settle(cx);

    assert!(!asked(cx) && !cx.has_pending_prompt());
    assert!(tab_keys(cx, &shell).is_empty(), "no open tabs");

    show_script(cx, &shell);
    assert_eq!(focused_key(cx, &shell).as_deref(), Some(MISSION_KEY));
    assert_eq!(editor_text(cx, &shell), ONE);
}

#[gpui_kit::test]
fn cancel_keeps_the_tab_and_the_unsaved_text(cx: &mut TestAppContext) {
    let env = LiveEnv::new("doc-tabs-close-cancel");
    let (shell, cx) = open_mission(cx, &env, ONE);
    type_in_editor(cx, &shell);

    close_mission(cx, &shell);
    assert!(asked(cx), "unsaved text is asked about");
    click(cx, "confirm-choice-0");

    assert!(!asked(cx));
    assert_eq!(focused_key(cx, &shell).as_deref(), Some(MISSION_KEY));
    assert_eq!(editor_text(cx, &shell), EDITED);
    assert_eq!(fs::read_to_string(&env.mission_a).expect("read"), ONE);

    // Escape is the same answer.
    close_mission(cx, &shell);
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!asked(cx));
    assert_eq!(editor_text(cx, &shell), EDITED);
    assert_eq!(tab_keys(cx, &shell).len(), 1);
}

#[gpui_kit::test]
fn discard_closes_the_tab_and_reopens_with_the_file_text(cx: &mut TestAppContext) {
    let env = LiveEnv::new("doc-tabs-close-discard");
    let (shell, cx) = open_mission(cx, &env, ONE);
    type_in_editor(cx, &shell);

    close_mission(cx, &shell);
    click(cx, "confirm-choice-1");

    wait_until(cx, |cx| tab_keys(cx, &shell).is_empty());
    assert_eq!(fs::read_to_string(&env.mission_a).expect("read"), ONE);
    show_script(cx, &shell);
    assert_eq!(editor_text(cx, &shell), ONE);
}

#[gpui_kit::test]
fn save_and_close_writes_the_file_then_closes(cx: &mut TestAppContext) {
    let env = LiveEnv::new("doc-tabs-close-save");
    let (shell, cx) = open_mission(cx, &env, ONE);
    type_in_editor(cx, &shell);

    close_mission(cx, &shell);
    click(cx, "confirm-choice-2");

    wait_until(cx, |cx| tab_keys(cx, &shell).is_empty());
    assert_eq!(fs::read_to_string(&env.mission_a).expect("read"), EDITED);

    // The mission's file in the Files section opens the same tab again.
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.open_listed_file("Alpha.script".to_owned(), window, cx)
        });
    });
    wait_until(cx, |cx| {
        focused_key(cx, &shell).as_deref() == Some(MISSION_KEY)
    });
    wait_until(cx, |cx| editor_text(cx, &shell) == EDITED);
}

#[gpui_kit::test]
fn a_save_that_fails_keeps_the_tab(cx: &mut TestAppContext) {
    let env = LiveEnv::new("doc-tabs-close-fail");
    let (shell, cx) = open_mission(cx, &env, ONE);
    type_in_editor(cx, &shell);

    fs::remove_file(&env.mission_a).expect("remove");
    close_mission(cx, &shell);
    click(cx, "confirm-choice-2");
    wait_until(cx, |cx| {
        cx.update(|_, app| {
            let pane = shell.read(app).mission_pane.clone();
            !pane.read(app).is_saving()
        })
    });
    settle(cx);

    assert_eq!(tab_keys(cx, &shell).len(), 1, "the text is nowhere else");
    assert_eq!(editor_text(cx, &shell), EDITED);
}
