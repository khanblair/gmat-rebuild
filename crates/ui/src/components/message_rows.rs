//! Pure rendering helpers for `MessageList` filter bar, rows, and feedback states.

use gpui_kit::{
    App, Context, ElementId, FocusHandle, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Role, StatefulInteractiveElement as _, Styled,
    TestSupportExt as _,
    assets::IconName as LucideIcon,
    component::{Icon, Sizable as _, Theme, h_flex, spinner::Spinner, v_flex},
    div, px,
};

use crate::{
    components::{
        message_list::MessageList,
        message_model::{MessageCounts, MessageFilter, MessageLevel, MessageListRow},
        panel_placeholder,
        safe_text::wrap_text_columns,
    },
    tokens::{
        ICON_SMALL, MIN_TARGET_SIZE, RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3, TYPE_DENSE_LINE,
        TYPE_DENSE_SIZE, TYPE_LABEL_SIZE,
    },
};

const LEVEL_COL_WIDTH: f32 = 76.0;

pub(crate) fn render_notice_bar(
    id: &'static str,
    icon: LucideIcon,
    text: &'static str,
    color: gpui_kit::Hsla,
    theme: &Theme,
) -> impl IntoElement {
    h_flex()
        .id(id)
        .test_support()
        .w_full()
        .flex_shrink_0()
        .items_center()
        .gap(px(SPACE_2))
        .px(px(SPACE_3))
        .py(px(SPACE_1))
        .bg(theme.muted)
        .border_b_1()
        .border_color(theme.border)
        .child(Icon::new(icon).with_size(px(ICON_SMALL)).text_color(color))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .whitespace_normal()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(color)
                .child(text),
        )
}

pub(crate) fn render_streaming_bar(theme: &Theme) -> impl IntoElement {
    h_flex()
        .id("messages-streaming-indicator")
        .test_support()
        .role(Role::Status)
        .aria_label("Receiving messages")
        .w_full()
        .flex_shrink_0()
        .items_center()
        .gap(px(SPACE_2))
        .px(px(SPACE_3))
        .py(px(SPACE_1))
        .bg(theme.muted)
        .border_b_1()
        .border_color(theme.border)
        .child(Spinner::new().xsmall().color(theme.primary))
        .child(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child("Receiving messages"),
        )
}

struct FilterColors {
    bg: gpui_kit::Hsla,
    text: gpui_kit::Hsla,
    border: gpui_kit::Hsla,
    icon: gpui_kit::Hsla,
    weight: FontWeight,
}

fn filter_colors(filter: MessageFilter, active: bool, theme: &Theme) -> FilterColors {
    let text = if active {
        theme.foreground
    } else {
        theme.muted_foreground
    };
    let icon = match filter {
        MessageFilter::All => text,
        MessageFilter::Error => MessageLevel::Error.color(theme),
        MessageFilter::Warning => MessageLevel::Warning.color(theme),
        MessageFilter::Info => MessageLevel::Info.color(theme),
    };
    FilterColors {
        bg: if active {
            theme.list_active
        } else {
            theme.muted
        },
        text,
        border: if active { theme.primary } else { theme.border },
        icon,
        weight: if active {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        },
    }
}

/// Count and selection state shown on one filter button.
pub(crate) struct FilterButtonState {
    pub count: usize,
    pub active: bool,
}

pub(crate) fn render_filter_button(
    filter: MessageFilter,
    state: FilterButtonState,
    focus: &FocusHandle,
    theme: &Theme,
    cx: &mut Context<MessageList>,
) -> impl IntoElement + use<> {
    let FilterButtonState { count, active } = state;
    let id = ElementId::Name(format!("messages-filter-{}", filter.label().to_lowercase()).into());
    let colors = filter_colors(filter, active, theme);
    let aria = format!("Filter {}, {count}", filter.label());

    let mut btn = h_flex()
        .id(id)
        .test_support()
        .role(Role::Button)
        .aria_label(aria)
        .h(px(MIN_TARGET_SIZE))
        .min_w(px(MIN_TARGET_SIZE))
        .px(px(SPACE_2))
        .items_center()
        .gap(px(SPACE_1))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(colors.border)
        .bg(colors.bg)
        .cursor_pointer()
        .hover(|style| style.bg(theme.list_hover))
        .track_focus(focus)
        .tab_stop(true)
        .focus_visible(|style| style.border_2().border_color(theme.ring))
        .on_click(cx.listener(move |this, _, _, cx| this.set_filter(filter, cx)))
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
            this.on_filter_key_down(filter, event, cx);
        }));

    if let Some(icon) = filter.icon() {
        btn = btn.child(
            Icon::new(icon)
                .with_size(px(ICON_SMALL))
                .text_color(colors.icon),
        );
    }

    btn.child(
        div()
            .text_size(px(TYPE_LABEL_SIZE))
            .font_weight(colors.weight)
            .text_color(colors.text)
            .child(filter.label()),
    )
    .child(
        div()
            .font_family(theme.mono_font_family.clone())
            .text_size(px(TYPE_LABEL_SIZE))
            .text_color(theme.muted_foreground)
            .child(count.to_string()),
    )
}

