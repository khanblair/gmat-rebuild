//! Virtualized diff view built on `v_virtual_list` with hard-wrapped rows.

use std::{ops::Range, rc::Rc};

use gpui_kit::{
    Context, ElementId, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Render, ScrollStrategy, StatefulInteractiveElement as _, Styled, TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Icon, Sizable as _, Theme, VirtualListScrollHandle, h_flex, v_flex,
        v_virtual_list,
    },
    div, px, size,
};

use crate::{
    components::{
        line_diff::{DiffLineKind, LineDiff, compute_line_diff},
        safe_text::wrap_text_columns,
    },
    tokens::{
        ICON_SMALL, RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3, TYPE_CODE_LINE, TYPE_DENSE_SIZE,
        TYPE_LABEL_SIZE,
    },
};

/// Conservative column wrap limit that fits within the narrowest 320 px agent panel
/// without horizontal scrolling.
pub const DIFF_WRAP_COLS: usize = 24;

const DEFAULT_DIFF_MAX_HEIGHT_PX: f32 = 240.0;
const LINE_NUMBER_WIDTH_PX: f32 = 28.0;
const MARKER_WIDTH_PX: f32 = 14.0;
const PAGE_SCROLL_ROWS: usize = 8;

/// One visual row rendered inside [`DiffView`]. Long diff lines wrap into
/// multiple rows with `is_continuation == true` and drop no character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrappedDiffRow {
    pub logical_line_index: usize,
    pub kind: DiffLineKind,
    pub old_line: Option<usize>,
    pub new_line: Option<usize>,
    pub is_continuation: bool,
    pub text: String,
}

/// Wraps every line in `diff` into visual rows fitting within `max_cols` columns.
pub fn wrap_diff_lines(diff: &LineDiff, max_cols: usize) -> Vec<WrappedDiffRow> {
    let mut rows = Vec::with_capacity(diff.lines.len());
    for (logical_line_index, line) in diff.lines.iter().enumerate() {
        for (chunk_ix, chunk) in wrap_text_columns(&line.text, max_cols)
            .into_iter()
            .enumerate()
        {
            let is_continuation = chunk_ix > 0;
            rows.push(WrappedDiffRow {
                logical_line_index,
                kind: line.kind,
                old_line: if is_continuation { None } else { line.old_line },
                new_line: if is_continuation { None } else { line.new_line },
                is_continuation,
                text: chunk,
            });
        }
    }
    rows
}

/// Virtualized, keyboard-scrollable view of a [`LineDiff`].
pub struct DiffView {
    id_prefix: String,
    diff: LineDiff,
    rows: Vec<WrappedDiffRow>,
    max_height_px: f32,
    scroll_row: usize,
    focus_handle: FocusHandle,
    scroll_handle: VirtualListScrollHandle,
    total_lines: Option<usize>,
}

impl DiffView {
    /// Creates a `DiffView` from raw before and after text.
    pub fn from_texts(
        id_prefix: impl Into<String>,
        before: &str,
        after: &str,
        cx: &mut Context<Self>,
    ) -> Self {
        let diff = compute_line_diff(before, after);
        Self::new(id_prefix, diff, cx)
    }

    /// Creates a `DiffView` from an already-computed [`LineDiff`].
    pub fn new(id_prefix: impl Into<String>, diff: LineDiff, cx: &mut Context<Self>) -> Self {
        let rows = wrap_diff_lines(&diff, DIFF_WRAP_COLS);
        Self {
            id_prefix: id_prefix.into(),
            diff,
            rows,
            max_height_px: DEFAULT_DIFF_MAX_HEIGHT_PX,
            scroll_row: 0,
            focus_handle: cx.focus_handle().tab_stop(true),
            scroll_handle: VirtualListScrollHandle::new(),
            total_lines: None,
        }
    }

    /// Sets the line count shown in the summary, for a diff the caller trimmed before it
    /// reached the view. `None` shows the number of lines held.
    pub fn set_total_lines(&mut self, total: Option<usize>, cx: &mut Context<Self>) {
        self.total_lines = total;
        cx.notify();
    }

    pub fn diff(&self) -> &LineDiff {
        &self.diff
    }

    pub fn rows(&self) -> &[WrappedDiffRow] {
        &self.rows
    }

