//! GMAT script editor: line numbers, undo and redo, find and replace, go to line,
//! comment and indent, diagnostics, and completion from caller-supplied names.
//!
//! The component reads and writes text only through its caller's calls. It writes no
//! files and runs no engine work; Save, Sync and Run are events for the caller.

use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, SharedString, Styled, Subscription, Window,
    base::input::{Diagnostic, DiagnosticSeverity as BaseSeverity},
    component::input::{
        Editor, EditorState, Indent, InputEvent, InputState, Outdent, Position, Replace, Search,
    },
    div, px,
};

use crate::{
    components::script_editor_model::{
        CompletionSource, DiagnosticList, DiagnosticSeverity, ScriptDiagnostic, ScriptSyncState,
    },
    tokens::SPACE_2,
};

#[path = "script_editor_ops.rs"]
mod ops;
#[path = "script_editor_rows.rs"]
mod rows;

pub use ops::{
    ScriptCommand, ScriptComment, ScriptComplete, ScriptFind, ScriptGoToLine, ScriptIndent,
    ScriptNextProblem, ScriptOutdent, ScriptSaveAndSync, command_for_key,
};

/// Events the caller handles. The editor never writes a file or starts a run itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptEditorEvent {
    /// The text changed by typing or by an edit command.
    TextChanged,
    /// Cmd+Shift+S: save the script and sync it with the GUI.
    SaveAndSync,
    /// Cmd+S: save the script.
    Save,
    /// Cmd+R: sync, then run the mission.
    SyncAndRun,
}

/// Mark for one problem: an underline across its line in the text widget.
fn line_mark(item: &ScriptDiagnostic) -> Diagnostic {
    let line = u32::try_from(item.line.saturating_sub(1)).unwrap_or(u32::MAX);
    let severity = match item.severity {
        DiagnosticSeverity::Error => BaseSeverity::Error,
        DiagnosticSeverity::Warning => BaseSeverity::Warning,
        DiagnosticSeverity::Info => BaseSeverity::Info,
    };
    Diagnostic::new(
        Position { line, character: 0 }..Position {
            line: line.saturating_add(1),
            character: 0,
        },
        item.message.clone(),
    )
    .with_severity(severity)
}

/// Which bar sits above the text. Only one is open at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OpenBar {
    Find,
    GoTo,
}

/// Keyboard controls in the find and go-to bars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptBarControl {
    FindNext,
    Replace,
    ReplaceAll,
    Close,
    GoTo,
}

/// Editor for one GMAT script.
pub struct ScriptEditor {
    bar_focus: Vec<(ScriptBarControl, FocusHandle)>,
    editor: Entity<EditorState>,
    find_input: Entity<InputState>,
    replace_input: Entity<InputState>,
    goto_input: Entity<InputState>,
    sync: ScriptSyncState,
    diagnostics: DiagnosticList,
    diagnostic_focus: Vec<FocusHandle>,
    completion_source: CompletionSource,
    completions: Vec<String>,
    completion_focus: Vec<FocusHandle>,
    open_bar: Option<OpenBar>,
    case_sensitive: bool,
    status: SharedString,
    /// The status line below the text. Escape moves focus here, out of the text.
    status_focus: FocusHandle,
    _subs: Vec<Subscription>,
}

impl EventEmitter<ScriptEditorEvent> for ScriptEditor {}

impl ScriptEditor {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let editor = cx.new(|cx| EditorState::new(window, cx).line_number(true));
        let find_input = cx.new(|cx| InputState::new(window, cx).placeholder("Find"));
        let replace_input = cx.new(|cx| InputState::new(window, cx).placeholder("Replace with"));
        let goto_input = cx.new(|cx| InputState::new(window, cx).placeholder("Line number"));

