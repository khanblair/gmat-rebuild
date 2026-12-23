//! Routes the script editor's Edit-menu actions to the editor the window shows. An editor that
//! has focus takes its action first and stops it, so this runs only when focus is elsewhere.

use gpui_kit::{Context, Div, InteractiveElement as _, Stateful, Window};
use ui::components::{
    ScriptCommand, ScriptComment, ScriptComplete, ScriptFind, ScriptGoToLine, ScriptIndent,
    ScriptNextProblem, ScriptOutdent, ScriptSaveAndSync,
};

use crate::actions::ShowScriptChanges;
use crate::panels::work_area::WorkTab;
use crate::shell::MainWindow;

/// Attaches the script command handlers to the window's root element.
pub(crate) fn bind(root: Stateful<Div>, cx: &mut Context<MainWindow>) -> Stateful<Div> {
    root.on_action(
        cx.listener(|this, _: &ShowScriptChanges, w, cx| this.script_show_changes(w, cx)),
    )
    .on_action(
        cx.listener(|this, _: &ScriptFind, w, cx| this.script_command(ScriptCommand::Find, w, cx)),
    )
    .on_action(cx.listener(|this, _: &ScriptGoToLine, w, cx| {
        this.script_command(ScriptCommand::GoToLine, w, cx)
    }))
    .on_action(cx.listener(|this, _: &ScriptComment, w, cx| {
        this.script_command(ScriptCommand::Comment, w, cx)
    }))
    .on_action(cx.listener(|this, _: &ScriptIndent, w, cx| {
        this.script_command(ScriptCommand::Indent, w, cx)
    }))
    .on_action(cx.listener(|this, _: &ScriptOutdent, w, cx| {
        this.script_command(ScriptCommand::Outdent, w, cx)
    }))
    .on_action(cx.listener(|this, _: &ScriptComplete, w, cx| {
        this.script_command(ScriptCommand::Complete, w, cx)
    }))
    .on_action(cx.listener(|this, _: &ScriptNextProblem, w, cx| {
        this.script_command(ScriptCommand::NextProblem, w, cx)
    }))
    .on_action(cx.listener(|this, _: &ScriptSaveAndSync, w, cx| {
        this.script_command(ScriptCommand::SaveAndSync, w, cx)
    }))
}

impl MainWindow {
    /// Runs one script command on the shown editor. Nothing happens while a dialog is open,
    /// with no mission open, or when the work area shows another tab (no editor is shown).
    pub(crate) fn script_command(
        &mut self,
        command: ScriptCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog_open() || self.mission_name().is_none() {
            return;
        }
        if !matches!(self.active_tab(), WorkTab::Script) {
            return;
        }
        let editor = self.script_pane.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.run_command(command, window, cx));
    }

    /// Edit > Show Changes: opens the comparison of the shown script. It only opens; the Hide
    /// control closes it. Nothing happens while a dialog is open, with no mission open, when
    /// another tab is shown, or when the pane holds no text to compare.
    pub(crate) fn script_show_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_open() || self.mission_name().is_none() {
            return;
        }
        if !matches!(self.active_tab(), WorkTab::Script) {
            return;
        }
        self.script_pane.update(cx, |pane, cx| {
            if !pane.diff_open() {
                pane.toggle_diff(window, cx);
            }
        });
    }
}
