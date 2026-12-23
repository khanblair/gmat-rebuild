//! Find, replace, Cmd+F, and problem marks in the script editor, in a window.

use gpui_kit::TestAppContext;
use ui::components::{
    DiagnosticSeverity, ScriptBarControl, ScriptCommand, ScriptDiagnostic, ScriptEditor,
};

mod common;
use common::script_editor::*;
use common::*;

fn set_problems(
    cx: &mut gpui_kit::VisualTestContext,
    editor: &gpui_kit::Entity<ScriptEditor>,
    lines: &[usize],
) {
    let items = lines
        .iter()
        .map(|line| ScriptDiagnostic {
            line: *line,
            severity: DiagnosticSeverity::Error,
            message: "Problem".to_owned(),
        })
        .collect();
    cx.update(|_, app| editor.update(app, |e, cx| e.set_diagnostics(items, cx)));
    settle(cx);
}

fn marked(
    cx: &mut gpui_kit::VisualTestContext,
    editor: &gpui_kit::Entity<ScriptEditor>,
) -> Vec<usize> {
    cx.update(|_, app| editor.read(app).marked_lines(app))
}

// ---------- Find, then replace ----------

#[gpui_kit::test]
fn replace_current_replaces_the_selected_match_and_moves_on(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, "Run;\nRun;\n");
    run_editor_command(cx, &editor, ScriptCommand::Find);
    cx.simulate_keystrokes("r u n");
    settle(cx);
    press(cx, "enter");
    assert_eq!(status_of(cx, &editor), "Found on line 1");
    press(cx, "tab");
    cx.simulate_keystrokes("s t o p");
    settle(cx);
    press_bar(cx, &editor, ScriptBarControl::Replace);
    assert_eq!(
        text_of(cx, &editor),
        "stop;\nRun;\n",
        "first match replaced"
    );
    assert_eq!(
        status_of(cx, &editor),
        "Found on line 2",
        "moves to the next match"
    );
}

#[gpui_kit::test]
fn replace_all_replaces_every_match_in_one_edit(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, "Run;\nRun;\n");
    run_editor_command(cx, &editor, ScriptCommand::Find);
    cx.simulate_keystrokes("r u n");
    settle(cx);
    press(cx, "tab");
    cx.simulate_keystrokes("s t o p");
    settle(cx);
    press_bar(cx, &editor, ScriptBarControl::ReplaceAll);
    assert_eq!(text_of(cx, &editor), "stop;\nstop;\n");
    assert_eq!(status_of(cx, &editor), "Replaced 2 matches");
}

#[gpui_kit::test]
fn replace_all_with_no_match_says_so(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, "Run;\n");
    run_editor_command(cx, &editor, ScriptCommand::Find);
    cx.simulate_keystrokes("m i s s");
    settle(cx);
    press_bar(cx, &editor, ScriptBarControl::ReplaceAll);
    assert_eq!(text_of(cx, &editor), "Run;\n");
    assert_eq!(status_of(cx, &editor), "No match for \"miss\"");
}

#[gpui_kit::test]
fn find_next_button_moves_to_the_match(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, "a\nb\nRun;\n");
    run_editor_command(cx, &editor, ScriptCommand::Find);
    cx.simulate_keystrokes("r u n");
    settle(cx);
    press_bar(cx, &editor, ScriptBarControl::FindNext);
    assert_eq!(status_of(cx, &editor), "Found on line 3");
}

// ---------- Cmd+F inside the focused text ----------

#[gpui_kit::test]
fn cmd_f_inside_the_text_opens_our_find_bar_once(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, "Run;\n");
    focus_editor(cx, &editor);
    cx.simulate_keystrokes("cmd-f");
    settle(cx);
    assert!(
        cx.update(|_, app| editor.read(app).find_bar_open()),
        "Cmd+F opens the script editor's find bar"
    );
}

// ---------- Problem marks in the text widget ----------

#[gpui_kit::test]
fn problem_lines_are_marked_and_cleared(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, "a\nb\nc\n");
    assert!(marked(cx, &editor).is_empty(), "no marks at start");
    set_problems(cx, &editor, &[2]);
    assert_eq!(marked(cx, &editor), vec![2], "line 2 marked");
    set_problems(cx, &editor, &[1, 3]);
    assert_eq!(marked(cx, &editor), vec![1, 3], "marks replaced");
    set_problems(cx, &editor, &[]);
    assert!(marked(cx, &editor).is_empty(), "marks cleared");
}
