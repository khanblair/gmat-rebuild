//! `XyPlotView`: an XY plot with a table view, its states and keyboard switch.

use std::cell::RefCell;
use std::rc::Rc;

use engine_protocol::{PlotEndFrame, PlotOpenFrame, PlotPointsFrame};
use gpui_kit::{
    App, ClickEvent, Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, ScrollStrategy, StatefulInteractiveElement as _, Styled,
    TestSupportExt as _, UniformListScrollHandle, Window,
    assets::IconName as LucideIcon,
    component::{ActiveTheme as _, Icon, Sizable as _, Theme, h_flex, v_flex},
    div,
    prelude::FluentBuilder as _,
    px,
};
use ui::{
    components::panel_placeholder,
    tokens::{
        CONTROL_HEIGHT, ICON_SMALL, RADIUS_CONTROL, SPACE_2, SPACE_3, SPACE_4, TYPE_DENSE_SIZE,
        TYPE_LABEL_SIZE,
    },
};

use crate::{
    model::XyPlotModel,
    state::{Status, XyPlotState},
    view_plot::render_plot,
    view_table::{render_table, row_after_key},
};

/// Which view of the data is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Plot,
    Table,
}

/// An XY plot with a plot view and a table view of the same values.
pub struct XyPlotView {
    state: XyPlotState,
    mode: ViewMode,
    selected_row: usize,
    plot_toggle_focus: FocusHandle,
    table_toggle_focus: FocusHandle,
    table_focus: FocusHandle,
    table_scroll: UniformListScrollHandle,
}

