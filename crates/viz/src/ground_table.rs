//! Table view of a ground track's rows: object, epoch, latitude and longitude, as stored.
//! Rows are built only when they are on screen.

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
    ground_model::{GROUND_COLUMN_NAMES, GroundRow, GroundTrackModel},
    ground_view::GroundTrackView,
};

/// Width of one table column, in pixels.
const CELL_WIDTH: f32 = 140.0;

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
                    .map(|row| table_row(&model, row, row == selected, &theme))
                    .collect()
            },
        ),
    )
    .track_scroll(view.table_scroll())
    .flex_1()
    .min_h_0()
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
        .bg(theme.background)
        .child(table_header(theme))
        .child(div().flex_1().min_h_0().min_w_0().child(list))
}

/// Column names across the top of the table.
fn table_header(theme: &Theme) -> impl IntoElement {
    h_flex()
        .w_full()
        .h(px(ROW_HEIGHT))
        .flex_shrink_0()
        .bg(theme.muted)
        .border_b_1()
        .border_color(theme.border)
        .children(GROUND_COLUMN_NAMES.iter().map(|name| {
            div()
                .w(px(CELL_WIDTH))
                .flex_shrink_0()
                .px(px(SPACE_3))
                .truncate()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child(*name)
        }))
}

/// One row of values. Missing values show as "no value".
fn table_row(
    model: &GroundTrackModel,
    index: usize,
    selected: bool,
    theme: &Theme,
) -> Stateful<Div> {
    let row: Option<&GroundRow> = model.rows().get(index);
    h_flex()
        .id(("ground-track-row", index))
        .w_full()
        .h(px(ROW_HEIGHT))
        .items_center()
        .text_size(px(TYPE_DENSE_SIZE))
        .text_color(theme.foreground)
        .when(selected, |line| line.bg(theme.accent))
        .children((0..GROUND_COLUMN_NAMES.len()).map(|column| {
            let text = row
                .map(|row| model.cell_text(row, column))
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
