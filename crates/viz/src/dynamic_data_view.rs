//! `DynamicDataView`: a grid of labelled values that update while a mission runs, as
//! GMAT's DynamicDataDisplay shows them. Tab reaches the grid, and the arrow keys move
//! the cursor from cell to cell.

use std::ops::Range;

use gpui_kit::{
    App, Context, Div, ElementId, FocusHandle, Hsla, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, ScrollStrategy, Stateful, StatefulInteractiveElement as _, Styled,
    TestSupportExt as _, UniformListScrollHandle, Window,
    assets::IconName as LucideIcon,
    component::{ActiveTheme as _, Icon, Sizable as _, Theme, h_flex, v_flex},
    div,
    prelude::FluentBuilder as _,
    px, uniform_list,
};
use ui::{
    components::panel_placeholder,
    tokens::{ICON_SMALL, ROW_HEIGHT, SPACE_2, SPACE_3, SPACE_4, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE},
};

use crate::{
    dynamic_data_model::{Cell, CellUpdate, Grid, Level, Limits, cursor_after_key},
    dynamic_data_state::{DynamicDataState, UpdateError},
    plot_bar::plot_bar,
    state::Status,
};

/// Width of one cell, in pixels.
const CELL_WIDTH: f32 = 160.0;

/// A grid of labelled values, with a keyboard cursor on one cell.
pub struct DynamicDataView {
    state: DynamicDataState,
    /// The (row, column) the keyboard cursor is on.
    cursor: (usize, usize),
    /// The most rows one drawing pass built since the grid was opened. Only the rows on
    /// screen are built, so this stays near the number of rows on screen.
    rows_built: usize,
    /// The grid as a tab stop. The handle keeps its own tab-stop flag, so it is set here.
    grid_focus: FocusHandle,
    scroll: UniformListScrollHandle,
}

