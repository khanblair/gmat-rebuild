//! Plot drawing: the canvas with grid and curves, tick labels, and the legend.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::{
    Bounds, Div, Hsla, InteractiveElement, IntoElement, ParentElement, PathBuilder, Pixels, Point,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _, Window, canvas, component::Theme,
    component::h_flex, component::v_flex, div, px, relative,
};

use ui::tokens::{SPACE_2, SPACE_3, TYPE_LABEL_SIZE};

use crate::{
    axis::AxisTick,
    decimate::CurveLines,
    model::XyPlotModel,
    style::{Marker, SeriesStyle, marker_path, series},
};

/// Width of the y tick label column, in pixels.
const Y_GUTTER: f32 = 56.0;
/// Height of the x tick label row, in pixels.
const X_GUTTER: f32 = 20.0;
/// Stroke width of a curve, in pixels.
const LINE_WIDTH: f32 = 1.5;
/// Stroke width of a grid line, in pixels.
const GRID_WIDTH: f32 = 1.0;
/// Radius of a marker, in pixels.
const MARKER_RADIUS: f32 = 4.0;

/// Renders the plot area: axes, tick labels, grid, curves and legend.
pub fn render_plot(model: Rc<RefCell<XyPlotModel>>, theme: &Theme) -> impl IntoElement {
    let text = theme.muted_foreground;
    let (curves, x_name, y_name, x_ticks, y_ticks) = {
        let m = model.borrow();
        (
            m.curve_count(),
            m.x_axis_name().to_owned(),
            m.y_axis_name().to_owned(),
            m.x_ticks(),
            m.y_ticks(),
        )
    };

    let legend = (0..curves).fold(h_flex().gap(px(SPACE_3)).flex_wrap(), |row, curve| {
        row.child(legend_item(curve, &model.borrow(), theme))
    });

    v_flex()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .p(px(SPACE_3))
        .gap(px(SPACE_2))
        .child(
            h_flex()
                .flex_1()
                .min_h_0()
                .child(
                    div()
                        .relative()
                        .w(px(Y_GUTTER))
                        .h_full()
                        .flex_shrink_0()
                        .children(y_tick_labels(&y_ticks, text)),
                )
                .child(plot_canvas(model, theme)),
        )
        .child(
            h_flex()
                .w_full()
                .h(px(X_GUTTER))
                .flex_shrink_0()
                .child(div().w(px(Y_GUTTER)).flex_shrink_0())
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .children(x_tick_labels(&x_ticks, text)),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .justify_between()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(text)
                .child(div().child(y_name))
                .child(div().child(x_name)),
        )
        .child(legend)
}

/// The plot canvas. It is painted from the model's cached pixel-column lines.
fn plot_canvas(model: Rc<RefCell<XyPlotModel>>, theme: &Theme) -> impl IntoElement {
    let dark = theme.mode.is_dark();
    let grid = theme.border;
    div()
        .id("xy-plot-canvas")
        .test_support()
        .aria_label("XY plot area")
        .flex_1()
        .min_w_0()
        .h_full()
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    paint_plot(window, bounds, &model.borrow(), dark, grid);
                },
            )
            .size_full(),
        )
}

fn y_tick_labels(ticks: &[AxisTick], text: Hsla) -> Vec<Div> {
    ticks
        .iter()
        .map(|tick| {
            div()
                .absolute()
                .right(px(SPACE_2))
                .top(relative(1.0 - tick.fraction as f32))
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(text)
                .child(tick.label.clone())
        })
        .collect()
}

fn x_tick_labels(ticks: &[AxisTick], text: Hsla) -> Vec<Div> {
    ticks
        .iter()
        .map(|tick| {
            div()
                .absolute()
                .left(relative(tick.fraction as f32))
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(text)
                .child(tick.label.clone())
        })
        .collect()
}

