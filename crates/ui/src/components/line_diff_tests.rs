//! Unit tests for `line_diff`.

use crate::components::line_diff::{DiffLineKind, LineDiff, compute_line_diff};

fn kinds_and_text(diff: &LineDiff) -> Vec<(DiffLineKind, &str)> {
    diff.lines
        .iter()
        .map(|line| (line.kind, line.text.as_str()))
        .collect()
}

#[test]
fn equal_inputs_produce_unchanged_lines() {
    let diff = compute_line_diff("a\nb\nc\n", "a\nb\nc\n");
    assert!(!diff.used_fallback);
    assert!(!diff.has_changes());
    assert_eq!(
        kinds_and_text(&diff),
        vec![
            (DiffLineKind::Unchanged, "a"),
            (DiffLineKind::Unchanged, "b"),
            (DiffLineKind::Unchanged, "c"),
        ]
    );
}

#[test]
fn insert_delete_and_replace() {
    let insert = compute_line_diff("a\nc\n", "a\nb\nc\n");
    assert_eq!(
        kinds_and_text(&insert),
        vec![
            (DiffLineKind::Unchanged, "a"),
            (DiffLineKind::Added, "b"),
            (DiffLineKind::Unchanged, "c"),
        ]
    );

    let delete = compute_line_diff("a\nb\nc\n", "a\nc\n");
    assert_eq!(
        kinds_and_text(&delete),
        vec![
            (DiffLineKind::Unchanged, "a"),
            (DiffLineKind::Removed, "b"),
            (DiffLineKind::Unchanged, "c"),
        ]
    );

    let replace = compute_line_diff("a\nold\nc\n", "a\nnew\nc\n");
    assert_eq!(replace.removed_count, 1);
    assert_eq!(replace.added_count, 1);
    assert_eq!(
        kinds_and_text(&replace),
        vec![
            (DiffLineKind::Unchanged, "a"),
            (DiffLineKind::Removed, "old"),
            (DiffLineKind::Added, "new"),
            (DiffLineKind::Unchanged, "c"),
        ]
    );
}

#[test]
fn empty_before_and_empty_after() {
    let added = compute_line_diff("", "line1\nline2\n");
    assert_eq!(added.added_count, 2);
    assert_eq!(added.removed_count, 0);
    assert_eq!(
        kinds_and_text(&added),
        vec![
            (DiffLineKind::Added, "line1"),
            (DiffLineKind::Added, "line2"),
        ]
    );

    let removed = compute_line_diff("line1\nline2\n", "");
    assert_eq!(removed.added_count, 0);
    assert_eq!(removed.removed_count, 2);
    assert_eq!(
        kinds_and_text(&removed),
        vec![
            (DiffLineKind::Removed, "line1"),
            (DiffLineKind::Removed, "line2"),
        ]
    );

    let both_empty = compute_line_diff("", "");
    assert!(both_empty.is_empty());
    assert!(!both_empty.has_changes());
}

#[test]
fn final_newline_only_change_is_reported_as_change() {
    let added_nl = compute_line_diff("a\nb", "a\nb\n");
    assert!(added_nl.has_changes());
    assert_eq!(added_nl.added_count, 1);
    assert_eq!(added_nl.removed_count, 0);
    assert_eq!(
        kinds_and_text(&added_nl),
        vec![
            (DiffLineKind::Unchanged, "a"),
            (DiffLineKind::Unchanged, "b"),
            (DiffLineKind::Added, "\\n (final newline)"),
        ]
    );

    let removed_nl = compute_line_diff("a\nb\n", "a\nb");
    assert!(removed_nl.has_changes());
    assert_eq!(removed_nl.added_count, 0);
    assert_eq!(removed_nl.removed_count, 1);
    assert_eq!(
        kinds_and_text(&removed_nl),
        vec![
            (DiffLineKind::Unchanged, "a"),
            (DiffLineKind::Unchanged, "b"),
            (DiffLineKind::Removed, "\\n (final newline)"),
        ]
    );

    let crlf_added_nl = compute_line_diff("a\r\nb", "a\r\nb\r\n");
    assert!(crlf_added_nl.has_changes());
    assert!(!crlf_added_nl.had_escaped);
    assert_eq!(
        kinds_and_text(&crlf_added_nl),
        vec![
            (DiffLineKind::Unchanged, "a"),
            (DiffLineKind::Unchanged, "b"),
            (DiffLineKind::Added, "\\r\\n (final newline)"),
        ]
    );
}

#[test]
fn both_crlf_has_no_escape_noise_and_mismatched_endings_show_difference() {
    let same_crlf = compute_line_diff("a\r\nb\r\n", "a\r\nc\r\n");
    assert!(!same_crlf.had_escaped);
    assert_eq!(
        kinds_and_text(&same_crlf),
        vec![
            (DiffLineKind::Unchanged, "a"),
            (DiffLineKind::Removed, "b"),
            (DiffLineKind::Added, "c"),
        ]
    );

    let embedded_cr = compute_line_diff("a\r\nb\r\n", "a\r\nb\rspoof\r\n");
    assert!(embedded_cr.had_escaped);
    assert_eq!(embedded_cr.lines[2].text, "b\\rspoof");

    let mismatched = compute_line_diff("a\nb\n", "a\r\nb\r\n");
    assert!(mismatched.had_escaped);
    assert_eq!(mismatched.removed_count, 2);
    assert_eq!(mismatched.added_count, 2);
    assert_eq!(mismatched.lines[2].text, "a\\r");
    assert_eq!(mismatched.lines[3].text, "b\\r");
}

