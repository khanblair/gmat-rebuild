//! The Edit-menu and right-click entries for `MissionTree`. The Edit menu reaches the focused tree
//! through the actions in `mission_tree_actions.rs`. A right click selects the row under the
//! pointer and opens a menu of the same commands; a disabled command shows disabled.

use gpui_kit::{
    Context, MouseButton, WeakEntity, Window,
    component::menu::{ContextMenu, ContextMenuExt as _, PopupMenu, PopupMenuItem},
};

use super::{
    mission_tree::MissionTree,
    mission_tree_actions::{
        CommandAction, CommandAppend, CommandDelete, CommandInsertAfter, CommandInsertBefore,
        CommandMoveDown, CommandMoveUp, CommandRename, CommandSummary,
    },
};

impl MissionTree {
    pub(super) fn edit_append(
        &mut self,
        _: &CommandAppend,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.perform(CommandAction::Append, window, cx);
    }

    pub(super) fn edit_insert_before(
        &mut self,
        _: &CommandInsertBefore,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.perform(CommandAction::InsertBefore, window, cx);
    }

    pub(super) fn edit_insert_after(
        &mut self,
        _: &CommandInsertAfter,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.perform(CommandAction::InsertAfter, window, cx);
    }

    pub(super) fn edit_rename(
        &mut self,
        _: &CommandRename,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.perform(CommandAction::Rename, window, cx);
    }

    pub(super) fn edit_delete(
        &mut self,
        _: &CommandDelete,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.perform(CommandAction::Delete, window, cx);
    }

    pub(super) fn edit_move_up(
        &mut self,
        _: &CommandMoveUp,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.perform(CommandAction::MoveUp, window, cx);
    }

    pub(super) fn edit_move_down(
        &mut self,
        _: &CommandMoveDown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.perform(CommandAction::MoveDown, window, cx);
    }

    pub(super) fn edit_summary(
        &mut self,
        _: &CommandSummary,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.perform(CommandAction::Summary, window, cx);
    }

    /// A right click gives the tree focus and selects the command on the row under the pointer.
    pub(super) fn select_for_menu(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_handle.focus(window, cx);
        self.focused_index = Some(index);
        match self.rows.get(index).map(|row| row.path.clone()) {
            Some(path) => self.select(&path, cx),
            None => cx.notify(),
        }
    }
}

/// Wraps one row so a right click selects it and opens the row menu.
pub(super) fn with_row_menu<E>(
    row: E,
    index: usize,
    cx: &mut Context<MissionTree>,
) -> ContextMenu<E>
where
    E: gpui_kit::InteractiveElement + gpui_kit::ParentElement + gpui_kit::Styled + 'static,
{
    let weak = cx.entity().downgrade();
    let select = weak.clone();
    row.on_mouse_down(MouseButton::Right, move |_, window, cx| {
        let _ = select.update(cx, |tree, cx| tree.select_for_menu(index, window, cx));
    })
    .context_menu(move |menu, _, cx| row_menu(menu, &weak, cx))
}

/// The row menu: every command, grouped, and disabled when it does not apply now.
fn row_menu(
    menu: PopupMenu,
    weak: &WeakEntity<MissionTree>,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let Some(tree) = weak.upgrade() else {
        return menu;
    };
    let states = tree.read(cx).menu_state();
    let mut menu = menu;
    for (action, enabled) in states {
        if matches!(
            action,
            CommandAction::InsertBefore
                | CommandAction::Rename
                | CommandAction::MoveUp
                | CommandAction::Summary
        ) {
            menu = menu.separator();
        }
        menu = menu.item(command_item(weak, action, enabled));
    }
    menu
}

fn command_item(
    weak: &WeakEntity<MissionTree>,
    action: CommandAction,
    enabled: bool,
) -> PopupMenuItem {
    let weak = weak.clone();
    PopupMenuItem::new(action.menu_label())
        .disabled(!enabled)
        .on_click(move |_, window, cx| {
            let _ = weak.update(cx, |tree, cx| tree.perform(action, window, cx));
        })
}