    pub fn line_count(&self) -> usize {
        self.diff.lines.len()
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    pub fn scroll_to_row(&mut self, row_index: usize, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let clamped = row_index.min(self.rows.len() - 1);
        self.scroll_row = clamped;
        self.scroll_handle
            .scroll_to_item(clamped, ScrollStrategy::Top);
        cx.notify();
    }

    pub fn scroll_to_line(&mut self, line_index: usize, cx: &mut Context<Self>) {
        if let Some(row_ix) = self
            .rows
            .iter()
            .position(|row| row.logical_line_index == line_index)
        {
            self.scroll_to_row(row_ix, cx);
        } else if !self.rows.is_empty() {
            self.scroll_to_row(self.rows.len() - 1, cx);
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let last = self.rows.len() - 1;
        let next = match event.keystroke.key.as_str() {
            "down" => self.scroll_row.saturating_add(1).min(last),
            "up" => self.scroll_row.saturating_sub(1),
            "pagedown" => self.scroll_row.saturating_add(PAGE_SCROLL_ROWS).min(last),
            "pageup" => self.scroll_row.saturating_sub(PAGE_SCROLL_ROWS),
            "home" => 0,
            "end" => last,
            _ => return,
        };
        self.scroll_to_row(next, cx);
        cx.stop_propagation();
    }

    fn render_rows(
        &mut self,
        range: Range<usize>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<impl IntoElement + use<>> {
        let theme = cx.theme().clone();
        let prefix = self.id_prefix.clone();

        range
            .filter_map(|ix| {
                let row = self.rows.get(ix)?.clone();
                Some(render_diff_row(&prefix, ix, &row, &theme))
            })
            .collect()
    }

    fn render_body(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        if self.rows.is_empty() {
            return div()
                .px(px(SPACE_3))
                .py(px(SPACE_2))
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(theme.muted_foreground)
                .child("No line changes.")
                .into_any_element();
        }
        let content_height = (self.rows.len() as f32 * TYPE_CODE_LINE)
            .min(self.max_height_px)
            .max(TYPE_CODE_LINE);
        let item_sizes = Rc::new(
            self.rows
                .iter()
                .map(|_| size(px(0.0), px(TYPE_CODE_LINE)))
                .collect::<Vec<_>>(),
        );
        let entity = cx.entity().clone();
        let list_id = ElementId::Name(format!("{}-list", self.id_prefix).into());
        let scroll_handle = self.scroll_handle.clone();

        div()
            .w_full()
            .h(px(content_height))
            .min_h_0()
            .overflow_hidden()
            .child(
                v_virtual_list(entity, list_id, item_sizes, Self::render_rows)
                    .track_scroll(&scroll_handle)
                    .size_full(),
            )
            .into_any_element()
    }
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

fn render_diff_row(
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

fn render_notice_bar(text: &'static str, theme: &Theme) -> impl IntoElement {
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

impl Render for DiffView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let summary = format!(
            "+{} / -{} lines ({} total)",
            self.diff.added_count,
            self.diff.removed_count,
            self.total_lines.unwrap_or(self.diff.lines.len())
        );
        let fallback_notice = self.diff.used_fallback.then(|| {
            render_notice_bar(
                "Large diff: showing all old lines removed and all new lines added.",
                &theme,
            )
        });
        let escaped_notice = self
            .diff
            .had_escaped
            .then(|| render_notice_bar("Control and direction characters are escaped.", &theme));
        let body = self.render_body(&theme, cx);

        v_flex()
            .id(ElementId::Name(self.id_prefix.clone().into()))
            .test_support()
            .aria_label(format!("Diff, {summary}"))
            .w_full()
            .min_w_0()
            .rounded(px(RADIUS_CONTROL))
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .overflow_hidden()
            .track_focus(&self.focus_handle)
            .tab_stop(true)
            .focus_visible(|style| style.border_2().border_color(theme.ring))
            .on_key_down(cx.listener(Self::on_key_down))
            .child(
                h_flex()
                    .w_full()
                    .px(px(SPACE_2))
                    .py(px(SPACE_1))
                    .bg(theme.muted)
                    .border_b_1()
                    .border_color(theme.border)
                    .font_family(theme.mono_font_family.clone())
                    .text_size(px(TYPE_LABEL_SIZE))
                    .text_color(theme.muted_foreground)
                    .child(summary),
            )
            .children(fallback_notice)
            .children(escaped_notice)
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_padded_long_line_into_continuation_rows_without_dropping_chars() {
        let hidden_tail = "delete_everything();";
        let long_line = format!("x = 1;{}{hidden_tail}", " ".repeat(96));
        let diff = compute_line_diff("x = 1;\n", &format!("{long_line}\n"));
        let rows = wrap_diff_lines(&diff, DIFF_WRAP_COLS);

        let added_rows: Vec<&WrappedDiffRow> = rows
            .iter()
            .filter(|row| row.kind == DiffLineKind::Added)
            .collect();
        assert!(added_rows.len() >= 5);
        assert!(!added_rows[0].is_continuation);
        assert_eq!(added_rows[0].new_line, Some(1));
        for cont in &added_rows[1..] {
            assert!(cont.is_continuation);
            assert_eq!(cont.old_line, None);
            assert_eq!(cont.new_line, None);
        }

        let reconstructed: String = added_rows.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(reconstructed, long_line);
        assert!(added_rows.iter().all(|r| r.text.len() <= DIFF_WRAP_COLS));
        assert!(added_rows.last().expect("last row").text.ends_with(");"));
    }
}
