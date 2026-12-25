//! Turns a run's load errors into marks on the lines of the script editor.
//!
//! GMAT quotes the failing line after `in line:`, for example
//! `in line:    " 102: GSFC.HorizonMaskFileName = '...';"`. A message can hold several such
//! quotes. The number may point into an `#Include` file, so a quoted line is marked only when
//! the editor holds the same text on that line. A message with no `in line:` quote marks the
//! lines it lists that exist.

use engine_protocol::LoadErrorFrame;
use ui::components::{DiagnosticSeverity, ScriptDiagnostic};

const IN_LINE: &str = "in line:";

/// The marks for the load errors of one run, for the script text `text`.
pub(crate) fn load_error_marks(errors: &[LoadErrorFrame], text: &str) -> Vec<ScriptDiagnostic> {
    let line_count = text.split('\n').count();
    let mut marks = Vec::new();
    for error in errors {
        if error.message.contains(IN_LINE) {
            let quotes = line_quotes(&error.message).into_iter();
            let matching = quotes.filter(|&(line, quoted)| {
                line_text(text, line).is_some_and(|actual| actual.trim() == quoted)
            });
            marks.extend(matching.map(|(line, _)| mark(line, &error.message)));
        } else {
            let listed = error.lines.iter().map(|&line| line as usize);
            let existing = listed.filter(|line| (1..=line_count).contains(line));
            marks.extend(existing.map(|line| mark(line, &error.message)));
        }
    }
    marks
}

fn mark(line: usize, message: &str) -> ScriptDiagnostic {
    ScriptDiagnostic {
        line,
        severity: DiagnosticSeverity::Error,
        message: crate::load_rows::without_banner(message).trim().to_owned(),
    }
}

/// Every line quote in a message: the quote that follows each `in line:`, read as `N: text`.
/// Other quotes, such as `"abc"` in a field error, are not line quotes.
fn line_quotes(message: &str) -> Vec<(usize, &str)> {
    let mut quotes = Vec::new();
    let mut rest = message;
    while let Some(at) = rest.find(IN_LINE) {
        let after = rest[at + IN_LINE.len()..].trim_start();
        let Some(body) = after.strip_prefix('"') else {
            rest = after;
            continue;
        };
        let Some(close) = body.find('"') else {
            break;
        };
        if let Some(quote) = parse_quote(&body[..close]) {
            quotes.push(quote);
        }
        rest = &body[close + 1..];
    }
    quotes
}

/// Reads the inside of a line quote, `N: text`.
fn parse_quote(body: &str) -> Option<(usize, &str)> {
    let (number, text) = body.trim().split_once(':')?;
    let line = number.trim().parse().ok()?;
    Some((line, text.trim()))
}

/// The text of one-based `line`, without its line break. `None` when the script is shorter.
fn line_text(text: &str, line: usize) -> Option<&str> {
    if line == 0 {
        return None;
    }
    text.split('\n').nth(line - 1)
}
