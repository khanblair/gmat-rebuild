//! Builds the chat box of `AgentPanel` from the `composer` component. Send and Stop call back
//! into the panel through a weak handle.

use std::rc::Rc;

use gpui_kit::{App, Context, IntoElement, Window, component::Theme};

use super::{AgentPanel, tokens::token_total_text};
use crate::components::{
    ProviderKind,
    agent_panel_rows::CloseCallback,
    composer::{self, ComposerProps},
};

impl AgentPanel {
    /// The chat box: the text field, mode, model and effort controls, and Send or Stop.
    pub(super) fn render_composer(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let panel = cx.entity().downgrade();
        let send_panel = panel.clone();
        let on_send: CloseCallback = Rc::new(move |window: &mut Window, cx: &mut App| {
            let _ = send_panel.update(cx, |this, cx| this.submit_input(window, cx));
        });
        let on_stop: CloseCallback = Rc::new(move |_: &mut Window, cx: &mut App| {
            let _ = panel.update(cx, |this, cx| this.stop_turn(cx));
        });
        composer::render_composer(
            ComposerProps {
                input: &self.input_state,
                mode: self.mode_menu.clone().into_any_element(),
                model: self.model_menu.clone().into_any_element(),
                effort: self.thinking_menu.clone().into_any_element(),
                is_running: self.turn_state.is_running(),
                send_focus: &self.send_focus,
                stop_focus: &self.stop_focus,
                on_send,
                on_stop,
                foot: foot_text(self.model_choice.selected(), self.reported_tokens),
            },
            theme,
            cx,
        )
    }
}

/// The line under the chat box: who gets what the user types and what the agent reads, then the
/// tokens the providers reported, or how Return works.
fn foot_text(provider: Option<ProviderKind>, tokens: u64) -> String {
    let who = provider.map_or_else(String::new, |provider| {
        format!(
            "{} gets this chat and the script text the agent reads. ",
            provider.label()
        )
    });
    let rest = token_total_text(tokens)
        .unwrap_or_else(|| "Return sends, Shift Return adds a line.".to_owned());
    format!("{who}{rest}")
}

#[cfg(test)]
mod tests {
    use super::foot_text;
    use crate::components::ProviderKind;

    #[test]
    fn the_foot_names_the_provider_only_when_one_is_chosen() {
        assert_eq!(
            foot_text(None, 0),
            "Return sends, Shift Return adds a line."
        );
        assert_eq!(
            foot_text(Some(ProviderKind::Claude), 3060),
            "Claude gets this chat and the script text the agent reads. \
             3,060 tokens this session."
        );
    }
}
