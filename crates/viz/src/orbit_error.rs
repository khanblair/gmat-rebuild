//! The panel an orbit view shows in place of the plot when the plot cannot be shown.

use gpui_kit::{
    InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement as _, Styled,
    TestSupportExt as _,
    assets::IconName as LucideIcon,
    component::{Icon, Sizable as _, Theme, h_flex, v_flex},
    div, px,
};
use ui::tokens::{ICON_SMALL, SPACE_2, SPACE_4, TYPE_DENSE_SIZE};

/// The error panel with a title, an icon and the message.
pub fn error_view(message: String, theme: &Theme) -> impl IntoElement {
    v_flex()
        .id("orbit-plot-error")
        .test_support()
        .aria_label(message.clone())
        .size_full()
        .p(px(SPACE_4))
        .gap(px(SPACE_2))
        .bg(theme.background)
        .child(
            h_flex()
                .items_center()
                .gap(px(SPACE_2))
                .child(
                    Icon::new(LucideIcon::TriangleAlert)
                        .with_size(px(ICON_SMALL))
                        .text_color(theme.danger),
                )
                .child(
                    div()
                        .text_size(px(TYPE_DENSE_SIZE))
                        .text_color(theme.foreground)
                        .child("Plot could not be shown"),
                ),
        )
        .child(
            div()
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(theme.muted_foreground)
                .child(message),
        )
}
