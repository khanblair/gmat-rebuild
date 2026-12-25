//! Pure, bounded line diff between two texts.

use crate::components::{line_diff_search::matching_lines, safe_text::escape_visible_text};

/// Maximum combined line count of the changed middle (after the common prefix and suffix
/// are removed) eligible for the table search. A larger middle goes to the bounded search of
/// `line_diff_search`, which falls back only when too many lines differ.
pub const MAX_DIFF_LINES: usize = 4_000;

/// Maximum DP cell count (at 4 bytes per cell, <= 400 KiB) for minimal LCS diff.
pub const MAX_LCS_CELLS: usize = 100_000;

/// Classification of one line in a [`LineDiff`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffLineKind {
    Unchanged,
    Removed,
    Added,
}

impl DiffLineKind {
    /// One-character marker shown in the diff gutter.
    pub fn marker(self) -> &'static str {
        match self {
            Self::Unchanged => " ",
            Self::Removed => "-",
            Self::Added => "+",
        }
    }
}

/// One escaped line produced by [`compute_line_diff`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    pub old_line: Option<usize>,
    pub new_line: Option<usize>,
    /// Line text with control and text direction characters visibly escaped.
    pub text: String,
    pub had_escaped: bool,
}

/// Result of computing a line diff between before and after text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineDiff {
    pub lines: Vec<DiffLine>,
    /// True when the inputs exceeded bounds and all old/new lines were emitted directly.
    pub used_fallback: bool,
    pub added_count: usize,
    pub removed_count: usize,
    pub had_escaped: bool,
}

impl LineDiff {
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn has_changes(&self) -> bool {
        self.added_count > 0 || self.removed_count > 0
    }
}

/// Returns true when `text` has at least one `\r\n` and no bare `\n`.
fn is_pure_crlf(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut saw_crlf = false;
    for (idx, &byte) in bytes.iter().enumerate() {
        if byte == b'\n' {
            if idx > 0 && bytes[idx - 1] == b'\r' {
                saw_crlf = true;
            } else {
                return false;
            }
        }
    }
    saw_crlf
}

/// Splits text on `'\n'`. Only strips line-ending `'\r'` when `strip_crlf` is
/// true so mismatched endings and embedded `'\r'` characters stay visible.
fn split_diff_lines(text: &str, strip_crlf: bool) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut parts: Vec<&str> = text.split('\n').collect();
    if text.ends_with('\n') {
        parts.pop();
    }
    if strip_crlf {
        let len = parts.len();
        let ends_nl = text.ends_with('\n');
        for (idx, part) in parts.iter_mut().enumerate() {
            if (idx + 1 < len || ends_nl)
                && let Some(stripped) = part.strip_suffix('\r')
            {
                *part = stripped;
            }
        }
    }
    parts
}

fn push_line(
    out: &mut Vec<DiffLine>,
    kind: DiffLineKind,
    old_line: Option<usize>,
    new_line: Option<usize>,
    raw: &str,
) -> bool {
    let escaped = escape_visible_text(raw);
    let had_escaped = escaped.had_escaped;
    out.push(DiffLine {
        kind,
        old_line,
        new_line,
        text: escaped.text,
        had_escaped,
    });
    had_escaped
}

fn append_final_newline_change(diff: &mut LineDiff, before: &str, after: &str, both_crlf: bool) {
    if before.is_empty() || after.is_empty() {
        return;
    }
    let before_nl = before.ends_with('\n');
    let after_nl = after.ends_with('\n');
    if before_nl == after_nl {
        return;
    }
    let text = if both_crlf {
        "\\r\\n (final newline)"
    } else {
        "\\n (final newline)"
    };
    let kind = if after_nl {
        diff.added_count += 1;
        DiffLineKind::Added
    } else {
        diff.removed_count += 1;
        DiffLineKind::Removed
    };
    diff.lines.push(DiffLine {
        kind,
        old_line: None,
        new_line: None,
        text: text.to_owned(),
        had_escaped: false,
    });
}

