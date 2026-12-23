//! Edit-menu commands for the script editor, dispatched as actions, and the keyboard path
//! that must still run each command once per key press.

use gpui_kit::TestAppContext;
use ui::components::{ScriptComment, ScriptIndent};

mod common;
use common::script_editor::*;
use common::*;

fn bind_keys(cx: &mut gpui_kit::VisualTestContext) {
    cx.update(|_, app| ui::components::bind_script_editor_keys(app));
}

#[gpui_kit::test]
fn comment_action_comments_the_line_the_editor_shows(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, "Run;\n");
    focus_editor(cx, &editor);

    cx.dispatch_action(ScriptComment);
    settle(cx);

    assert!(
        text_of(cx, &editor).starts_with('%'),
        "Comment puts % at the start of the line"
    );
}

#[gpui_kit::test]
fn indent_action_indents_once(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, "a\n");
    focus_editor(cx, &editor);

    cx.dispatch_action(ScriptIndent);
    settle(cx);

    assert_eq!(text_of(cx, &editor), "   a\n", "one indent step");
}

#[gpui_kit::test]
fn indent_shortcut_runs_the_command_once(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    bind_keys(cx);
    set_text(cx, &editor, "a\n");
    focus_editor(cx, &editor);

    cx.simulate_keystrokes("cmd-]");
    settle(cx);

    assert_eq!(
        text_of(cx, &editor),
        "   a\n",
        "one key press indents by one step, not two"
    );
}

#[gpui_kit::test]
fn comment_action_does_nothing_while_the_script_is_read_only(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, "Run;\n");
    set_sync(cx, &editor, ui::components::ScriptSyncState::ReadOnly);
    focus_editor(cx, &editor);

    cx.dispatch_action(ScriptComment);
    settle(cx);

    assert_eq!(text_of(cx, &editor), "Run;\n", "read only text is kept");
}
