//! The look of a plot's data table: a bordered card with a tinted header and ruled rows.
//! The first column is at the left, the values after it are at the right. A table too
//! narrow for its columns scrolls sideways, so the digits of a value stay readable.

use gpui_kit::{
    AnyElement, Div, FontWeight, InteractiveElement as _, ParentElement, Stateful,
    StatefulInteractiveElement as _, Styled, UniformList,
    component::{Theme, h_flex, v_flex},
    div,
    prelude::FluentBuilder as _,
    px,
};
use ui::tokens::{RADIUS_CARD, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE};

/// Height of one table row, with its rule.
const ROW: f32 = 29.0;
/// Space between a cell's text and its edges.
const CELL_PAD: f32 = 10.0;

/// The narrowest a column of values gets. A long value is then cut after its whole part.
const VALUE_WIDTH: f32 = 140.0;

/// The narrowest width that holds all the columns.
fn min_table_width(columns: usize, lead: Lead) -> f32 {
    let names = usize::from(lead == Lead::Name && columns > 0);
    let values = u16::try_from(columns - names).unwrap_or(u16::MAX);
    let lead_width = if names == 1 { NAME_WIDTH } else { 0.0 };
    lead_width + f32::from(values) * VALUE_WIDTH
}

/// Keeps a swipe to the side for the columns, so it does not also move the rows.
pub fn rows_only(mut list: UniformList) -> UniformList {
    list.style().restrict_scroll_to_axis = Some(true);
    list
}

/// The padding around the card, and the card around the header and the rows.
pub fn table_frame(
    columns: usize,
    lead: Lead,
    header: Div,
    rows: AnyElement,
    theme: &Theme,
) -> Div {
    let content = v_flex()
        .flex_1()
        .min_h_0()
        .w_full()
        .min_w(px(min_table_width(columns, lead)))
        .child(header)
        .child(div().flex_1().min_h_0().min_w_0().child(rows));
    v_flex().flex_1().min_h_0().min_w_0().p(px(12.0)).child(
        v_flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .rounded(px(RADIUS_CARD))
            .border_1()
            .border_color(theme.border)
            .child(
                v_flex()
                    .id("plot-table-columns")
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_x_scroll()
                    // A wheel turned up or down stays with the rows.
                    .restrict_scroll_to_axis()
                    .child(content),
            ),
    )
}

/// Width of a first column that holds a name, not a value.
const NAME_WIDTH: f32 = 84.0;

/// What the first column holds. A name is short, so the values get the width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lead {
    Name,
    Value,
}

/// One cell of the header or of a row.
fn cell(text: String, column: usize, lead: Lead) -> Div {
    let content = match split_exponent(&text) {
        // A long mantissa is cut, never the exponent: it gives the size of the value.
        Some((mantissa, exponent)) => h_flex()
            .when(column > 0, |parts| parts.justify_end())
            .child(div().min_w_0().truncate().child(mantissa.to_owned()))
            .child(div().flex_none().child(exponent.to_owned())),
        None => div().truncate().child(text),
    };
    div()
        .px(px(CELL_PAD))
        .when(column > 0 || lead == Lead::Value, |cell| {
            cell.flex_1().min_w(px(VALUE_WIDTH))
        })
        .when(column == 0 && lead == Lead::Name, |cell| {
            cell.w(px(NAME_WIDTH)).flex_none()
        })
        .when(column > 0, |cell| cell.text_right())
        .child(content)
}

/// The mantissa and the exponent of a number in exponent form, else None.
fn split_exponent(text: &str) -> Option<(&str, &str)> {
    let at = text.find('e')?;
    text.parse::<f64>().ok()?;
    Some(text.split_at(at))
}

/// The column names.
pub fn table_header(names: Vec<String>, lead: Lead, theme: &Theme) -> Div {
    h_flex()
        .w_full()
        .h(px(ROW))
        .flex_shrink_0()
        .items_center()
        .bg(theme.muted)
        .border_b_1()
        .border_color(theme.border)
        .text_size(px(TYPE_LABEL_SIZE))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.muted_foreground)
        .children(
            names
                .into_iter()
                .enumerate()
                .map(|(column, name)| cell(name, column, lead)),
        )
}

/// One row of values, filled when the keyboard cursor is on it.
pub fn table_line(
    id: (&'static str, usize),
    cells: Vec<String>,
    lead: Lead,
    selected: bool,
    theme: &Theme,
) -> Stateful<Div> {
    h_flex()
        .id(id)
        .w_full()
        .h(px(ROW))
        .items_center()
        .border_b_1()
        .border_color(theme.border)
        .text_size(px(TYPE_DENSE_SIZE))
        .text_color(theme.foreground)
        .font_family(theme.mono_font_family.clone())
        .when(selected, |line| line.bg(theme.accent))
        .children(
            cells
                .into_iter()
                .enumerate()
                .map(|(column, text)| cell(text, column, lead)),
        )
}

#[cfg(test)]
mod tests {
    use super::{Lead, min_table_width, split_exponent};

    #[test]
    fn every_value_column_keeps_its_width() {
        assert!((min_table_width(5, Lead::Name) - 644.0).abs() < f32::EPSILON);
        assert!((min_table_width(2, Lead::Value) - 280.0).abs() < f32::EPSILON);
        assert!(min_table_width(0, Lead::Name).abs() < f32::EPSILON);
    }

    #[test]
    fn only_a_number_in_exponent_form_is_split() {
        assert_eq!(
            split_exponent("8.213338687841554e-13"),
            Some(("8.213338687841554", "e-13"))
        );
        assert_eq!(split_exponent("-6706.7"), None);
        assert_eq!(split_exponent("no value"), None);
        assert_eq!(split_exponent("-inf"), None);
        assert_eq!(split_exponent("Sat"), None);
    }
}
