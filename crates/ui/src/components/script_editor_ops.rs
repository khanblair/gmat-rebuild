//! Commands for the script editor: each one reads the text, applies a change or moves
//! the cursor, and reports the result in words. Kept apart from the view so the file
//! stays small.

use std::ops::Range;

use gpui_kit::{Context, Window, actions};

use super::{OpenBar, ScriptEditor, ScriptEditorEvent};
use crate::components::script_editor_model::{self as model, TextEdit};

const READ_ONLY_MESSAGE: &str = "The script is read only. Unlock it to edit.";

// The Edit menu and the right-click menu send these. Each one runs the matching command
// on the editor that has focus, or the editor the app shows.
actions!(
    script_editor,
    [
        ScriptFind,
        ScriptGoToLine,
        ScriptComment,
        ScriptIndent,
        ScriptOutdent,
        ScriptComplete,
        ScriptNextProblem,
        ScriptSaveAndSync,
    ]
);

/// Every command with a shortcut or a visible control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptCommand {
    Find,
    GoToLine,
    Comment,
    Indent,
    Outdent,
    Complete,
    NextProblem,
    Save,
    SaveAndSync,
    SyncAndRun,
}

impl ScriptCommand {
    /// Every command. The editor has no toolbar: the Edit menu, the right-click menu and the
    /// keys run them, and tests walk this list.
    pub const TOOLBAR: [ScriptCommand; 10] = [
        ScriptCommand::Find,
        ScriptCommand::GoToLine,
        ScriptCommand::Comment,
        ScriptCommand::Indent,
        ScriptCommand::Outdent,
        ScriptCommand::Complete,
        ScriptCommand::NextProblem,
        ScriptCommand::Save,
        ScriptCommand::SaveAndSync,
        ScriptCommand::SyncAndRun,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ScriptCommand::Find => "Find",
            ScriptCommand::GoToLine => "Go to line",
            ScriptCommand::Comment => "Comment",
            ScriptCommand::Indent => "Indent",
            ScriptCommand::Outdent => "Outdent",
            ScriptCommand::Complete => "Complete",
            ScriptCommand::NextProblem => "Next problem",
            ScriptCommand::Save => "Save",
            ScriptCommand::SaveAndSync => "Save and sync",
            ScriptCommand::SyncAndRun => "Sync and run",
        }
    }

    /// Shortcut in words, shown in the control's label.
    pub fn shortcut(self) -> &'static str {
        match self {
            ScriptCommand::Find => "Cmd+F",
            ScriptCommand::GoToLine => "Cmd+L",
            ScriptCommand::Comment => "Cmd+/",
            ScriptCommand::Indent => "Cmd+]",
            ScriptCommand::Outdent => "Cmd+[",
            ScriptCommand::Complete => "Ctrl+Space",
            ScriptCommand::NextProblem => "F8",
            ScriptCommand::Save => "Cmd+S",
            ScriptCommand::SaveAndSync => "Cmd+Shift+S",
            ScriptCommand::SyncAndRun => "Cmd+R",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            ScriptCommand::Find => "script-editor-find",
            ScriptCommand::GoToLine => "script-editor-go-to-line",
            ScriptCommand::Comment => "script-editor-comment",
            ScriptCommand::Indent => "script-editor-indent",
            ScriptCommand::Outdent => "script-editor-outdent",
            ScriptCommand::Complete => "script-editor-complete",
            ScriptCommand::NextProblem => "script-editor-next-problem",
            ScriptCommand::Save => "script-editor-save",
            ScriptCommand::SaveAndSync => "script-editor-save-and-sync",
            ScriptCommand::SyncAndRun => "script-editor-sync-and-run",
        }
    }
}

/// Maps a key press to a command. `platform` is Cmd on macOS.
pub fn command_for_key(
    key: &str,
    platform: bool,
    shift: bool,
    control: bool,
) -> Option<ScriptCommand> {
    match (key, platform, shift, control) {
        ("f", true, false, false) => Some(ScriptCommand::Find),
        ("l", true, false, false) => Some(ScriptCommand::GoToLine),
        ("/", true, false, false) => Some(ScriptCommand::Comment),
        ("]", true, false, false) => Some(ScriptCommand::Indent),
        ("[", true, false, false) => Some(ScriptCommand::Outdent),
        ("s", true, false, false) => Some(ScriptCommand::Save),
        ("s", true, true, false) => Some(ScriptCommand::SaveAndSync),
        ("r", true, false, false) => Some(ScriptCommand::SyncAndRun),
        ("space", false, false, true) => Some(ScriptCommand::Complete),
        ("f8", false, false, false) => Some(ScriptCommand::NextProblem),
        _ => None,
    }
}

