//! The list of `ResourceTree`: its virtual rows, each row's content and what a click does.

use std::{ops::Range, rc::Rc};

use gpui_kit::{
    AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _, Window,
    component::{ActiveTheme as _, input::Input, v_virtual_list},
    div,
    prelude::FluentBuilder as _,
    px, size,
};

use crate::{
    components::{
        outline_row::outline_row_frame,
        resource_tree::ResourceTree,
        resource_tree_menu::with_row_menu,
        resource_tree_model::ResourceRow,
        resource_tree_rows::{group_row_content, item_row_content, row_label},
    },
    kit::{reveal_row, row_height},
};

impl ResourceTree {
    pub(super) fn render_list(&mut self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let theme = cx.theme().clone();
        let row = row_height(cx);
        let item_sizes = Rc::new(
            self.rows
                .iter()
                .map(|_| size(px(0.0), px(row)))
                .collect::<Vec<_>>(),
        );
        let full = self.rows.len() as f32 * row;
        let entity = cx.entity().clone();
        let focus_handle = self.focus_handle.clone();
        let scroll_handle = self.scroll_handle.clone();
        div()
            .id("resource-tree")
            .test_support()
            .role(Role::Tree)
            .aria_label("Mission resources")
            .map(|list| {
                if self.embedded {
                    list.flex_none().h(px(full))
                } else {
                    list.flex_1()
                }
            })
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .track_focus(&focus_handle)
            .tab_stop(true)
            .focus_visible(|style| style.border_2().border_color(theme.ring))
            .on_key_down(cx.listener(Self::on_key_down))
            .on_action(cx.listener(Self::edit_add))
            .on_action(cx.listener(Self::edit_clone))
            .on_action(cx.listener(Self::edit_rename))
            .on_action(cx.listener(Self::edit_delete))
            .child(
                v_virtual_list(entity, "resource-tree-list", item_sizes, Self::render_rows)
                    .track_scroll(&scroll_handle)
                    .size_full(),
            )
            .into_any_element()
    }

    fn render_rows(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<impl IntoElement + use<>> {
        let range_len = range.len();
        self.rendered_rows = range_len;
        // The ring marks the keyboard row, so a click shows none.
        let tree_focused = self.focus_handle.is_focused(window) && window.last_input_was_keyboard();
        let mut out = Vec::with_capacity(range.len());
        for ix in range {
            let Some(row) = self.rows.get(ix).cloned() else {
                continue;
            };
            let focused = tree_focused && self.focused_index == Some(ix);
            out.push(self.render_row(ix, &row, focused, cx));
        }
        // The list first builds one row to measure it, and that row is not drawn.
        if range_len > 1 || self.rows.len() == 1 {
            self.reveal = false;
        }
        out
    }

    /// The inside of a row. A resource being renamed shows its name box instead of its label.
    fn row_content(&self, row: &ResourceRow, cx: &App) -> AnyElement {
        let editing = match (row, &self.rename) {
            (ResourceRow::Item { index, .. }, Some(edit))
                if self.resources[*index].name == edit.original =>
            {
                Some(edit.input.clone())
            }
            _ => None,
        };
        match (row, editing) {
            (_, Some(input)) => Input::new(&input)
                .aria_label("New name for the resource")
                .w_full()
                .min_w_0()
                .into_any_element(),
            (
                ResourceRow::Group {
                    group,
                    count,
                    expanded,
                },
                None,
            ) => group_row_content(*group, *count, *expanded, &self.query, cx).into_any_element(),
            (ResourceRow::Item { index, .. }, None) => {
                item_row_content(&self.resources[*index], &self.query, cx).into_any_element()
            }
        }
    }

    /// One row: its content, its selection and focus ring, and a click that activates it.
    fn render_row(
        &mut self,
        ix: usize,
        row: &ResourceRow,
        focused: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let is_selected = match row {
            ResourceRow::Item { index, .. } => self.lit() == Some(&self.resources[*index].name),
            ResourceRow::Group { .. } => false,
        };
        let label = row_label(row, &self.resources);
        let content = self.row_content(row, cx);
        let reveal = (self.reveal && self.focused_index == Some(ix))
            .then(|| reveal_row(cx))
            .flatten();
        let weak = cx.entity().downgrade();
        let row = outline_row_frame(div(), is_selected, focused, cx)
            .id(gpui_kit::ElementId::Name(
                format!("resource-row-{ix}").into(),
            ))
            .test_support()
            .role(Role::TreeItem)
            .aria_label(label)
            .on_click(move |_, _, cx| {
                let _ = weak.update(cx, |this, cx| this.activate_row(ix, cx));
            })
            .children(reveal)
            .child(content);
        with_row_menu(row, ix, cx)
    }
}
