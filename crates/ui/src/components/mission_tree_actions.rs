//! Actions on the mission tree: select, move, expand, rename, delete, add and insert. Each action
//! ends in an event to the caller, or only changes what the tree shows. None of them changes the
//! command list.

use gpui_kit::{
    AppContext as _, Context, Entity, Focusable as _, Window, actions,
    component::input::{InputEvent, InputState},
};

use super::{
    mission_tree::{MissionRenameEdit, MissionTree},
    mission_tree_model::{AddPlace, MissionTreeEvent, check_command_name, command_at},
};

actions!(
    mission_tree,
    [
        CommandAppend,
        CommandInsertBefore,
        CommandInsertAfter,
        CommandRename,
        CommandDelete,
        CommandMoveUp,
        CommandMoveDown,
        CommandSummary,
    ]
);

/// The mission tree's commands. The Edit menu, the row menu and the actions above all run them
/// through [`MissionTree::perform`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandAction {
    Append,
    InsertBefore,
    InsertAfter,
    Rename,
    Delete,
    MoveUp,
    MoveDown,
    Summary,
}

impl CommandAction {
    /// Every command, in menu order.
    pub const ALL: [CommandAction; 8] = [
        CommandAction::Append,
        CommandAction::InsertBefore,
        CommandAction::InsertAfter,
        CommandAction::Rename,
        CommandAction::Delete,
        CommandAction::MoveUp,
        CommandAction::MoveDown,
        CommandAction::Summary,
    ];

    /// The label in the row menu and the Edit menu.
    pub fn menu_label(self) -> &'static str {
        match self {
            CommandAction::Append => "Append Command",
            CommandAction::InsertBefore => "Insert Command Before",
            CommandAction::InsertAfter => "Insert Command After",
            CommandAction::Rename => "Rename Command",
            CommandAction::Delete => "Delete Command",
            CommandAction::MoveUp => "Move Command Up",
            CommandAction::MoveDown => "Move Command Down",
            CommandAction::Summary => "Show Command Summary",
        }
    }
}

impl MissionTree {
    /// Whether a command that needs a selected command may run: one is selected and no rename is
    /// open. Adding is off while a category filter is set, as the buttons are.
    fn enabled(&self, action: CommandAction) -> bool {
        let has_target = self.selected.is_some() && self.rename.is_none();
        match action {
            CommandAction::Append => self.filter.is_none(),
            CommandAction::InsertBefore | CommandAction::InsertAfter => {
                self.filter.is_none() && has_target
            }
            CommandAction::Rename => {
                has_target
                    && self
                        .selected
                        .as_ref()
                        .and_then(|path| command_at(&self.commands, path))
                        .is_some_and(|command| command.can_rename)
            }
            CommandAction::Delete | CommandAction::Summary => has_target,
            CommandAction::MoveUp | CommandAction::MoveDown => {
                self.rename.is_none() && self.focused_index.is_some()
            }
        }
    }

    /// Each command with whether it is enabled now, in menu order.
    pub(super) fn menu_state(&self) -> Vec<(CommandAction, bool)> {
        CommandAction::ALL
            .iter()
            .map(|action| (*action, self.enabled(*action)))
            .collect()
    }

    /// Runs a command as its button or key does. A disabled command does nothing.
    pub fn perform(&mut self, action: CommandAction, window: &mut Window, cx: &mut Context<Self>) {
        if !self.enabled(action) {
            return;
        }
        match action {
            CommandAction::Append => self.open_add(AddPlace::Append, cx),
            CommandAction::InsertBefore => self.open_add_beside(AddPlace::InsertBefore, cx),
            CommandAction::InsertAfter => self.open_add_beside(AddPlace::InsertAfter, cx),
            CommandAction::Rename => self.start_rename(window, cx),
            CommandAction::Delete => self.request_delete(cx),
            CommandAction::MoveUp => self.request_move(true, cx),
            CommandAction::MoveDown => self.request_move(false, cx),
            CommandAction::Summary => self.request_summary(cx),
        }
    }
}

