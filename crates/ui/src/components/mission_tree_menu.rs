//! The Edit-menu and right-click entries for `MissionTree`. The Edit menu reaches the focused tree
//! through the actions in `mission_tree_actions.rs`. A right click selects the row under the
//! pointer and opens a menu of the same commands; a disabled command shows disabled.

use gpui_kit::{
    App, Context, Entity, IntoElement, MouseButton, WeakEntity, Window,
    assets::IconName as LucideIcon,
    component::{
        Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        menu::{ContextMenu, ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem},
    },
};

use super::{
    mission_tree::MissionTree,
    mission_tree_actions::{
        CommandAction, CommandAppend, CommandDelete, CommandInsertAfter, CommandInsertBefore,
        CommandMoveDown, CommandMoveUp, CommandRename, CommandSummary,
    },
    mission_tree_groups::grouped_types,
};

/// The "+" on the Mission sequence section header. Its menu lists the command types, one titled
/// group per category, and choosing one appends it. It is off while a category filter is set,
/// as adding is.
pub fn mission_append_button(tree: &Entity<MissionTree>, cx: &App) -> impl IntoElement + use<> {
    let weak = tree.downgrade();
    let blocked = tree.read(cx).filter().is_some();
    Button::new("mission-tree-header-append")
        .small()
        .ghost()
        .icon(LucideIcon::Plus)
        .tooltip(if blocked {
            "Clear the category filter to add a command"
        } else {
            "Append a command"
        })
        .accessibility_label("Append a command")
        .disabled(blocked)
        .dropdown_menu(move |menu, _, cx| header_menu(menu, &weak, cx))
}

/// The filter button on the Mission sequence header. Its menu lists All and each category, with
/// the current choice checked. While a category filter is set, the button is filled, so the
/// filter is visible even when the menu is closed.
pub fn mission_filter_button(tree: &Entity<MissionTree>, cx: &App) -> impl IntoElement + use<> {
    let weak = tree.downgrade();
    let current = tree.read(cx).filter().map(str::to_owned);
    let label = match &current {
        Some(category) => format!("Filter commands: {category}"),
        None => "Filter commands by category".to_owned(),
    };
    let button = Button::new("mission-tree-header-filter")
        .small()
        .icon(LucideIcon::Funnel)
        .tooltip(label.clone())
        .accessibility_label(label);
    let button = if current.is_some() {
        button.primary()
    } else {
        button.ghost()
    };
    button.dropdown_menu(move |menu, _, cx| filter_menu(menu, &weak, cx))
}

/// The filter menu: All, then each category. The current choice is checked.
fn filter_menu(
    menu: PopupMenu,
    weak: &WeakEntity<MissionTree>,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let Some(tree) = weak.upgrade() else {
        return menu;
    };
    let (current, categories) = {
        let tree = tree.read(cx);
        (tree.filter().map(str::to_owned), tree.categories().to_vec())
    };
    let mut menu = menu.item(filter_item(weak, None, "All", current.is_none()));
    for category in categories {
        let checked = current.as_deref() == Some(category.as_str());
        menu = menu.item(filter_item(
            weak,
            Some(category.clone()),
            &category,
            checked,
        ));
    }
    menu
}

fn filter_item(
    weak: &WeakEntity<MissionTree>,
    choice: Option<String>,
    label: &str,
    checked: bool,
) -> PopupMenuItem {
    let weak = weak.clone();
    PopupMenuItem::new(label.to_owned())
        .checked(checked)
        .on_click(move |_, _, cx| {
            let _ = weak.update(cx, |tree, cx| tree.set_filter(choice.as_deref(), cx));
        })
}

/// The header menu: one titled block per category, with a separator between blocks.
fn header_menu(
    menu: PopupMenu,
    weak: &WeakEntity<MissionTree>,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let Some(tree) = weak.upgrade() else {
        return menu;
    };
    let types = tree.read(cx).command_types.clone();
    let groups = grouped_types(&types);
    if groups.is_empty() {
        return menu
            .item(PopupMenuItem::new("No command types are available to add.").disabled(true));
    }
    let last = groups.len() - 1;
    let mut menu = menu;
    for (position, (category, names)) in groups.into_iter().enumerate() {
        menu = menu.label(category);
        for type_name in names {
            menu = menu.item(append_item(weak, &type_name));
        }
        if position < last {
            menu = menu.separator();
        }
    }
    menu
}

fn append_item(weak: &WeakEntity<MissionTree>, type_name: &str) -> PopupMenuItem {
    let weak = weak.clone();
    let type_name = type_name.to_owned();
    PopupMenuItem::new(type_name.clone()).on_click(move |_, _, cx| {
        let _ = weak.update(cx, |tree, cx| tree.choose_append(&type_name, cx));
    })
}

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