impl DynamicDataView {
    /// Creates a view in the empty state.
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            state: DynamicDataState::default(),
            cursor: (0, 0),
            rows_built: 0,
            grid_focus: cx.focus_handle().tab_stop(true),
            scroll: UniformListScrollHandle::new(),
        }
    }

    /// The display's state and cells.
    pub fn state(&self) -> &DynamicDataState {
        &self.state
    }

    /// The (row, column) the keyboard cursor is on.
    pub fn cursor(&self) -> (usize, usize) {
        self.cursor
    }

    /// The most rows one drawing pass has built since the grid was opened. It stays near
    /// the number of rows on screen, however many rows the grid has.
    pub fn rows_built(&self) -> usize {
        self.rows_built
    }

    /// Opens a display of `rows` by `cols` cells. A new display replaces the old one.
    pub fn open(&mut self, name: &str, rows: usize, cols: usize, cx: &mut Context<Self>) {
        self.state.open(name, rows, cols);
        self.cursor = (0, 0);
        self.rows_built = 0;
        cx.notify();
    }

    /// Replaces the label and value of one cell, in place.
    pub fn update_cell(
        &mut self,
        row: usize,
        col: usize,
        update: CellUpdate,
        cx: &mut Context<Self>,
    ) -> Result<(), UpdateError> {
        let result = self.state.update(row, col, update);
        cx.notify();
        result
    }

    /// Sets the warning and critical limits of one cell.
    pub fn set_limits(
        &mut self,
        row: usize,
        col: usize,
        limits: Limits,
        cx: &mut Context<Self>,
    ) -> Result<(), UpdateError> {
        let result = self.state.set_limits(row, col, limits);
        cx.notify();
        result
    }

    /// Ends the display. Its values are final.
    pub fn end(&mut self, cx: &mut Context<Self>) {
        self.state.end();
        cx.notify();
    }

    /// Shows an error in place of the display.
    pub fn fail(&mut self, message: String, cx: &mut Context<Self>) {
        self.state.fail(message);
        cx.notify();
    }

    /// Moves keyboard focus to the grid, so the arrow keys reach it.
    pub fn focus_grid(&self, window: &mut Window, cx: &mut App) {
        self.grid_focus.focus(window, cx);
    }

    /// Moves the cursor for an arrow key and scrolls its row into view.
    fn on_grid_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(grid) = self.state.grid() else {
            return;
        };
        let (rows, cols) = (grid.rows(), grid.cols());
        if let Some(next) = cursor_after_key(event.keystroke.key.as_str(), self.cursor, rows, cols)
        {
            self.cursor = next;
            self.scroll.scroll_to_item(next.0, ScrollStrategy::Top);
            cx.notify();
        }
    }

    /// The grid: the top bar, the readout for the cursor cell, then the rows. Only the rows
    /// on screen are built.
    fn render_grid(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self.state.name().to_owned();
        let status = self.state.status_line().to_owned();
        let rows = self.state.grid().map_or(0, Grid::rows);
        let cursor = self.cursor;
        let readout = self
            .state
            .grid()
            .and_then(|grid| grid.cell(cursor.0, cursor.1))
            .map(|cell| readout(cell, cursor, theme).into_any_element());
        let list = uniform_list(
            "dynamic-data-rows",
            rows,
            cx.processor(
                move |this: &mut DynamicDataView, range: Range<usize>, _, cx| {
                    let theme = cx.theme().clone();
                    let cursor = this.cursor;
                    this.rows_built = this.rows_built.max(range.len());
                    let Some(grid) = this.state.grid() else {
                        return Vec::new();
                    };
                    range
                        .map(|row| grid_row(grid, row, cursor, &theme))
                        .collect()
                },
            ),
        )
        .track_scroll(&self.scroll)
        .flex_1()
        .min_h_0()
        .size_full();

        v_flex()
            .id("dynamic-data-grid")
            .test_support()
            .aria_label(format!("{name} dynamic data grid"))
            .track_focus(&self.grid_focus)
            .tab_stop(true)
            .on_key_down(cx.listener(DynamicDataView::on_grid_key))
            .flex_1()
            .min_h_0()
            .min_w_0()
            .bg(theme.background)
            .child(plot_bar(&name, vec![status], Vec::new(), theme))
            .children(readout)
            .child(div().flex_1().min_h_0().min_w_0().child(list))
    }
}

/// Above the rows: where the cursor is, and what its cell holds. The warning or critical
/// word is shown here too, so a reader gets the state in words as well as colour.
fn readout(cell: &Cell, cursor: (usize, usize), theme: &Theme) -> impl IntoElement {
    let (value_color, word) = level_style(cell.level(), theme);
    let aria = cell_aria(cell, word, true);
    h_flex()
        .id("dynamic-data-readout")
        .test_support()
        .aria_label(aria)
        .w_full()
        .h(px(ROW_HEIGHT))
        .flex_shrink_0()
        .items_center()
        .gap(px(SPACE_2))
        .px(px(SPACE_3))
        .border_b_1()
        .border_color(theme.border)
        .text_size(px(TYPE_LABEL_SIZE))
        .text_color(theme.muted_foreground)
        .child(format!("Row {}, column {}", cursor.0 + 1, cursor.1 + 1))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(theme.foreground)
                .child(format!("{} {}", cell.label, cell.value)),
        )
        .when_some(word, |row, word| {
            row.child(
                div()
                    .id("dynamic-data-level")
                    .test_support()
                    .aria_label(word)
                    .flex_shrink_0()
                    .text_color(value_color)
                    .child(word),
            )
        })
}

/// The colour and the word for a level. Normal values have no word.
fn level_style(level: Level, theme: &Theme) -> (Hsla, Option<&'static str>) {
    match level {
        Level::Normal => (theme.foreground, None),
        Level::Warning => (theme.warning, Some("Warning")),
        Level::Critical => (theme.danger, Some("Critical")),
    }
}

