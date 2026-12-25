//! Table view of a ground track's rows: object, epoch, latitude and longitude, as stored.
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
    ground_model::{GROUND_COLUMN_NAMES, GroundTrackModel},
    ground_view::GroundTrackView,
    table_card::{Lead, rows_only, table_frame, table_header, table_line},
};

/// Table of every stored row. Keyboard: arrows, Page Up and Page Down, Home and End.
pub fn render_ground_table(
    view: &GroundTrackView,
    model: Rc<RefCell<GroundTrackModel>>,
    theme: &Theme,
    cx: &mut Context<GroundTrackView>,
) -> impl IntoElement {
    let rows = model.borrow().len();
    let list = uniform_list(
        "ground-track-rows",
        rows,
        cx.processor(
            move |this: &mut GroundTrackView, range: Range<usize>, _, cx| {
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
                            ("ground-track-row", row),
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
        .id("ground-track-table")
        .test_support()
        .aria_label("Ground track data table")
        .track_focus(view.table_focus())
        .tab_stop(true)
        .on_key_down(cx.listener(GroundTrackView::on_table_key))
        .flex_1()
        .min_h_0()
        .min_w_0()
        .child(table_frame(
            GROUND_COLUMN_NAMES.len(),
            Lead::Name,
            table_header(column_names(), Lead::Name, theme),
            rows_only(list).into_any_element(),
            theme,
        ))
}

fn column_names() -> Vec<String> {
    GROUND_COLUMN_NAMES
        .iter()
        .map(|name| (*name).to_owned())
        .collect()
}

/// One row of values. Missing values show as "no value".
fn row_cells(model: &GroundTrackModel, index: usize) -> Vec<String> {
    let row = model.rows().get(index);
    (0..GROUND_COLUMN_NAMES.len())
        .map(|column| {
            row.map(|row| model.cell_text(row, column))
                .unwrap_or_default()
        })
        .collect()
}