/// One-based line number of the byte `offset`. Work is proportional to `offset`.
fn line_of(text: &str, offset: usize) -> usize {
    let offset = offset.min(text.len());
    text[..offset].matches('\n').count() + 1
}

impl ScriptEditor {
    /// Runs one command on this editor, as its key or its menu item does.
    pub fn run_command(
        &mut self,
        command: ScriptCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match command {
            ScriptCommand::Find => self.open_bar(OpenBar::Find, window, cx),
            ScriptCommand::GoToLine => self.open_bar(OpenBar::GoTo, window, cx),
            ScriptCommand::Comment => {
                self.apply_text_edit(model::toggle_comment, "Toggled comment", window, cx)
            }
            ScriptCommand::Indent => self.apply_text_edit(
                |text, sel| model::change_indent(text, sel, false),
                "Indented",
                window,
                cx,
            ),
            ScriptCommand::Outdent => self.apply_text_edit(
                |text, sel| model::change_indent(text, sel, true),
                "Outdented",
                window,
                cx,
            ),
            ScriptCommand::Complete => self.open_completions(cx),
            ScriptCommand::NextProblem => self.next_problem(cx),
            ScriptCommand::Save => cx.emit(ScriptEditorEvent::Save),
            ScriptCommand::SaveAndSync => cx.emit(ScriptEditorEvent::SaveAndSync),
            ScriptCommand::SyncAndRun => cx.emit(ScriptEditorEvent::SyncAndRun),
        }
    }

    /// Applies `edit` as one undoable replace, then selects the new text.
    fn replace_range(&mut self, edit: TextEdit, window: &mut Window, cx: &mut Context<Self>) {
        let select = edit.selection_after();
        self.editor.update(cx, |state, cx| {
            state.set_selected_range(edit.range, cx);
            state.replace(edit.replacement, window, cx);
            state.set_selected_range(select, cx);
        });
    }

    fn apply_text_edit(
        &mut self,
        build: impl FnOnce(&str, Range<usize>) -> Option<TextEdit>,
        done: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_read_only() {
            self.set_status(READ_ONLY_MESSAGE, cx);
            return;
        }
        let text = self.text(cx);
        let selection = self.editor.read(cx).selected_range();
        let Some(edit) = build(&text, selection) else {
            return;
        };
        self.replace_range(edit, window, cx);
        self.set_status(done, cx);
    }

    fn open_bar(&mut self, bar: OpenBar, window: &mut Window, cx: &mut Context<Self>) {
        self.open_bar = Some(bar);
        match bar {
            OpenBar::Find => self
                .find_input
                .update(cx, |state, cx| state.focus(window, cx)),
            OpenBar::GoTo => self
                .goto_input
                .update(cx, |state, cx| state.focus(window, cx)),
        }
        cx.notify();
    }

    /// Moves to the next match after the cursor, wrapping to the top.
    pub(super) fn find_next(&mut self, cx: &mut Context<Self>) {
        let needle = self.find_input.read(cx).value().to_string();
        let text = self.text(cx);
        let from = self.editor.read(cx).selected_range().end;
        match model::find_next(&text, &needle, from, self.case_sensitive) {
            Some(range) => {
                let line = line_of(&text, range.start);
                self.editor
                    .update(cx, |state, cx| state.set_selected_range(range, cx));
                self.set_status(format!("Found on line {line}"), cx);
            }
            None => self.set_status(format!("No match for \"{needle}\""), cx),
        }
    }

