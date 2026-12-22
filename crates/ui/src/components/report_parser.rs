//! Pure parser for GMAT space-padded report files.
//!
//! Report text comes from untrusted engine runs, so byte and row limits are
//! enforced before allocating parsed rows or cell vectors.

/// Maximum accepted report size in bytes (2 MiB).
pub const MAX_REPORT_BYTES: usize = 2 * 1024 * 1024;

/// Maximum accepted number of data rows in a report.
pub const MAX_REPORT_ROWS: usize = 20_000;

/// Which size limit prevented a report from being shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportLimitReason {
    Bytes,
    Rows,
}

/// Tabular report parsed with exact verbatim cell strings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportTable {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// Maximum display character count in each column (header and cells).
    pub column_chars: Vec<usize>,
}

/// Result of parsing a GMAT report file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedReport {
    Empty,
    Table(ReportTable),
    PlainLines(Vec<String>),
    TooLarge {
        byte_len: usize,
        row_count: Option<usize>,
        reason: ReportLimitReason,
    },
}

/// Splits a report line on runs of two or more ASCII spaces.
///
/// Single spaces inside values such as `01 Jan 2000 11:59:28.000` are kept.
pub fn split_report_columns(line: &str) -> Vec<String> {
    let trimmed = line.trim_matches(' ');
    if trimmed.is_empty() {
        return Vec::new();
    }

    let mut cols = Vec::new();
    let mut start = 0;
    let mut space_run = 0;
    let mut run_start = 0;

    for (idx, ch) in trimmed.char_indices() {
        if ch == ' ' {
            if space_run == 0 {
                run_start = idx;
            }
            space_run += 1;
        } else {
            if space_run >= 2 {
                cols.push(trimmed[start..run_start].to_owned());
                start = idx;
            }
            space_run = 0;
        }
    }
    cols.push(trimmed[start..].to_owned());
    cols
}

/// Parses a GMAT report string without modifying or formatting any values.
///
/// Returns [`ParsedReport::TooLarge`] when the input exceeds
/// [`MAX_REPORT_BYTES`] or has more than [`MAX_REPORT_ROWS`] data rows.
/// Returns [`ParsedReport::PlainLines`] when any data row does not match the
/// header column count.
pub fn parse_report(input: &str) -> ParsedReport {
    let byte_len = input.len();
    if byte_len > MAX_REPORT_BYTES {
        return ParsedReport::TooLarge {
            byte_len,
            row_count: None,
            reason: ReportLimitReason::Bytes,
        };
    }

    let raw_lines = trimmed_report_lines(input);
    let Some((&header_line, data_lines)) = raw_lines.split_first() else {
        return ParsedReport::Empty;
    };

    if data_lines.len() > MAX_REPORT_ROWS {
        return ParsedReport::TooLarge {
            byte_len,
            row_count: Some(data_lines.len()),
            reason: ReportLimitReason::Rows,
        };
    }

    let headers = split_report_columns(header_line);
    if headers.is_empty() {
        return ParsedReport::PlainLines(plain_lines(&raw_lines));
    }

    match parse_table_rows(&headers, data_lines) {
        Some(table) => ParsedReport::Table(table),
        None => ParsedReport::PlainLines(plain_lines(&raw_lines)),
    }
}

/// Explains why a report exceeded the viewer limits.
pub fn format_too_large_message(
    byte_len: usize,
    row_count: Option<usize>,
    reason: ReportLimitReason,
) -> String {
    match reason {
        ReportLimitReason::Bytes => format!(
            "This report is {byte_len} bytes, over the {MAX_REPORT_BYTES}-byte (2 MiB) limit."
        ),
        ReportLimitReason::Rows => {
            let rows = row_count.unwrap_or(MAX_REPORT_ROWS + 1);
            format!("This report has {rows} rows, over the {MAX_REPORT_ROWS}-row limit.")
        }
    }
}

fn trimmed_report_lines(input: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = input.lines().collect();
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines.pop();
    }
    let first_non_empty = lines.iter().position(|line| !line.trim().is_empty());
    match first_non_empty {
        Some(start) => lines[start..].to_vec(),
        None => Vec::new(),
    }
}

fn parse_table_rows(headers: &[String], data_lines: &[&str]) -> Option<ReportTable> {
    let mut column_chars: Vec<usize> = headers.iter().map(|h| h.chars().count()).collect();
    let mut rows = Vec::with_capacity(data_lines.len());

    for line in data_lines {
        let cols = split_report_columns(line);
        if cols.len() != headers.len() {
            return None;
        }
        for (width, cell) in column_chars.iter_mut().zip(&cols) {
            let cell_len = cell.chars().count();
            if cell_len > *width {
                *width = cell_len;
            }
        }
        rows.push(cols);
    }

    Some(ReportTable {
        headers: headers.to_vec(),
        rows,
        column_chars,
    })
}

