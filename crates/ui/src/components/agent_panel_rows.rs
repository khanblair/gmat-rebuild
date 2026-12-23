//! Row types and pure rendering helpers for `AgentPanel`.

use std::rc::Rc;

use gpui_kit::{
    App, ElementId, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        Icon, Sizable as _, Theme,
        button::{Button, ButtonVariants as _},
        h_flex,
        spinner::Spinner,
        v_flex,
    },
    div, px,
};

use crate::{
    components::{
        agent_conversation_model::{AgentTurnState, TurnEnd},
        approval_card::ApprovalCard,
        mode_menu::ModeMenu,
        panel_header::panel_header,
        panel_placeholder::panel_placeholder,
        plan_card::PlanCard,
        question_card::QuestionCard,
        question_model::QuestionRequest,
        safe_text::{EscapedText, escape_layout_text},
        thinking_menu::ThinkingMenu,
        thinking_row::ThinkingRow,
        tool_call_row::ToolCallRow,
    },
    tokens::{
        CONTROL_HEIGHT, ICON_SMALL, RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3, TYPE_DENSE_LINE,
        TYPE_DENSE_SIZE, TYPE_LABEL_SIZE,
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

pub(crate) type CloseCallback = Rc<dyn Fn(&mut Window, &mut App)>;

pub(crate) struct AgentHeaderProps<'a> {
    pub mode_menu: &'a Entity<ModeMenu>,
    pub thinking_menu: &'a Entity<ThinkingMenu>,
    pub settings_focus: &'a gpui_kit::FocusHandle,
    pub overlay: bool,
    pub on_open_settings: Option<CloseCallback>,
    pub on_help: Option<CloseCallback>,
    pub on_close: Option<CloseCallback>,
}

pub(crate) fn render_agent_header(props: AgentHeaderProps<'_>, cx: &App) -> gpui_kit::Div {
    let help_btn = props.on_help.map(render_help_button);
    let settings_btn = props
        .on_open_settings
        .map(|h| render_settings_button(props.settings_focus, h));
    let close_btn = props
        .on_close
        .map(|h| render_close_button(props.overlay, h));
    let trailing = h_flex()
        .items_center()
        .gap(px(SPACE_1))
        .child(props.mode_menu.clone())
        .child(props.thinking_menu.clone())
        .children(help_btn)
        .children(settings_btn)
        .children(close_btn)
        .into_any_element();
    panel_header("Agent", Some(trailing), cx)
}

/// The Help button of the agent header. It opens the help index, because GMAT has no agent page.
pub(crate) fn render_help_button(handler: CloseCallback) -> impl IntoElement + use<> {
    Button::new("agent-help")
        .xsmall()
        .ghost()
        .label("Open help")
        .accessibility_label("Open the help page for the agent")
        .tab_stop(true)
        .on_click(move |_, window, cx| {
            handler(window, cx);
        })
}

pub(crate) fn render_settings_button(
    focus: &gpui_kit::FocusHandle,
    handler: CloseCallback,
) -> impl IntoElement + use<> {
    Button::new("agent-settings")
        .xsmall()
        .ghost()
        .icon(LucideIcon::Settings)
        .tooltip("Provider settings")
        .accessibility_label("Provider settings")
        .track_focus(focus)
        .tab_stop(true)
        .on_click(move |_, window, cx| {
            handler(window, cx);
        })
}

pub(crate) fn render_close_button(
    overlay: bool,
    handler: CloseCallback,
) -> impl IntoElement + use<> {
    Button::new("agent-close")
        .xsmall()
        .ghost()
        .icon(LucideIcon::Close)
        .tooltip(agent_close_tooltip(overlay))
        .accessibility_label("Close agent panel")
        .on_click(move |_, window, cx| {
            handler(window, cx);
        })
}

pub(crate) fn render_composer_frame(
    textarea: gpui_kit::AnyElement,
    stop_btn: Option<gpui_kit::AnyElement>,
    send_btn: gpui_kit::AnyElement,
    theme: &Theme,
) -> impl IntoElement + use<> {
    v_flex()
        .w_full()
        .min_w_0()
        .min_h(px(CONTROL_HEIGHT))
        .flex_shrink_0()
        .gap(px(SPACE_2))
        .px(px(SPACE_3))
        .py(px(SPACE_2))
        .border_t_1()
        .border_color(theme.border)
        .bg(theme.background)
        .child(textarea)
        .child(
            h_flex()
                .w_full()
                .items_center()
                .justify_end()
                .gap(px(SPACE_2))
                .children(stop_btn)
                .child(send_btn),
        )
}

/// Child view handle for a tool call row or approval card in the agent panel.
pub enum AgentEntryView {
    ToolCall(Entity<ToolCallRow>),
    Approval(Entity<ApprovalCard>),
}

/// Prepared row stored in `AgentPanel`'s virtualized conversation list.
pub enum AgentConversationRow {
    UserMessage {
        id: String,
        escaped: EscapedText,
    },
    AgentText {
        id: String,
        raw: String,
        escaped: EscapedText,
    },
    /// Streamed reasoning. The row toggles its own text.
    Thinking(Entity<ThinkingRow>),
    ToolCall(Entity<ToolCallRow>),
    Approval(Entity<ApprovalCard>),
    /// A plan card, built when its row is added.
    Plan(Entity<PlanCard>),
    /// The card is built on the first render after the rows change, since it needs a window.
    Question {
        request: QuestionRequest,
        card: Option<Entity<QuestionCard>>,
    },
    EndLine {
        kind: TurnEnd,
        detail: Option<EscapedText>,
    },
}

pub(crate) fn prepare_end_line(kind: TurnEnd, detail: Option<String>) -> AgentConversationRow {
    AgentConversationRow::EndLine {
        kind,
        detail: detail.map(|raw| escape_layout_text(&raw)),
    }
}

pub(crate) fn prepare_user_message(id: String, text: String) -> AgentConversationRow {
    AgentConversationRow::UserMessage {
        id,
        escaped: escape_layout_text(&text),
    }
}

pub(crate) fn prepare_agent_text(id: String, text: String) -> AgentConversationRow {
    AgentConversationRow::AgentText {
        id,
        escaped: escape_layout_text(&text),
        raw: text,
    }
}

pub(crate) fn render_empty_state(cx: &App) -> impl IntoElement {
    div()
        .id("agent-panel-empty")
        .test_support()
        .size_full()
        .child(panel_placeholder(
            LucideIcon::Bot,
            "Agent panel",
            "Ask the agent to read, edit, or run your mission script and explain the results.",
            cx,
        ))
}

pub(crate) fn render_turn_state_bar(state: AgentTurnState, theme: &Theme) -> impl IntoElement {
    let color = state.color(theme);
    let icon = if state.uses_spinner() {
        Spinner::new().xsmall().color(color).into_any_element()
    } else {
        Icon::new(state.icon())
            .with_size(px(ICON_SMALL))
            .text_color(color)
            .into_any_element()
    };

    h_flex()
        .id("agent-turn-state")
        .test_support()
        .role(Role::Status)
        .aria_label(state.label())
        .w_full()
        .flex_shrink_0()
        .items_center()
        .gap(px(SPACE_2))
        .px(px(SPACE_3))
        .py(px(SPACE_1))
        .bg(theme.background)
        .border_b_1()
        .border_color(theme.border)
        .child(icon)
        .child(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(color)
                .child(state.label()),
        )
}

fn render_escaped_notice(theme: &Theme) -> impl IntoElement {
    h_flex()
        .w_full()
        .items_center()
        .gap(px(SPACE_1))
        .child(
            Icon::new(LucideIcon::TriangleAlert)
                .with_size(px(ICON_SMALL))
                .text_color(theme.warning),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .whitespace_normal()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.warning)
                .child("Control and direction characters are escaped."),
        )
}

