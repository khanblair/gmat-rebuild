//! Flat panel header bar styled from theme tokens.

use gpui_kit::{
    AnyElement, App, Div, FontWeight, ParentElement, SharedString, Styled,
    component::{ActiveTheme as _, h_flex},
    div,
    prelude::FluentBuilder as _,
    px,
};

use crate::tokens::{CONTROL_HEIGHT, SPACE_3, TYPE_LABEL_SIZE};

/// Renders a flat 28 px panel header with a 1 px bottom divider.
pub fn panel_header(title: impl Into<SharedString>, trailing: Option<AnyElement>, cx: &App) -> Div {
    let theme = cx.theme();
    h_flex()
        .w_full()
        .h(px(CONTROL_HEIGHT))
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .px(px(SPACE_3))
        .bg(theme.muted)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.muted_foreground)
                .child(title.into()),
        )
        .when_some(trailing, |this, extra| {
            this.child(h_flex().items_center().gap_1().child(extra))
        })
}
