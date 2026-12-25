//! Table view of an orbit plot's rows: object, epoch, x, y and z, as the engine sent them.
//! Rows are built only when they are on screen.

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
    orbit_model::{COLUMN_NAMES, OrbitPlotModel},
    orbit_view::OrbitPlotView,
    table_card::{Lead, rows_only, table_frame, table_header, table_line},
};

/// Table of every stored row. Keyboard: arrows, Page Up and Page Down, Home and End.
pub fn render_orbit_table(
    view: &OrbitPlotView,
    model: Rc<RefCell<OrbitPlotModel>>,
    theme: &Theme,
    cx: &mut Context<OrbitPlotView>,
) -> impl IntoElement {
    let rows = model.borrow().len();
    let list = uniform_list(
        "orbit-plot-rows",
        rows,
        cx.processor(
            move |this: &mut OrbitPlotView, range: Range<usize>, _, cx| {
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
                            ("orbit-plot-row", row),
                            cells,
                            Lead::Name,
                            row == selected,
                            &theme,
                        )
                    })
                    .collect()
            },
        ),
    )
    .track_scroll(view.table_scroll())
    .size_full();

    v_flex()
        .id("orbit-plot-table")
        .test_support()
        .aria_label("Orbit data table")
        .track_focus(view.table_focus())
        .tab_stop(true)
        .on_key_down(cx.listener(OrbitPlotView::on_table_key))
        .flex_1()
        .min_h_0()
        .min_w_0()
        .child(table_frame(
            COLUMN_NAMES.len(),
            Lead::Name,
            table_header(column_names(), Lead::Name, theme),
            rows_only(list).into_any_element(),
            theme,
        ))
}

fn column_names() -> Vec<String> {
    COLUMN_NAMES.iter().map(|name| (*name).to_owned()).collect()
}

/// One row of values. Missing values show as "no value".
fn row_cells(model: &OrbitPlotModel, index: usize) -> Vec<String> {
    let row = model.rows().get(index);
    (0..COLUMN_NAMES.len())
        .map(|column| {
            row.map(|row| model.cell_text(row, column))
                .unwrap_or_default()
        })
        .collect()
}
