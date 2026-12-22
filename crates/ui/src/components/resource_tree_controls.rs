//! Visible controls for `ResourceTree`: the toolbar, the add-type list, the delete confirmation and
//! the rename status line. Every control is a Tab stop, and a disabled control is not.

use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
    },
    div, px,
};

use super::{
    resource_tree::ResourceTree, resource_tree_model::ResourceGroup, resource_tree_rows::group_icon,
};
use crate::tokens::{SPACE_2, TYPE_DENSE_SIZE};

/// The kind of styling a control gets.
#[derive(Clone, Copy)]
enum Look {
    Outline,
    Primary,
    Ghost,
}

/// What a control shows and says. Built with [`spec`] and the setters below.
struct ControlSpec {
    key: String,
    label: String,
    aria: String,
    icon: Option<LucideIcon>,
    look: Look,
    enabled: bool,
}

fn spec(key: &str, label: &str, aria: impl Into<String>, look: Look, enabled: bool) -> ControlSpec {
    ControlSpec {
        key: key.to_owned(),
        label: label.to_owned(),
        aria: aria.into(),
        icon: None,
        look,
        enabled,
    }
}

impl ResourceTree {
    /// A small button with a stable id. An enabled one is a Tab stop. A disabled one has no focus
    /// handle, so Tab skips it, and it emits nothing.
    fn control(
        &mut self,
        spec: ControlSpec,
        cx: &mut gpui_kit::Context<Self>,
        action: impl Fn(&mut ResourceTree, &mut Window, &mut gpui_kit::Context<ResourceTree>) + 'static,
    ) -> Button {
        let id = ElementId::Name(format!("resource-tree-{}", spec.key).into());
        let mut button = Button::new(id)
            .small()
            .label(spec.label)
            .accessibility_label(spec.aria);
        if let Some(icon) = spec.icon {
            button = button.icon(icon);
        }
        if spec.enabled {
            let handle = self.handle(&spec.key, cx);
            button = button.track_focus(&handle).tab_stop(true);
        }
        let enabled = spec.enabled;
        let weak = cx.entity().downgrade();
        let button =
            button
                .disabled(!enabled)
                .on_click(move |_, window: &mut Window, cx: &mut App| {
                    if enabled {
                        let _ = weak.update(cx, |this, cx| action(this, window, cx));
                    }
                });
        match spec.look {
            Look::Outline => button.outline(),
            Look::Primary => button.primary(),
            Look::Ghost => button.ghost(),
        }
    }

    /// Add, Clone, Rename and Delete. Clone, Rename and Delete need a selected resource.
    pub(super) fn render_toolbar(
        &mut self,
        cx: &mut gpui_kit::Context<Self>,
    ) -> impl IntoElement + use<> {
        let has_target = self.selected.is_some() && self.rename.is_none();
        let mut add = spec("add", "Add", "Add a resource", Look::Outline, true);
        add.icon = Some(LucideIcon::Plus);
        let add = self.control(add, cx, |this, _, cx| this.toggle_add_list(cx));

        let mut clone = spec(
            "clone",
            "Clone",
            "Clone the selected resource",
            Look::Ghost,
            has_target,
        );
        clone.icon = Some(LucideIcon::Copy);
        let clone = self.control(clone, cx, |this, _, cx| this.clone_selected(cx));

        let mut rename = spec(
            "rename",
            "Rename",
            "Rename the selected resource",
            Look::Ghost,
            has_target,
        );
        rename.icon = Some(LucideIcon::Pencil);
        let rename = self.control(rename, cx, |this, window, cx| this.start_rename(window, cx));

        let mut delete = spec(
            "delete",
            "Delete",
            "Delete the selected resource",
            Look::Ghost,
            has_target,
        );
        delete.icon = Some(LucideIcon::Trash);
        let delete = self.control(delete, cx, |this, _, cx| this.request_delete(cx));

        h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .gap(px(SPACE_2))
            .child(add)
            .child(clone)
            .child(rename)
            .child(delete)
    }

