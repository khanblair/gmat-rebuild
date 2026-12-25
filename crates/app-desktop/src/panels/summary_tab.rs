//! The summary tab: the list of commands at the left and the summary of the selected one.

use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    component::{
        ActiveTheme as _, Sizable as _, Size,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div, px,
};
use ui::{components::command_label, tokens::WindowTier};

use crate::mission_ops::listed_at;
use crate::shell::MainWindow;

/// Width of the command list.
const LIST_WIDTH: f32 = 220.0;
/// Space left of a top-level command, and the step for each level inside a block.
const PAD: f32 = 8.0;
const STEP: f32 = 14.0;

/// The command list and the summary view. A narrow window has no room for the list; the mission
/// sequence in the sidebar picks the command there.
pub(crate) fn render_summary_tab(view: &MainWindow, cx: &Context<MainWindow>) -> AnyElement {
    let list = (view.last_tier != WindowTier::Compact).then(|| command_list(view, cx));
    h_flex()
        .size_full()
        .min_h_0()
        .items_stretch()
        .overflow_hidden()
        .children(list)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .child(view.mission_book.summary.view.clone()),
        )
        .into_any_element()
}

/// The commands as the mission sequence lists them, with the shown one filled.
fn command_list(view: &MainWindow, cx: &Context<MainWindow>) -> AnyElement {
    let theme = cx.theme();
    let selected = view.mission_book.summary.selected.as_deref();
    let commands = &view.mission_book.listing.commands;
    let rows = view.mission_book.tree.read(cx).rows().iter();
    let items = rows.enumerate().filter_map(|(at, row)| {
        let command = listed_at(commands, &row.path)?;
        let label = command_label(&command.kind, command.name.as_deref(), &command.text);
        let on = selected == Some(row.path.as_slice());
        let path = row.path.clone();
        let button = Button::new(("summary-command", at))
            .ghost()
            .with_size(Size::Large)
            .h(px(ui::kit::row_height(cx)))
            .w_full()
            .px(px(0.0))
            .accessibility_label(format!("Summary of {label}"))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.summary_select(Some(path.clone()), window, cx);
            }))
            .child(
                div()
                    .w_full()
                    .truncate()
                    .pl(px(PAD + row.depth as f32 * STEP))
                    .pr(px(PAD))
                    .text_size(px(13.0))
                    .child(label),
            );
        Some(if on {
            button.bg(theme.sidebar_accent)
        } else {
            button
        })
    });
    v_flex()
        .id("summary-commands")
        .test_support()
        .w(px(LIST_WIDTH))
        .flex_none()
        .min_h_0()
        .overflow_y_scroll()
        .border_r_1()
        .border_color(theme.border)
        .px(px(6.0))
        .py(px(8.0))
        .child(
            div()
                .px(px(PAD))
                .pb(px(4.0))
                .child(ui::kit::cap("Commands", cx)),
        )
        .children(items)
        .into_any_element()
}