fn fallback_diff(
    old_lines: &[&str],
    new_lines: &[&str],
    before: &str,
    after: &str,
    both_crlf: bool,
) -> LineDiff {
    let mut lines = Vec::with_capacity(old_lines.len() + new_lines.len());
    let mut had_escaped = false;

    for (idx, raw) in old_lines.iter().enumerate() {
        had_escaped |= push_line(&mut lines, DiffLineKind::Removed, Some(idx + 1), None, raw);
    }
    for (idx, raw) in new_lines.iter().enumerate() {
        had_escaped |= push_line(&mut lines, DiffLineKind::Added, None, Some(idx + 1), raw);
    }

    let mut diff = LineDiff {
        lines,
        used_fallback: true,
        added_count: new_lines.len(),
        removed_count: old_lines.len(),
        had_escaped,
    };
    append_final_newline_change(&mut diff, before, after, both_crlf);
    diff
}

fn common_prefix_len(old_lines: &[&str], new_lines: &[&str]) -> usize {
    old_lines
        .iter()
        .zip(new_lines.iter())
        .take_while(|(a, b)| a == b)
        .count()
}

fn common_suffix_len(old_lines: &[&str], new_lines: &[&str], prefix: usize) -> usize {
    let old_rem = &old_lines[prefix..];
    let new_rem = &new_lines[prefix..];
    old_rem
        .iter()
        .rev()
        .zip(new_rem.iter().rev())
        .take_while(|(a, b)| a == b)
        .count()
}

fn build_lcs_table(old_mid: &[&str], new_mid: &[&str]) -> Vec<u32> {
    let rows = old_mid.len();
    let cols = new_mid.len();
    let stride = cols + 1;
    let mut dp = vec![0u32; (rows + 1) * stride];

    for i in (0..rows).rev() {
        for j in (0..cols).rev() {
            let cell = if old_mid[i] == new_mid[j] {
                dp[(i + 1) * stride + (j + 1)] + 1
            } else {
                dp[(i + 1) * stride + j].max(dp[i * stride + (j + 1)])
            };
            dp[i * stride + j] = cell;
        }
    }
    dp
}

struct DiffBuilder {
    lines: Vec<DiffLine>,
    added_count: usize,
    removed_count: usize,
    had_escaped: bool,
}

impl DiffBuilder {
    fn new(capacity: usize) -> Self {
        Self {
            lines: Vec::with_capacity(capacity),
            added_count: 0,
            removed_count: 0,
            had_escaped: false,
        }
    }

    fn push(
        &mut self,
        kind: DiffLineKind,
        old_no: Option<usize>,
        new_no: Option<usize>,
        raw: &str,
    ) {
        match kind {
            DiffLineKind::Added => self.added_count += 1,
            DiffLineKind::Removed => self.removed_count += 1,
            DiffLineKind::Unchanged => {}
        }
        self.had_escaped |= push_line(&mut self.lines, kind, old_no, new_no, raw);
    }

    fn push_lcs_middle(
        &mut self,
        old_mid: &[&str],
        new_mid: &[&str],
        old_offset: usize,
        new_offset: usize,
    ) {
        let dp = build_lcs_table(old_mid, new_mid);
        let stride = new_mid.len() + 1;
        let (mut i, mut j) = (0usize, 0usize);

        while i < old_mid.len() && j < new_mid.len() {
            if old_mid[i] == new_mid[j] {
                self.push(
                    DiffLineKind::Unchanged,
                    Some(old_offset + i + 1),
                    Some(new_offset + j + 1),
                    old_mid[i],
                );
                i += 1;
                j += 1;
            } else if dp[(i + 1) * stride + j] >= dp[i * stride + (j + 1)] {
                self.push(
                    DiffLineKind::Removed,
                    Some(old_offset + i + 1),
                    None,
                    old_mid[i],
                );
                i += 1;
            } else {
                self.push(
                    DiffLineKind::Added,
                    None,
                    Some(new_offset + j + 1),
                    new_mid[j],
                );
                j += 1;
            }
        }
        while i < old_mid.len() {
            self.push(
                DiffLineKind::Removed,
                Some(old_offset + i + 1),
                None,
                old_mid[i],
            );
            i += 1;
        }
        while j < new_mid.len() {
            self.push(
                DiffLineKind::Added,
                None,
                Some(new_offset + j + 1),
                new_mid[j],
            );
            j += 1;
        }
    }

