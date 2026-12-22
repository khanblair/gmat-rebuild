//! Table view of a plot's values. Rows are built only when they are on screen.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui_kit::{
    Context, Div, InteractiveElement, IntoElement, ParentElement, Stateful,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    component::{ActiveTheme as _, Theme, h_flex, v_flex},
    div,
    prelude::FluentBuilder as _,
    px, uniform_list,
};

use ui::tokens::{ROW_HEIGHT, SPACE_3, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE};

use crate::{
    model::{XyPlotModel, format_value},
    view::XyPlotView,
};

/// Width of one table column, in pixels.
const CELL_WIDTH: f32 = 140.0;
/// Rows moved by Page Up and Page Down.
const PAGE_ROWS: usize = 20;

/// Table of every stored value. Keyboard: arrows, Page Up and Page Down, Home and End.
pub fn render_table(
    view: &XyPlotView,
    model: Rc<RefCell<XyPlotModel>>,
    theme: &Theme,
    cx: &mut Context<XyPlotView>,
) -> impl IntoElement {
    let rows = model.borrow().len();
    let list = uniform_list(
        "xy-plot-rows",
        rows,
        cx.processor(move |this: &mut XyPlotView, range: Range<usize>, _, cx| {
            let theme = cx.theme().clone();
            let selected = this.selected_row();
            let Some(shared) = this.state().model().cloned() else {
                return Vec::new();
            };
            let model = shared.borrow();
            range
                .map(|row| table_row(&model, row, row == selected, &theme))
                .collect()
        }),
    )
    .track_scroll(view.table_scroll())
    .flex_1()
    .min_h_0()
    .size_full();

    v_flex()
        .id("xy-plot-table")
        .test_support()
        .aria_label("Plot data table")
        .track_focus(view.table_focus())
        .tab_stop(true)
        .on_key_down(cx.listener(XyPlotView::on_table_key))
        .flex_1()
        .min_h_0()
        .min_w_0()
        .bg(theme.background)
        .child(table_header(&model.borrow(), theme))
        .child(div().flex_1().min_h_0().min_w_0().child(list))
}

/// Column names across the top of the table.
fn table_header(model: &XyPlotModel, theme: &Theme) -> impl IntoElement {
    h_flex()
        .w_full()
        .h(px(ROW_HEIGHT))
        .flex_shrink_0()
        .bg(theme.muted)
        .border_b_1()
        .border_color(theme.border)
        .children((0..model.column_count()).map(|column| {
            div()
                .w(px(CELL_WIDTH))
                .flex_shrink_0()
                .px(px(SPACE_3))
                .truncate()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child(model.column_name(column))
        }))
}

/// One row of values. Missing values show as "no value".
fn table_row(model: &XyPlotModel, row: usize, selected: bool, theme: &Theme) -> Stateful<Div> {
    h_flex()
        .id(("xy-plot-row", row))
        .w_full()
        .h(px(ROW_HEIGHT))
        .items_center()
        .text_size(px(TYPE_DENSE_SIZE))
        .text_color(theme.foreground)
        .when(selected, |line| line.bg(theme.accent))
        .children((0..model.column_count()).map(|column| {
            let text = model
                .cell(row, column)
                .map(format_value)
                .unwrap_or_default();
            div()
                .w(px(CELL_WIDTH))
                .flex_shrink_0()
                .px(px(SPACE_3))
                .truncate()
                .font_family(theme.mono_font_family.clone())
                .child(text)
        }))
}

/// Row moved to by a key, given the current row and the number of rows.
pub fn row_after_key(key: &str, current: usize, rows: usize) -> Option<usize> {
    let last = rows.saturating_sub(1);
    let next = match key {
        "down" => current.saturating_add(1),
        "up" => current.saturating_sub(1),
        "pagedown" => current.saturating_add(PAGE_ROWS),
        "pageup" => current.saturating_sub(PAGE_ROWS),
        "home" => 0,
        "end" => last,
        _ => return None,
    };
    Some(next.min(last))
}

#[cfg(test)]
#[path = "view_table_tests.rs"]
mod tests;