    /// Replaces the selection if it is a match, then moves to the next match.
    pub(super) fn replace_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_read_only() {
            self.set_status(READ_ONLY_MESSAGE, cx);
            return;
        }
        let needle = self.find_input.read(cx).value().to_string();
        let replacement = self.replace_input.read(cx).value().to_string();
        let text = self.text(cx);
        let selection = self.editor.read(cx).selected_range();
        let is_match = text.get(selection.clone()).is_some_and(|picked| {
            if self.case_sensitive {
                picked == needle
            } else {
                picked.eq_ignore_ascii_case(&needle)
            }
        });
        if is_match && !needle.is_empty() {
            let edit = TextEdit {
                range: selection,
                replacement,
            };
            self.replace_range(edit, window, cx);
        }
        self.find_next(cx);
    }

    /// Replaces every match in one undoable edit.
    pub(super) fn replace_everywhere(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_read_only() {
            self.set_status(READ_ONLY_MESSAGE, cx);
            return;
        }
        let needle = self.find_input.read(cx).value().to_string();
        let replacement = self.replace_input.read(cx).value().to_string();
        let text = self.text(cx);
        let (updated, count) =
            model::replace_all(&text, &needle, &replacement, self.case_sensitive);
        if count == 0 {
            self.set_status(format!("No match for \"{needle}\""), cx);
            return;
        }
        let edit = TextEdit {
            range: 0..text.len(),
            replacement: updated,
        };
        self.replace_range(edit, window, cx);
        self.set_status(format!("Replaced {count} matches"), cx);
    }

    pub(super) fn go_to_line_from_input(&mut self, cx: &mut Context<Self>) {
        let value = self.goto_input.read(cx).value().to_string();
        match value.trim().parse::<usize>() {
            Ok(line) => self.go_to_line(line, cx),
            Err(_) => self.set_status("Type a line number", cx),
        }
    }

    pub(super) fn go_to_line(&mut self, line: usize, cx: &mut Context<Self>) {
        let text = self.text(cx);
        match model::line_offset(&text, line) {
            Some(offset) => {
                self.editor
                    .update(cx, |state, cx| state.set_selected_range(offset..offset, cx));
                self.set_status(format!("Moved to line {line}"), cx);
            }
            None => {
                let total = line_of(&text, text.len());
                self.set_status(format!("The script has {total} lines"), cx);
            }
        }
    }

    pub(super) fn next_problem(&mut self, cx: &mut Context<Self>) {
        let text = self.text(cx);
        let line = line_of(&text, self.editor.read(cx).selected_range().end);
        let Some(index) = self.diagnostics.next_after(line) else {
            self.set_status("No problems in this script", cx);
            return;
        };
        self.go_to_diagnostic(index, cx);
    }

    /// Moves to a problem from the list and states it in words.
    pub(super) fn go_to_diagnostic(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(item) = self.diagnostics.items().get(index).cloned() else {
            return;
        };
        self.go_to_line(item.line, cx);
        self.set_status(
            format!(
                "{} on line {}: {}",
                item.severity.label(),
                item.line,
                item.message
            ),
            cx,
        );
    }

    /// Lists the names that fit the text before the cursor.
    pub(super) fn open_completions(&mut self, cx: &mut Context<Self>) {
        let text = self.text(cx);
        let cursor = self.editor.read(cx).selected_range().end;
        let start = model::line_start(&text, cursor);
        let before = text.get(start..cursor).unwrap_or("");
        self.completions = self.completion_source.items_for(before);
        self.completion_focus = self
            .completions
            .iter()
            .map(|_| cx.focus_handle().tab_stop(true))
            .collect();
        if self.completions.is_empty() {
            self.set_status("No names to complete here", cx);
        } else {
            self.set_status(format!("{} names to complete", self.completions.len()), cx);
        }
    }

    /// Inserts one listed name in place of the word typed before the cursor.
    pub(super) fn accept_completion(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_read_only() {
            self.set_status(READ_ONLY_MESSAGE, cx);
            return;
        }
        let Some(item) = self.completions.get(index).cloned() else {
            return;
        };
        let text = self.text(cx);
        let cursor = self.editor.read(cx).selected_range().end;
        let start = model::line_start(&text, cursor);
        let prefix = model::typed_prefix(text.get(start..cursor).unwrap_or(""));
        let from = cursor - prefix.len();
        let edit = TextEdit {
            range: from..cursor,
            replacement: item,
        };
        self.replace_range(edit, window, cx);
        self.completions.clear();
        self.completion_focus.clear();
        self.editor.update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    pub(super) fn close_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_bar = None;
        self.editor.update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_map_to_commands() {
        assert_eq!(
            command_for_key("f", true, false, false),
            Some(ScriptCommand::Find)
        );
        assert_eq!(
            command_for_key("s", true, true, false),
            Some(ScriptCommand::SaveAndSync)
        );
        assert_eq!(
            command_for_key("s", true, false, false),
            Some(ScriptCommand::Save)
        );
        assert_eq!(
            command_for_key("space", false, false, true),
            Some(ScriptCommand::Complete)
        );
        assert_eq!(command_for_key("f", false, false, false), None);
    }

    #[test]
    fn line_of_counts_from_one() {
        let text = "a\nb\nc";
        assert_eq!(line_of(text, 0), 1);
        assert_eq!(line_of(text, 2), 2);
        assert_eq!(line_of(text, 4), 3);
    }

    #[test]
    fn every_toolbar_command_has_label_shortcut_and_id() {
        for command in ScriptCommand::TOOLBAR {
            assert!(!command.label().is_empty());
            assert!(!command.shortcut().is_empty());
            assert!(command.id().starts_with("script-editor-"));
        }
    }
}
