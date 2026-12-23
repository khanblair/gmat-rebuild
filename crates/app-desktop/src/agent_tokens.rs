//! Conversation token total: adds the tokens a finished session reported, and shows the total.

use gpui_kit::Context;

use crate::shell::MainWindow;

impl MainWindow {
    /// Adds the tokens one finished session reported, then shows the conversation total.
    pub(crate) fn agent_add_tokens(&mut self, tokens: u64, cx: &mut Context<Self>) {
        self.agent.reported_tokens = self.agent.reported_tokens.saturating_add(tokens);
        self.agent_show_tokens(cx);
    }

    /// Passes the conversation's reported token total to the agent panel.
    pub(crate) fn agent_show_tokens(&mut self, cx: &mut Context<Self>) {
        let total = self.agent.reported_tokens;
        self.agent_panel
            .update(cx, |panel, cx| panel.set_reported_tokens(total, cx));
    }
}
