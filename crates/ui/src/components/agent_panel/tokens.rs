//! The token total line of `AgentPanel`. It shows only numbers a provider reported.

use gpui_kit::{Context, IntoElement, ParentElement, Styled, component::Theme, div, px};

use super::AgentPanel;
use crate::tokens::{SPACE_1, SPACE_3, TYPE_DENSE_SIZE};

/// The line text for a reported total, or None when no provider reported usage.
pub(super) fn token_total_text(tokens: u64) -> Option<String> {
    (tokens > 0).then(|| format!("Tokens used: {tokens}"))
}

/// The token total line, or None when no provider reported usage.
pub(super) fn render_token_total(tokens: u64, theme: &Theme) -> Option<impl IntoElement + use<>> {
    let text = token_total_text(tokens)?;
    Some(
        div()
            .w_full()
            .flex_shrink_0()
            .px(px(SPACE_3))
            .py(px(SPACE_1))
            .text_size(px(TYPE_DENSE_SIZE))
            .text_color(theme.muted_foreground)
            .child(text),
    )
}

impl AgentPanel {
    /// Sets the total tokens the providers reported for this conversation. Zero hides the line.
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
            Some("Tokens used: 1234".to_string())
        );
    }
}
