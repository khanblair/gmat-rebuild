//! The Edit-menu and right-click entries for `ResourceTree`. The Edit menu reaches the focused
//! tree through the actions in `resource_tree_actions.rs`. A right click selects the row under the
//! pointer and opens a menu of the same commands; a disabled command shows disabled.

use gpui_kit::{
    Context, Entity, IntoElement, MouseButton, WeakEntity, Window,
    assets::IconName as LucideIcon,
    component::{
        Sizable as _,
        button::{Button, ButtonVariants as _},
        menu::{ContextMenu, ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem},
    },
};

use super::{
    resource_tree::ResourceTree,
    resource_tree_actions::{
        ResourceAdd, ResourceClone, ResourceCommand, ResourceDelete, ResourceRename,
    },
    resource_tree_model::{ResourceGroup, ResourceRow},
};

/// The "+" on the Resources section header. Its menu lists the types to add, one titled group per
/// GMAT resource group, and choosing one adds it as the type list does.
pub fn resource_add_button(tree: &Entity<ResourceTree>) -> impl IntoElement + use<> {
    let weak = tree.downgrade();
    Button::new("resource-tree-header-add")
        .small()
        .ghost()
        .icon(LucideIcon::Plus)
        .tooltip("Add a resource")
        .accessibility_label("Add a resource")
        .dropdown_menu(move |menu, _, cx| header_menu(menu, &weak, cx))
}

/// The header menu: each group with addable types is a titled block, and a separator follows it.
fn header_menu(
    menu: PopupMenu,
    weak: &WeakEntity<ResourceTree>,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let Some(tree) = weak.upgrade() else {
        return menu;
    };
    let groups: Vec<(ResourceGroup, Vec<String>)> = tree.read(cx).addable.clone();
    let groups: Vec<_> = groups
        .into_iter()
        .filter(|(_, types)| !types.is_empty())
        .collect();
    if groups.is_empty() {
        return menu
            .item(PopupMenuItem::new("No resource types are available to add.").disabled(true));
    }
    let last = groups.len() - 1;
    let mut menu = menu;
    for (position, (group, types)) in groups.into_iter().enumerate() {
        menu = menu.label(group.title());
        for type_name in types {
            menu = menu.item(type_item(weak, group, &type_name));
        }
        if position < last {
            menu = menu.separator();
        }
    }
    menu
}

fn type_item(
    weak: &WeakEntity<ResourceTree>,
    group: ResourceGroup,
    type_name: &str,
) -> PopupMenuItem {
    let weak = weak.clone();
    let type_name = type_name.to_owned();
    PopupMenuItem::new(type_name.clone()).on_click(move |_, _, cx| {
        let _ = weak.update(cx, |tree, cx| tree.choose_add(group, &type_name, cx));
    })
}

impl ResourceTree {
    pub(super) fn edit_add(
        &mut self,
        _: &ResourceAdd,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.perform(ResourceCommand::Add, window, cx);
    }

    pub(super) fn edit_clone(
        &mut self,
        _: &ResourceClone,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.perform(ResourceCommand::Clone, window, cx);
    }

    pub(super) fn edit_rename(
        &mut self,
        _: &ResourceRename,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.perform(ResourceCommand::Rename, window, cx);
    }

    pub(super) fn edit_delete(
        &mut self,
        _: &ResourceDelete,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.perform(ResourceCommand::Delete, window, cx);
    }

    /// A right click gives the tree focus and selects the resource under the pointer. A group
    /// row selects nothing.
    pub(super) fn select_for_menu(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_handle.focus(window, cx);
        self.focused_index = Some(index);
        match self.rows.get(index).cloned() {
            Some(ResourceRow::Item { index: item, .. }) => {
                let name = self.resources[item].name.clone();
                self.select(&name, cx);
            }
            _ => cx.notify(),
        }
    }
}

/// Wraps one row so a right click selects it and opens the row menu.
pub(super) fn with_row_menu<E>(
    row: E,
    index: usize,
    cx: &mut Context<ResourceTree>,
) -> ContextMenu<E>
where
    E: gpui_kit::InteractiveElement + gpui_kit::ParentElement + gpui_kit::Styled + 'static,
{
    let weak = cx.entity().downgrade();
    let select = weak.clone();
    row.on_mouse_down(MouseButton::Right, move |_, window, cx| {
        let _ = select.update(cx, |tree, cx| tree.select_for_menu(index, window, cx));
    })
    .context_menu(move |menu, _, cx| row_menu(menu, &weak, index, cx))
}

/// The row menu: every command, disabled when it does not apply now. A group row offers only
/// Add, so nothing in its menu can act on a resource selected elsewhere.
fn row_menu(
    menu: PopupMenu,
    weak: &WeakEntity<ResourceTree>,
    index: usize,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let Some(tree) = weak.upgrade() else {
        return menu;
    };
    let tree = tree.read(cx);
    let on_resource = matches!(tree.rows.get(index), Some(ResourceRow::Item { .. }));
    tree.menu_state()
        .into_iter()
        .filter(|(command, _)| on_resource || *command == ResourceCommand::Add)
        .fold(menu, |menu, (command, enabled)| {
            menu.item(command_item(weak, command, enabled))
        })
}

fn command_item(
    weak: &WeakEntity<ResourceTree>,
    command: ResourceCommand,
    enabled: bool,
) -> PopupMenuItem {
    let weak = weak.clone();
    PopupMenuItem::new(command.menu_label())
        .disabled(!enabled)
        .on_click(move |_, window, cx| {
            let _ = weak.update(cx, |tree, cx| tree.perform(command, window, cx));
        })
}