        let subs = vec![
            cx.subscribe(&editor, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.emit(ScriptEditorEvent::TextChanged);
                }
            }),
            cx.subscribe(&find_input, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.find_next(cx);
                }
            }),
            cx.subscribe(&goto_input, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.go_to_line_from_input(cx);
                }
            }),
        ];

        let bar_focus = [
            ScriptBarControl::FindNext,
            ScriptBarControl::Replace,
            ScriptBarControl::ReplaceAll,
            ScriptBarControl::Close,
            ScriptBarControl::GoTo,
        ]
        .into_iter()
        .map(|control| (control, cx.focus_handle().tab_stop(true)))
        .collect();

        Self {
            bar_focus,
            editor,
            find_input,
            replace_input,
            goto_input,
            sync: ScriptSyncState::Synchronized,
            diagnostics: DiagnosticList::default(),
            diagnostic_focus: Vec::new(),
            completion_source: CompletionSource::default(),
            completions: Vec::new(),
            completion_focus: Vec::new(),
            open_bar: None,
            case_sensitive: false,
            status: SharedString::default(),
            status_focus: cx.focus_handle().tab_stop(true),
            _subs: subs,
        }
    }

    /// Replaces the whole script text. The caller owns the text; this does not save it.
    pub fn set_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |state, cx| {
            state.set_value(text.to_owned(), window, cx);
        });
    }

    /// Current script text. Copies the whole script, so call it on a command, not per key.
    pub fn text(&self, cx: &gpui_kit::App) -> SharedString {
        self.editor.read(cx).value()
    }

    /// Sets the sync state. Read-only blocks typing and every edit command.
    pub fn set_sync_state(
        &mut self,
        sync: ScriptSyncState,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sync = sync;
        let read_only = sync.blocks_editing();
        self.editor
            .update(cx, |state, cx| state.set_readonly(read_only, cx));
        cx.notify();
    }

    pub fn sync_state(&self) -> ScriptSyncState {
        self.sync
    }

    /// Sets the problems for the script. They are sorted by line.
    pub fn set_diagnostics(&mut self, items: Vec<ScriptDiagnostic>, cx: &mut Context<Self>) {
        self.diagnostics = DiagnosticList::new(items);
        self.diagnostic_focus = self
            .diagnostics
            .items()
            .iter()
            .map(|_| cx.focus_handle().tab_stop(true))
            .collect();
        // Replace the marks in the text widget: one underline per problem line.
        let marks = self.diagnostics.items().to_vec();
        self.editor.update(cx, |state, _| {
            if let Some(set) = state.diagnostics_mut() {
                set.clear();
                marks.iter().for_each(|item| set.push(line_mark(item)));
            }
        });
        cx.notify();
    }

    /// One-based lines that carry a mark in the text widget, sorted.
    pub fn marked_lines(&self, cx: &gpui_kit::App) -> Vec<usize> {
        let state = self.editor.read(cx);
        let text = state.value();
        let Some(set) = state.diagnostics() else {
            return Vec::new();
        };
        let mut lines: Vec<usize> = set
            .iter()
            .map(|entry| {
                let offset = entry.range.start.min(text.len());
                text[..offset].matches('\n').count() + 1
            })
            .collect();
        lines.sort_unstable();
        lines.dedup();
        lines
    }

    pub fn diagnostics(&self) -> &DiagnosticList {
        &self.diagnostics
    }

    /// Sets the names offered by completion. Only these names are ever offered.
    pub fn set_completion_source(&mut self, source: CompletionSource) {
        self.completion_source = source;
    }

    /// Sets whether find and replace match case.
    pub fn set_case_sensitive(&mut self, case_sensitive: bool, cx: &mut Context<Self>) {
        self.case_sensitive = case_sensitive;
        cx.notify();
    }

    /// Message shown under the toolbar: the last action's result, in words.
    pub fn status(&self) -> &SharedString {
        &self.status
    }

    pub fn is_read_only(&self) -> bool {
        self.sync.blocks_editing()
    }

    /// Read-only flag of the text widget itself (not the view's sync state).
    pub fn text_widget_read_only(&self, cx: &gpui_kit::App) -> bool {
        self.editor.read(cx).presentation().is_readonly()
    }

    /// Window-pixel bounds of the text area. Tests use it to check the editor's height.
    #[doc(hidden)]
    pub fn text_area_bounds(&self, cx: &gpui_kit::App) -> gpui_kit::Bounds<gpui_kit::Pixels> {
        self.editor.read(cx).input_bounds()
    }

    /// Focus handle for the status line, where Escape leaves the text. Tests use it.
    pub fn status_focus(&self) -> &FocusHandle {
        &self.status_focus
    }

    /// Focus handle for a control in the find or go-to bar.
    pub fn bar_focus(&self, control: ScriptBarControl) -> Option<&FocusHandle> {
        self.bar_focus
            .iter()
            .find(|(c, _)| *c == control)
            .map(|(_, handle)| handle)
    }

    /// Whether the find bar is open.
    pub fn find_bar_open(&self) -> bool {
        self.open_bar == Some(OpenBar::Find)
    }

    /// Focus handle for the problem at `index` in the problem list.
    pub fn diagnostic_focus(&self, index: usize) -> Option<&FocusHandle> {
        self.diagnostic_focus.get(index)
    }

    /// Focus handle for the name at `index` in the completion list.
    pub fn completion_focus(&self, index: usize) -> Option<&FocusHandle> {
        self.completion_focus.get(index)
    }

    /// Moves keyboard focus into the script text.
    pub fn focus_editor(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |state, cx| state.focus(window, cx));
    }

    /// Names offered by completion right now (empty when the list is closed).
    pub fn completions(&self) -> &[String] {
        &self.completions
    }

    fn set_status(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.status = message.into();
        cx.notify();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let mods = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        if key == "escape" {
            self.leave_editor(window, cx);
            cx.stop_propagation();
            return;
        }
        if let Some(command) = command_for_key(key, mods.platform, mods.shift, mods.control) {
            self.run_command(command, window, cx);
            cx.stop_propagation();
        }
    }

    /// Runs one editor action in place of the text widget's own action, so that find,
    /// replace, indent and outdent use this component's bar and step size.
    fn take_action(&mut self, command: ScriptCommand, window: &mut Window, cx: &mut Context<Self>) {
        self.run_command(command, window, cx);
        cx.stop_propagation();
    }

    /// Escape moves focus to the status line, outside the text. Tab is not used for this
    /// because Tab inside the script indents, so Escape is the only keyboard way out.
    fn leave_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.status_focus.focus(window, cx);
    }
}

