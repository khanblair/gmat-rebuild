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
    div, px, relative,
};

use crate::{
    components::{
        agent_conversation_model::TurnEnd,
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
        CONTROL_HEIGHT, ICON_SMALL, RADIUS_COMPOSER, RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3,
        SPACE_4, TYPE_DENSE_LINE, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE,
    },
};

/// Widest share of the panel that one of your messages fills.
pub const USER_BUBBLE_MAX_WIDTH: f32 = 0.85;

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
    pub on_close: Option<CloseCallback>,
}

pub(crate) fn render_agent_header(props: AgentHeaderProps<'_>, cx: &App) -> gpui_kit::Div {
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
        .children(settings_btn)
        .children(close_btn)
        .into_any_element();
    panel_header("Agent", Some(trailing), cx)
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

/// The spinner line shown at the end of the conversation while a turn runs.
pub(crate) fn render_working_line(theme: &Theme) -> impl IntoElement + use<> {
    h_flex()
        .id("agent-working")
        .test_support()
        .role(Role::Status)
        .aria_label("Working")
        .w_full()
        .flex_shrink_0()
        .items_center()
        .gap(px(SPACE_2))
        .px(px(SPACE_3))
        .py(px(SPACE_1))
        .child(
            Spinner::new()
                .xsmall()
                .color(theme.muted_foreground)
                .into_any_element(),
        )
        .child(
            div()
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(theme.muted_foreground)
                .child("Working"),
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
    // A right-aligned bubble. Its label is for screen readers only; no "You" text is drawn.
    let mut bubble = v_flex()
        .id(ElementId::Name(format!("agent-msg-{id}").into()))
        .test_support()
        .role(Role::Group)
        .aria_label(format!("You: {}", escaped.text))
        .max_w(relative(USER_BUBBLE_MAX_WIDTH))
        .min_w_0()
        .overflow_hidden()
        .px(px(SPACE_3))
        .py(px(SPACE_2))
        .gap(px(SPACE_1))
        .rounded(px(RADIUS_COMPOSER))
        .bg(theme.muted);

    if escaped.had_escaped {
        bubble = bubble.child(render_escaped_notice(theme));
    }
    h_flex()
        .w_full()
        .min_w_0()
        .justify_end()
        .child(bubble.child(render_chat_text(&escaped.text, theme)))
}

/// Agent answers are plain text: no box and no label. The accessibility label keeps "Agent".
pub(crate) fn render_agent_text_row(
    id: &str,
    escaped: &EscapedText,
    theme: &Theme,
) -> impl IntoElement {
    let mut text_el = v_flex()
        .id(ElementId::Name(format!("agent-msg-{id}").into()))
        .test_support()
        .role(Role::Group)
        .aria_label(format!("Agent: {}", escaped.text))
        .w_full()
        .min_w_0()
        .gap(px(SPACE_1));

    if escaped.had_escaped {
        text_el = text_el.child(render_escaped_notice(theme));
    }
    text_el.child(render_chat_text(&escaped.text, theme))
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

    // One line: icon, word, then the cause. The cause wraps under the word when it is long.
    let line = h_flex()
        .id(ElementId::Name(format!("agent-end-line-{ix}").into()))
        .test_support()
        .role(Role::Status)
        .aria_label(label)
        .w_full()
        .min_w_0()
        .items_start()
        .gap(px(SPACE_2))
        .py(px(SPACE_1))
        .child(
            Icon::new(kind.icon())
                .with_size(px(ICON_SMALL))
                .text_color(color),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_size(px(TYPE_LABEL_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(color)
                .child(kind.label()),
        )
        .children(detail.map(|d| {
            div()
                .flex_1()
                .min_w_0()
                .whitespace_normal()
                .text_size(px(TYPE_DENSE_SIZE))
                .line_height(px(TYPE_DENSE_LINE))
                .text_color(theme.muted_foreground)
                .child(d.text.clone())
        }));

    v_flex()
        .w_full()
        .min_w_0()
        .child(line)
        .children(had_escaped.then(|| render_escaped_notice(theme)))
}

/// Where a tool call row sits among its neighbours. Tool call rows that follow each other form
/// one bordered list: they touch, and only the first and last rows carry the outer edges.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ToolEdges {
    pub(crate) joins_above: bool,
    pub(crate) joins_below: bool,
}

/// The edges of row `ix`. A row that is not a tool call has no edges to join.
pub(crate) fn tool_edges(rows: &[AgentConversationRow], ix: usize) -> ToolEdges {
    let is_tool =
        |row: Option<&AgentConversationRow>| matches!(row, Some(AgentConversationRow::ToolCall(_)));
    if !is_tool(rows.get(ix)) {
        return ToolEdges::default();
    }
    ToolEdges {
        joins_above: ix > 0 && is_tool(rows.get(ix - 1)),
        joins_below: is_tool(rows.get(ix + 1)),
    }
}

/// Frames one tool call row. Each row has a top rule, which is also the divider between grouped
/// rows; the list's outer corners and bottom rule belong to its first and last row.
fn render_tool_frame(child: impl IntoElement, edges: ToolEdges, theme: &Theme) -> impl IntoElement {
    let mut frame = div()
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .border_l_1()
        .border_r_1()
        .border_t_1()
        .border_color(theme.border)
        .bg(theme.background);
    if !edges.joins_above {
        frame = frame.rounded_t(px(RADIUS_CONTROL));
    }
    if !edges.joins_below {
        frame = frame.border_b_1().rounded_b(px(RADIUS_CONTROL));
    }
    frame.child(child)
}

pub(crate) fn render_conversation_row(
    ix: usize,
    row: Option<&AgentConversationRow>,
    edges: ToolEdges,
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
        AgentConversationRow::ToolCall(entity) => {
            render_tool_frame(entity.clone(), edges, theme).into_any_element()
        }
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

    // Grouped tool call rows touch: only a row with no tool call below it leaves a gap.
    let pad_bottom = if edges.joins_below { 0.0 } else { SPACE_4 };
    div()
        .w_full()
        .min_w_0()
        .px(px(SPACE_3))
        .pb(px(pad_bottom))
        .child(inner)
        .into_any_element()
}
