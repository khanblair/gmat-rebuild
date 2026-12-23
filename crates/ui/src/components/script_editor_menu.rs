//! The script editor's menu commands: the actions the Edit menu sends, their key bindings,
//! and the right-click menu. The keys and the menu send the same actions, and each action
//! runs once on the editor that has focus.

use gpui_kit::{
    Action, App, Context, Div, InteractiveElement as _, KeyBinding,
    component::{input as text, native_menu::NativeMenu},
};

use super::script_editor::{
    ScriptCommand, ScriptComment, ScriptComplete, ScriptEditor, ScriptFind, ScriptGoToLine,
    ScriptIndent, ScriptNextProblem, ScriptOutdent, ScriptSaveAndSync,
};

/// The key context of the script editor. Its shortcuts apply only inside the editor.
const KEY_CONTEXT: &str = "ScriptEditor";

/// One row of the right-click menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ContextRow {
    Find,
    GoToLine,
    Comment,
    Indent,
    Outdent,
    Complete,
    NextProblem,
    SaveAndSync,
    Cut,
    Copy,
    Paste,
    SelectAll,
}

/// The right-click menu, in groups. A separator sits between groups.
const GROUPS: [&[ContextRow]; 3] = [
    &[
        ContextRow::Find,
        ContextRow::GoToLine,
        ContextRow::Comment,
        ContextRow::Indent,
        ContextRow::Outdent,
        ContextRow::Complete,
        ContextRow::NextProblem,
        ContextRow::SaveAndSync,
    ],
    &[ContextRow::Cut, ContextRow::Copy, ContextRow::Paste],
    &[ContextRow::SelectAll],
];

impl ContextRow {
    pub(crate) fn label(self) -> &'static str {
        match self {
            ContextRow::Find => "Find...",
            ContextRow::GoToLine => "Go to Line...",
            ContextRow::Comment => "Comment or Uncomment",
            ContextRow::Indent => "Indent",
            ContextRow::Outdent => "Outdent",
            ContextRow::Complete => "Complete",
            ContextRow::NextProblem => "Next Problem",
            ContextRow::SaveAndSync => "Save and Sync",
            ContextRow::Cut => "Cut",
            ContextRow::Copy => "Copy",
            ContextRow::Paste => "Paste",
            ContextRow::SelectAll => "Select All",
        }
    }

    /// Whether the row changes the text. Those rows are off while the script is read only.
    pub(crate) fn changes_text(self) -> bool {
        matches!(
            self,
            ContextRow::Comment
                | ContextRow::Indent
                | ContextRow::Outdent
                | ContextRow::Complete
                | ContextRow::Cut
                | ContextRow::Paste
        )
    }

    fn action(self) -> Box<dyn Action> {
        match self {
            ContextRow::Find => Box::new(ScriptFind),
            ContextRow::GoToLine => Box::new(ScriptGoToLine),
            ContextRow::Comment => Box::new(ScriptComment),
            ContextRow::Indent => Box::new(ScriptIndent),
            ContextRow::Outdent => Box::new(ScriptOutdent),
            ContextRow::Complete => Box::new(ScriptComplete),
            ContextRow::NextProblem => Box::new(ScriptNextProblem),
            ContextRow::SaveAndSync => Box::new(ScriptSaveAndSync),
            ContextRow::Cut => Box::new(text::Cut),
            ContextRow::Copy => Box::new(text::Copy),
            ContextRow::Paste => Box::new(text::Paste),
            ContextRow::SelectAll => Box::new(text::SelectAll),
        }
    }
}

/// Every row of the right-click menu, in menu order.
#[cfg(test)]
pub(crate) fn context_rows() -> Vec<ContextRow> {
    GROUPS
        .iter()
        .flat_map(|group| group.iter().copied())
        .collect()
}

/// Fills the text widget's right-click menu. The widget has one menu hook, so this replaces
/// its built-in items: the script commands, then the text items. Edits are off while
/// `read_only` is set.
pub(crate) fn context_menu(menu: NativeMenu, read_only: bool) -> NativeMenu {
    let mut menu = menu;
    for (index, group) in GROUPS.iter().enumerate() {
        if index > 0 {
            menu = menu.separator();
        }
        for row in group.iter() {
            let disabled = read_only && row.changes_text();
            menu = menu.menu_with_disabled(row.label(), disabled, row.action());
        }
    }
    menu
}