    /// Status lines between the toolbar and the list: the rename box's Save, Cancel and reason,
    /// the delete confirmation, and the add-type list. Each is shown only when it is open.
    pub(super) fn render_status(&mut self, cx: &mut gpui_kit::Context<Self>) -> Vec<AnyElement> {
        let mut lines = Vec::new();
        if self.rename.is_some() {
            lines.push(self.rename_line(cx));
        }
        if let Some(name) = self.pending_delete.clone() {
            lines.push(self.delete_line(&name, cx));
        }
        if self.adding {
            lines.push(self.add_line(cx));
        }
        lines
    }

    fn rename_line(&mut self, cx: &mut gpui_kit::Context<Self>) -> AnyElement {
        let reason = self
            .rename
            .as_ref()
            .and_then(|edit| edit.error)
            .map(|error| error.message().to_owned());
        let save = self.control(
            spec(
                "save",
                "Save name",
                "Save the new name",
                Look::Primary,
                true,
            ),
            cx,
            |this, _, cx| this.submit_rename(cx),
        );
        let cancel = self.control(
            spec(
                "rename-cancel",
                "Cancel",
                "Cancel the rename",
                Look::Ghost,
                true,
            ),
            cx,
            |this, _, cx| this.cancel_rename(cx),
        );
        let mut line = h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .gap(px(SPACE_2))
            .text_size(px(TYPE_DENSE_SIZE))
            .child(save)
            .child(cancel);
        if let Some(reason) = reason {
            let text = format!("Name refused: {reason}");
            line = line.child(
                div()
                    .id("resource-tree-rename-error")
                    .test_support()
                    .aria_label(text.clone())
                    .child(text),
            );
        }
        line.into_any_element()
    }

    fn delete_line(&mut self, name: &str, cx: &mut gpui_kit::Context<Self>) -> AnyElement {
        let mut confirm = spec(
            "confirm-delete",
            "Confirm delete",
            format!("Confirm: delete {name}"),
            Look::Primary,
            true,
        );
        confirm.icon = Some(LucideIcon::Trash);
        let confirm = self.control(confirm, cx, |this, _, cx| this.confirm_delete(cx));
        let cancel = self.control(
            spec(
                "cancel-delete",
                "Cancel",
                "Keep the resource",
                Look::Ghost,
                true,
            ),
            cx,
            |this, _, cx| this.cancel_delete(cx),
        );
        h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .gap(px(SPACE_2))
            .text_size(px(TYPE_DENSE_SIZE))
            .child(div().child(format!("Delete {name}?")))
            .child(confirm)
            .child(cancel)
            .into_any_element()
    }

    /// One button in the add-type list. It adds `type_name` to `group` when pressed.
    fn add_choice(
        &mut self,
        group: ResourceGroup,
        type_name: &str,
        cx: &mut gpui_kit::Context<Self>,
    ) -> Button {
        let mut choice = spec(
            &format!("add-{}-{type_name}", group_position(group)),
            type_name,
            format!("Add {type_name} to {}", group.title()),
            Look::Outline,
            true,
        );
        choice.icon = Some(group_icon(group));
        let chosen = type_name.to_owned();
        self.control(choice, cx, move |this, _, cx| {
            this.choose_add(group, &chosen, cx)
        })
    }

    fn add_line(&mut self, cx: &mut gpui_kit::Context<Self>) -> AnyElement {
        let choices = self.addable.clone();
        let mut buttons = Vec::new();
        for (group, types) in choices {
            for type_name in types {
                buttons.push(self.add_choice(group, &type_name, cx));
            }
        }
        if buttons.is_empty() {
            return div()
                .text_size(px(TYPE_DENSE_SIZE))
                .child("No resource types are available to add.")
                .into_any_element();
        }
        let cancel = self.control(
            spec(
                "add-cancel",
                "Cancel",
                "Close the list of types",
                Look::Ghost,
                true,
            ),
            cx,
            |this, _, cx| this.toggle_add_list(cx),
        );
        h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .gap(px(SPACE_2))
            .children(buttons)
            .child(cancel)
            .into_any_element()
    }
}

/// A group's place in GMAT's order, used to make control ids unique.
fn group_position(group: ResourceGroup) -> usize {
    ResourceGroup::ALL
        .iter()
        .position(|candidate| *candidate == group)
        .unwrap_or(usize::MAX)
}