impl MissionTree {
    /// Selects the command at `path` and tells the caller. Does nothing if the path has no command.
    pub fn select(&mut self, path: &[usize], cx: &mut Context<Self>) {
        if command_at(&self.commands, path).is_some() {
            self.selected = Some(path.to_vec());
            cx.emit(MissionTreeEvent::Select {
                path: path.to_vec(),
            });
            cx.notify();
        }
    }

    /// Scrolls the sidebar so the selected command's row shows, on the next draw.
    pub fn reveal_selected(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self
            .rows
            .iter()
            .position(|row| self.selected.as_deref() == Some(row.path.as_slice()))
        else {
            return;
        };
        self.focused_index = Some(index);
        self.reveal = true;
        cx.notify();
    }

    /// Expands or collapses a branch. Does nothing for a command that is not a branch.
    pub fn toggle_branch(&mut self, path: &[usize], cx: &mut Context<Self>) {
        let is_branch = command_at(&self.commands, path).is_some_and(|command| command.is_branch);
        if !is_branch {
            return;
        }
        if !self.collapsed.remove(path) {
            self.collapsed.insert(path.to_vec());
        }
        self.rebuild_rows();
        cx.notify();
    }

    /// Moves the keyboard position to a row. A command row also selects its command.
    pub(super) fn move_focus(&mut self, next: usize, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let clamped = next.min(self.rows.len() - 1);
        self.focused_index = Some(clamped);
        self.scroll_to_row(clamped);
        self.reveal = true;
        let path = self.rows[clamped].path.clone();
        self.select(&path, cx);
        cx.notify();
    }

    /// Row activation: a branch toggles, and the command is selected.
    pub(super) fn activate_row(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(index).cloned() else {
            return;
        };
        self.focused_index = Some(index);
        if row.branch {
            self.toggle_branch(&row.path, cx);
        }
        self.select(&row.path, cx);
        cx.emit(MissionTreeEvent::Activate {
            path: row.path.clone(),
        });
    }