/// Shortcuts for the Edit menu. They apply inside the editor only, so typing elsewhere keeps
/// its own keys. Each key press reaches its command once: the editor's key handler takes it
/// first.
pub fn bind_script_editor_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-f", ScriptFind, Some(KEY_CONTEXT)),
        KeyBinding::new("cmd-l", ScriptGoToLine, Some(KEY_CONTEXT)),
        KeyBinding::new("cmd-/", ScriptComment, Some(KEY_CONTEXT)),
        KeyBinding::new("cmd-]", ScriptIndent, Some(KEY_CONTEXT)),
        KeyBinding::new("cmd-[", ScriptOutdent, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-space", ScriptComplete, Some(KEY_CONTEXT)),
        KeyBinding::new("f8", ScriptNextProblem, Some(KEY_CONTEXT)),
        KeyBinding::new("cmd-shift-s", ScriptSaveAndSync, Some(KEY_CONTEXT)),
    ]);
}

/// Runs one command for an Edit-menu action and stops the action there, so that the
/// application's own handler does not run it a second time.
fn run(
    this: &mut ScriptEditor,
    command: ScriptCommand,
    window: &mut gpui_kit::Window,
    cx: &mut Context<ScriptEditor>,
) {
    this.run_command(command, window, cx);
    cx.stop_propagation();
}

/// Sets the editor's key context and runs the menu actions on the editor.
pub(crate) fn bind_commands(column: Div, cx: &mut Context<ScriptEditor>) -> Div {
    column
        .key_context(KEY_CONTEXT)
        .on_action(cx.listener(|this, _: &ScriptFind, w, cx| run(this, ScriptCommand::Find, w, cx)))
        .on_action(
            cx.listener(|this, _: &ScriptGoToLine, w, cx| {
                run(this, ScriptCommand::GoToLine, w, cx)
            }),
        )
        .on_action(
            cx.listener(|this, _: &ScriptComment, w, cx| run(this, ScriptCommand::Comment, w, cx)),
        )
        .on_action(
            cx.listener(|this, _: &ScriptIndent, w, cx| run(this, ScriptCommand::Indent, w, cx)),
        )
        .on_action(
            cx.listener(|this, _: &ScriptOutdent, w, cx| run(this, ScriptCommand::Outdent, w, cx)),
        )
        .on_action(
            cx.listener(|this, _: &ScriptComplete, w, cx| {
                run(this, ScriptCommand::Complete, w, cx)
            }),
        )
        .on_action(cx.listener(|this, _: &ScriptNextProblem, w, cx| {
            run(this, ScriptCommand::NextProblem, w, cx)
        }))
        .on_action(cx.listener(|this, _: &ScriptSaveAndSync, w, cx| {
            run(this, ScriptCommand::SaveAndSync, w, cx)
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_click_menu_offers_the_commands_then_the_text_items() {
        let rows = context_rows();
        assert_eq!(rows.len(), 12);
        assert_eq!(rows.first(), Some(&ContextRow::Find));
        assert_eq!(rows.last(), Some(&ContextRow::SelectAll));
        assert!(rows.contains(&ContextRow::SaveAndSync));
        assert!(rows.contains(&ContextRow::Paste));
    }

    #[test]
    fn read_only_turns_off_only_the_edits() {
        let disabled: Vec<ContextRow> = context_rows()
            .into_iter()
            .filter(|row| row.changes_text())
            .collect();
        assert_eq!(
            disabled,
            vec![
                ContextRow::Comment,
                ContextRow::Indent,
                ContextRow::Outdent,
                ContextRow::Complete,
                ContextRow::Cut,
                ContextRow::Paste,
            ]
        );
        assert!(!ContextRow::Find.changes_text());
        assert!(!ContextRow::Copy.changes_text());
    }

    #[test]
    fn each_row_sends_the_action_the_edit_menu_uses() {
        assert_eq!(
            ContextRow::Comment.action().name(),
            ScriptComment.name(),
            "Comment in the right-click menu is the Edit menu's Comment"
        );
        assert_eq!(ContextRow::Copy.action().name(), text::Copy.name());
    }
}
