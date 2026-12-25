//! Escaping and wrapping helpers for untrusted paths, arguments, and file text.

/// Maximum byte length allowed for a single path, action, or argument field.
pub const MAX_FIELD_BYTES: usize = 4 * 1024;

/// Maximum byte length allowed for a single rendered diff line.
pub const MAX_DIFF_LINE_BYTES: usize = 16 * 1024;

/// Maximum combined byte length allowed for before and after diff text.
pub const MAX_DIFF_BYTES: usize = 1024 * 1024;

/// Escaped text along with whether any hidden or control characters were replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EscapedText {
    pub text: String,
    pub had_escaped: bool,
}

/// Returns true for control characters, Unicode direction controls, and
/// invisible formatting characters that can disguise text.
pub fn is_control_or_direction_char(ch: char) -> bool {
    ch.is_control()
        || matches!(
            ch,
            '\u{00AD}'
                | '\u{034F}'
                | '\u{061C}'
                | '\u{115F}'
                | '\u{1160}'
                | '\u{180E}'
                | '\u{200B}'..='\u{200F}'
                | '\u{2028}'..='\u{202E}'
                | '\u{2060}'..='\u{2064}'
                | '\u{2066}'..='\u{206F}'
                | '\u{3164}'
                | '\u{FEFF}'
                | '\u{FFA0}'
                | '\u{FFF9}'..='\u{FFFB}'
                | '\u{E0000}'..='\u{E007F}'
        )
}

/// Replaces control and text direction characters with visible escape sequences.
pub fn escape_visible_text(input: &str) -> EscapedText {
    let mut text = String::with_capacity(input.len());
    let mut had_escaped = false;

    for ch in input.chars() {
        match ch {
            '\t' => {
                text.push_str("\\t");
                had_escaped = true;
            }
            '\r' => {
                text.push_str("\\r");
                had_escaped = true;
            }
            '\n' => {
                text.push_str("\\n");
                had_escaped = true;
            }
            other if is_control_or_direction_char(other) => {
                use std::fmt::Write as _;
                let _ = write!(text, "\\u{{{:04X}}}", other as u32);
                had_escaped = true;
            }
            normal => text.push(normal),
        }
    }

    EscapedText { text, had_escaped }
}

/// The lines of an engine message that carry words, each trimmed. Blank lines and the rules of
/// `=` signs that GMAT prints around an error are left out.
pub fn message_lines(input: &str) -> impl Iterator<Item = &str> {
    input
        .lines()
        .map(str::trim)
        .filter(|line| line.chars().any(char::is_alphanumeric))
}

/// A message of several lines without its blank lines and rules of `=` signs. The other lines
/// keep their indentation.
pub(crate) fn message_block(input: &str) -> String {
    let kept: Vec<&str> = input
        .split('\n')
        .filter(|line| !line.trim().trim_start_matches('=').is_empty())
        .collect();
    if kept.is_empty() {
        input.to_owned()
    } else {
        kept.join("\n")
    }
}

/// A message of several lines as one line for a narrow place, with the rest escaped. A message
/// with no words is kept as it is.
pub fn one_line(input: &str) -> String {
    let joined = message_lines(input).collect::<Vec<_>>().join(" ");
    if joined.is_empty() {
        escape_str(input)
    } else {
        escape_str(&joined)
    }
}

/// Convenience wrapper returning only the escaped display string.
pub fn escape_str(input: &str) -> String {
    escape_visible_text(input).text
}

/// Escapes text that is drawn with its line breaks kept. CRLF becomes LF, LF is kept and
/// a tab becomes four spaces; none of those sets `had_escaped`. A lone CR and every other
/// control or direction character are escaped as `escape_visible_text` escapes them.
pub fn escape_layout_text(input: &str) -> EscapedText {
    let mut text = String::with_capacity(input.len());
    let mut had_escaped = false;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        match ch {
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' => text.push('\n'),
            '\t' => text.push_str("    "),
            '\r' => {
                text.push_str("\\r");
                had_escaped = true;
            }
            other if is_control_or_direction_char(other) => {
                use std::fmt::Write as _;
                let _ = write!(text, "\\u{{{:04X}}}", other as u32);
                had_escaped = true;
            }
            normal => text.push(normal),
        }
    }

    EscapedText { text, had_escaped }
}

