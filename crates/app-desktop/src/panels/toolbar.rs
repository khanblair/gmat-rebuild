//! Main window toolbar rendered inside GPUI Kit's `TitleBar`.

use gpui_kit::{
    Context, IntoElement, ParentElement, Styled, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Sizable as _, TitleBar,
        button::{Button, ButtonVariants as _},
        h_flex,
    },
    div, px,
};
use ui::tokens::{SPACE_2, SPACE_3, TOOLBAR_HEIGHT, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE};

use crate::shell::MainWindow;

/// Action button specification for the toolbar.
struct ToolbarButtonSpec {
    id: &'static str,
    label: &'static str,
    tooltip: &'static str,
    icon: LucideIcon,
    notice: &'static str,
    primary: bool,
}

const LEFT_BUTTONS: &[ToolbarButtonSpec] = &[
    ToolbarButtonSpec {
        id: "tb-open",
        label: "Open",
        tooltip: "Open a mission file",
        icon: LucideIcon::FolderOpen,
        notice: "Open mission is not available yet.",
        primary: false,
    },
    ToolbarButtonSpec {
        id: "tb-save",
        label: "Save",
        tooltip: "Save the current mission",
        icon: LucideIcon::Save,
        notice: "Save mission is not available yet.",
        primary: false,
    },
    ToolbarButtonSpec {
        id: "tb-run",
        label: "Run",
        tooltip: "Run the mission in the GMAT engine",
        icon: LucideIcon::Play,
        notice: "Run mission is not available yet.",
        primary: true,
    },
    ToolbarButtonSpec {
        id: "tb-pause",
        label: "Pause",
        tooltip: "Pause the current run",
        icon: LucideIcon::Pause,
        notice: "Pause run is not available yet.",
        primary: false,
    },
    ToolbarButtonSpec {
        id: "tb-stop",
        label: "Stop",
        tooltip: "Stop the current run",
        icon: LucideIcon::Square,
        notice: "Stop run is not available yet.",
        primary: false,
    },
];

fn build_action_button(spec: &ToolbarButtonSpec, cx: &mut Context<MainWindow>) -> Button {
    let notice = spec.notice;
    let button = Button::new(spec.id)
        .small()
        .icon(spec.icon)
        .label(spec.label)
        .tooltip(spec.tooltip)
        .accessibility_label(spec.label)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.set_notice(notice, cx);
        }));
    if spec.primary {
        button.primary()
    } else {
        button.ghost()
    }
}

fn panel_toggle_button(
    id: &'static str,
    label: &'static str,
    icon: LucideIcon,
    active: bool,
) -> Button {
    Button::new(id)
        .small()
        .ghost()
        .icon(icon)
        .tooltip(label)
        .accessibility_label(label)
        .toggled(active)
}

/// Renders the title bar with mission actions, status summary, and panel toggles.
pub fn render_toolbar(
    view: &MainWindow,
    _: &mut Window,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let theme = cx.theme();
    let left_open = view.left_panel_open();
    let agent_open = view.agent_panel_open();
    let messages_open = view.messages_visible();

    TitleBar::new()
        .h(px(TOOLBAR_HEIGHT))
        .bg(theme.title_bar)
        .border_b_1()
        .border_color(theme.title_bar_border)
        .child(
            h_flex()
                .w_full()
                .h_full()
                .items_center()
                .justify_between()
                .gap(px(SPACE_3))
                .pr(px(SPACE_3))
                .child(render_left_actions(cx))
                .child(render_right_controls(
                    left_open,
                    messages_open,
                    agent_open,
                    cx,
                )),
        )
}

fn render_left_actions(cx: &mut Context<MainWindow>) -> impl IntoElement {
    h_flex().items_center().gap(px(SPACE_2)).children(
        LEFT_BUTTONS
            .iter()
            .map(|spec| build_action_button(spec, cx)),
    )
}

fn render_right_controls(
    left_open: bool,
    messages_open: bool,
    agent_open: bool,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let theme = cx.theme();
    let status_text = div()
        .text_size(px(TYPE_DENSE_SIZE))
        .text_color(theme.foreground)
        .child("No mission open");
    let state_label = div()
        .text_size(px(TYPE_LABEL_SIZE))
        .text_color(theme.muted_foreground)
        .child("Idle");

    h_flex()
        .items_center()
        .gap(px(SPACE_3))
        .flex_shrink_0()
        .child(
            h_flex()
                .items_center()
                .gap(px(SPACE_2))
                .child(status_text)
                .child(state_label),
        )
        .child(
            h_flex()
                .items_center()
                .gap(px(SPACE_2))
                .child(
                    panel_toggle_button(
                        "tb-toggle-left",
                        "Toggle left panel (Cmd+B)",
                        LucideIcon::PanelLeft,
                        left_open,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.toggle_left_panel(window, cx);
                    })),
                )
                .child(
                    panel_toggle_button(
                        "tb-toggle-messages",
                        "Toggle messages panel (Cmd+J)",
                        LucideIcon::PanelBottom,
                        messages_open,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.toggle_messages_panel(window, cx);
                    })),
                )
                .child(
                    panel_toggle_button(
                        "tb-toggle-agent",
                        "Toggle agent panel (Cmd+Shift+A)",
                        LucideIcon::PanelRight,
                        agent_open,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.toggle_agent_panel(window, cx);
                    })),
                ),
        )
}
