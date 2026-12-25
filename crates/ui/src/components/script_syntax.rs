//! GMAT syntax colors for the script editor, and the tinted band behind a line with an error.
//! The tokenizer is plain logic; the colors come from the theme's syntax colors.

use std::{ops::Range, rc::Rc};

use gpui_kit::{
    App, Entity, FontStyle, FontWeight, HighlightStyle, Hsla, UnderlineStyle,
    base::input::{
        LineDecoration, LineDecorationCollection, LineDecorationProvider, TextDecoration,
        TextDecorationCollection,
    },
    component::{ActiveTheme as _, input::EditorState},
    px,
};

use crate::theme::AppExtraColors;

/// What a colored piece of a script is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SyntaxKind {
    Comment,
    Keyword,
    Type,
    Text,
    Number,
}

/// GMAT words that open, close or name a command, and the two truth values.
const KEYWORDS: &[&str] = &[
    "Create",
    "GMAT",
    "Global",
    "BeginMissionSequence",
    "Propagate",
    "Maneuver",
    "Target",
    "EndTarget",
    "Vary",
    "Achieve",
    "Optimize",
    "EndOptimize",
    "Minimize",
    "NonlinearConstraint",
    "BeginFiniteBurn",
    "EndFiniteBurn",
    "BeginScript",
    "EndScript",
    "Report",
    "Toggle",
    "If",
    "Else",
    "EndIf",
    "While",
    "EndWhile",
    "For",
    "EndFor",
    "true",
    "false",
];

/// Resource types colored wherever they stand. The word after `Create` is a type too.
const TYPES: &[&str] = &[
    "Spacecraft",
    "ChemicalTank",
    "ImpulsiveBurn",
    "ForceModel",
    "Propagator",
    "DifferentialCorrector",
    "OrbitView",
    "XYPlot",
    "ReportFile",
];

fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// The end of the run of bytes from `start` for which `keep` holds.
fn run_end(bytes: &[u8], start: usize, keep: impl Fn(u8) -> bool) -> usize {
    bytes[start..]
        .iter()
        .position(|&byte| !keep(byte))
        .map_or(bytes.len(), |length| start + length)
}

/// The end of a number starting at `start`: digits, a fraction and an exponent.
fn number_end(bytes: &[u8], start: usize) -> usize {
    let digit = |byte: u8| byte.is_ascii_digit();
    let mut end = run_end(bytes, start, digit);
    if bytes.get(end) == Some(&b'.') && bytes.get(end + 1).is_some_and(u8::is_ascii_digit) {
        end = run_end(bytes, end + 1, digit);
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        if bytes.get(end + 1 + sign).is_some_and(u8::is_ascii_digit) {
            end = run_end(bytes, end + 1 + sign, digit);
        }
    }
    end
}

/// The colored pieces of one line, offset by `base`. A `%` outside quotes starts a comment.
fn tokenize_line(line: &str, base: usize, out: &mut Vec<(Range<usize>, SyntaxKind)>) {
    let bytes = line.as_bytes();
    let mut at = 0;
    let mut after_create = false;
    let mut push = |from: usize, to: usize, kind| out.push((base + from..base + to, kind));
    while at < bytes.len() {
        let byte = bytes[at];
        if byte == b'%' {
            push(
                at,
                line.trim_end_matches(['\r', '\n']).len(),
                SyntaxKind::Comment,
            );
            return;
        }
        if byte == b'\'' {
            let close = run_end(bytes, at + 1, |next| !matches!(next, b'\'' | b'\r' | b'\n'));
            let end = if bytes.get(close) == Some(&b'\'') {
                close + 1
            } else {
                close
            };
            push(at, end, SyntaxKind::Text);
            at = end;
        } else if byte.is_ascii_digit() {
            let end = number_end(bytes, at);
            let word = run_end(bytes, end, is_word_byte);
            if word == end {
                push(at, end, SyntaxKind::Number);
            }
            at = word;
        } else if is_word_byte(byte) {
            let end = run_end(bytes, at, is_word_byte);
            let word = &line[at..end];
            if KEYWORDS.contains(&word) {
                push(at, end, SyntaxKind::Keyword);
            } else if after_create || TYPES.contains(&word) {
                push(at, end, SyntaxKind::Type);
            }
            after_create = word == "Create";
            at = end;
        } else {
            at += 1;
        }
    }
}

/// The colored pieces of a script, as byte ranges in order.
pub(crate) fn tokenize(text: &str) -> Vec<(Range<usize>, SyntaxKind)> {
    let mut out = Vec::new();
    let mut base = 0;
    for line in text.split_inclusive('\n') {
        tokenize_line(line, base, &mut out);
        base += line.len();
    }
    out
}

/// The theme's color for a syntax name, or the text color.
fn theme_color(name: &str, cx: &App) -> Hsla {
    let theme = cx.theme();
    theme
        .highlight_theme
        .style
        .syntax
        .style(name)
        .and_then(|style| style.color)
        .unwrap_or(theme.foreground)
}

