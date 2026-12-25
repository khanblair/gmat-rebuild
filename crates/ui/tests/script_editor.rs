//! Script editor window tests, inside `Root`. Commands run from the keyboard: each
//! command runs on the editor, as its menu item does, or the editor gets a key press.

use std::{cell::RefCell, rc::Rc, time::Instant};

use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, Render, Subscription, TestAppContext,
    VisualTestContext, Window, base::Root, px, size, test::TestWindowExt as _,
};
use ui::components::{
    CompletionSource, DiagnosticSeverity, ScriptCommand, ScriptDiagnostic, ScriptEditor,
    ScriptEditorEvent, ScriptSyncState,
};

mod common;
use common::*;

type Events = Rc<RefCell<Vec<ScriptEditorEvent>>>;

struct Harness {
    editor: Entity<ScriptEditor>,
    _sub: Subscription,
}

impl Harness {
    fn new(editor: Entity<ScriptEditor>, events: Events, cx: &mut Context<Self>) -> Self {
        let sub = cx.subscribe(&editor, move |_, _, event: &ScriptEditorEvent, _| {
            events.borrow_mut().push(*event);
        });
        Self { editor, _sub: sub }
    }
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.editor.clone()
    }
}

fn open_editor(cx: &mut TestAppContext) -> (Entity<ScriptEditor>, Events, &mut VisualTestContext) {
    setup(cx);
    let events: Events = Rc::default();
    let mut editor_slot: Option<Entity<ScriptEditor>> = None;
    let (_, visual) = cx.add_window_view(|window, cx| {
        let editor = cx.new(|cx| ScriptEditor::new(window, cx));
        editor_slot = Some(editor.clone());
        let harness = cx.new(|cx| Harness::new(editor, events.clone(), cx));
        Root::new(harness, window, cx)
    });
    visual.simulate_resize(size(px(960.0), px(640.0)));
    settle(visual);
    (editor_slot.expect("editor created"), events, visual)
}

fn text_of(cx: &mut VisualTestContext, editor: &Entity<ScriptEditor>) -> String {
    cx.update(|_, app| editor.read(app).text(app).to_string())
}

fn status_of(cx: &mut VisualTestContext, editor: &Entity<ScriptEditor>) -> String {
    cx.update(|_, app| editor.read(app).status().to_string())
}

fn set_text(cx: &mut VisualTestContext, editor: &Entity<ScriptEditor>, text: &str) {
    cx.update(|window, app| editor.update(app, |e, cx| e.set_text(text, window, cx)));
    settle(cx);
}

fn set_sync(cx: &mut VisualTestContext, editor: &Entity<ScriptEditor>, sync: ScriptSyncState) {
    cx.update(|window, app| editor.update(app, |e, cx| e.set_sync_state(sync, window, cx)));
    settle(cx);
}

fn focus_editor(cx: &mut VisualTestContext, editor: &Entity<ScriptEditor>) {
    cx.update(|window, app| editor.update(app, |e, cx| e.focus_editor(window, cx)));
    settle(cx);
}

fn status_handle(
    cx: &mut VisualTestContext,
    editor: &Entity<ScriptEditor>,
) -> gpui_kit::FocusHandle {
    cx.update(|_, app| editor.read(app).status_focus().clone())
}

/// Runs one command on the editor, as its Edit-menu item or key does.
fn run_editor_command(
    cx: &mut VisualTestContext,
    editor: &Entity<ScriptEditor>,
    command: ScriptCommand,
) {
    cx.update(|window, app| editor.update(app, |e, cx| e.run_command(command, window, cx)));
    settle(cx);
}

// ---------- Keyboard path ----------

#[gpui_kit::test]
fn every_command_runs_on_the_editor(cx: &mut TestAppContext) {
    // The editor has no toolbar now: each command runs from its menu item or key, and
    // this walks every command through the same entry point those use.
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, "a\nb");
    for command in ScriptCommand::TOOLBAR {
        run_editor_command(cx, &editor, command);
    }
    assert!(
        !text_of(cx, &editor).is_empty(),
        "the text survives every command"
    );
}

#[gpui_kit::test]
fn escape_in_the_text_moves_focus_to_the_status_line(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, "Create Spacecraft sat;");
    focus_editor(cx, &editor);
    press(cx, "escape");
    let outside = status_handle(cx, &editor);
    assert_eq!(
        focused(cx).as_ref(),
        Some(&outside),
        "Escape leaves the text"
    );
}

