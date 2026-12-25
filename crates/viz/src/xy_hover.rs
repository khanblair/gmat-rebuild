//! The point of an XY plot under the pointer: which one it is, and the line, dot and
//! tooltip that mark it.

use gpui_kit::{
    AnyElement, Bounds, Div, FontWeight, IntoElement, ParentElement, Pixels, Point, Styled,
    component::{Theme, h_flex, v_flex},
    div,
    prelude::FluentBuilder as _,
    px, relative,
};
use ui::tokens::{RADIUS_CARD, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE};

use crate::{axis::AxisRange, figures::split_figure, model::XyPlotModel, style::series};

/// How far from the pointer, in pixels, a point may be sideways and still compete on height.
const COLUMN_REACH: f64 = 4.0;
/// Curves listed in the tooltip. The data table holds every curve.
const TOOLTIP_CURVES: usize = 6;
/// Past this share of the width the tooltip is left of the point.
const FLIP_AT: f32 = 0.6;

/// The marked point: its row in the data, and the curve the pointer is nearest to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hover {
    pub row: usize,
    pub curve: usize,
}

/// The pointer as shares of the plot area: from the left, and from the bottom. None when
/// the area has no size yet or the pointer is outside it.
pub fn pointer_share(at: Point<Pixels>, area: Bounds<Pixels>) -> Option<(f64, f64)> {
    if area.size.width <= px(0.0) || area.size.height <= px(0.0) || !area.contains(&at) {
        return None;
    }
    let x = f32::from(at.x - area.origin.x) / f32::from(area.size.width);
    let y = f32::from(at.y - area.origin.y) / f32::from(area.size.height);
    Some((f64::from(x), f64::from(1.0 - y)))
}

/// The point nearest to the pointer. Among the points close to it sideways the nearest in
/// height wins, so a plot with several passes marks the line under the pointer. Otherwise
/// the nearest sideways wins. Of two equal points the later one wins.
pub fn nearest(
    model: &XyPlotModel,
    pointer: (f64, f64),
    size: (f64, f64),
    y_range: AxisRange,
) -> Option<Hover> {
    let x_axis = model.x_axis()?;
    let mut best: Option<((u8, f64), Hover)> = None;
    for (row, point) in model.points().iter().enumerate() {
        if !point.x.is_finite() {
            continue;
        }
        let dx = (x_axis.fraction(point.x) - pointer.0).abs() * size.0;
        for (curve, value) in point.y.iter().enumerate() {
            if !value.is_finite() {
                continue;
            }
            let rank = if dx <= COLUMN_REACH {
                (0, (y_range.fraction(*value) - pointer.1).abs() * size.1)
            } else {
                (1, dx)
            };
            if best.is_none_or(|(old, _)| rank <= old) {
                best = Some((rank, Hover { row, curve }));
            }
        }
    }
    best.map(|(_, hover)| hover)
}

/// Where the marked point is, as shares of the area from the left and from the top.
fn position(model: &XyPlotModel, hover: Hover, y_range: AxisRange) -> Option<(f32, f32)> {
    let point = model.point(hover.row)?;
    let value = *point.y.get(hover.curve)?;
    let x = model.x_axis()?.fraction(point.x) as f32;
    Some((x, 1.0 - y_range.fraction(value) as f32))
}

/// The dashed line, the dot and the tooltip of the marked point, laid over the plot area.
pub fn hover_layer(
    model: &XyPlotModel,
    hover: Hover,
    y_range: AxisRange,
    units: &[Option<String>],
    theme: &Theme,
) -> Vec<AnyElement> {
    let Some((x, y)) = position(model, hover, y_range) else {
        return Vec::new();
    };
    let color = series(hover.curve).color(theme.mode.is_dark());
    let line = div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(relative(x))
        .w(px(1.0))
        .border_l_1()
        .border_dashed()
        .border_color(theme.muted_foreground);
    let dot = div()
        .absolute()
        .left(relative(x))
        .top(relative(y))
        .ml(px(-5.0))
        .mt(px(-5.0))
        .size(px(10.0))
        .rounded(px(5.0))
        .border_2()
        .border_color(theme.background)
        .bg(color);
    let top = (y - 0.3).clamp(0.0, 0.6);
    let tip = tooltip(model, hover.row, units, theme)
        .absolute()
        .top(relative(top))
        .when(x <= FLIP_AT, |tip| tip.left(relative(x)).ml(px(14.0)))
        .when(x > FLIP_AT, |tip| tip.right(relative(1.0 - x)).mr(px(14.0)));
    vec![
        line.into_any_element(),
        dot.into_any_element(),
        tip.into_any_element(),
    ]
}

/// One curve's value in the tooltip, with its name when there is more than one curve.
fn value_line(
    model: &XyPlotModel,
    (row, curve): (usize, usize),
    units: &[Option<String>],
    theme: &Theme,
) -> Div {
    let muted = theme.muted_foreground;
    let (whole, decimals) = model
        .cell(row, curve + 1)
        .map(split_figure)
        .unwrap_or_default();
    let small = |text: String| {
        div()
            .text_size(px(TYPE_DENSE_SIZE))
            .font_weight(FontWeight::NORMAL)
            .text_color(muted)
            .child(text)
    };
    let name = (model.curve_count() > 1).then(|| model.column_name(curve + 1));
    let unit = units.get(curve).cloned().flatten();
    h_flex()
        .items_baseline()
        .text_size(px(17.0))
        .line_height(px(24.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.foreground)
        .children(name.map(|name| small(name).mr(px(8.0))))
        .child(whole)
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .text_color(muted)
                .child(decimals),
        )
        .children(unit.map(|unit| small(unit).ml(px(3.0))))
}

/// The x of the row, then each curve's value.
fn tooltip(model: &XyPlotModel, row: usize, units: &[Option<String>], theme: &Theme) -> Div {
    let muted = theme.muted_foreground;
    let x = model.cell(row, 0).map(split_figure).unwrap_or_default();
    let curves = model.curve_count();
    v_flex()
        .px(px(12.0))
        .py(px(8.0))
        .whitespace_nowrap()
        .rounded(px(RADIUS_CARD))
        .border_1()
        .border_color(theme.border)
        .bg(theme.popover)
        .shadow_lg()
        .child(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(muted)
                .child(format!("{} {}{}", model.column_name(0), x.0, x.1)),
        )
        .children(
            (0..curves.min(TOOLTIP_CURVES))
                .map(|curve| value_line(model, (row, curve), units, theme)),
        )
        .children((curves > TOOLTIP_CURVES).then(|| {
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(muted)
                .child(format!("{} more curves", curves - TOOLTIP_CURVES))
        }))
}

#[cfg(test)]
#[path = "xy_hover_tests.rs"]
mod tests;
