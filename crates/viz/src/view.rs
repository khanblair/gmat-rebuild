//! `XyPlotView`: an XY plot with a table view, its states and keyboard switch.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use engine_protocol::{PlotEndFrame, PlotOpenFrame, PlotPointsFrame};
use gpui_kit::{
    App, Bounds, Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    MouseMoveEvent, ParentElement, Pixels, Render, ScrollStrategy, StatefulInteractiveElement as _,
    Styled, TestSupportExt as _, UniformListScrollHandle, Window,
    assets::IconName as LucideIcon,
    component::{ActiveTheme as _, Icon, Sizable as _, Theme, h_flex, v_flex},
    div, px,
};
use ui::{
    components::panel_placeholder,
    tokens::{ICON_SMALL, SPACE_2, SPACE_4, TYPE_DENSE_SIZE},
};

use crate::{
    figures::{curve_figures, curves_without_figures, render_figures},
    model::XyPlotModel,
    plot_bar::{BarButton, bar_button, plot_bar},
    state::{Status, XyPlotState},
    view_plot::render_plot,
    view_table::{render_table, row_after_key},
    xy_hover::{Hover, nearest, pointer_share},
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
    /// The focus of the one button that switches between the plot and the table.
    mode_focus: FocusHandle,
    /// Which run the data is from, as the bar says it.
    run_label: Option<String>,
    /// The unit of each curve, where it is known.
    units: Vec<Option<String>>,
    /// The point under the pointer.
    hover: Option<Hover>,
    /// Where the curves were last painted, for reading the pointer.
    plot_bounds: Rc<Cell<Bounds<Pixels>>>,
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
            mode_focus: cx.focus_handle().tab_stop(true),
            run_label: None,
            units: Vec::new(),
            hover: None,
            plot_bounds: Rc::default(),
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

    /// The point under the pointer, if any.
    pub fn hover(&self) -> Option<Hover> {
        self.hover
    }

    /// The unit of each curve, where it is known.
    pub(crate) fn units(&self) -> &[Option<String>] {
        &self.units
    }

    /// Sets the unit of each curve, in curve order.
    pub fn set_units(&mut self, units: Vec<Option<String>>, cx: &mut Context<Self>) {
        self.units = units;
        cx.notify();
    }

    /// Sets which run the bar says the data is from.
    pub fn set_run_label(&mut self, label: Option<String>, cx: &mut Context<Self>) {
        if self.run_label != label {
            self.run_label = label;
            cx.notify();
        }
    }

    pub(crate) fn plot_bounds(&self) -> Rc<Cell<Bounds<Pixels>>> {
        Rc::clone(&self.plot_bounds)
    }

    /// Marks the point nearest to the pointer.
    pub(crate) fn on_plot_move(
        &mut self,
        event: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let area = self.plot_bounds.get();
        let size = (
            f64::from(f32::from(area.size.width)),
            f64::from(f32::from(area.size.height)),
        );
        let hover = self.state.model().and_then(|model| {
            let model = model.borrow();
            let range = model.y_axis()?.nice();
            nearest(&model, pointer_share(event.position, area)?, size, range)
        });
        if hover != self.hover {
            self.hover = hover;
            cx.notify();
        }
    }

    /// Removes the mark when the pointer leaves the plot.
    pub(crate) fn on_plot_hover(&mut self, over: &bool, _: &mut Window, cx: &mut Context<Self>) {
        if !over && self.hover.take().is_some() {
            cx.notify();
        }
    }

    /// Opens a plot from the engine's plot-open frame.
    pub fn open(&mut self, frame: PlotOpenFrame, cx: &mut Context<Self>) {
        self.state.open(frame);
        self.selected_row = 0;
        self.hover = None;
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

    /// Moves keyboard focus to the button that switches between the plot and the table.
    /// Enter or Space on it switches to the other view.
    pub fn focus_mode_button(&self, _mode: ViewMode, window: &mut Window, cx: &mut App) {
        self.mode_focus.focus(window, cx);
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

    /// The one button of the bar: to the table from the plot, and back.
    fn mode_button(&self, theme: &Theme, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let (id, label, next) = match self.mode {
            ViewMode::Plot => ("xy-plot-mode-table", "Data table", ViewMode::Table),
            ViewMode::Table => ("xy-plot-mode-plot", "Show plot", ViewMode::Plot),
        };
        let button = BarButton {
            id,
            label,
            focus: &self.mode_focus,
        };
        bar_button(button, theme, cx, move |this: &mut Self, cx| {
            this.set_mode(next, cx);
        })
    }

    fn render_data(
        &self,
        model: Rc<RefCell<XyPlotModel>>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let name = model.borrow().name().to_owned();
        let details = vec![
            what_is_plotted(&model.borrow()),
            self.run_label.clone().unwrap_or_default(),
            self.state.status_line(),
        ];
        let body = match self.mode {
            ViewMode::Plot => self
                .render_chart(Rc::clone(&model), theme, cx)
                .into_any_element(),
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
            .child(plot_bar(
                &name,
                details,
                vec![self.mode_button(theme, cx)],
                theme,
            ))
            .child(body)
    }

    /// The large figures, then the chart.
    fn render_chart(
        &self,
        model: Rc<RefCell<XyPlotModel>>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let live = self.state.status() == Status::Streaming;
        let (figures, more) = {
            let model = model.borrow();
            (
                curve_figures(&model, &self.units, live),
                curves_without_figures(&model),
            )
        };
        v_flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .px(px(16.0))
            .pt(px(12.0))
            .pb(px(8.0))
            .gap(px(14.0))
            .child(render_figures(figures, more, theme))
            .child(render_plot(self, model, theme, cx))
    }
}

/// "Sat.Earth.RMAG against Sat.ElapsedDays", from the plot's own names.
fn what_is_plotted(model: &XyPlotModel) -> String {
    let x = model.column_name(0);
    let y = match model.y_axis_name() {
        "" => (1..model.column_count())
            .map(|column| model.column_name(column))
            .collect::<Vec<_>>()
            .join(", "),
        name => name.to_owned(),
    };
    format!("{y} against {x}")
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
