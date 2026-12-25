//! Virtualized diff view built on `v_virtual_list` with hard-wrapped rows.

use std::{ops::Range, rc::Rc};

use gpui_kit::{
    Context, ElementId, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Render, ScrollStrategy, StatefulInteractiveElement as _, Styled, TestSupportExt as _, Window,
    component::{ActiveTheme as _, Theme, VirtualListScrollHandle, h_flex, v_flex, v_virtual_list},
    div, px, size,
};

use crate::{
    components::{
        diff_fold::{ShownRow, all_rows, change_count, first_change, fold_button, folded_rows},
        diff_row::{render_diff_row, render_gap_row, render_more_note, render_notice_bar},
        line_diff::{DiffLineKind, LineDiff, compute_line_diff},
        safe_text::wrap_text_columns,
    },
    tokens::{
        RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3, TYPE_CODE_LINE, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE,
    },
};

/// Conservative column wrap limit that fits within the narrowest 320 px agent panel
/// without horizontal scrolling.
pub const DIFF_WRAP_COLS: usize = 24;

const DEFAULT_DIFF_MAX_HEIGHT_PX: f32 = 240.0;
/// Rows of the box on an approval card. It stays low enough that the whole box and the Allow
/// button fit the agent panel of the smallest usual window.
pub const APPROVAL_DIFF_ROWS: usize = 20;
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

/// Virtualized, keyboard-scrollable view of a [`LineDiff`]. It shows every row in a low box
/// unless [`DiffView::for_approval`] is called.
pub struct DiffView {
    id_prefix: String,
    diff: LineDiff,
    rows: Vec<WrappedDiffRow>,
    /// The rows the list draws: all of them, or the changes with their context.
    shown: Vec<ShownRow>,
    /// `None` when the view cannot fold, else whether it is folded now.
    folded: Option<bool>,
    /// The view is on an approval card: a taller box, which says when it has more to show.
    approval: bool,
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
        let shown = all_rows(&rows);
        Self {
            id_prefix: id_prefix.into(),
            diff,
            rows,
            shown,
            folded: None,
            approval: false,
            max_height_px: DEFAULT_DIFF_MAX_HEIGHT_PX,
            scroll_row: 0,
            focus_handle: cx.focus_handle().tab_stop(true),
            scroll_handle: VirtualListScrollHandle::new(),
            total_lines: None,
        }
    }

    /// Sets the view up for an approval card: a taller box that says when it has more rows,
    /// and long stretches of unchanged lines folded, with a button that shows the whole file.
    /// Every removed and added row stays in the list.
    pub fn for_approval(&mut self) {
        self.approval = true;
        self.max_height_px = APPROVAL_DIFF_ROWS as f32 * TYPE_CODE_LINE;
        if folded_rows(&self.diff.lines, &self.rows).len() < self.rows.len() {
            self.show_folded(true);
        }
    }

    /// The words under the box of an approval card that cannot hold every row.
    fn more_note(&self) -> Option<String> {
        let changed = self.diff.added_count + self.diff.removed_count;
        (self.approval && self.shown.len() > APPROVAL_DIFF_ROWS && changed > 0)
            .then(|| format!("Scroll to see all {changed} changed lines."))
    }

    fn show_folded(&mut self, folded: bool) {
        self.folded = Some(folded);
        self.shown = match folded {
            true => folded_rows(&self.diff.lines, &self.rows),
            false => all_rows(&self.rows),
        };
        // Centred, so wrapped lines above cannot push the first change out of the box.
        self.scroll_row = first_change(&self.rows, &self.shown);
        self.scroll_handle
            .scroll_to_item(self.scroll_row, ScrollStrategy::Center);
    }

    /// The rows the list draws, in order.
    pub fn shown_rows(&self) -> &[ShownRow] {
        &self.shown
    }

    /// The row of the list that is scrolled to.
    pub fn scroll_row(&self) -> usize {
        self.scroll_row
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
        if self.shown.is_empty() {
            return;
        }
        let clamped = row_index.min(self.shown.len() - 1);
        self.scroll_row = clamped;
        self.scroll_handle
            .scroll_to_item(clamped, ScrollStrategy::Top);
        cx.notify();
    }

    pub fn scroll_to_line(&mut self, line_index: usize, cx: &mut Context<Self>) {
        // A folded line scrolls to the next row shown.
        let found = self.shown.iter().position(|shown| match shown {
            ShownRow::Row(ix) => self.rows[*ix].logical_line_index >= line_index,
            ShownRow::Gap { .. } => false,
        });
        self.scroll_to_row(found.unwrap_or(usize::MAX), cx);
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.shown.is_empty() {
            return;
        }
        let last = self.shown.len() - 1;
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
            .filter_map(|ix| match *self.shown.get(ix)? {
                ShownRow::Row(row) => Some(
                    render_diff_row(&prefix, row, self.rows.get(row)?, &theme).into_any_element(),
                ),
                ShownRow::Gap { first_row, lines } => {
                    Some(render_gap_row(&prefix, first_row, lines, &theme).into_any_element())
                }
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
        let content_height = (self.shown.len() as f32 * TYPE_CODE_LINE)
            .min(self.max_height_px)
            .max(TYPE_CODE_LINE);
        let item_sizes = Rc::new(
            self.shown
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

impl DiffView {
    /// The counts above the rows. Two or more separate changes are said, so a change further
    /// down is not missed.
    fn summary(&self) -> String {
        let places = match change_count(&self.diff.lines) {
            0 | 1 => String::new(),
            count => format!(" in {count} places"),
        };
        format!(
            "+{} / -{} lines{places} ({} total)",
            self.diff.added_count,
            self.diff.removed_count,
            self.total_lines.unwrap_or(self.diff.lines.len())
        )
    }

    fn render_header(
        &self,
        summary: String,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let toggle = self.folded.map(|folded| {
            fold_button(&self.id_prefix, folded).on_click(cx.listener(move |this, _, _, cx| {
                this.show_folded(!folded);
                cx.notify();
            }))
        });
        h_flex()
            .w_full()
            .items_center()
            .gap(px(SPACE_2))
            .px(px(SPACE_2))
            .py(px(SPACE_1))
            .bg(theme.muted)
            .border_b_1()
            .border_color(theme.border)
            .font_family(theme.mono_font_family.clone())
            .text_size(px(TYPE_LABEL_SIZE))
            .text_color(theme.muted_foreground)
            .child(div().flex_1().min_w_0().child(summary))
            .children(toggle)
    }
}

impl Render for DiffView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let summary = self.summary();
        let header = self.render_header(summary.clone(), &theme, cx);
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
        let more = self
            .more_note()
            .map(|note| render_more_note(&self.id_prefix, note, &theme));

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
            .child(header)
            .children(fallback_notice)
            .children(escaped_notice)
            .child(body)
            .children(more)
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
