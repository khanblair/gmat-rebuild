//! The large figures over an XY plot: the final and peak value of each plotted quantity.
//! Every figure is one of the values the engine sent.

use gpui_kit::{
    Div, FontWeight, ParentElement, Styled,
    component::{Theme, h_flex, v_flex},
    div, px,
};
use ui::tokens::{TYPE_DENSE_SIZE, TYPE_LABEL_SIZE};

use crate::model::XyPlotModel;

/// Curves that get figures. The data table holds every curve.
const FIGURE_CURVES: usize = 3;

/// One figure: what it is, its whole part, its decimals and its unit.
#[derive(Debug, Clone, PartialEq)]
pub struct Figure {
    pub label: String,
    pub whole: String,
    pub decimals: String,
    pub unit: Option<String>,
}

/// A value as its whole part, with thousands separators, and its decimals with the point.
/// Very large and very small values are in exponent form, and are all whole part.
pub fn split_figure(value: f64) -> (String, String) {
    if !value.is_finite() {
        return ("no value".to_owned(), String::new());
    }
    let size = value.abs();
    if value != 0.0 && !(1e-4..1e15).contains(&size) {
        return (format!("{value:.6e}"), String::new());
    }
    let places = if size >= 100.0 {
        2
    } else if size >= 1.0 {
        4
    } else {
        6
    };
    let text = format!("{size:.places$}");
    let (whole, decimals) = text.split_once('.').unwrap_or((&text, ""));
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    let sign = if value < 0.0 && text.chars().any(|c| ('1'..='9').contains(&c)) {
        "-"
    } else {
        ""
    };
    (format!("{sign}{grouped}"), format!(".{decimals}"))
}

/// The short name of a curve: the part after the last dot, unless another curve ends the same.
fn short_name(names: &[String], index: usize) -> String {
    let last = |name: &str| name.rsplit('.').next().unwrap_or(name).to_owned();
    let short = last(&names[index]);
    let shared = names
        .iter()
        .enumerate()
        .any(|(other, name)| other != index && last(name) == short);
    if shared { names[index].clone() } else { short }
}

/// The final and peak figures of the first curves. `live` is true while points still arrive.
/// The peak says so when the plotted points are not the whole story: the x value goes back,
/// so the plot holds more than one pass, or points were dropped.
pub fn curve_figures(model: &XyPlotModel, units: &[Option<String>], live: bool) -> Vec<Figure> {
    let names: Vec<String> = (0..model.curve_count())
        .map(|curve| model.column_name(curve + 1))
        .collect();
    let mut figures = Vec::new();
    for curve in 0..names.len().min(FIGURE_CURVES) {
        let name = short_name(&names, curve);
        let unit = units.get(curve).cloned().flatten();
        let mut figure = |label: String, value: Option<f64>| {
            let Some(value) = value else {
                return;
            };
            let (whole, decimals) = split_figure(value);
            figures.push(Figure {
                label,
                whole,
                decimals,
                unit: unit.clone(),
            });
        };
        let final_label = if live {
            format!("{name} now")
        } else {
            format!("Final {name}")
        };
        figure(final_label, model.last_value(curve));
        let mut peak_label = format!("Peak {name}");
        if model.x_goes_back() {
            peak_label.push_str(", all passes");
        }
        if model.dropped() > 0 {
            peak_label.push_str(", kept points");
        }
        figure(peak_label, model.peak(curve));
    }
    figures
}

/// The figures side by side, and how many curves have none.
pub fn render_figures(figures: Vec<Figure>, more: usize, theme: &Theme) -> Div {
    let muted = theme.muted_foreground;
    h_flex()
        .flex_none()
        .flex_wrap()
        .items_end()
        .gap(px(32.0))
        .children(figures.into_iter().map(|figure| {
            v_flex()
                .child(
                    div()
                        .text_size(px(TYPE_DENSE_SIZE))
                        .text_color(muted)
                        .child(figure.label),
                )
                .child(
                    h_flex()
                        .items_baseline()
                        .text_size(px(24.0))
                        .line_height(px(30.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.foreground)
                        .child(figure.whole)
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(muted)
                                .child(figure.decimals),
                        )
                        .children(figure.unit.map(|unit| {
                            div()
                                .ml(px(4.0))
                                .text_size(px(TYPE_DENSE_SIZE))
                                .font_weight(FontWeight::NORMAL)
                                .text_color(muted)
                                .child(unit)
                        })),
                )
        }))
        .children((more > 0).then(|| {
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(muted)
                .child(format!("{more} more curves are in the data table."))
        }))
}

/// How many curves of the model have no figure.
pub fn curves_without_figures(model: &XyPlotModel) -> usize {
    model.curve_count().saturating_sub(FIGURE_CURVES)
}

#[cfg(test)]
#[path = "figures_tests.rs"]
mod tests;
