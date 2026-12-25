//! Which rows of a diff show when its unchanged lines are folded. Only unchanged lines are ever
//! hidden: every removed and added row stays, so a folded diff never shows less of the change.

use std::ops::Range;

use gpui_kit::{
    ElementId,
    component::button::{Button, ButtonVariants as _},
};

use crate::{
    components::{
        diff_view::WrappedDiffRow,
        line_diff::{DiffLine, DiffLineKind},
    },
    kit::text_button,
    tokens::{TYPE_CODE_LINE, TYPE_LABEL_SIZE},
};

/// Unchanged lines kept above and below each change.
pub const FOLD_CONTEXT_LINES: usize = 2;

/// One row of the list a diff view draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShownRow {
    /// A row of the full diff, by its index.
    Row(usize),
    /// Unchanged lines that are folded away.
    Gap {
        /// Index of the first folded row, which names the gap.
        first_row: usize,
        lines: usize,
    },
}

/// The number of separate changes: runs of removed and added lines.
pub fn change_count(lines: &[DiffLine]) -> usize {
    let changed = |line: &DiffLine| line.kind != DiffLineKind::Unchanged;
    let mut before = false;
    let mut count = 0;
    for line in lines {
        count += usize::from(changed(line) && !before);
        before = changed(line);
    }
    count
}

/// Every row of the diff, in order.
pub fn all_rows(rows: &[WrappedDiffRow]) -> Vec<ShownRow> {
    (0..rows.len()).map(ShownRow::Row).collect()
}

/// The rows with each long stretch of unchanged lines replaced by one gap row. A stretch of one
/// line stays, because its gap would take the same room.
pub fn folded_rows(lines: &[DiffLine], rows: &[WrappedDiffRow]) -> Vec<ShownRow> {
    let hidden = hidden_stretches(lines);
    let mut shown = Vec::new();
    let mut next = 0;
    for stretch in hidden {
        let from = first_row_of(rows, stretch.start);
        let to = first_row_of(rows, stretch.end);
        shown.extend((next..from).map(ShownRow::Row));
        shown.push(ShownRow::Gap {
            first_row: from,
            lines: stretch.len(),
        });
        next = to;
    }
    shown.extend((next..rows.len()).map(ShownRow::Row));
    shown
}

/// The place in `shown` of the first changed row, or the top when nothing changed.
pub fn first_change(rows: &[WrappedDiffRow], shown: &[ShownRow]) -> usize {
    let changed = |row: &WrappedDiffRow| row.kind != DiffLineKind::Unchanged;
    let first = shown.iter().position(|shown| match shown {
        ShownRow::Row(ix) => rows.get(*ix).is_some_and(changed),
        ShownRow::Gap { .. } => false,
    });
    first.unwrap_or(0)
}

/// The button that swaps between the changes and the whole file.
pub(super) fn fold_button(prefix: &str, folded: bool) -> Button {
    let label = match folded {
        true => "Show whole file",
        false => "Show changes only",
    };
    let id = ElementId::Name(format!("{prefix}-fold").into());
    text_button(id, label.into(), TYPE_LABEL_SIZE, TYPE_CODE_LINE)
        .ghost()
        .tab_stop(true)
}

fn first_row_of(rows: &[WrappedDiffRow], line: usize) -> usize {
    rows.partition_point(|row| row.logical_line_index < line)
}

/// Ranges of line indices that are further than the context from every change.
fn hidden_stretches(lines: &[DiffLine]) -> Vec<Range<usize>> {
    let mut keep = vec![false; lines.len()];
    for (ix, line) in lines.iter().enumerate() {
        if line.kind == DiffLineKind::Unchanged {
            continue;
        }
        let end = ix.saturating_add(FOLD_CONTEXT_LINES + 1).min(lines.len());
        keep[ix.saturating_sub(FOLD_CONTEXT_LINES)..end].fill(true);
    }
    let mut stretches = Vec::new();
    let mut ix = 0;
    for run in keep.chunk_by(|a, b| a == b) {
        if !run[0] && run.len() > 1 {
            stretches.push(ix..ix + run.len());
        }
        ix += run.len();
    }
    stretches
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::{
        diff_view::{DIFF_WRAP_COLS, wrap_diff_lines},
        line_diff::{LineDiff, compute_line_diff},
    };

    fn numbered(changed: &[usize]) -> LineDiff {
        let line = |n: usize| format!("line {n}\n");
        let before: String = (1..=100).map(line).collect();
        let after: String = (1..=100)
            .map(|n| match changed.contains(&n) {
                true => format!("changed {n}\n"),
                false => line(n),
            })
            .collect();
        compute_line_diff(&before, &after)
    }

    /// The text of every changed row, in the order shown.
    fn changed_text(rows: &[WrappedDiffRow], shown: &[ShownRow]) -> Vec<String> {
        (shown.iter())
            .filter_map(|row| match row {
                ShownRow::Row(ix) => rows.get(*ix),
                ShownRow::Gap { .. } => None,
            })
            .filter(|row| row.kind != DiffLineKind::Unchanged)
            .map(|row| row.text.clone())
            .collect()
    }

    #[test]
    fn two_changes_far_apart_both_stay_with_their_context() {
        let diff = numbered(&[10, 90]);
        let rows = wrap_diff_lines(&diff, DIFF_WRAP_COLS);
        let shown = folded_rows(&diff.lines, &rows);
        assert_eq!(change_count(&diff.lines), 2);
        assert_eq!(
            changed_text(&rows, &shown),
            ["line 10", "changed 10", "line 90", "changed 90"]
        );
        let gaps: Vec<usize> = (shown.iter())
            .filter_map(|row| match row {
                ShownRow::Gap { lines, .. } => Some(*lines),
                ShownRow::Row(_) => None,
            })
            .collect();
        // Lines 1 to 7, 13 to 87 and 93 to 100.
        assert_eq!(gaps, [7, 75, 8]);
        // Each change keeps two lines on both sides: 2 + 2 + 2 rows, plus the three gaps.
        assert_eq!(shown.len(), 6 + 6 + 3);
    }

    #[test]
    fn a_single_unchanged_line_is_not_folded() {
        // Lines 6 and 7 are the context of the first change, 9 and 10 of the second.
        let diff = numbered(&[5, 11]);
        let rows = wrap_diff_lines(&diff, DIFF_WRAP_COLS);
        let shown = folded_rows(&diff.lines, &rows);
        let gaps = (shown.iter())
            .filter(|row| matches!(row, ShownRow::Gap { .. }))
            .count();
        assert_eq!(gaps, 2, "line 8 alone stays between the changes");
    }

    #[test]
    fn a_wrapped_changed_line_keeps_every_one_of_its_rows() {
        let tail = "delete_everything();";
        let long = format!("x = 1;{}{tail}", " ".repeat(200));
        let before = "a\n".repeat(30);
        let diff = compute_line_diff(&before, &format!("{before}{long}\n"));
        let rows = wrap_diff_lines(&diff, DIFF_WRAP_COLS);
        let shown = folded_rows(&diff.lines, &rows);
        assert_eq!(changed_text(&rows, &shown).concat(), long);
    }

    #[test]
    fn a_diff_with_no_unchanged_line_folds_nothing() {
        let diff = compute_line_diff("a\nb\n", "c\nd\n");
        let rows = wrap_diff_lines(&diff, DIFF_WRAP_COLS);
        assert_eq!(folded_rows(&diff.lines, &rows), all_rows(&rows));
    }
}
