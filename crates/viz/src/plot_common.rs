//! Pieces the orbit view and the ground track share: the top bar, the mode buttons,
//! the legend, and the strokes, markers and swatches they paint with.

use gpui_kit::{
    Bounds, ClickEvent, Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, PathBuilder, Pixels, Point, StatefulInteractiveElement as _, Styled,
    TestSupportExt as _, Window, canvas, component::Theme, component::h_flex, div, point,
    prelude::FluentBuilder as _, px,
};
use ui::tokens::{CONTROL_HEIGHT, RADIUS_CONTROL, SPACE_2, SPACE_3, TYPE_LABEL_SIZE};

use crate::style::{Marker, SeriesStyle, marker_path, series};

/// Stroke width of a trail, in pixels.
pub const TRAIL_WIDTH: f32 = 1.5;
/// Radius of a marker, in pixels.
pub const MARKER_RADIUS: f32 = 4.0;
/// Side of a legend swatch, in pixels, as (width, height).
const SWATCH: (f32, f32) = (28.0, 12.0);

/// How a line is stroked: its width in pixels, and its dash lengths if any.
#[derive(Clone, Copy)]
pub struct Pen<'a> {
    pub width: f32,
    pub dash: Option<&'a [Pixels]>,
}

/// Top bar with the plot name, and the point count with any dropped points.
pub fn meta_bar(name: &str, status: String, theme: &Theme) -> impl IntoElement {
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

/// What one mode button shows and where its focus goes.
pub struct ModeButton<'a> {
    /// Element id, unique in the view.
    pub id: &'static str,
    pub label: &'static str,
    pub focus: &'a FocusHandle,
    /// True when this button's view is the one shown; the button then has a filled background.
    pub selected: bool,
}

/// A text button that switches the view mode. Click, Enter or Space runs `select`.
pub fn mode_button<V: 'static>(
    button: ModeButton,
    theme: &Theme,
    cx: &mut Context<V>,
    select: impl Fn(&mut V, &mut Context<V>) + Clone + 'static,
) -> impl IntoElement {
    let click = select.clone();
    div()
        .id(button.id)
        .track_focus(button.focus)
        .tab_stop(true)
        .test_support()
        .aria_label(button.label)
        .h(px(CONTROL_HEIGHT))
        .px(px(SPACE_3))
        .flex()
        .items_center()
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(theme.border)
        .text_size(px(TYPE_LABEL_SIZE))
        .text_color(theme.foreground)
        .when(button.selected, |element| element.bg(theme.muted))
        .child(button.label)
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| click(this, cx)))
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
            if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                select(this, cx);
            }
        }))
}

/// Legend: one swatch and name per object, in index order.
pub fn legend(names: Vec<String>, theme: &Theme) -> impl IntoElement {
    h_flex()
        .gap(px(SPACE_3))
        .flex_wrap()
        .children(names.into_iter().enumerate().map(|(index, name)| {
            let style = series(index);
            h_flex()
                .gap(px(SPACE_2))
                .items_center()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.foreground)
                .child(
                    div().w(px(SWATCH.0)).h(px(SWATCH.1)).flex_shrink_0().child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| paint_swatch(window, bounds, style),
                        )
                        .size_full(),
                    ),
                )
                .child(name)
        }))
}

/// Strokes one polyline, given in pixels from `origin`, with `pen`.
pub fn stroke(
    window: &mut Window,
    origin: Point<Pixels>,
    line: &[(f32, f32)],
    pen: Pen,
    color: gpui_kit::Hsla,
) {
    let mut points = line
        .iter()
        .map(|&(x, y)| point(origin.x + px(x), origin.y + px(y)));
    let Some(first) = points.next() else {
        return;
    };
    let mut builder = PathBuilder::stroke(px(pen.width));
    if let Some(dash) = pen.dash {
        builder = builder.dash_array(dash);
    }
    builder.move_to(first);
    for next in points {
        builder.line_to(next);
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

/// Paints a series marker centred on `center`.
pub fn paint_marker(
    window: &mut Window,
    marker: Marker,
    center: Point<Pixels>,
    color: gpui_kit::Hsla,
) {
    if let Some(path) = marker_path(marker, center, MARKER_RADIUS) {
        window.paint_path(path, color);
    }
}

/// A legend swatch: the object's dash, with its marker in the middle.
pub fn paint_swatch(window: &mut Window, bounds: Bounds<Pixels>, style: SeriesStyle) {
    let color = style.color(true);
    let y = bounds.origin.y + bounds.size.height / 2.0;
    let x0 = bounds.origin.x;
    let x1 = bounds.origin.x + bounds.size.width;
    let mut builder = PathBuilder::stroke(px(TRAIL_WIDTH));
    if let Some(dash) = style.dash_pixels() {
        builder = builder.dash_array(&dash);
    }
    builder.move_to(point(x0, y));
    builder.line_to(point(x1, y));
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
    paint_marker(window, style.marker, point(x0 + (x1 - x0) / 2.0, y), color);
}
