//! The rows a diff view draws: a changed or unchanged line, the gap that stands for folded
//! lines, and the notice bar above them.

use gpui_kit::{
    ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _,
    assets::IconName as LucideIcon,
    component::{Icon, Sizable as _, Theme, h_flex},
    div, px,
};

use crate::{
    components::{diff_view::WrappedDiffRow, line_diff::DiffLineKind},
    tokens::{ICON_SMALL, SPACE_1, SPACE_2, TYPE_CODE_LINE, TYPE_LABEL_SIZE},
};

const LINE_NUMBER_WIDTH_PX: f32 = 28.0;
const MARKER_WIDTH_PX: f32 = 14.0;

/// The fixed line under a box that cannot hold every row.
pub(super) fn render_more_note(
    prefix: &str,
    note: String,
    theme: &Theme,
) -> impl IntoElement + use<> {
    h_flex()
        .id(ElementId::Name(format!("{prefix}-more").into()))
        .test_support()
        .aria_label(note.clone())
        .w_full()
        .px(px(SPACE_2))
        .py(px(SPACE_1))
        .bg(theme.muted)
        .border_t_1()
        .border_color(theme.border)
        .text_size(px(TYPE_LABEL_SIZE))
        .text_color(theme.warning)
        .child(div().flex_1().min_w_0().child(note))
}

/// The row that stands for folded unchanged lines.
pub(super) fn render_gap_row(
    prefix: &str,
    first_row: usize,
    lines: usize,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let text = format!("{lines} unchanged lines");
    h_flex()
        .id(ElementId::Name(format!("{prefix}-gap-{first_row}").into()))
        .test_support()
        .aria_label(text.clone())
        .w_full()
        .h(px(TYPE_CODE_LINE))
        .items_center()
        .justify_center()
        .gap(px(SPACE_2))
        .bg(theme.background)
        .font_family(theme.mono_font_family.clone())
        .text_size(px(TYPE_LABEL_SIZE))
        .text_color(theme.muted_foreground)
        .child(text)
}

fn format_line_no(number: Option<usize>) -> String {
    match number {
        Some(n) => n.to_string(),
        None => String::new(),
    }
}

fn render_gutter_cell(
    width_px: f32,
    text: String,
    color: gpui_kit::Hsla,
) -> impl IntoElement + use<> {
    div()
        .w(px(width_px))
        .flex_shrink_0()
        .px(px(SPACE_1))
        .text_color(color)
        .child(text)
}

fn row_gutter_labels(row: &WrappedDiffRow) -> (String, String, String) {
    let marker = row.kind.marker();
    if row.is_continuation {
        return (
            String::new(),
            "\\".to_owned(),
            format!("{marker} \\ {}", row.text),
        );
    }
    let old_col = format_line_no(row.old_line);
    let new_col = format_line_no(row.new_line);
    let label = format!("{marker} {old_col} {new_col} {}", row.text);
    (old_col, new_col, label)
}

pub(super) fn render_diff_row(
    prefix: &str,
    ix: usize,
    row: &WrappedDiffRow,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let (accent, row_bg) = match row.kind {
        DiffLineKind::Unchanged => (theme.muted_foreground, theme.background),
        DiffLineKind::Removed => (theme.danger, theme.muted),
        DiffLineKind::Added => (theme.success, theme.muted),
    };
    let (old_col, new_col, label) = row_gutter_labels(row);
    let marker = row.kind.marker();
    let new_color = if row.is_continuation {
        accent
    } else {
        theme.muted_foreground
    };
    let border_color = if row.kind == DiffLineKind::Unchanged {
        theme.background
    } else {
        accent
    };

    h_flex()
        .id(ElementId::Name(format!("{prefix}-line-{ix}").into()))
        .test_support()
        .aria_label(label)
        .w_full()
        .h(px(TYPE_CODE_LINE))
        .items_center()
        .bg(row_bg)
        .border_l_2()
        .border_color(border_color)
        .font_family(theme.mono_font_family.clone())
        .text_size(px(TYPE_LABEL_SIZE))
        .child(render_gutter_cell(
            LINE_NUMBER_WIDTH_PX,
            old_col,
            theme.muted_foreground,
        ))
        .child(render_gutter_cell(LINE_NUMBER_WIDTH_PX, new_col, new_color))
        .child(
            div()
                .w(px(MARKER_WIDTH_PX))
                .flex_shrink_0()
                .text_color(accent)
                .child(marker),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .pr(px(SPACE_2))
                .text_color(theme.foreground)
                .child(row.text.clone()),
        )
}

pub(super) fn render_notice_bar(text: &'static str, theme: &Theme) -> impl IntoElement {
    h_flex()
        .w_full()
        .items_center()
        .gap(px(SPACE_2))
        .px(px(SPACE_2))
        .py(px(SPACE_1))
        .bg(theme.muted)
        .border_b_1()
        .border_color(theme.border)
        .child(
            Icon::new(LucideIcon::TriangleAlert)
                .with_size(px(ICON_SMALL))
                .text_color(theme.warning),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.warning)
                .child(text),
        )
}