/// Splits `text` into drawn rows of at most `max_cols` display columns. Each line feed
/// starts a row. A row breaks after a space when the next word does not fit, and the
/// space stays at the end of its row, and a space that ends a row may pass the limit
/// because it is not drawn. A word longer than a row breaks inside the word.
/// Trailing line feeds are dropped, and empty input gives one empty row. The rows joined
/// equal `text` without its line feeds.
pub fn layout_rows(text: &str, max_cols: usize) -> Vec<String> {
    let limit = max_cols.max(2);
    let mut rows = Vec::new();
    for line in text.trim_end_matches('\n').split('\n') {
        layout_line(line, limit, &mut rows);
    }
    rows
}

fn layout_line(line: &str, limit: usize, rows: &mut Vec<String>) {
    let mut current = String::new();
    let mut cols = 0usize;
    // Byte end and column count just after the last space in `current`.
    let mut after_space: Option<(usize, usize)> = None;

    for ch in line.chars() {
        let width = char_display_cols(ch);
        if ch != ' ' && cols > 0 && cols + width > limit {
            match after_space.take() {
                Some((byte_end, space_cols)) => {
                    let rest = current.split_off(byte_end);
                    rows.push(std::mem::replace(&mut current, rest));
                    cols -= space_cols;
                }
                None => {
                    rows.push(std::mem::take(&mut current));
                    cols = 0;
                }
            }
        }
        current.push(ch);
        cols += width;
        if ch == ' ' {
            after_space = Some((current.len(), cols));
        }
    }
    rows.push(current);
}

fn char_display_cols(ch: char) -> usize {
    if ch.is_ascii() { 1 } else { 2 }
}