/// Draws chat text as one element. GPUI keeps its line feeds and wraps it at words to the
/// panel width.
fn render_chat_text(text: &str, theme: &Theme) -> impl IntoElement + use<> {
    div()
        .w_full()
        .min_w_0()
        .whitespace_normal()
        .line_height(px(TYPE_DENSE_LINE))
        .text_size(px(TYPE_DENSE_SIZE))
        .text_color(theme.foreground)
        .child(text.to_owned())
}

pub(crate) fn render_user_message_row(
    id: &str,
    escaped: &EscapedText,
    theme: &Theme,
) -> impl IntoElement {
    let mut box_el = v_flex()
        .id(ElementId::Name(format!("agent-msg-{id}").into()))
        .test_support()
        .role(Role::Group)
        .aria_label(format!("You: {}", escaped.text))
        .w_full()
        .min_w_0()
        .p(px(SPACE_2))
        .gap(px(SPACE_1))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(theme.border)
        .bg(theme.muted)
        .child(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.muted_foreground)
                .child("You"),
        );

    if escaped.had_escaped {
        box_el = box_el.child(render_escaped_notice(theme));
    }
    box_el.child(render_chat_text(&escaped.text, theme))
}

pub(crate) fn render_agent_text_row(
    id: &str,
    escaped: &EscapedText,
    theme: &Theme,
) -> impl IntoElement {
    let mut box_el = v_flex()
        .id(ElementId::Name(format!("agent-msg-{id}").into()))
        .test_support()
        .role(Role::Group)
        .aria_label(format!("Agent: {}", escaped.text))
        .w_full()
        .min_w_0()
        .p(px(SPACE_2))
        .gap(px(SPACE_1))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .child(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.muted_foreground)
                .child("Agent"),
        );

    if escaped.had_escaped {
        box_el = box_el.child(render_escaped_notice(theme));
    }
    box_el.child(render_chat_text(&escaped.text, theme))
}

