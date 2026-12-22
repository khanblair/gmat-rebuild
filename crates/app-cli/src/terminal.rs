pub(crate) fn strip_control_chars(value: &str) -> String {
    value
        .chars()
        .map(|character| {
            if character.is_control()
                || matches!(character, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            {
                ' '
            } else {
                character
            }
        })
        .collect()
}

pub(crate) fn format_error(error: &anyhow::Error) -> String {
    strip_control_chars(&format!("{error:#}"))
}

#[cfg(test)]
mod tests {
    use super::{format_error, strip_control_chars};

    #[test]
    fn replaces_controls_and_text_direction_characters_with_spaces() {
        let value = "before\nnext\u{200e}word\u{202e}part\u{2066}end\u{061c}\u{1b}";
        assert_eq!(strip_control_chars(value), "before next word part end  ");
    }

    #[test]
    fn error_message_includes_cleaned_causes() {
        let error = anyhow::anyhow!("bad\npath").context("could not open");
        assert_eq!(format_error(&error), "could not open: bad path");
    }
}