/// Wraps `text` into rows of at most `max_cols` display columns without dropping
/// any character. Empty input returns a single empty row.
pub fn wrap_text_columns(text: &str, max_cols: usize) -> Vec<String> {
    let limit = max_cols.max(2);
    if text.is_empty() {
        return vec![String::new()];
    }
    let mut rows = Vec::new();
    let mut current = String::new();
    let mut cols = 0usize;

    for ch in text.chars() {
        let width = char_display_cols(ch);
        if cols > 0 && cols + width > limit {
            rows.push(std::mem::take(&mut current));
            cols = 0;
        }
        current.push(ch);
        cols += width;
    }
    if !current.is_empty() {
        rows.push(current);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_plain_text_unchanged() {
        let input = "Hohmann.script: delta-v = 2.45 km/s";
        let escaped = escape_visible_text(input);
        assert_eq!(escaped.text, input);
        assert!(!escaped.had_escaped);
    }

    #[test]
    fn escapes_ascii_and_c1_control_characters() {
        let input = "a\0b\tc\rd\ne\x1b[31mf\x7fg\u{0085}h\u{009B}i";
        let escaped = escape_visible_text(input);
        assert!(escaped.had_escaped);
        assert_eq!(
            escaped.text,
            "a\\u{0000}b\\tc\\rd\\ne\\u{001B}[31mf\\u{007F}g\\u{0085}h\\u{009B}i"
        );
    }

    #[test]
    fn escapes_bidi_and_invisible_direction_characters() {
        let input = "safe\u{202E}txt.exe\u{2066}\u{2069}\u{200F}\u{200E}\u{061C}\u{2028}\u{2029}\u{200B}\u{FEFF}";
        let escaped = escape_visible_text(input);
        assert!(escaped.had_escaped);
        assert_eq!(
            escaped.text,
            "safe\\u{202E}txt.exe\\u{2066}\\u{2069}\\u{200F}\\u{200E}\\u{061C}\\u{2028}\\u{2029}\\u{200B}\\u{FEFF}"
        );
        assert!(!escaped.text.contains('\u{202E}'));
        assert!(!escaped.text.contains('\u{2066}'));
        assert!(!escaped.text.contains('\u{200F}'));
    }

    #[test]
    fn escapes_all_additional_invisible_format_characters() {
        let samples = [
            ('\u{00AD}', "\\u{00AD}"),
            ('\u{034F}', "\\u{034F}"),
            ('\u{115F}', "\\u{115F}"),
            ('\u{1160}', "\\u{1160}"),
            ('\u{180E}', "\\u{180E}"),
            ('\u{2061}', "\\u{2061}"),
            ('\u{2064}', "\\u{2064}"),
            ('\u{206A}', "\\u{206A}"),
            ('\u{206F}', "\\u{206F}"),
            ('\u{3164}', "\\u{3164}"),
            ('\u{FFA0}', "\\u{FFA0}"),
            ('\u{FFF9}', "\\u{FFF9}"),
            ('\u{FFFA}', "\\u{FFFA}"),
            ('\u{FFFB}', "\\u{FFFB}"),
            ('\u{E0000}', "\\u{E0000}"),
            ('\u{E0041}', "\\u{E0041}"),
            ('\u{E007F}', "\\u{E007F}"),
        ];
        for (ch, expected) in samples {
            let input = format!("x{ch}y");
            let escaped = escape_visible_text(&input);
            assert!(escaped.had_escaped, "expected {expected} to be escaped");
            assert_eq!(escaped.text, format!("x{expected}y"));
            assert!(!escaped.text.contains(ch));
        }
    }

    #[test]
    fn preserves_normal_non_ascii_letters() {
        let input = "café Δv θ = 30°";
        let escaped = escape_visible_text(input);
        assert_eq!(escaped.text, input);
        assert!(!escaped.had_escaped);
    }

    #[test]
    fn wrap_text_columns_preserves_every_character_including_padding() {
        let padded = format!("{}run_command()", " ".repeat(60));
        let wrapped = wrap_text_columns(&padded, 24);
        assert_eq!(wrapped.len(), 4);
        assert_eq!(wrapped.concat(), padded);
        assert!(wrapped.iter().all(|chunk| chunk.len() <= 24));
        assert!(wrapped.last().expect("last chunk").ends_with(')'));

        let wide = "αβγδεζηθικλμνξοπ";
        let wrapped_wide = wrap_text_columns(wide, 6);
        assert_eq!(wrapped_wide.concat(), wide);
        assert!(wrapped_wide.iter().all(|chunk| chunk.chars().count() <= 3));
    }

    #[test]
    fn escape_layout_text_keeps_line_feeds_and_turns_tabs_into_spaces() {
        let escaped = escape_layout_text("a\r\nb\tc");
        assert_eq!(escaped.text, "a\nb    c");
        assert!(!escaped.had_escaped);
    }

    #[test]
    fn escape_layout_text_still_escapes_lone_cr_and_direction_characters() {
        let lone_cr = escape_layout_text("a\rb");
        assert_eq!(lone_cr.text, "a\\rb");
        assert!(lone_cr.had_escaped);

        let bidi = escape_layout_text("x\u{202E}y");
        assert_eq!(bidi.text, "x\\u{202E}y");
        assert!(bidi.had_escaped);
    }

    #[test]
    fn layout_rows_breaks_at_spaces_and_keeps_every_character() {
        assert_eq!(
            layout_rows("alpha beta gamma", 11),
            vec!["alpha beta ".to_owned(), "gamma".to_owned()]
        );

        let text = "one two\nthree\u{00E9}four five six seven";
        let rows = layout_rows(text, 8);
        assert_eq!(rows.concat(), text.replace('\n', ""));
        assert!(
            rows.iter()
                .all(|row| row.trim_end_matches(' ').chars().count() <= 8)
        );
    }

    #[test]
    fn layout_rows_breaks_long_words_and_drops_trailing_newlines() {
        assert_eq!(
            layout_rows("abcdefgh", 3),
            vec!["abc".to_owned(), "def".to_owned(), "gh".to_owned()]
        );
        assert_eq!(layout_rows("done\n\n", 20), vec!["done".to_owned()]);
        assert_eq!(layout_rows("", 20), vec![String::new()]);
        assert_eq!(
            layout_rows("a\n\nb", 20),
            vec!["a".to_owned(), String::new(), "b".to_owned()]
        );
    }
}
