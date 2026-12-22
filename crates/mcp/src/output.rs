//! Turning action results and errors into MCP tool results. Both are bounded.

use app_core::actions::ActionOutput;
use rmcp::model::{CallToolResult, ContentBlock};

/// Largest result sent to the client, in bytes.
pub const MAX_RESULT_BYTES: usize = 32 * 1024;
/// Longest error text sent to the client, in characters.
pub const MAX_ERROR_CHARS: usize = 300;

/// A finished action as a successful tool result: its JSON, cut with a note
/// when it is too long.
pub fn output_result(output: &ActionOutput) -> CallToolResult {
    match serde_json::to_string(output) {
        Ok(json) => {
            CallToolResult::success(vec![ContentBlock::text(cap_text(json, MAX_RESULT_BYTES))])
        }
        Err(_) => error_result("the result could not be written as JSON".to_string()),
    }
}

/// A refusal or action error as a tool error. The client sees the text, and
/// the protocol carries no error.
pub fn error_result(message: String) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(short_error(&message))])
}

/// Cut `text` to at most `max_bytes`, on a character boundary, and say so.
pub(crate) fn cap_text(text: String, max_bytes: usize) -> String {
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

/// Shorten an error message to `MAX_ERROR_CHARS` characters.
pub(crate) fn short_error(message: &str) -> String {
    if message.chars().count() <= MAX_ERROR_CHARS {
        return message.to_string();
    }
    let short: String = message.chars().take(MAX_ERROR_CHARS).collect();
    format!("{short} [cut]")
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
        let text = short_error(&"x".repeat(MAX_ERROR_CHARS + 50));
        assert_eq!(text.chars().count(), MAX_ERROR_CHARS + " [cut]".len());
        assert!(text.ends_with("[cut]"));
        assert_eq!(short_error("short"), "short");
    }
}
