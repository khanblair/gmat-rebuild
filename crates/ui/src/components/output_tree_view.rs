//! The list of `OutputTree`: its virtual rows, their heights and content, the click and the
//! row menu.

use std::ops::Range;

use gpui_kit::{
    AnyElement, App, Context, ElementId, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Role, StatefulInteractiveElement as _, Styled, TestSupportExt as _, WeakEntity,
    Window,
    component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
    div, px,
};

use crate::{
    components::{
        outline_row::outline_row_frame,
        output_model::{OutputTreeEvent, OutputTreeRow},
        output_rows::{
            RunRowExtra, render_file_row_content, render_logs_row_content, render_plot_row_content,
            render_record_row_content, render_run_row_content,
        },
        output_tree::OutputTree,
    },
    kit::{reveal_row, row_height},
};

/// Where a row stands in the list.
struct RowVisual {
    ix: usize,
    selected: bool,
    focused: bool,
}

impl OutputTree {
    /// A row's height: the sidebar row, or the taller run row that carries a reason.
    pub(super) fn row_px(&self, row: &OutputTreeRow, cx: &App) -> f32 {
        match row {
            OutputTreeRow::Run {
                reason: Some(_), ..
            } => row.height_px(),
            _ => row_height(cx),
        }
    }

    pub(super) fn render_rows(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<impl IntoElement + use<>> {
        // The ring marks the keyboard row, so a click shows none.
        let tree_focused = self.focus_handle.is_focused(window) && window.last_input_was_keyboard();
        let selected = self.lit().cloned();
        let focused_index = self.focused_index;

        let rows = range
            .filter_map(|ix| {
                let row = self.rows.get(ix)?.clone();
                let style = RowVisual {
                    ix,
                    selected: selected.as_ref() == Some(&row.selection()),
                    focused: tree_focused && focused_index == Some(ix),
                };
                Some(self.render_row(row, style, cx))
            })
            .collect();
        self.reveal = false;
        rows
    }

    fn row_content(&self, row: OutputTreeRow, cx: &App) -> AnyElement {
        match row {
            OutputTreeRow::Run { ref run_id, .. } => {
                let extra = RunRowExtra {
                    number: self.run_number(run_id),
                    mission: self.mission.as_deref(),
                    misses: self.sparklines.get(run_id).map(Vec::as_slice),
                    query: &self.query,
                };
                render_run_row_content(&row, &extra, cx)
            }
            OutputTreeRow::Logs {
                count, expanded, ..
            } => render_logs_row_content(count, expanded, cx),
            OutputTreeRow::File { name, kind, .. } => {
                render_file_row_content(name, kind, &self.query, cx)
            }
            OutputTreeRow::Record { .. } => render_record_row_content(cx),
            OutputTreeRow::Plot { plot, .. } => render_plot_row_content(plot, &self.query, cx),
        }
    }

    fn render_row(
        &self,
        row: OutputTreeRow,
        style: RowVisual,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let label = row.accessibility_label();
        let height = self.row_px(&row, cx);
        let ix = style.ix;
        let content = self.row_content(row, cx);
        let reveal = (self.reveal && self.focused_index == Some(ix))
            .then(|| reveal_row(cx))
            .flatten();

        let row = outline_row_frame(div(), style.selected, style.focused, cx)
            .id(ElementId::Name(format!("output-row-{ix}").into()))
            .test_support()
            .role(Role::TreeItem)
            .aria_label(label)
            .h(px(height))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.activate_row(ix, window, cx);
            }))
            .children(reveal)
            .child(content);
        let weak = cx.entity().downgrade();
        let select = weak.clone();
        row.on_mouse_down(MouseButton::Right, move |_, window, cx| {
            let _ = select.update(cx, |tree, cx| tree.select_for_menu(ix, window, cx));
        })
        .context_menu(move |menu, _, _| open_menu(menu, &weak, ix))
    }

    /// A right click selects the row and gives the tree focus. It does not open the row.
    fn select_for_menu(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_handle.focus(window, cx);
        self.focused_index = Some(index);
        if let Some(row) = self.rows.get(index) {
            let selection = row.selection();
            self.selected = Some(selection.clone());
            cx.emit(OutputTreeEvent::Select(selection));
        }
        cx.notify();
    }
}

/// The row menu: one entry, Open, which does what a click on the row does.
fn open_menu(menu: PopupMenu, weak: &WeakEntity<OutputTree>, ix: usize) -> PopupMenu {
    let weak = weak.clone();
    menu.item(PopupMenuItem::new("Open").on_click(move |_, window, cx| {
        let _ = weak.update(cx, |tree, cx| tree.activate_row(ix, window, cx));
    }))
}