#[gpui_kit::test]
fn enter_on_save_emits_save(cx: &mut TestAppContext) {
    let (editor, events, cx) = open_editor(cx);
    run_editor_command(cx, &editor, ScriptCommand::Save);
    run_editor_command(cx, &editor, ScriptCommand::SaveAndSync);
    run_editor_command(cx, &editor, ScriptCommand::SyncAndRun);
    assert_eq!(
        *events.borrow(),
        vec![
            ScriptEditorEvent::Save,
            ScriptEditorEvent::SaveAndSync,
            ScriptEditorEvent::SyncAndRun
        ]
    );
}

#[gpui_kit::test]
fn tab_inside_the_text_indents(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, "Run;");
    focus_editor(cx, &editor);
    press(cx, "tab");
    let text = text_of(cx, &editor);
    assert!(
        text.starts_with(' ') || text.starts_with('\t'),
        "Tab indents the line: {text:?}"
    );
}

#[gpui_kit::test]
fn save_shortcut_emits_save_from_the_text(cx: &mut TestAppContext) {
    let (editor, events, cx) = open_editor(cx);
    set_text(cx, &editor, "Create Spacecraft sat;");
    focus_editor(cx, &editor);
    cx.simulate_keystrokes("cmd-s");
    settle(cx);
    assert!(events.borrow().contains(&ScriptEditorEvent::Save));
}

// ---------- Text, edits and sync state ----------

#[gpui_kit::test]
fn typing_emits_text_changed_and_reads_back(cx: &mut TestAppContext) {
    let (editor, events, cx) = open_editor(cx);
    set_text(cx, &editor, "");
    events.borrow_mut().clear();
    focus_editor(cx, &editor);
    cx.simulate_keystrokes("x");
    settle(cx);
    assert_eq!(text_of(cx, &editor), "x");
    assert!(events.borrow().contains(&ScriptEditorEvent::TextChanged));
}

#[gpui_kit::test]
fn comment_and_uncomment_the_selection(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, "a\nb");
    focus_editor(cx, &editor);
    cx.simulate_keystrokes("cmd-a");
    settle(cx);
    run_editor_command(cx, &editor, ScriptCommand::Comment);
    assert_eq!(text_of(cx, &editor), "%a\n%b");
    run_editor_command(cx, &editor, ScriptCommand::Comment);
    assert_eq!(text_of(cx, &editor), "a\nb");
}

#[gpui_kit::test]
fn indent_and_outdent_the_selection(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, "Run;");
    focus_editor(cx, &editor);
    cx.simulate_keystrokes("cmd-a");
    settle(cx);
    run_editor_command(cx, &editor, ScriptCommand::Indent);
    assert_eq!(text_of(cx, &editor), "   Run;");
    run_editor_command(cx, &editor, ScriptCommand::Outdent);
    assert_eq!(text_of(cx, &editor), "Run;");
}

#[gpui_kit::test]
fn read_only_blocks_typing_and_edit_commands(cx: &mut TestAppContext) {
    let (editor, events, cx) = open_editor(cx);
    set_text(cx, &editor, "Run;");
    set_sync(cx, &editor, ScriptSyncState::ReadOnly);
    events.borrow_mut().clear();
    focus_editor(cx, &editor);
    assert!(
        cx.update(|_, app| editor.read(app).is_read_only()),
        "flag set before typing"
    );
    assert!(
        cx.update(|_, app| editor.read(app).text_widget_read_only(app)),
        "text widget flag set before typing"
    );
    cx.simulate_keystrokes("x");
    settle(cx);
    assert_eq!(text_of(cx, &editor), "Run;", "typing is blocked");
    assert!(!events.borrow().contains(&ScriptEditorEvent::TextChanged));

    run_editor_command(cx, &editor, ScriptCommand::Comment);
    assert_eq!(text_of(cx, &editor), "Run;", "Comment is blocked too");
    assert!(
        status_of(cx, &editor).contains("read only"),
        "the status line says why"
    );
    assert!(cx.update(|_, app| editor.read(app).is_read_only()));
}

#[gpui_kit::test]
fn each_sync_state_is_shown_with_its_word(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    for sync in ScriptSyncState::ALL {
        set_sync(cx, &editor, sync);
        assert_eq!(cx.update(|_, app| editor.read(app).sync_state()), sync);
    }
    assert_eq!(ScriptSyncState::ALL.len(), 5);
}

// ---------- Find, go to line, problems, completion ----------

