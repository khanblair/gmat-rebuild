//! Row types and pure rendering helpers for `AgentPanel`.

use std::{rc::Rc, sync::Arc};

use gpui_kit::{
    App, ElementId, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _, Window,
    component::{
        Theme,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div, px, relative,
};

use crate::{
    components::{
        agent_conversation_model::TurnEnd,
        agent_markdown::{AgentMarkdownProps, LinkCallback, agent_markdown, confirm_and_open},
        agent_panel_notes::{ErrorActions, render_end_line_row},
        approval_card::ApprovalCard,
        plan_card::PlanCard,
        question_card::QuestionCard,
        question_model::QuestionRequest,
        safe_text::{EscapedText, escape_layout_text},
        thinking_row::ThinkingRow,
        tool_call_row::ToolCallRow,
    },
    icons::Glyph,
    tokens::{
        RADIUS_CARD, RADIUS_COMPOSER, SPACE_1, SPACE_2, SPACE_3, SPACE_4, SPACE_5, TYPE_BODY_LINE,
        TYPE_BODY_SIZE, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE,
    },
};

/// Widest share of the panel that one of your messages fills.
pub const USER_BUBBLE_MAX_WIDTH: f32 = 0.85;

/// Widest one of your messages gets in a wide panel.
const USER_BUBBLE_MAX_PIXELS: f32 = 300.0;

/// The corner of the bubble that points at its sender.
const USER_BUBBLE_TAIL_RADIUS: f32 = 4.0;

pub(crate) type CloseCallback = Rc<dyn Fn(&mut Window, &mut App)>;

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

pub(crate) fn render_escaped_notice(theme: &Theme) -> impl IntoElement + use<> {
    h_flex()
        .w_full()
        .items_center()
        .gap(px(SPACE_2))
        .child(Glyph::Warn.icon(14.0).text_color(theme.warning))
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
        .line_height(px(TYPE_BODY_LINE))
        .text_size(px(TYPE_BODY_SIZE))
        .text_color(theme.foreground)
        .child(text.to_owned())
}

pub(crate) fn render_user_message_row(
    id: &str,
    escaped: &EscapedText,
    theme: &Theme,
) -> impl IntoElement + use<> {
    // A right-aligned bubble. Its label is for screen readers only; no "You" text is drawn.
    let mut bubble = v_flex()
        .id(ElementId::Name(format!("agent-msg-{id}").into()))
        .test_support()
        .role(Role::Group)
        .aria_label(format!("You: {}", escaped.text))
        .max_w(px(USER_BUBBLE_MAX_PIXELS))
        .min_w_0()
        .overflow_hidden()
        .px(px(SPACE_4))
        .py(px(SPACE_3))
        .gap(px(SPACE_2))
        .rounded(px(RADIUS_COMPOSER))
        .rounded_br(px(USER_BUBBLE_TAIL_RADIUS))
        .bg(theme.muted);

    if escaped.had_escaped {
        bubble = bubble.child(render_escaped_notice(theme));
    }
    h_flex().w_full().min_w_0().justify_end().child(
        h_flex()
            .max_w(relative(USER_BUBBLE_MAX_WIDTH))
            .min_w_0()
            .justify_end()
            .child(bubble.child(render_chat_text(&escaped.text, theme))),
    )
}

/// Agent answers are formatted text: no box and no label. Links ask before they open. The
/// accessibility label keeps "Agent".
pub(crate) fn render_agent_text_row(
    id: &str,
    raw: &str,
    escaped: &EscapedText,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let on_link: LinkCallback = Arc::new(confirm_and_open);
    let answer = agent_markdown(AgentMarkdownProps {
        id: ElementId::Name(format!("agent-md-{id}").into()),
        text: raw.to_owned(),
        on_link,
    });
    let mut text_el = v_flex()
        .id(ElementId::Name(format!("agent-msg-{id}").into()))
        .test_support()
        .role(Role::Group)
        .aria_label(format!("Agent: {}", escaped.text))
        .w_full()
        .min_w_0()
        .gap(px(SPACE_2));

    if escaped.had_escaped {
        text_el = text_el.child(render_escaped_notice(theme));
    }
    text_el.child(answer)
}

/// The heading of a group of tool calls, drawn above its first row.
pub(crate) struct GroupHeader {
    /// The id of the group's first call.
    pub id: String,
    pub summary: String,
    pub on_toggle: CloseCallback,
}

/// Where a tool call row sits in its group. Tool call rows that follow each other form one card:
/// they touch, the first carries the heading, and the last closes the frame.
#[derive(Default)]
pub(crate) struct ToolGroup {
    pub joins_above: bool,
    pub joins_below: bool,
    pub collapsed: bool,
    pub header: Option<GroupHeader>,
}

/// What a row needs beyond its own data.
#[derive(Default)]
pub(crate) struct RowContext {
    pub group: ToolGroup,
    /// Set on the error that ended the newest turn.
    pub error_actions: Option<ErrorActions>,
    /// Settings can hide the reasoning rows.
    pub hide_thinking: bool,
}

fn render_group_header(
    header: &GroupHeader,
    collapsed: bool,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let (chevron, state) = if collapsed {
        (Glyph::ChevronRight, "collapsed")
    } else {
        (Glyph::ChevronDown, "expanded")
    };
    let on_toggle = header.on_toggle.clone();
    let button = Button::new(ElementId::Name(
        format!("agent-tool-group-{}", header.id).into(),
    ))
    .ghost()
    .w_full()
    .h_auto()
    .px(px(SPACE_3 + SPACE_1))
    .py(px(SPACE_3 - SPACE_1))
    .justify_start()
    .tab_stop(true)
    .accessibility_label(format!("{}, {state}", header.summary))
    .on_click(move |_, window, cx| on_toggle(window, cx))
    .child(
        h_flex()
            .w_full()
            .min_w_0()
            .items_center()
            .gap(px(SPACE_3))
            .child(chevron.icon(10.0).text_color(theme.muted_foreground))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_normal()
                    .text_size(px(TYPE_DENSE_SIZE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(header.summary.clone()),
            ),
    );
    let mut frame = div().w_full().min_w_0().child(button);
    if !collapsed {
        frame = frame.border_b_1().border_color(theme.border);
    }
    frame
}

/// Frames one tool call row of a group.
fn render_tool_frame(
    child: Entity<ToolCallRow>,
    group: &ToolGroup,
    theme: &Theme,
) -> gpui_kit::Div {
    let mut frame = v_flex()
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .border_l_1()
        .border_r_1()
        .border_color(theme.border)
        .bg(theme.background);
    if !group.joins_above {
        frame = frame.border_t_1().rounded_t(px(RADIUS_CARD));
    }
    if !group.joins_below || group.collapsed {
        frame = frame.border_b_1().rounded_b(px(RADIUS_CARD));
    }
    frame = frame.children(
        group
            .header
            .as_ref()
            .map(|header| render_group_header(header, group.collapsed, theme)),
    );
    if group.collapsed {
        return frame;
    }
    let pad_top = if group.joins_above { 0.0 } else { SPACE_2 };
    let pad_bottom = if group.joins_below { 0.0 } else { SPACE_2 };
    frame.child(
        div()
            .w_full()
            .pt(px(pad_top))
            .pb(px(pad_bottom))
            .child(child),
    )
}

/// The space under a row. Rows of one group touch, and a hidden row takes no space.
fn row_gap(row: &AgentConversationRow, context: &RowContext) -> f32 {
    let group = &context.group;
    match row {
        AgentConversationRow::Thinking(_) if context.hide_thinking => 0.0,
        AgentConversationRow::ToolCall(_) if group.collapsed => {
            if group.header.is_some() {
                SPACE_4
            } else {
                0.0
            }
        }
        _ if group.joins_below => 0.0,
        _ => SPACE_4,
    }
}

pub(crate) fn render_conversation_row(
    ix: usize,
    row: Option<&AgentConversationRow>,
    context: RowContext,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let Some(row) = row else {
        return div().into_any_element();
    };
    let gap = row_gap(row, &context);
    let inner = match row {
        AgentConversationRow::UserMessage { id, escaped } => {
            render_user_message_row(id, escaped, theme).into_any_element()
        }
        AgentConversationRow::AgentText { id, raw, escaped } => {
            render_agent_text_row(id, raw, escaped, theme).into_any_element()
        }
        AgentConversationRow::Thinking(_) if context.hide_thinking => div().into_any_element(),
        AgentConversationRow::Thinking(entity) => entity.clone().into_any_element(),
        AgentConversationRow::ToolCall(_)
            if context.group.collapsed && context.group.header.is_none() =>
        {
            div().into_any_element()
        }
        AgentConversationRow::ToolCall(entity) => {
            render_tool_frame(entity.clone(), &context.group, theme).into_any_element()
        }
        AgentConversationRow::Approval(entity) => entity.clone().into_any_element(),
        AgentConversationRow::Plan(entity) => entity.clone().into_any_element(),
        AgentConversationRow::Question {
            card: Some(entity), ..
        } => entity.clone().into_any_element(),
        AgentConversationRow::Question { card: None, .. } => div().into_any_element(),
        AgentConversationRow::EndLine { kind, detail } => {
            render_end_line_row(ix, *kind, detail.as_ref(), context.error_actions, theme)
                .into_any_element()
        }
    };

    let top = if ix == 0 { SPACE_4 } else { 0.0 };
    div()
        .w_full()
        .min_w_0()
        .px(px(SPACE_5))
        .pt(px(top))
        .pb(px(gap))
        .child(inner)
        .into_any_element()
}