/// One row of cells, from left to right.
fn grid_row(grid: &Grid, row: usize, cursor: (usize, usize), theme: &Theme) -> Stateful<Div> {
    h_flex()
        .id(("dynamic-data-row", row))
        .w_full()
        .h(px(ROW_HEIGHT))
        .flex_shrink_0()
        .items_center()
        .children((0..grid.cols()).filter_map(|col| {
            let index = row * grid.cols() + col;
            let selected = cursor == (row, col);
            grid.cell(row, col)
                .map(|cell| grid_cell(cell, index, selected, theme))
        }))
}

/// One cell: its label, its value, and a word for a warning or critical value, so the
/// state does not depend on colour alone.
fn grid_cell(cell: &Cell, index: usize, selected: bool, theme: &Theme) -> impl IntoElement {
    let (value_color, word) = level_style(cell.level(), theme);
    let aria = cell_aria(cell, word, selected);
    div()
        .id(ElementId::Name(format!("dynamic-data-cell-{index}").into()))
        .test_support()
        .aria_label(aria)
        .w(px(CELL_WIDTH))
        .h_full()
        .flex_shrink_0()
        .px(px(SPACE_2))
        .border_1()
        .border_color(theme.border)
        .when(selected, |element| {
            element.border_2().border_color(theme.accent)
        })
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .items_center()
                .gap(px(SPACE_2))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(TYPE_LABEL_SIZE))
                        .text_color(theme.muted_foreground)
                        .child(cell.label.clone()),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .font_family(theme.mono_font_family.clone())
                        .text_size(px(TYPE_DENSE_SIZE))
                        .text_color(value_color)
                        .child(cell.value.clone()),
                )
                .when_some(word, |row, word| {
                    row.child(
                        div()
                            .id(ElementId::Name(
                                format!("dynamic-data-level-{index}").into(),
                            ))
                            .flex_shrink_0()
                            .text_size(px(TYPE_LABEL_SIZE))
                            .text_color(value_color)
                            .child(word),
                    )
                }),
        )
}

/// The text a screen reader gets for a cell.
fn cell_aria(cell: &Cell, word: Option<&str>, selected: bool) -> String {
    let mut text = if cell.label.is_empty() && cell.value.is_empty() {
        "Empty cell".to_owned()
    } else {
        format!("{}: {}", cell.label, cell.value)
    };
    if let Some(word) = word {
        text.push_str(", ");
        text.push_str(word);
    }
    if selected {
        text.push_str(", selected");
    }
    text
}

impl Render for DynamicDataView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        match self.state.status() {
            Status::Empty => v_flex()
                .id("dynamic-data-empty")
                .test_support()
                .aria_label("Run the mission to see this display")
                .size_full()
                .bg(theme.background)
                .child(panel_placeholder(
                    LucideIcon::Activity,
                    "No dynamic data yet",
                    "Run the mission to see this display",
                    cx,
                ))
                .into_any_element(),
            Status::Error => {
                let message = self
                    .state
                    .error()
                    .unwrap_or("The display could not be shown.")
                    .to_owned();
                v_flex()
                    .id("dynamic-data-error")
                    .test_support()
                    .aria_label(message.clone())
                    .size_full()
                    .p(px(SPACE_4))
                    .gap(px(SPACE_2))
                    .bg(theme.background)
                    .child(
                        h_flex()
                            .items_center()
                            .gap(px(SPACE_2))
                            .child(
                                Icon::new(LucideIcon::TriangleAlert)
                                    .with_size(px(ICON_SMALL))
                                    .text_color(theme.danger),
                            )
                            .child(
                                div()
                                    .text_size(px(TYPE_DENSE_SIZE))
                                    .text_color(theme.foreground)
                                    .child("Dynamic data could not be shown"),
                            ),
                    )
                    .child(
                        div()
                            .px(px(SPACE_3))
                            .text_size(px(TYPE_DENSE_SIZE))
                            .text_color(theme.muted_foreground)
                            .child(message),
                    )
                    .into_any_element()
            }
            Status::Streaming | Status::Filled => self.render_grid(&theme, cx).into_any_element(),
        }
    }
}
