//! Turning action results and errors into text for the model.

use std::fmt::Display;

use app_core::actions::ActionOutput;

use crate::ToolError;

/// Largest result sent to the model, in bytes.
pub const MAX_RESULT_BYTES: usize = 32 * 1024;
/// Longest error text sent to the model, in characters.
pub const MAX_ERROR_CHARS: usize = 300;

/// The action output as JSON, cut with a note when it is too long.
pub(super) fn output_text(output: &ActionOutput) -> Result<String, ToolError> {
    let json = serde_json::to_string(output)
        .map_err(|_| ToolError::new("the result could not be written as JSON"))?;
    Ok(cap_text(json, MAX_RESULT_BYTES))
}

/// Cut `text` to at most `max_bytes`, on a character boundary, and say so.
pub(super) fn cap_text(text: String, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!(
        "{}\n[cut: the result was {} bytes; only the first {end} are shown]",
        &text[..end],
        text.len()
    )
}

/// A short error for the model.
pub(super) fn error_text(err: impl Display) -> ToolError {
    let text = err.to_string();
    if text.chars().count() <= MAX_ERROR_CHARS {
        return ToolError::new(text);
    }
    let short: String = text.chars().take(MAX_ERROR_CHARS).collect();
    ToolError::new(format!("{short} [cut]"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_text_is_unchanged() {
        assert_eq!(cap_text("abc".into(), 10), "abc");
    }

    #[test]
    fn long_text_is_cut_on_a_char_boundary_with_a_note() {
        // Each character is two bytes, so a cut at 5 must move back to 4.
        let capped = cap_text("éééééé".into(), 5);
        assert!(capped.starts_with("éé\n[cut:"));
        assert!(capped.contains("12 bytes"));
        assert!(capped.contains("first 4"));
    }

    #[test]
    fn long_error_is_shortened() {
        let err = error_text("x".repeat(MAX_ERROR_CHARS + 50));
        assert_eq!(
            err.message.chars().count(),
            MAX_ERROR_CHARS + " [cut]".len()
        );
        assert!(err.message.ends_with("[cut]"));
        assert_eq!(error_text("short").message, "short");
    }
}