/// The text styles of a script in the current theme.
pub(crate) fn decorations(text: &str, cx: &App) -> Vec<TextDecoration> {
    let color = |name| HighlightStyle {
        color: Some(theme_color(name, cx)),
        ..HighlightStyle::default()
    };
    let comment = HighlightStyle {
        font_style: Some(FontStyle::Italic),
        ..color("comment")
    };
    let keyword = HighlightStyle {
        font_weight: Some(FontWeight::MEDIUM),
        ..color("keyword")
    };
    let (kind_type, string, number) = (color("type"), color("string"), color("number"));
    tokenize(text)
        .into_iter()
        .map(|(range, kind)| {
            let style = match kind {
                SyntaxKind::Comment => comment,
                SyntaxKind::Keyword => keyword,
                SyntaxKind::Type => kind_type,
                SyntaxKind::Text => string,
                SyntaxKind::Number => number,
            };
            TextDecoration::new(range, style)
        })
        .collect()
}

/// The zero-based rows that carry an error.
struct ErrorRows(Vec<usize>);

impl LineDecorationProvider for ErrorRows {
    fn line_decorations(&self, rows: Range<usize>, cx: &App) -> Vec<LineDecoration> {
        let Some(color) = AppExtraColors::global(cx).map(|colors| colors.err_bg) else {
            return Vec::new();
        };
        self.0
            .iter()
            .filter(|row| rows.contains(row))
            .map(|&row| LineDecoration::new(row).with_background(color))
            .collect()
    }
}

/// The marks of the lines with an error: a tint behind the line and a wavy line under its text.
#[derive(Default)]
pub(crate) struct ErrorMarks {
    tint: Option<LineDecorationCollection>,
    underline: Option<TextDecorationCollection>,
}

/// The wavy underline for the text of each one-based line in `lines`, indent left out.
fn underlines(text: &str, lines: &[usize], cx: &App) -> Vec<TextDecoration> {
    let style = HighlightStyle {
        underline: Some(UnderlineStyle {
            color: Some(cx.theme().danger),
            thickness: px(1.0),
            wavy: true,
        }),
        ..HighlightStyle::default()
    };
    let mut start = 0;
    let mut out = Vec::new();
    for (index, line) in text.split_inclusive('\n').enumerate() {
        let body = line.trim();
        if !body.is_empty() && lines.contains(&(index + 1)) {
            let from = start + (line.len() - line.trim_start().len());
            out.push(TextDecoration::new(from..from + body.len(), style));
        }
        start += line.len();
    }
    out
}

/// Marks the given one-based lines. A decoration collection updates the editor itself, so this
/// must not be called from inside an editor update.
pub(crate) fn set_error_lines(
    editor: &Entity<EditorState>,
    marks: &mut ErrorMarks,
    lines: &[usize],
    cx: &mut App,
) {
    let styles = underlines(&editor.read(cx).value(), lines, cx);
    match &marks.underline {
        Some(collection) => collection.set(styles, cx),
        None => {
            marks.underline = Some(editor.update(cx, |state, cx| {
                state.create_decorations_collection(styles, cx)
            }));
        }
    }
    let rows = Rc::new(ErrorRows(
        lines.iter().map(|line| line.saturating_sub(1)).collect(),
    ));
    let slot = &mut marks.tint;
    match slot {
        Some(collection) => collection.set_provider(rows, cx),
        None => {
            let made = editor.update(cx, |state, cx| {
                state.create_line_decorations_collection(rows, cx)
            });
            *slot = Some(made);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pieces(text: &str) -> Vec<(&str, SyntaxKind)> {
        tokenize(text)
            .into_iter()
            .map(|(range, kind)| (&text[range], kind))
            .collect()
    }

    #[test]
    fn keywords_types_strings_and_numbers_are_found() {
        assert_eq!(
            pieces(
                "Create Spacecraft Sat;\nGMAT Sat.Epoch = '01 Jan 2027';\nGMAT Sat.SMA = 6700.5e-1;"
            ),
            vec![
                ("Create", SyntaxKind::Keyword),
                ("Spacecraft", SyntaxKind::Type),
                ("GMAT", SyntaxKind::Keyword),
                ("'01 Jan 2027'", SyntaxKind::Text),
                ("GMAT", SyntaxKind::Keyword),
                ("6700.5e-1", SyntaxKind::Number),
            ]
        );
    }

    #[test]
    fn a_word_after_create_is_a_type() {
        assert_eq!(
            pieces("Create Variable x1;"),
            vec![
                ("Create", SyntaxKind::Keyword),
                ("Variable", SyntaxKind::Type),
            ]
        );
    }

    #[test]
    fn comments_run_to_the_line_end_but_not_inside_quotes() {
        assert_eq!(
            pieces("  % Create 1\nGMAT a = 'x % y'; % 2\n"),
            vec![
                ("% Create 1", SyntaxKind::Comment),
                ("GMAT", SyntaxKind::Keyword),
                ("'x % y'", SyntaxKind::Text),
                ("% 2", SyntaxKind::Comment),
            ]
        );
    }

    #[test]
    fn an_open_quote_and_non_ascii_text_stay_on_their_line() {
        assert_eq!(
            pieces("GMAT a = 'open\nGMAT b = é 2;"),
            vec![
                ("GMAT", SyntaxKind::Keyword),
                ("'open", SyntaxKind::Text),
                ("GMAT", SyntaxKind::Keyword),
                ("2", SyntaxKind::Number),
            ]
        );
    }
}
