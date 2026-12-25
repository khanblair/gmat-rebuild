//! The header of `AgentPanel` and the Bypass banner above its chat box.

use gpui_kit::{
    App, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _, Theme,
        button::{Button, ButtonVariants as _},
        h_flex,
    },
    div, px,
};

use crate::{
    components::{
        agent_conversation_model::{AgentTurnState, BYPASS_WARNING},
        agent_panel_rows::CloseCallback,
    },
    icons::Glyph,
    kit::{btn, text_button},
    tokens::{
        AGENT_HEADER_HEIGHT, RADIUS_CARD, SPACE_2, SPACE_3, SPACE_4, SPACE_5, TYPE_DENSE_SIZE,
    },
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

/// The banner shown above the chat box in Bypass mode, with a way back to Ask.
pub(crate) fn render_bypass_banner(
    on_use_ask: CloseCallback,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let use_ask = btn("agent-use-ask", "Use Ask")
        .outline()
        .tab_stop(true)
        .on_click(move |_, window, cx| on_use_ask(window, cx));
    div().w_full().flex_shrink_0().px(px(SPACE_4)).child(
        h_flex()
            .id("agent-bypass-banner")
            .test_support()
            .role(Role::Alert)
            .aria_label(BYPASS_WARNING)
            .w_full()
            .min_w_0()
            .items_center()
            .gap(px(SPACE_3))
            .px(px(SPACE_4 - SPACE_2))
            .py(px(SPACE_3))
            .rounded(px(RADIUS_CARD))
            .bg(theme.danger.opacity(0.14))
            .text_color(theme.danger)
            .child(Glyph::Warn.icon(14.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_normal()
                    .text_size(px(TYPE_DENSE_SIZE))
                    .child(BYPASS_WARNING),
            )
            .child(use_ask),
    )
}