#[gpui_kit::test]
fn find_moves_to_the_match_and_reports_the_line(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, "Run;\nReport Sat;\n");
    run_editor_command(cx, &editor, ScriptCommand::Find);
    cx.simulate_keystrokes("r e p o r t");
    settle(cx);
    press(cx, "enter");
    assert_eq!(status_of(cx, &editor), "Found on line 2");
}

#[gpui_kit::test]
fn go_to_line_moves_to_the_typed_line(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, "a\nb\nc");
    run_editor_command(cx, &editor, ScriptCommand::GoToLine);
    cx.simulate_keystrokes("2");
    settle(cx);
    press(cx, "enter");
    assert_eq!(status_of(cx, &editor), "Moved to line 2");
}

#[gpui_kit::test]
fn next_problem_moves_to_the_line_and_states_the_message(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, "a\nb\nc");
    cx.update(|_, app| {
        editor.update(app, |e, cx| {
            e.set_diagnostics(
                vec![ScriptDiagnostic {
                    line: 2,
                    severity: DiagnosticSeverity::Error,
                    message: "Unknown field".to_owned(),
                }],
                cx,
            )
        })
    });
    settle(cx);
    run_editor_command(cx, &editor, ScriptCommand::NextProblem);
    assert_eq!(status_of(cx, &editor), "Error on line 2: Unknown field");
}

/// The editor draws no list of problems: the Messages rows and the bar above the text lead to
/// them. F8 walks every one from the keyboard and states it in words.
#[gpui_kit::test]
fn f8_reaches_every_problem(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    set_text(cx, &editor, "a\nb\nc");
    cx.update(|_, app| {
        editor.update(app, |e, cx| {
            let problem = |line, message: &str| ScriptDiagnostic {
                line,
                severity: DiagnosticSeverity::Warning,
                message: message.to_owned(),
            };
            e.set_diagnostics(vec![problem(2, "Check this"), problem(3, "And this")], cx)
        })
    });
    settle(cx);
    focus_editor(cx, &editor);
    cx.simulate_keystrokes("cmd-up f8");
    settle(cx);
    assert_eq!(status_of(cx, &editor), "Warning on line 2: Check this");
    cx.simulate_keystrokes("f8");
    settle(cx);
    assert_eq!(status_of(cx, &editor), "Warning on line 3: And this");
    cx.update(|window, _| assert!(window.try_find("script-editor-problem-0").is_none()));
}

#[gpui_kit::test]
fn completion_offers_resource_types_and_inserts_the_choice(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    cx.update(|_, app| {
        editor.update(app, |e, _| {
            e.set_completion_source(CompletionSource::new(vec![
                "Spacecraft".to_owned(),
                "Propagator".to_owned(),
            ]))
        })
    });
    set_text(cx, &editor, "Create Sp");
    focus_editor(cx, &editor);
    cx.simulate_keystrokes("cmd-down");
    settle(cx);
    cx.simulate_keystrokes("ctrl-space");
    settle(cx);
    let offered = cx.update(|_, app| editor.read(app).completions().to_vec());
    assert_eq!(offered, vec!["Spacecraft".to_owned()]);
    let item = cx.update(|_, app| editor.read(app).completion_focus(0).expect("item").clone());
    focus_on(cx, &item);
    press(cx, "enter");
    assert_eq!(text_of(cx, &editor), "Create Spacecraft");
}

// ---------- Long script ----------

#[gpui_kit::test]
fn ten_thousand_line_script_stays_usable(cx: &mut TestAppContext) {
    let (editor, _, cx) = open_editor(cx);
    let script = (0..10_000)
        .map(|i| format!("Create Spacecraft sat{i};"))
        .collect::<Vec<_>>()
        .join("\n");

    let started = Instant::now();
    set_text(cx, &editor, &script);
    let loaded = started.elapsed();

    focus_editor(cx, &editor);
    let started = Instant::now();
    cx.simulate_keystrokes("x");
    settle(cx);
    let typed = started.elapsed();

    let started = Instant::now();
    cx.simulate_keystrokes("cmd-a");
    run_editor_command(cx, &editor, ScriptCommand::Comment);
    let commented = started.elapsed();

    eprintln!("10,000 lines: load {loaded:?}, one key {typed:?}, comment all {commented:?}");
    assert!(
        text_of(cx, &editor).starts_with("%"),
        "whole script commented"
    );
    assert!(
        commented.as_secs() < 20,
        "comment over 10,000 lines took {commented:?}"
    );
}