impl XyPlotView {
    /// Creates a view in the empty state, showing the plot.
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            state: XyPlotState::default(),
            mode: ViewMode::Plot,
            selected_row: 0,
            // A handle passed to `track_focus` keeps its own tab-stop flag, so the
            // flag is set here; `tab_stop(true)` on the element alone does nothing.
            plot_toggle_focus: cx.focus_handle().tab_stop(true),
            table_toggle_focus: cx.focus_handle().tab_stop(true),
            table_focus: cx.focus_handle().tab_stop(true),
            table_scroll: UniformListScrollHandle::new(),
        }
    }

    /// The plot's state and data.
    pub fn state(&self) -> &XyPlotState {
        &self.state
    }

    /// The view being shown.
    pub fn mode(&self) -> ViewMode {
        self.mode
    }

    /// The table row the keyboard cursor is on.
    pub fn selected_row(&self) -> usize {
        self.selected_row
    }

    /// Opens a plot from the engine's plot-open frame.
    pub fn open(&mut self, frame: PlotOpenFrame, cx: &mut Context<Self>) {
        self.state.open(frame);
        self.selected_row = 0;
        cx.notify();
    }

    /// Adds points from the engine's plot-points frame.
    pub fn append(&mut self, frame: PlotPointsFrame, cx: &mut Context<Self>) {
        self.state.points(frame);
        cx.notify();
    }

    /// Ends the plot from the engine's plot-end frame.
    pub fn end(&mut self, frame: PlotEndFrame, cx: &mut Context<Self>) {
        self.state.end(frame);
        cx.notify();
    }

    /// Shows an error in place of the plot.
    pub fn fail(&mut self, message: String, cx: &mut Context<Self>) {
        self.state.fail(message);
        cx.notify();
    }

    /// Switches between the plot and the table.
    pub fn set_mode(&mut self, mode: ViewMode, cx: &mut Context<Self>) {
        self.mode = mode;
        cx.notify();
    }

    /// Moves keyboard focus to one of the Plot and Table buttons.
    /// Enter or Space on a focused button switches to its view.
    pub fn focus_mode_button(&self, mode: ViewMode, window: &mut Window, cx: &mut App) {
        match mode {
            ViewMode::Plot => self.plot_toggle_focus.focus(window, cx),
            ViewMode::Table => self.table_toggle_focus.focus(window, cx),
        }
    }

    /// Moves keyboard focus to the table, so the arrow, Page, Home and End keys reach it.
    pub fn focus_table(&self, window: &mut Window, cx: &mut App) {
        self.table_focus.focus(window, cx);
    }

    pub(crate) fn table_scroll(&self) -> &UniformListScrollHandle {
        &self.table_scroll
    }

    pub(crate) fn table_focus(&self) -> &FocusHandle {
        &self.table_focus
    }

    /// Moves the table cursor for arrow, Page, Home and End keys.
    pub(crate) fn on_table_key(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rows = self.state.model().map_or(0, |model| model.borrow().len());
        if let Some(next) = row_after_key(event.keystroke.key.as_str(), self.selected_row, rows) {
            self.selected_row = next;
            self.table_scroll.scroll_to_item(next, ScrollStrategy::Top);
            cx.notify();
        }
    }

    fn mode_button(
        &self,
        mode: ViewMode,
        label: &'static str,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected = self.mode == mode;
        let focus = match mode {
            ViewMode::Plot => &self.plot_toggle_focus,
            ViewMode::Table => &self.table_toggle_focus,
        };
        let id = match mode {
            ViewMode::Plot => "xy-plot-mode-plot",
            ViewMode::Table => "xy-plot-mode-table",
        };
        div()
            .id(id)
            .track_focus(focus)
            .tab_stop(true)
            .test_support()
            .aria_label(label)
            .h(px(CONTROL_HEIGHT))
            .px(px(SPACE_3))
            .flex()
            .items_center()
            .rounded(px(RADIUS_CONTROL))
            .border_1()
            .border_color(theme.border)
            .text_size(px(TYPE_LABEL_SIZE))
            .text_color(theme.foreground)
            .when(selected, |button| button.bg(theme.muted))
            .child(label)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.set_mode(mode, cx);
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    this.set_mode(mode, cx);
                }
            }))
    }

    fn render_data(
        &self,
        model: Rc<RefCell<XyPlotModel>>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let status = self.state.status_line();
        let name = model.borrow().name().to_owned();
        let body = match self.mode {
            ViewMode::Plot => render_plot(Rc::clone(&model), theme).into_any_element(),
            ViewMode::Table => render_table(self, Rc::clone(&model), theme, cx).into_any_element(),
        };
        v_flex()
            .id("xy-plot")
            .test_support()
            .aria_label(format!("{name} plot"))
            .size_full()
            .min_h_0()
            .min_w_0()
            .bg(theme.background)
            .child(meta_bar(&name, status, theme))
            .child(
                h_flex()
                    .gap(px(SPACE_2))
                    .px(px(SPACE_3))
                    .pt(px(SPACE_2))
                    .flex_shrink_0()
                    .child(self.mode_button(ViewMode::Plot, "Plot", theme, cx))
                    .child(self.mode_button(ViewMode::Table, "Table", theme, cx)),
            )
            .child(body)
    }
}

/// Top bar with the plot name, and the point count with any dropped points.
fn meta_bar(name: &str, status: String, theme: &Theme) -> impl IntoElement {
    h_flex()
        .w_full()
        .h(px(CONTROL_HEIGHT))
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .gap(px(SPACE_3))
        .px(px(SPACE_3))
        .bg(theme.muted)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.foreground)
                .child(name.to_owned()),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child(status),
        )
}

impl Render for XyPlotView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        match self.state.status() {
            Status::Empty => v_flex()
                .id("xy-plot-empty")
                .test_support()
                .aria_label("Run the mission to see this plot")
                .size_full()
                .bg(theme.background)
                .child(panel_placeholder(
                    LucideIcon::Activity,
                    "No plot yet",
                    "Run the mission to see this plot",
                    cx,
                ))
                .into_any_element(),
            Status::Error => {
                let message = self
                    .state
                    .error()
                    .unwrap_or("The plot could not be shown.")
                    .to_owned();
                v_flex()
                    .id("xy-plot-error")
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
                                    .child("Plot could not be shown"),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(TYPE_DENSE_SIZE))
                            .text_color(theme.muted_foreground)
                            .child(message),
                    )
                    .into_any_element()
            }
            Status::Streaming | Status::Filled => match self.state.model().cloned() {
                Some(model) => self.render_data(model, &theme, cx).into_any_element(),
                None => div().into_any_element(),
            },
        }
    }
}