#[test]
fn raw_direction_char_is_not_equal_to_literal_escape_text() {
    let diff = compute_line_diff("a\\u{202E}b", "a\u{202E}b");
    assert_eq!(diff.removed_count, 1);
    assert_eq!(diff.added_count, 1);
    assert!(diff.had_escaped);
    assert_eq!(diff.lines[1].text, "a\\u{202E}b");
    assert!(diff.lines[1].had_escaped);
}

#[test]
fn large_pair_uses_fallback_and_keeps_every_line() {
    let old_count = 350;
    let new_count = 350;
    let before: String = (0..old_count).map(|i| format!("old-{i}\n")).collect();
    let after: String = (0..new_count).map(|i| format!("new-{i}\n")).collect();

    let diff = compute_line_diff(&before, &after);
    assert!(diff.used_fallback);
    assert_eq!(diff.removed_count, old_count);
    assert_eq!(diff.added_count, new_count);
    assert_eq!(diff.lines.len(), old_count + new_count);

    for (i, line) in diff.lines[..old_count].iter().enumerate() {
        assert_eq!(line.kind, DiffLineKind::Removed);
        assert_eq!(line.old_line, Some(i + 1));
        assert_eq!(line.new_line, None);
        assert_eq!(line.text, format!("old-{i}"));
    }
    for (i, line) in diff.lines[old_count..].iter().enumerate() {
        assert_eq!(line.kind, DiffLineKind::Added);
        assert_eq!(line.old_line, None);
        assert_eq!(line.new_line, Some(i + 1));
        assert_eq!(line.text, format!("new-{i}"));
    }
}

#[test]
fn one_edit_in_a_10000_line_text_is_a_minimal_diff() {
    let before: String = (1..=10_000).map(|n| format!("Line{n};\n")).collect();
    let after = before.replacen("Line5000;", "Line5000 = 1;", 1);

    let diff = compute_line_diff(&before, &after);
    assert!(!diff.used_fallback);
    assert_eq!(diff.removed_count, 1);
    assert_eq!(diff.added_count, 1);
    assert_eq!(diff.lines.len(), 10_001);

    let removed = diff
        .lines
        .iter()
        .find(|line| line.kind == DiffLineKind::Removed)
        .expect("removed line");
    assert_eq!(removed.old_line, Some(5000));
    assert_eq!(removed.text, "Line5000;");
    let added = diff
        .lines
        .iter()
        .find(|line| line.kind == DiffLineKind::Added)
        .expect("added line");
    assert_eq!(added.new_line, Some(5000));
    assert_eq!(added.text, "Line5000 = 1;");
}

#[test]
fn large_changed_middle_still_falls_back() {
    let before: String = (0..3_000).map(|i| format!("old-{i}\n")).collect();
    let after: String = (0..3_000).map(|i| format!("new-{i}\n")).collect();

    let diff = compute_line_diff(&before, &after);
    assert!(diff.used_fallback);
    assert_eq!(diff.lines.len(), 6_000);
}

/// Above the table limit the bounded search decides what an approval shows, so both texts must
/// come back from its lines, numbers included.
#[test]
fn a_diff_over_the_table_limit_rebuilds_both_texts() {
    // Every fourth line repeats, so equal lines are not all unique.
    let line = |n: usize| match n % 4 {
        0 => "end;".to_owned(),
        _ => format!("line {n};"),
    };
    let old: Vec<String> = (0..900).map(line).collect();
    let mut new = old.clone();
    new.remove(700);
    new.remove(699);
    new[450] = "changed;".to_owned();
    new.insert(300, "end;".to_owned());
    new.insert(300, "added;".to_owned());
    new[5] = "first change;".to_owned();
    new.push("tail without a newline".to_owned());
    let before = format!("{}\n", old.join("\n"));
    let after = new.join("\n");

    let diff = compute_line_diff(&before, &after);
    assert!(!diff.used_fallback);
    // The note on the final newline has no line number and is in neither text.
    let real = (diff.lines.iter()).filter(|line| line.old_line.or(line.new_line).is_some());
    let (mut rebuilt_old, mut rebuilt_new) = (Vec::new(), Vec::new());
    for line in real {
        if line.kind != DiffLineKind::Added {
            assert_eq!(line.old_line, Some(rebuilt_old.len() + 1));
            rebuilt_old.push(line.text.clone());
        }
        if line.kind != DiffLineKind::Removed {
            assert_eq!(line.new_line, Some(rebuilt_new.len() + 1));
            rebuilt_new.push(line.text.clone());
        }
    }
    assert_eq!(rebuilt_old, old);
    assert_eq!(rebuilt_new, new);
}
