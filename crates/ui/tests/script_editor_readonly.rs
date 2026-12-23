//! Read-only script: every edit path must leave the text unchanged. Each test checks one
//! path (typing, paste, cut, undo, indent, comment, replace, completion), and one test
//! checks that the same edits work again once the script is editable.

use gpui_kit::TestAppContext;
use ui::components::{CompletionSource, ScriptBarControl, ScriptCommand, ScriptSyncState};

mod common;
use common::script_editor::*;
use common::*;

const SCRIPT: &str = "Run;";

#[gpui_kit::test]
fn read_only_widget_flag_is_set_and_readable(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, SCRIPT);
    set_sync(cx, &editor, ScriptSyncState::ReadOnly);
    assert!(
        cx.update(|_, app| editor.read(app).text_widget_read_only(app)),
        "the text widget reports read-only after the next render too"
    );
    focus_editor(cx, &editor);
    settle(cx);
    assert!(
        cx.update(|_, app| editor.read(app).text_widget_read_only(app)),
        "render does not reset the read-only flag"
    );
}

#[gpui_kit::test]
fn read_only_blocks_typing(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, SCRIPT);
    set_sync(cx, &editor, ScriptSyncState::ReadOnly);
    focus_editor(cx, &editor);
    cx.simulate_keystrokes("x");
    settle(cx);
    assert_eq!(text_of(cx, &editor), SCRIPT, "typing");
}

#[gpui_kit::test]
fn read_only_blocks_backspace_and_delete(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, SCRIPT);
    set_sync(cx, &editor, ScriptSyncState::ReadOnly);
    focus_editor(cx, &editor);
    cx.simulate_keystrokes("cmd-down");
    press(cx, "backspace");
    press(cx, "delete");
    assert_eq!(text_of(cx, &editor), SCRIPT, "backspace and delete");
}

#[gpui_kit::test]
fn read_only_blocks_paste(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, SCRIPT);
    write_clipboard(cx, "Stop;");
    set_sync(cx, &editor, ScriptSyncState::ReadOnly);
    focus_editor(cx, &editor);
    cx.simulate_keystrokes("cmd-v");
    settle(cx);
    assert_eq!(text_of(cx, &editor), SCRIPT, "paste");
}

#[gpui_kit::test]
fn read_only_blocks_cut(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, SCRIPT);
    set_sync(cx, &editor, ScriptSyncState::ReadOnly);
    focus_editor(cx, &editor);
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_keystrokes("cmd-x");
    settle(cx);
    assert_eq!(text_of(cx, &editor), SCRIPT, "cut");
}

#[gpui_kit::test]
fn read_only_blocks_undo(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, SCRIPT);
    focus_editor(cx, &editor);
    cx.simulate_keystrokes("cmd-down");
    cx.simulate_keystrokes("x");
    settle(cx);
    assert_eq!(text_of(cx, &editor), "Run;x");
    set_sync(cx, &editor, ScriptSyncState::ReadOnly);
    focus_editor(cx, &editor);
    cx.simulate_keystrokes("cmd-z");
    settle(cx);
    assert_eq!(text_of(cx, &editor), "Run;x", "undo");
}

#[gpui_kit::test]
fn read_only_blocks_indent_and_outdent(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, SCRIPT);
    set_sync(cx, &editor, ScriptSyncState::ReadOnly);
    focus_editor(cx, &editor);
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_keystrokes("cmd-]");
    settle(cx);
    assert_eq!(text_of(cx, &editor), SCRIPT, "indent");
    cx.simulate_keystrokes("cmd-[");
    settle(cx);
    assert_eq!(text_of(cx, &editor), SCRIPT, "outdent");
}

#[gpui_kit::test]
fn read_only_blocks_comment(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, SCRIPT);
    set_sync(cx, &editor, ScriptSyncState::ReadOnly);
    focus_editor(cx, &editor);
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_keystrokes("cmd-/");
    settle(cx);
    assert_eq!(text_of(cx, &editor), SCRIPT, "comment");
    assert_eq!(
        status_of(cx, &editor),
        "The script is read only. Unlock it to edit."
    );
}

#[gpui_kit::test]
fn read_only_blocks_replace_and_replace_all(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, "Run;\nRun;\n");
    run_editor_command(cx, &editor, ScriptCommand::Find);
    cx.simulate_keystrokes("r u n");
    settle(cx);
    set_sync(cx, &editor, ScriptSyncState::ReadOnly);
    press_bar(cx, &editor, ScriptBarControl::Replace);
    assert_eq!(text_of(cx, &editor), "Run;\nRun;\n", "replace");
    press_bar(cx, &editor, ScriptBarControl::ReplaceAll);
    assert_eq!(text_of(cx, &editor), "Run;\nRun;\n", "replace all");
}

#[gpui_kit::test]
fn read_only_blocks_completion(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    cx.update(|_, app| {
        editor.update(app, |e, _| {
            e.set_completion_source(CompletionSource::new(vec!["Spacecraft".to_owned()]))
        })
    });
    set_text(cx, &editor, "Create Sp");
    focus_editor(cx, &editor);
    cx.simulate_keystrokes("cmd-down");
    cx.simulate_keystrokes("ctrl-space");
    settle(cx);
    assert_eq!(cx.update(|_, app| editor.read(app).completions().len()), 1);
    set_sync(cx, &editor, ScriptSyncState::ReadOnly);
    let item = cx.update(|_, app| editor.read(app).completion_focus(0).expect("item").clone());
    focus_on(cx, &item);
    press(cx, "enter");
    assert_eq!(text_of(cx, &editor), "Create Sp", "completion");
}

#[gpui_kit::test]
fn paste_works_when_not_read_only(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, SCRIPT);
    write_clipboard(cx, "Stop;");
    focus_editor(cx, &editor);
    cx.simulate_keystrokes("cmd-v");
    settle(cx);
    assert_eq!(
        text_of(cx, &editor),
        "Stop;Run;",
        "paste is the control for the read-only test"
    );
}

#[gpui_kit::test]
fn editing_works_again_when_not_read_only(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, SCRIPT);
    set_sync(cx, &editor, ScriptSyncState::ReadOnly);
    set_sync(cx, &editor, ScriptSyncState::Synchronized);
    focus_editor(cx, &editor);
    cx.simulate_keystrokes("x");
    settle(cx);
    assert_eq!(text_of(cx, &editor), "xRun;", "typing works after unlock");
}
