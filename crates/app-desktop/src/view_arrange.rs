//! The `view_arrange` answer: shows or hides the side panels, and refuses a change that
//! would hide a text field the user is typing in.

use agent::ViewAnswer;
use gpui_kit::{Context, Window};
use serde_json::json;

use crate::shell::{CompactSide, MainWindow};
use crate::view_actions::Panels;

impl MainWindow {
    /// Shows or hides the side panels. Answers with the panels as they are now, and with
    /// each change that was refused and why.
    pub(crate) fn view_arrange(
        &mut self,
        panels: Panels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ViewAnswer {
        let typing = self.composer_has_keyboard(window, cx);
        let mut notes = Vec::new();
        let mut refused = Vec::new();
        if let Some(show) = panels.left
            && let Err(why) = self.arrange_left(show, typing, &mut notes)
        {
            refused.push(format!("left: {why}"));
        }
        if let Some(show) = panels.messages {
            self.messages_visible = show;
        }
        if let Some(show) = panels.agent {
            if !show && self.agent_needs_user() {
                refused.push(
                    "agent: the panel shows an approval or a question, so it stays open".to_owned(),
                );
            } else if !show && typing {
                refused.push(
                    "agent: the message box has the keyboard, and hiding the panel would hide it. Move focus out of the message box first.".to_owned(),
                );
            } else {
                self.arrange_agent(show);
            }
        }
        cx.notify();
        Ok(json!({
            "panels": {
                "left": self.left_panel_open(),
                "messages": self.messages_visible(),
                "agent": self.agent_panel_open(),
            },
            "notes": notes,
            "refused": refused,
        }))
    }

    /// Shows or hides the left panel. It is docked at every width, so this never closes the
    /// agent panel and is never refused.
    pub(crate) fn arrange_left(
        &mut self,
        show: bool,
        _typing: bool,
        _notes: &mut Vec<String>,
    ) -> Result<(), String> {
        self.left_visible = show;
        Ok(())
    }

    /// Shows or hides the agent panel. The caller refuses hiding while it shows an
    /// approval, a question, or has the keyboard.
    fn arrange_agent(&mut self, show: bool) {
        if !self.is_compact() {
            self.agent_visible = show;
        } else if show {
            self.compact_side = CompactSide::Agent;
        } else if self.compact_side == CompactSide::Agent {
            self.compact_side = CompactSide::None;
        }
    }
}