pub(crate) fn render_run_header_row(
    ix: usize,
    row: &MessageListRow,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let MessageListRow::RunHeader {
        mission_name,
        started_at,
        counts,
        ..
    } = row
    else {
        return h_flex().into_any_element();
    };
    let label = row.accessibility_label();
    let height = row.height_px();

    h_flex()
        .id(ElementId::Name(format!("message-row-{ix}").into()))
        .test_support()
        .role(Role::Heading)
        .aria_label(label)
        .w_full()
        .h(px(height))
        .px(px(SPACE_3))
        .items_center()
        .gap(px(SPACE_3))
        .bg(theme.muted)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(TYPE_LABEL_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.foreground)
                .child(mission_name.clone()),
        )
        .child(
            div()
                .flex_shrink_0()
                .font_family(theme.mono_font_family.clone())
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child(started_at.clone()),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child(counts.summary()),
        )
        .into_any_element()
}

fn render_level_badge(level: MessageLevel, theme: &Theme) -> impl IntoElement + use<> {
    let level_color = level.color(theme);
    h_flex()
        .w(px(LEVEL_COL_WIDTH))
        .flex_shrink_0()
        .h(px(TYPE_DENSE_LINE))
        .items_center()
        .gap(px(SPACE_1))
        .child(
            Icon::new(level.icon())
                .with_size(px(ICON_SMALL))
                .text_color(level_color),
        )
        .child(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(level_color)
                .child(level.label()),
        )
}

pub(crate) fn render_message_row_content(
    ix: usize,
    row: &MessageListRow,
    wrap_cols: usize,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let MessageListRow::Message {
        level, text, line, ..
    } = row
    else {
        return h_flex().into_any_element();
    };
    let wrapped = wrap_text_columns(text, wrap_cols);
    let text_col = v_flex()
        .flex_1()
        .min_w_0()
        .children(wrapped.into_iter().map(|chunk| {
            div()
                .w_full()
                .min_w_0()
                .h(px(TYPE_DENSE_LINE))
                .whitespace_normal()
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(theme.foreground)
                .child(chunk)
        }));

    let mut content = h_flex()
        .w_full()
        .min_w_0()
        .py(px(SPACE_1))
        .items_start()
        .gap(px(SPACE_3))
        .child(render_level_badge(*level, theme))
        .child(text_col);

    if let Some(line_num) = line {
        content = content.child(
            div()
                .id(ElementId::Name(format!("message-line-{ix}").into()))
                .test_support()
                .flex_shrink_0()
                .h(px(TYPE_DENSE_LINE))
                .flex()
                .items_center()
                .font_family(theme.mono_font_family.clone())
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.link)
                .child(format!("Line {line_num}")),
        );
    }

    content.into_any_element()
}

pub(crate) fn render_empty_state(cx: &App) -> impl IntoElement {
    div()
        .id("messages-empty")
        .test_support()
        .aria_label("No messages yet")
        .size_full()
        .child(panel_placeholder(
            LucideIcon::SquareTerminal,
            "No messages yet",
            "Engine messages, warnings, errors, and solver status will appear here after a load or run.",
            cx,
        ))
}

pub(crate) fn render_filtered_empty(
    filter: MessageFilter,
    counts: MessageCounts,
    focus: &FocusHandle,
    theme: &Theme,
    cx: &mut Context<MessageList>,
) -> impl IntoElement + use<> {
    let title = filter.empty_title();
    let button = div()
        .id("messages-show-all")
        .test_support()
        .role(Role::Button)
        .aria_label("Show all messages")
        .min_h(px(MIN_TARGET_SIZE))
        .flex()
        .items_center()
        .px(px(SPACE_3))
        .py(px(SPACE_1))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(theme.border)
        .bg(theme.muted)
        .text_size(px(TYPE_LABEL_SIZE))
        .text_color(theme.foreground)
        .cursor_pointer()
        .hover(|style| style.bg(theme.list_hover))
        .track_focus(focus)
        .tab_stop(true)
        .focus_visible(|style| style.border_2().border_color(theme.ring))
        .on_click(cx.listener(|this, _, _, cx| {
            this.set_filter(MessageFilter::All, cx);
        }))
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
            this.on_filter_key_down(MessageFilter::All, event, cx);
        }))
        .child(format!("Show all ({})", counts.total));

    v_flex()
        .id("messages-filtered-empty")
        .test_support()
        .aria_label(title)
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(SPACE_2))
        .child(
            div()
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(theme.muted_foreground)
                .child(title),
        )
        .child(button)
}