/// Legend entry: a swatch with the curve's dash and marker, then its name.
fn legend_item(curve: usize, model: &XyPlotModel, theme: &Theme) -> impl IntoElement {
    let style = series(curve);
    let dark = theme.mode.is_dark();
    h_flex()
        .gap(px(SPACE_2))
        .items_center()
        .text_size(px(TYPE_LABEL_SIZE))
        .text_color(theme.foreground)
        .child(
            div().w(px(28.0)).h(px(12.0)).flex_shrink_0().child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        paint_swatch(window, bounds, style, dark);
                    },
                )
                .size_full(),
            ),
        )
        .child(model.column_name(curve + 1))
}

/// Paints the grid, one stroke per run of each curve, and a marker at each curve's end.
fn paint_plot(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    model: &XyPlotModel,
    dark: bool,
    grid: Hsla,
) {
    let Some(y_axis) = model.y_axis() else {
        return;
    };
    let width = bounds.size.width.as_f32().max(1.0).floor() as usize;
    let left = bounds.origin.x.as_f32();
    let top = bounds.origin.y.as_f32();
    let height = bounds.size.height.as_f32();

    for tick in model.y_ticks() {
        let y = top + (1.0 - tick.fraction as f32) * height;
        let mut builder = PathBuilder::stroke(px(GRID_WIDTH));
        builder.move_to(point_at(left, y));
        builder.line_to(point_at(left + width as f32 - 1.0, y));
        if let Ok(path) = builder.build() {
            window.paint_path(path, grid);
        }
    }

    let to_point = |column: usize, value: f64| -> Point<Pixels> {
        let fraction = y_axis.fraction(value) as f32;
        point_at(left + column as f32, top + (1.0 - fraction) * height)
    };
    for curve in model.lines(width).iter() {
        paint_curve(window, curve, dark, &to_point);
    }
}

/// Paints one curve: a stroke per run, then its marker at the last point.
fn paint_curve(
    window: &mut Window,
    curve: &CurveLines,
    dark: bool,
    to_point: &dyn Fn(usize, f64) -> Point<Pixels>,
) {
    let style = series(curve.curve);
    let color = style.color(dark);
    let mut last = None;
    for run in &curve.runs {
        let mut points = run
            .iter()
            .map(|vertex| to_point(vertex.column, vertex.value));
        let Some(first) = points.next() else {
            continue;
        };
        let mut builder = PathBuilder::stroke(px(LINE_WIDTH));
        if let Some(dash) = style.dash_pixels() {
            builder = builder.dash_array(&dash);
        }
        builder.move_to(first);
        let mut end = first;
        for point in points {
            builder.line_to(point);
            end = point;
        }
        if let Ok(path) = builder.build() {
            window.paint_path(path, color);
        }
        last = Some(end);
    }
    if let Some(end) = last {
        paint_marker(window, style.marker, end, color);
    }
}

/// A short sample of a curve: its dash, and its marker in the middle.
fn paint_swatch(window: &mut Window, bounds: Bounds<Pixels>, style: SeriesStyle, dark: bool) {
    let color = style.color(dark);
    let y = bounds.origin.y.as_f32() + bounds.size.height.as_f32() / 2.0;
    let x0 = bounds.origin.x.as_f32();
    let x1 = x0 + bounds.size.width.as_f32();
    let mut builder = PathBuilder::stroke(px(LINE_WIDTH));
    if let Some(dash) = style.dash_pixels() {
        builder = builder.dash_array(&dash);
    }
    builder.move_to(point_at(x0, y));
    builder.line_to(point_at(x1, y));
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
    paint_marker(
        window,
        style.marker,
        point_at(x0 + (x1 - x0) / 2.0, y),
        color,
    );
}

fn paint_marker(window: &mut Window, marker: Marker, center: Point<Pixels>, color: Hsla) {
    if let Some(path) = marker_path(marker, center, MARKER_RADIUS) {
        window.paint_path(path, color);
    }
}

fn point_at(x: f32, y: f32) -> Point<Pixels> {
    Point { x: px(x), y: px(y) }
}