    /// Emits the middle from its equal pairs: before each pair, the removed then the added
    /// lines.
    fn push_matched_middle(
        &mut self,
        old_mid: &[&str],
        new_mid: &[&str],
        offset: usize,
        matches: &[(usize, usize)],
    ) {
        let (mut i, mut j) = (0usize, 0usize);
        let end = (old_mid.len(), new_mid.len());
        for &(old_ix, new_ix) in matches.iter().chain([&end]) {
            for (ix, raw) in old_mid.iter().enumerate().take(old_ix).skip(i) {
                self.push(DiffLineKind::Removed, Some(offset + ix + 1), None, raw);
            }
            for (ix, raw) in new_mid.iter().enumerate().take(new_ix).skip(j) {
                self.push(DiffLineKind::Added, None, Some(offset + ix + 1), raw);
            }
            if let Some(raw) = old_mid.get(old_ix) {
                let (old_no, new_no) = (offset + old_ix + 1, offset + new_ix + 1);
                self.push(DiffLineKind::Unchanged, Some(old_no), Some(new_no), raw);
            }
            (i, j) = (old_ix + 1, new_ix + 1);
        }
    }

    fn finish(self) -> LineDiff {
        LineDiff {
            lines: self.lines,
            used_fallback: false,
            added_count: self.added_count,
            removed_count: self.removed_count,
            had_escaped: self.had_escaped,
        }
    }
}

/// Computes a bounded line diff that never drops a line.
///
/// Equality is checked on raw lines before escaping so a literal escape sequence
/// and a real control character are never treated as equal.
pub fn compute_line_diff(before: &str, after: &str) -> LineDiff {
    let both_crlf = is_pure_crlf(before) && is_pure_crlf(after);
    let old_lines = split_diff_lines(before, both_crlf);
    let new_lines = split_diff_lines(after, both_crlf);

    // Trim the common prefix and suffix first: only the changed middle needs the bounds.
    let prefix = common_prefix_len(&old_lines, &new_lines);
    let suffix = common_suffix_len(&old_lines, &new_lines, prefix);
    let old_mid_end = old_lines.len() - suffix;
    let new_mid_end = new_lines.len() - suffix;
    let old_mid = &old_lines[prefix..old_mid_end];
    let new_mid = &new_lines[prefix..new_mid_end];

    let middle_lines = old_mid.len().saturating_add(new_mid.len());
    let cells = old_mid.len().checked_mul(new_mid.len());
    let fits_table =
        middle_lines <= MAX_DIFF_LINES && cells.is_some_and(|count| count <= MAX_LCS_CELLS);
    let matches = match fits_table {
        true => None,
        // Two small edits far apart make a large middle that is nearly all unchanged.
        false => match matching_lines(old_mid, new_mid) {
            Some(matches) => Some(matches),
            None => return fallback_diff(&old_lines, &new_lines, before, after, both_crlf),
        },
    };

    let mut builder = DiffBuilder::new(old_lines.len().max(new_lines.len()));
    for (idx, raw) in old_lines[..prefix].iter().enumerate() {
        builder.push(DiffLineKind::Unchanged, Some(idx + 1), Some(idx + 1), raw);
    }
    match matches {
        Some(matches) => builder.push_matched_middle(old_mid, new_mid, prefix, &matches),
        None => builder.push_lcs_middle(old_mid, new_mid, prefix, prefix),
    }
    for idx in 0..suffix {
        builder.push(
            DiffLineKind::Unchanged,
            Some(old_mid_end + idx + 1),
            Some(new_mid_end + idx + 1),
            old_lines[old_mid_end + idx],
        );
    }
    let mut diff = builder.finish();
    append_final_newline_change(&mut diff, before, after, both_crlf);
    diff
}
