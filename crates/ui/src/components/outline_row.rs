//! The one look of a sidebar row: chevron, icon, label, and the small text at the right. The
//! trees and the outline's lists share it, so the whole sidebar reads as one list.

use std::ops::Range;

use gpui_kit::{
    AnyElement, App, Div, FontWeight, HighlightStyle, Hsla, InteractiveElement, IntoElement,
    ParentElement, SharedString, Styled, StyledText,
    component::{ActiveTheme as _, h_flex},
    div, px,
};

use crate::{icons::Glyph, kit::row_height, tokens::RADIUS_CONTROL};

/// The width of the disclosure chevron.
pub(crate) const CHEVRON: f32 = 10.0;
/// The size of a row's icon.
const ROW_ICON: f32 = 14.0;

/// What one row shows.
pub struct RowParts {
    /// Space left of the first item.
    pub pad: f32,
    /// A disclosure chevron, pointing down when true.
    pub chevron: Option<bool>,
    /// Draws the chevron inside `pad`, so the icon lines up with rows that have none.
    pub gutter_chevron: bool,
    /// The row's hover group, when the chevron shows only while the pointer is on the row.
    pub chevron_on_hover: Option<SharedString>,
    /// The icon and its color. No color means the muted one.
    pub glyph: Option<(Glyph, Option<Hsla>)>,
    pub label: SharedString,
    /// The small text at the right.
    pub meta: Option<SharedString>,
    /// Colors the label and the small text, for a running or failed row.
    pub color: Option<Hsla>,
    /// Drawn after the small text.
    pub trailing: Option<AnyElement>,
    /// The part of the label that matches this text is marked. Blank marks nothing.
    pub query: String,
}

impl RowParts {
    pub fn new(pad: f32, label: impl Into<SharedString>) -> Self {
        Self {
            pad,
            chevron: None,
            gutter_chevron: false,
            chevron_on_hover: None,
            glyph: None,
            label: label.into(),
            meta: None,
            color: None,
            trailing: None,
            query: String::new(),
        }
    }
}

/// The byte range of the first case-blind match of `query` in `label`.
fn match_range(label: &str, query: &str) -> Option<Range<usize>> {
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    let start = label.to_ascii_lowercase().find(&needle)?;
    Some(start..start + needle.len())
}

fn chevron(open: bool, color: Hsla) -> impl IntoElement {
    let glyph = if open {
        Glyph::ChevronDown
    } else {
        Glyph::ChevronRight
    };
    div()
        .flex_none()
        .w(px(CHEVRON))
        .child(glyph.icon(CHEVRON).text_color(color))
}

/// A row's chevron with `gap` after it. With a hover group it shows only under the pointer.
fn disclosure(open: bool, gap: f32, hover: Option<SharedString>, color: Hsla) -> impl IntoElement {
    let mark = div().flex_none().mr(px(gap)).child(chevron(open, color));
    match hover {
        Some(group) => mark.invisible().group_hover(group, |style| style.visible()),
        None => mark,
    }
}

/// The row's content, to be put inside a [`outline_row_frame`].
pub fn outline_row_content(parts: RowParts, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    let marked = match_range(&parts.label, &parts.query).map(|range| {
        let style = HighlightStyle {
            background_color: Some(theme.selection),
            ..Default::default()
        };
        StyledText::new(parts.label.clone()).with_highlights([(range, style)])
    });
    let pad = match (parts.chevron, parts.gutter_chevron) {
        (Some(_), true) => (parts.pad - CHEVRON).max(0.0),
        _ => parts.pad,
    };
    let mut line = h_flex()
        .w_full()
        .min_w_0()
        .items_center()
        .pl(px(pad))
        .pr(px(8.0))
        .text_size(px(13.0))
        .whitespace_nowrap();
    if let Some(open) = parts.chevron {
        let gap = if parts.gutter_chevron { 0.0 } else { 6.0 };
        line = line.child(disclosure(open, gap, parts.chevron_on_hover, muted));
    }
    if let Some((glyph, color)) = parts.glyph {
        line = line.child(
            div()
                .flex_none()
                .mr(px(6.0))
                .child(glyph.icon(ROW_ICON).text_color(color.unwrap_or(muted))),
        );
    }
    let label = div()
        .min_w_0()
        .truncate()
        .text_color(parts.color.unwrap_or(theme.foreground));
    let label = match marked {
        Some(text) => label.child(text),
        None => label.child(parts.label),
    };
    line.child(label)
        .child(div().flex_1())
        .children(parts.meta.map(|meta| {
            div()
                .min_w_0()
                .truncate()
                .pl(px(6.0))
                .text_size(px(11.0))
                .text_color(parts.color.unwrap_or(muted))
                .child(meta)
        }))
        .children(
            parts
                .trailing
                .map(|element| div().flex_none().pl(px(6.0)).child(element)),
        )
}

/// Sizes and colors a row's box: its height, selection, hover and keyboard ring.
pub fn outline_row_frame(row: Div, selected: bool, focused: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let ring = if focused {
        theme.ring
    } else {
        gpui_kit::transparent_black()
    };
    let hover = theme.muted;
    let row = row
        .relative()
        .w_full()
        .h(px(row_height(cx)))
        .flex_none()
        .flex()
        .items_center()
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(ring)
        .cursor_pointer();
    if selected {
        row.bg(theme.sidebar_accent).font_weight(FontWeight::NORMAL)
    } else {
        row.hover(move |style| style.bg(hover))
    }
}

/// The line a list shows when it has nothing: small, muted and indented.
pub fn outline_empty_line(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .pl(px(22.0))
        .pr(px(10.0))
        .py(px(4.0))
        .text_size(px(12.0))
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

#[cfg(test)]
mod tests {
    use super::match_range;

    #[test]
    fn a_match_is_found_without_case_and_a_blank_search_marks_nothing() {
        assert_eq!(match_range("Sat_TOI", "toi"), Some(4..7));
        assert_eq!(match_range("Sat", "  "), None);
        assert_eq!(match_range("Sat", "x"), None);
    }
}
