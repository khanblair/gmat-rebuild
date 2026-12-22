//! Right-hand agent panel placeholder.

use gpui_kit::{
    Context, InteractiveElement, IntoElement, ParentElement, Styled, TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div, px,
};
use ui::{
    components::{panel_header, panel_placeholder},
    tokens::{CONTROL_HEIGHT, RADIUS_CONTROL, SPACE_2, SPACE_3, TYPE_DENSE_SIZE},
};

use crate::shell::MainWindow;

/// Renders the agent panel showing what will hold conversation, actions, and
/// approval cards once a provider is configured.
pub fn render_agent_panel(
    view: &MainWindow,
    overlay: bool,
    _: &mut Window,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let theme = cx.theme();
    let focus_handle = view.agent_focus().clone();
    let close_button = Button::new("agent-close")
        .xsmall()
        .ghost()
        .icon(LucideIcon::Close)
        .tooltip(if overlay {
            "Close agent overlay (Esc)"
        } else {
            "Hide agent panel (Cmd+Shift+A)"
        })
        .accessibility_label("Close agent panel")
        .on_click(cx.listener(move |this, _, window, cx| {
            if overlay {
                this.close_overlay(window, cx);
            } else {
                this.toggle_agent_panel(window, cx);
            }
        }))
        .into_any_element();

    let header = panel_header("Agent", Some(close_button), cx);
    let placeholder = panel_placeholder(
        LucideIcon::Bot,
        "Agent panel",
        "Conversation, action rows, and approval cards will appear here once a provider is configured.",
        cx,
    );
    let bg = theme.sidebar;
    let border = theme.sidebar_border;
    let ring = theme.ring;
    let composer = render_composer(cx);

    v_flex()
        .id("agent-panel")
        .test_support()
        .size_full()
        .min_w_0()
        .bg(bg)
        .border_l_1()
        .border_color(border)
        .track_focus(&focus_handle)
        .tab_stop(true)
        .focus_visible(|style| style.border_2().border_color(ring))
        .child(header)
        .child(
            div()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(placeholder),
        )
        .child(composer)
}

fn render_composer(cx: &mut Context<MainWindow>) -> impl IntoElement {
    let theme = cx.theme();
    h_flex()
        .w_full()
        .min_h(px(CONTROL_HEIGHT))
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .gap(px(SPACE_2))
        .px(px(SPACE_3))
        .py(px(SPACE_2))
        .border_t_1()
        .border_color(theme.border)
        .bg(theme.background)
        .child(
            div()
                .flex_1()
                .h(px(CONTROL_HEIGHT))
                .px(px(SPACE_2))
                .flex()
                .items_center()
                .rounded(px(RADIUS_CONTROL))
                .border_1()
                .border_color(theme.input)
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(theme.muted_foreground)
                .child("Configure a provider to send a request"),
        )
        .child(
            Button::new("agent-send")
                .small()
                .ghost()
                .label("Send")
                .tooltip("No provider is configured yet")
                .accessibility_label("Send message to agent")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.set_notice("Agent provider is not configured yet.", cx);
                })),
        )
}