pub(crate) fn render_end_line_row(
    ix: usize,
    kind: TurnEnd,
    detail: Option<&EscapedText>,
    theme: &Theme,
) -> impl IntoElement {
    let color = kind.color(theme);
    let label = match detail {
        Some(d) => format!("{}: {}", kind.label(), d.text),
        None => kind.label().to_owned(),
    };
    let had_escaped = detail.is_some_and(|d| d.had_escaped);

    let mut row = v_flex()
        .id(ElementId::Name(format!("agent-end-line-{ix}").into()))
        .test_support()
        .role(Role::Status)
        .aria_label(label)
        .w_full()
        .min_w_0()
        .px(px(SPACE_2))
        .py(px(SPACE_2))
        .gap(px(SPACE_1))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(color)
        .bg(theme.background)
        .child(
            h_flex()
                .w_full()
                .items_center()
                .gap(px(SPACE_2))
                .child(
                    Icon::new(kind.icon())
                        .with_size(px(ICON_SMALL))
                        .text_color(color),
                )
                .child(
                    div()
                        .text_size(px(TYPE_LABEL_SIZE))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color)
                        .child(kind.label()),
                ),
        );

    if had_escaped {
        row = row.child(render_escaped_notice(theme));
    }
    if let Some(detail) = detail {
        row = row.child(render_chat_text(&detail.text, theme));
    }
    row
}

pub(crate) fn render_conversation_row(
    ix: usize,
    row: Option<&AgentConversationRow>,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let Some(row) = row else {
        return div().into_any_element();
    };
    let inner = match row {
        AgentConversationRow::UserMessage { id, escaped } => {
            render_user_message_row(id, escaped, theme).into_any_element()
        }
        AgentConversationRow::AgentText { id, escaped, .. } => {
            render_agent_text_row(id, escaped, theme).into_any_element()
        }
        AgentConversationRow::Thinking(entity) => entity.clone().into_any_element(),
        AgentConversationRow::ToolCall(entity) => entity.clone().into_any_element(),
        AgentConversationRow::Approval(entity) => entity.clone().into_any_element(),
        AgentConversationRow::Plan(entity) => entity.clone().into_any_element(),
        AgentConversationRow::Question {
            card: Some(entity), ..
        } => entity.clone().into_any_element(),
        AgentConversationRow::Question { card: None, .. } => div().into_any_element(),
        AgentConversationRow::EndLine { kind, detail } => {
            render_end_line_row(ix, *kind, detail.as_ref(), theme).into_any_element()
        }
    };

    div()
        .w_full()
        .min_w_0()
        .px(px(SPACE_3))
        .py(px(SPACE_1))
        .child(inner)
        .into_any_element()
}
