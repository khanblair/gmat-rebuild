//! Table view of a plot's values. Rows are built only when they are on screen.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui_kit::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement as _,
    Styled, TestSupportExt as _,
    component::{ActiveTheme as _, Theme, v_flex},
    uniform_list,
};

use crate::{
    model::{XyPlotModel, format_value},
    table_card::{Lead, rows_only, table_frame, table_header, table_line},
    view::XyPlotView,
};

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
                .map(|row| {
                    let cells = row_cells(&model, row);
                    table_line(
                        ("xy-plot-row", row),
                        cells,
                        Lead::Value,
                        row == selected,
                        &theme,
                    )
                })
                .collect()
        }),
    )
    .track_scroll(view.table_scroll())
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
        .child(table_frame(
            model.borrow().column_count(),
            Lead::Value,
            table_header(
                column_titles(&model.borrow(), view.units()),
                Lead::Value,
                theme,
            ),
            rows_only(list).into_any_element(),
            theme,
        ))
}

/// Column names across the top of the table, with the unit of a curve that has one.
fn column_titles(model: &XyPlotModel, units: &[Option<String>]) -> Vec<String> {
    (0..model.column_count())
        .map(|column| {
            let name = model.column_name(column);
            let unit = column
                .checked_sub(1)
                .and_then(|curve| units.get(curve))
                .and_then(Option::as_ref);
            match unit {
                Some(unit) => format!("{name} ({unit})"),
                None => name,
            }
        })
        .collect()
}

/// One row of values. Missing values show as "no value".
fn row_cells(model: &XyPlotModel, row: usize) -> Vec<String> {
    (0..model.column_count())
        .map(|column| {
            model
                .cell(row, column)
                .map(format_value)
                .unwrap_or_default()
        })
        .collect()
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