    /// Opens an in-place rename of the selected command and moves focus into its name box.
    pub fn start_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.selected.clone() else {
            return;
        };
        let Some(current) = command_at(&self.commands, &path)
            .filter(|command| command.can_rename)
            .map(|command| command.name.clone())
        else {
            return;
        };
        self.pending_delete = None;
        self.adding = None;
        let input = cx.new(|cx| InputState::new(window, cx));
        input.update(cx, |state, cx| {
            state.set_value(current, window, cx);
        });
        let sub = cx.subscribe(
            &input,
            |this: &mut Self,
             input: Entity<InputState>,
             event: &InputEvent,
             cx: &mut Context<Self>| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    let text = input.read(cx).value().to_string();
                    this.commit_rename(&text, cx);
                }
            },
        );
        input.read(cx).focus_handle(cx).focus(window, cx);
        self.rename = Some(MissionRenameEdit {
            path,
            input,
            error: None,
            _sub: sub,
        });
        cx.notify();
    }

    /// Checks the text in the rename box, as the Save button does.
    pub fn submit_rename(&mut self, cx: &mut Context<Self>) {
        let text = self
            .rename
            .as_ref()
            .map(|edit| edit.input.read(cx).value().to_string());
        if let Some(text) = text {
            self.commit_rename(&text, cx);
        }
    }

    /// Checks `text` as the new name and, when it passes, tells the caller. A refused name keeps
    /// the edit open with the reason.
    pub fn commit_rename(&mut self, text: &str, cx: &mut Context<Self>) {
        let Some(edit) = self.rename.as_ref() else {
            return;
        };
        let path = edit.path.clone();
        let current = command_at(&self.commands, &path).map(|command| command.name.clone());
        match check_command_name(text) {
            Ok(new_name) => {
                if current.as_deref() != Some(new_name.as_str()) {
                    cx.emit(MissionTreeEvent::Rename { path, new_name });
                }
                self.rename = None;
                self.refocus_tree = true;
            }
            Err(error) => {
                if let Some(edit) = self.rename.as_mut() {
                    edit.error = Some(error);
                }
            }
        }
        cx.notify();
    }

    /// Ends the rename without changing the name, and gives focus back to the tree.
    pub fn cancel_rename(&mut self, cx: &mut Context<Self>) {
        self.rename = None;
        self.refocus_tree = true;
        cx.notify();
    }

    /// Asks the user to confirm deleting the selected command. Nothing is deleted yet.
    /// Asks the caller to move the focused command one place up or down. Nothing changes here.
    pub fn request_move(&mut self, up: bool, cx: &mut Context<Self>) {
        let Some(path) = self
            .focused_index
            .and_then(|index| self.rows.get(index))
            .map(|row| row.path.clone())
        else {
            return;
        };
        cx.emit(MissionTreeEvent::Move { path, up });
    }

    /// Asks the caller for the summary of the selected command. Does nothing with no selection.
    pub fn request_summary(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.selected.clone() {
            cx.emit(MissionTreeEvent::Summary { path });
        }
    }

    pub fn request_delete(&mut self, cx: &mut Context<Self>) {
        if self.rename.is_some() {
            return;
        }
        if let Some(path) = self.selected.clone() {
            self.pending_delete = Some(path);
            self.adding = None;
            cx.notify();
        }
    }

    /// Closes the delete confirmation without deleting.
    pub fn cancel_delete(&mut self, cx: &mut Context<Self>) {
        self.pending_delete = None;
        cx.notify();
    }

    /// The user confirmed: tell the caller to delete the command.
    pub fn confirm_delete(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.pending_delete.take() {
            cx.emit(MissionTreeEvent::Delete { path });
        }
        cx.notify();
    }

    /// Opens the list of command types for `place`, or closes it when that list is already open.
    /// Nothing opens while a category filter is set, or for an insert with no selected command.
    pub fn open_add(&mut self, place: AddPlace, cx: &mut Context<Self>) {
        if self.adding.as_ref() == Some(&place) {
            self.adding = None;
            cx.notify();
            return;
        }
        if self.filter.is_some() || !self.add_place_is_valid(&place) {
            return;
        }
        self.adding = Some(place);
        self.pending_delete = None;
        cx.notify();
    }

    /// Whether the place names a command that exists, or is an append.
    pub(super) fn add_place_is_valid(&self, place: &AddPlace) -> bool {
        match place {
            AddPlace::Append => true,
            AddPlace::InsertBefore(path) | AddPlace::InsertAfter(path) => {
                command_at(&self.commands, path).is_some()
            }
        }
    }

    /// Closes the add list without adding.
    pub fn close_add(&mut self, cx: &mut Context<Self>) {
        self.adding = None;
        cx.notify();
    }

    /// The user picked a type from the open add list. The caller creates the command.
    pub fn choose_add(&mut self, type_name: &str, cx: &mut Context<Self>) {
        let Some(place) = self.adding.take() else {
            return;
        };
        let type_name = type_name.to_owned();
        let event = match place {
            AddPlace::Append => MissionTreeEvent::Append { type_name },
            AddPlace::InsertBefore(path) => MissionTreeEvent::InsertBefore { path, type_name },
            AddPlace::InsertAfter(path) => MissionTreeEvent::InsertAfter { path, type_name },
        };
        cx.emit(event);
        cx.notify();
    }

    /// Appends `type_name` as the header "+" menu does, without opening the add list first.
    /// Nothing is added while a category filter is set.
    pub fn choose_append(&mut self, type_name: &str, cx: &mut Context<Self>) {
        if self.filter.is_some() {
            return;
        }
        self.adding = Some(AddPlace::Append);
        self.pending_delete = None;
        self.choose_add(type_name, cx);
    }

    /// Keeps the row at `index` in view.
    pub(super) fn scroll_to_row(&self, index: usize) {
        self.scroll_handle
            .scroll_to_item(index, gpui_kit::ScrollStrategy::Top);
    }
}
