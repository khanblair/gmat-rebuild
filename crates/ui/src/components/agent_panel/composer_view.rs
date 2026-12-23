//! Builds the chat box of `AgentPanel` from the `composer` component. Send and Stop call back
//! into the panel through a weak handle.

use std::rc::Rc;

use gpui_kit::{App, Context, IntoElement, Window, component::Theme};

use super::AgentPanel;
use crate::components::{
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
            },
            theme,
            cx,
        )
    }
}
