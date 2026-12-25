//! The token total of `AgentPanel`. It shows only numbers a provider reported. The line sits
//! under the chat box.

use gpui_kit::Context;

use super::AgentPanel;

/// The number with a comma between each group of three digits.
fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (ix, digit) in digits.chars().enumerate() {
        if ix > 0 && (digits.len() - ix).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// The line text for a reported total, or None when no provider reported usage.
pub(super) fn token_total_text(tokens: u64) -> Option<String> {
    (tokens > 0).then(|| format!("{} tokens this session.", grouped(tokens)))
}

impl AgentPanel {
    /// Sets the total tokens the providers reported for this conversation. Zero hides the count.
    pub fn set_reported_tokens(&mut self, tokens: u64, cx: &mut Context<Self>) {
        self.reported_tokens = tokens;
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::token_total_text;

    #[test]
    fn total_line_shows_only_reported_counts() {
        assert_eq!(token_total_text(0), None);
        assert_eq!(
            token_total_text(1234),
            Some("1,234 tokens this session.".to_string())
        );
        assert_eq!(
            token_total_text(999),
            Some("999 tokens this session.".to_string())
        );
        assert_eq!(
            token_total_text(1_000_000),
            Some("1,000,000 tokens this session.".to_string())
        );
    }
}