impl Render for ScriptEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Capture-phase action listeners run before the text widget's own bindings for
        // Cmd+F, Cmd+Shift+F, Cmd+] and Cmd+[, so there is one search and one indent step.
        let read_only = self.is_read_only();
        let mut column =
            crate::components::script_editor_menu::bind_commands(rows::column_root(cx), cx)
                .capture_action(cx.listener(|this, _: &Search, window, cx| {
                    this.take_action(ScriptCommand::Find, window, cx);
                }))
                .capture_action(cx.listener(|this, _: &Replace, window, cx| {
                    this.take_action(ScriptCommand::Find, window, cx);
                }))
                .capture_action(cx.listener(|this, _: &Indent, window, cx| {
                    this.take_action(ScriptCommand::Indent, window, cx);
                }))
                .capture_action(cx.listener(|this, _: &Outdent, window, cx| {
                    this.take_action(ScriptCommand::Outdent, window, cx);
                }))
                .on_key_down(cx.listener(Self::on_key_down));
        if let Some(bar) = self.open_bar {
            column = column.child(rows::render_bar(self, bar, cx));
        }
        // Lists sit above the text: Tab inside the text indents, so a list placed below
        // the text could not be reached by Tab.
        if !self.completions.is_empty() {
            column = column.child(rows::render_completions(self, cx));
        }
        if !self.diagnostics.is_empty() {
            column = column.child(rows::render_diagnostics(self, cx));
        }
        column = column.child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                // The Editor element resets the text widget's read-only flag to its own
                // builder value on every render, so the flag must be passed here.
                .child(
                    Editor::new(&self.editor)
                        .readonly(read_only)
                        .context_menu(move |menu, _, _| {
                            crate::components::script_editor_menu::context_menu(menu, read_only)
                        })
                        .size_full(),
                ),
        );
        column.child(rows::render_status(self, cx)).px(px(SPACE_2))
    }
}
