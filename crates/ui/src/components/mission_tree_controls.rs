//! Visible controls for `MissionTree`: the category filter, the toolbar, and the status lines for
//! rename, delete confirmation and the add list. Every enabled control is a Tab stop; a disabled
//! control has no focus handle, so Tab skips it.

use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::Input,
    },
    div, px,
};

use super::{
    mission_tree::MissionTree,
    mission_tree_model::{AddPlace, command_at, types_for_place},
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

impl MissionTree {
    /// A small button with a stable id. An enabled one is a Tab stop. A disabled one has no focus
    /// handle and emits nothing.
    fn control(
        &mut self,
        spec: ControlSpec,
        cx: &mut gpui_kit::Context<Self>,
        action: impl Fn(&mut MissionTree, &mut Window, &mut gpui_kit::Context<MissionTree>) + 'static,
    ) -> Button {
        let id = ElementId::Name(format!("mission-tree-{}", spec.key).into());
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

    /// One button per category, plus All to clear the filter. The active category is primary.
    pub(super) fn render_filters(&mut self, cx: &mut gpui_kit::Context<Self>) -> AnyElement {
        let active = self.filter.clone();
        let categories = self.categories.clone();
        let all = spec(
            "filter-all",
            "All",
            "Show every command, with no category filter",
            Look::Ghost,
            active.is_some(),
        );
        let all = self.control(all, cx, |this, _, cx| this.set_filter(None, cx));
        let mut line = h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .gap(px(SPACE_2))
            .text_size(px(TYPE_DENSE_SIZE))
            .child(all);
        for (position, category) in categories.into_iter().enumerate() {
            let is_active = active.as_deref() == Some(category.as_str());
            let look = if is_active {
                Look::Primary
            } else {
                Look::Outline
            };
            let choice = spec(
                &format!("filter-{position}"),
                &category,
                format!("Show only {category} commands"),
                look,
                true,
            );
            let chosen = category.clone();
            let button = self.control(choice, cx, move |this, _, cx| {
                this.set_filter(Some(chosen.as_str()), cx);
            });
            line = line.child(button);
        }
        line.into_any_element()
    }

    /// Add, Insert before, Insert after, Rename and Delete. Adding is off while a category filter
    /// is set, and the insert and the rest need a selected command.
    pub(super) fn render_toolbar(&mut self, cx: &mut gpui_kit::Context<Self>) -> AnyElement {
        let has_target = self.selected.is_some() && self.rename.is_none();
        let can_add = self.filter.is_none();
        let mut append = spec(
            "append",
            "Append",
            "Append a command to the end of the sequence",
            Look::Outline,
            can_add,
        );
        append.icon = Some(LucideIcon::Plus);
        let append = self.control(append, cx, |this, _, cx| {
            this.open_add(AddPlace::Append, cx);
        });

        let before = spec(
            "insert-before",
            "Insert before",
            "Insert a command before the selected command",
            Look::Ghost,
            can_add && has_target,
        );
        let before = self.control(before, cx, |this, _, cx| {
            this.open_add_beside(AddPlace::InsertBefore, cx);
        });

        let after = spec(
            "insert-after",
            "Insert after",
            "Insert a command after the selected command",
            Look::Ghost,
            can_add && has_target,
        );
        let after = self.control(after, cx, |this, _, cx| {
            this.open_add_beside(AddPlace::InsertAfter, cx);
        });

        let (rename, delete) = self.rename_delete_buttons(has_target, cx);
        let summary = self.summary_button(has_target, cx);

        h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .gap(px(SPACE_2))
            .child(append)
            .child(before)
            .child(after)
            .child(rename)
            .child(delete)
            .child(summary)
            .into_any_element()
    }

    /// Shows the summary of the selected command. It needs a selected command.
    fn summary_button(&mut self, has_target: bool, cx: &mut gpui_kit::Context<Self>) -> Button {
        let mut summary = spec(
            "summary",
            "Summary",
            "Show the summary of the selected command",
            Look::Ghost,
            has_target,
        );
        summary.icon = Some(LucideIcon::FileText);
        self.control(summary, cx, |this, _, cx| this.request_summary(cx))
    }

    /// Rename and Delete. Both need a selected command and no open rename.
    fn rename_delete_buttons(
        &mut self,
        has_target: bool,
        cx: &mut gpui_kit::Context<Self>,
    ) -> (Button, Button) {
        let mut rename = spec(
            "rename",
            "Rename",
            "Rename the selected command",
            Look::Ghost,
            has_target
                && self
                    .selected
                    .as_ref()
                    .and_then(|path| super::mission_tree_model::command_at(&self.commands, path))
                    .is_some_and(|command| command.can_rename),
        );
        rename.icon = Some(LucideIcon::Pencil);
        let rename = self.control(rename, cx, |this, window, cx| this.start_rename(window, cx));

        let mut delete = spec(
            "delete",
            "Delete",
            "Delete the selected command",
            Look::Ghost,
            has_target,
        );
        delete.icon = Some(LucideIcon::Trash);
        let delete = self.control(delete, cx, |this, _, cx| this.request_delete(cx));
        (rename, delete)
    }

    /// Status lines between the toolbar and the list. Each is shown only when it applies.
    pub(super) fn render_status(&mut self, cx: &mut gpui_kit::Context<Self>) -> Vec<AnyElement> {
        let mut lines = Vec::new();
        if self.filter.is_some() {
            lines.push(
                div()
                    .text_size(px(TYPE_DENSE_SIZE))
                    .child("A category filter is on. Choose All to add or insert commands.")
                    .into_any_element(),
            );
        }
        if self.rename.is_some() {
            lines.push(self.rename_line(cx));
        }
        if let Some(path) = self.pending_delete.clone() {
            lines.push(self.delete_line(&path, cx));
        }
        if self.adding.is_some() {
            lines.push(self.add_line(cx));
        }
        lines
    }

    fn rename_line(&mut self, cx: &mut gpui_kit::Context<Self>) -> AnyElement {
        let Some(edit) = self.rename.as_ref() else {
            return div().into_any_element();
        };
        let input_state = edit.input.clone();
        let reason = edit.error.map(|error| error.message().to_owned());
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
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&input_state).aria_label("New name for the command")),
            )
            .child(save)
            .child(cancel);
        if let Some(reason) = reason {
            let text = format!("Name refused: {reason}");
            line = line.child(
                div()
                    .id("mission-tree-rename-error")
                    .test_support()
                    .aria_label(text.clone())
                    .child(text),
            );
        }
        line.into_any_element()
    }

    fn delete_line(&mut self, path: &[usize], cx: &mut gpui_kit::Context<Self>) -> AnyElement {
        let label = command_at(&self.commands, path).map_or_else(String::new, |command| {
            if command.name.is_empty() {
                command.type_name.clone()
            } else {
                command.name.clone()
            }
        });
        let mut confirm = spec(
            "confirm-delete",
            "Confirm delete",
            format!("Confirm: delete {label}"),
            Look::Primary,
            true,
        );
        confirm.icon = Some(LucideIcon::Trash);
        let confirm = self.control(confirm, cx, |this, _, cx| this.confirm_delete(cx));
        let cancel = self.control(
            spec(
                "cancel-delete",
                "Cancel",
                "Keep the command",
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
            .child(div().child(format!("Delete {label}? Commands after it move up.")))
            .child(confirm)
            .child(cancel)
            .into_any_element()
    }

    /// The types to add, one button each, and Cancel. Shown for the place in `adding`.
    fn add_line(&mut self, cx: &mut gpui_kit::Context<Self>) -> AnyElement {
        let question = match self.adding {
            Some(AddPlace::InsertBefore(_)) => "Insert a command before the selected command:",
            Some(AddPlace::InsertAfter(_)) => "Insert a command after the selected command:",
            _ => "Append a command:",
        };
        let types = types_for_place(&self.commands, &self.command_types, self.adding.as_ref());
        if types.is_empty() {
            return div()
                .text_size(px(TYPE_DENSE_SIZE))
                .child("No command types are available to add.")
                .into_any_element();
        }
        let mut line = h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .gap(px(SPACE_2))
            .text_size(px(TYPE_DENSE_SIZE))
            .child(div().child(question));
        for (position, type_name) in types.into_iter().enumerate() {
            let choice = spec(
                &format!("add-type-{position}"),
                &type_name,
                format!("Add {type_name}"),
                Look::Outline,
                true,
            );
            let chosen = type_name.clone();
            let button = self.control(choice, cx, move |this, _, cx| {
                this.choose_add(&chosen, cx);
            });
            line = line.child(button);
        }
        let cancel = self.control(
            spec(
                "add-cancel",
                "Cancel",
                "Close the list of command types",
                Look::Ghost,
                true,
            ),
            cx,
            |this, _, cx| this.close_add(cx),
        );
        line.child(cancel).into_any_element()
    }
}
