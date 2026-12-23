//! Actions on the resource tree: rename in place, delete with confirmation, add and clone.
//! Each action ends in an event to the caller. None of them changes the resource list.

use gpui_kit::{
    AppContext as _, Context, Entity, Focusable as _, Window, actions,
    component::input::{InputEvent, InputState},
};

use super::{
    resource_tree::{RenameEdit, ResourceTree},
    resource_tree_model::{ResourceGroup, ResourceTreeEvent},
};

actions!(
    resource_tree,
    [ResourceAdd, ResourceClone, ResourceRename, ResourceDelete]
);

/// The four tree actions. The Edit menu, the row menu and the actions above all run them through
/// [`ResourceTree::perform`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceCommand {
    Add,
    Clone,
    Rename,
    Delete,
}

impl ResourceCommand {
    /// Every command, in menu order.
    pub const ALL: [ResourceCommand; 4] = [
        ResourceCommand::Add,
        ResourceCommand::Clone,
        ResourceCommand::Rename,
        ResourceCommand::Delete,
    ];

    /// The label in the row menu and the Edit menu.
    pub fn menu_label(self) -> &'static str {
        match self {
            ResourceCommand::Add => "Add Resource",
            ResourceCommand::Clone => "Clone Resource",
            ResourceCommand::Rename => "Rename Resource",
            ResourceCommand::Delete => "Delete Resource",
        }
    }
}

impl ResourceTree {
    /// Whether a command with a target (Clone, Rename, Delete) may run: a resource is selected
    /// and no rename is open. Add is always allowed, as its button is.
    fn enabled(&self, command: ResourceCommand) -> bool {
        match command {
            ResourceCommand::Add => true,
            _ => self.selected.is_some() && self.rename.is_none(),
        }
    }

    /// Each command with whether it is enabled now, in menu order.
    pub(super) fn menu_state(&self) -> Vec<(ResourceCommand, bool)> {
        ResourceCommand::ALL
            .iter()
            .map(|command| (*command, self.enabled(*command)))
            .collect()
    }

    /// Runs a command as its button does. A disabled command does nothing.
    pub fn perform(
        &mut self,
        command: ResourceCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.enabled(command) {
            return;
        }
        match command {
            ResourceCommand::Add => self.toggle_add_list(cx),
            ResourceCommand::Clone => self.clone_selected(cx),
            ResourceCommand::Rename => self.start_rename(window, cx),
            ResourceCommand::Delete => self.request_delete(cx),
        }
    }
}

impl ResourceTree {
    /// Opens an in-place rename of the selected resource and moves focus into its name box.
    pub fn start_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(original) = self.selected.clone() else {
            return;
        };
        self.pending_delete = None;
        self.adding = false;
        let input = cx.new(|cx| InputState::new(window, cx));
        input.update(cx, |state, cx| {
            state.set_value(original.clone(), window, cx);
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
        self.rename = Some(RenameEdit {
            original,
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

    /// Ends the rename without changing the name, and gives focus back to the tree.
    pub fn cancel_rename(&mut self, cx: &mut Context<Self>) {
        self.rename = None;
        self.refocus_tree = true;
        cx.notify();
    }

    /// Asks the user to confirm deleting the selected resource. Nothing is deleted yet.
    pub fn request_delete(&mut self, cx: &mut Context<Self>) {
        if self.rename.is_some() {
            return;
        }
        if let Some(name) = self.selected.clone() {
            self.pending_delete = Some(name);
            cx.notify();
        }
    }

    /// Closes the delete confirmation without deleting.
    pub fn cancel_delete(&mut self, cx: &mut Context<Self>) {
        self.pending_delete = None;
        cx.notify();
    }

    /// The user confirmed: tell the caller to delete the named resource.
    pub fn confirm_delete(&mut self, cx: &mut Context<Self>) {
        if let Some(name) = self.pending_delete.take() {
            cx.emit(ResourceTreeEvent::Delete { name });
        }
        cx.notify();
    }

    /// Shows or hides the list of types to add.
    pub fn toggle_add_list(&mut self, cx: &mut Context<Self>) {
        self.adding = !self.adding;
        self.pending_delete = None;
        cx.notify();
    }

    /// The user picked a type to add. The caller chooses the new resource's name.
    pub fn choose_add(&mut self, group: ResourceGroup, type_name: &str, cx: &mut Context<Self>) {
        self.adding = false;
        cx.emit(ResourceTreeEvent::Add {
            group,
            type_name: type_name.to_owned(),
        });
        cx.notify();
    }

    /// Asks the caller to copy the selected resource. Does nothing with no selection.
    pub fn clone_selected(&mut self, cx: &mut Context<Self>) {
        if self.rename.is_some() {
            return;
        }
        if let Some(name) = self.selected.clone() {
            cx.emit(ResourceTreeEvent::Clone { name });
        }
    }
}
