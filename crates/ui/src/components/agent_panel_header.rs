//! The header of `AgentPanel`.

use gpui_kit::{
    App, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
    },
    div, px,
};

use crate::{
    components::{agent_conversation_model::AgentTurnState, agent_panel_rows::CloseCallback},
    icons::Glyph,
    kit::text_button,
    tokens::{AGENT_HEADER_HEIGHT, SPACE_3, SPACE_5, TYPE_DENSE_SIZE},
};

/// Header close button tooltip when the panel is shown as a compact overlay.
pub const AGENT_CLOSE_OVERLAY_TOOLTIP: &str = "Close agent overlay (Esc)";

/// Header close button tooltip when the panel is docked in the main split.
pub const AGENT_CLOSE_DOCKED_TOOLTIP: &str = "Hide agent panel (Cmd+Shift+A)";

pub(crate) fn agent_close_tooltip(overlay: bool) -> &'static str {
    if overlay {
        AGENT_CLOSE_OVERLAY_TOOLTIP
    } else {
        AGENT_CLOSE_DOCKED_TOOLTIP
    }
}

/// What the header says while a turn runs: the text drawn and the accessible label.
fn turn_words(turn: AgentTurnState) -> Option<(&'static str, &'static str)> {
    match turn {
        AgentTurnState::AwaitingApproval | AgentTurnState::AwaitingAnswer => {
            Some(("waiting for you", "Waiting for you"))
        }
        AgentTurnState::Streaming | AgentTurnState::RunningTool => Some(("working", "Working")),
        AgentTurnState::Idle | AgentTurnState::Ended(_) => None,
    }
}

/// Header contents. Mode, model and effort controls live in the chat box.
pub(crate) struct AgentHeaderProps {
    pub overlay: bool,
    pub on_close: Option<CloseCallback>,
    pub turn: AgentTurnState,
    pub on_new_chat: CloseCallback,
}

/// "Agent", what the agent is doing, "New chat" and the close button.
pub(crate) fn render_agent_header(props: AgentHeaderProps, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let status = turn_words(props.turn).map(|(text, label)| {
        div()
            .id("agent-working")
            .test_support()
            .role(Role::Status)
            .aria_label(label)
            .min_w_0()
            .truncate()
            .text_size(px(TYPE_DENSE_SIZE))
            .text_color(theme.muted_foreground)
            .child(text)
    });
    let on_new_chat = props.on_new_chat;
    let new_chat = text_button("agent-new-chat", "New chat".into(), TYPE_DENSE_SIZE, 26.0)
        .ghost()
        .tab_stop(true)
        .disabled(props.turn.is_running())
        .on_click(move |_, window, cx| on_new_chat(window, cx));
    let close = props
        .on_close
        .map(|handler| render_close_button(props.overlay, handler));

    h_flex()
        .w_full()
        .h(px(AGENT_HEADER_HEIGHT))
        .flex_shrink_0()
        .items_center()
        .gap(px(SPACE_3))
        .pl(px(SPACE_5))
        .pr(px(SPACE_3))
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .flex_shrink_0()
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child("Agent"),
        )
        .children(status)
        .child(div().flex_1())
        .child(new_chat)
        .children(close)
}

fn render_close_button(overlay: bool, handler: CloseCallback) -> impl IntoElement + use<> {
    Button::new("agent-close")
        .xsmall()
        .ghost()
        .icon(Glyph::Close.icon(14.0))
        .tooltip(agent_close_tooltip(overlay))
        .accessibility_label("Close agent panel")
        .on_click(move |_, window, cx| handler(window, cx))
}