fn plain_lines(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| (*line).to_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gmat_sample_with_exact_values() {
        let sample = "\
DefaultSC.ElapsedSecs     DefaultSC.SMA             DefaultSC.ECC
23566.79614306195         42165.07539926562         5.030588804745076e-07
";
        let ParsedReport::Table(table) = parse_report(sample) else {
            panic!("expected table");
        };
        assert_eq!(
            table.headers,
            vec!["DefaultSC.ElapsedSecs", "DefaultSC.SMA", "DefaultSC.ECC"]
        );
        assert_eq!(
            table.rows,
            vec![vec![
                "23566.79614306195",
                "42165.07539926562",
                "5.030588804745076e-07",
            ]]
        );
        assert_eq!(table.column_chars, vec![21, 17, 21]);
    }

    #[test]
    fn keeps_date_column_with_single_spaces_whole() {
        let sample = "\
DefaultSC.UTCGregorian     DefaultSC.SMA
01 Jan 2000 11:59:28.000   42165.07539926562
01 Jan 2000 12:00:28.000   42165.10000000000
";
        let ParsedReport::Table(table) = parse_report(sample) else {
            panic!("expected table");
        };
        assert_eq!(
            table.headers,
            vec!["DefaultSC.UTCGregorian", "DefaultSC.SMA"]
        );
        assert_eq!(table.rows[0][0], "01 Jan 2000 11:59:28.000");
        assert_eq!(table.rows[0][1], "42165.07539926562");
        assert_eq!(table.rows[1][0], "01 Jan 2000 12:00:28.000");
        assert_eq!(table.rows[1][1], "42165.10000000000");
        assert_eq!(table.column_chars, vec![24, 17]);
    }

    #[test]
    fn ragged_file_returns_plain_lines() {
        let ragged = "\
DefaultSC.ElapsedSecs     DefaultSC.SMA             DefaultSC.ECC
23566.79614306195         42165.07539926562
";
        let ParsedReport::PlainLines(lines) = parse_report(ragged) else {
            panic!("expected plain lines for ragged report");
        };
        assert_eq!(
            lines,
            vec![
                "DefaultSC.ElapsedSecs     DefaultSC.SMA             DefaultSC.ECC",
                "23566.79614306195         42165.07539926562",
            ]
        );
    }

    #[test]
    fn empty_and_whitespace_files_return_empty() {
        assert_eq!(parse_report(""), ParsedReport::Empty);
        assert_eq!(parse_report("   \n\r\n\t \n"), ParsedReport::Empty);
    }

    #[test]
    fn header_only_file_returns_empty_table() {
        let sample = "DefaultSC.A     DefaultSC.B\n\n";
        let ParsedReport::Table(table) = parse_report(sample) else {
            panic!("expected table with zero rows");
        };
        assert_eq!(table.headers, vec!["DefaultSC.A", "DefaultSC.B"]);
        assert!(table.rows.is_empty());
    }

    #[test]
    fn rejects_report_over_byte_limit() {
        let exact = "a".repeat(MAX_REPORT_BYTES);
        assert!(!matches!(
            parse_report(&exact),
            ParsedReport::TooLarge {
                reason: ReportLimitReason::Bytes,
                ..
            }
        ));

        let over = "a".repeat(MAX_REPORT_BYTES + 1);
        assert_eq!(
            parse_report(&over),
            ParsedReport::TooLarge {
                byte_len: MAX_REPORT_BYTES + 1,
                row_count: None,
                reason: ReportLimitReason::Bytes,
            }
        );
    }

    #[test]
    fn rejects_report_over_row_limit() {
        let mut exact = String::from("ColA  ColB\n");
        for i in 0..MAX_REPORT_ROWS {
            exact.push_str(&format!("{i}  1\n"));
        }
        let ParsedReport::Table(table) = parse_report(&exact) else {
            panic!("expected table at exact row limit");
        };
        assert_eq!(table.rows.len(), MAX_REPORT_ROWS);

        let mut over = exact;
        over.push_str("extra  1\n");
        assert_eq!(
            parse_report(&over),
            ParsedReport::TooLarge {
                byte_len: over.len(),
                row_count: Some(MAX_REPORT_ROWS + 1),
                reason: ReportLimitReason::Rows,
            }
        );
    }

    #[test]
    fn rejects_ragged_report_over_row_limit() {
        let mut over = String::from("ColA  ColB\n");
        for i in 0..=MAX_REPORT_ROWS {
            over.push_str(&format!("{i}\n"));
        }
        assert_eq!(
            parse_report(&over),
            ParsedReport::TooLarge {
                byte_len: over.len(),
                row_count: Some(MAX_REPORT_ROWS + 1),
                reason: ReportLimitReason::Rows,
            }
        );
    }

    #[test]
    fn splits_utf8_and_crlf_safely() {
        let sample = "Col A  Col B\r\nα β  γ δ\r\n";
        let ParsedReport::Table(table) = parse_report(sample) else {
            panic!("expected table");
        };
        assert_eq!(table.headers, vec!["Col A", "Col B"]);
        assert_eq!(table.rows, vec![vec!["α β", "γ δ"]]);
    }

    #[test]
    fn too_large_message_states_limit_and_actual_size() {
        let bytes_msg =
            format_too_large_message(MAX_REPORT_BYTES + 10, None, ReportLimitReason::Bytes);
        assert!(bytes_msg.contains("2 MiB"));
        let rows_msg =
            format_too_large_message(100, Some(MAX_REPORT_ROWS + 1), ReportLimitReason::Rows);
        assert!(rows_msg.contains("20000"));
        assert!(rows_msg.contains("20001"));
    }
}
