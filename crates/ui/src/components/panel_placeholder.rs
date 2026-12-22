//! Flat empty-state placeholder built on GPUI Kit's `Empty` component.

use gpui_kit::{
    App, ParentElement, SharedString, Styled,
    component::{
        ActiveTheme as _, Icon, IconNamed, Sizable as _,
        empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    },
    px,
};

use crate::tokens::{ICON_MEDIUM, RADIUS_NONE, SPACE_4, TYPE_BODY_SIZE, TYPE_DENSE_SIZE};

/// Renders a quiet placeholder explaining what a panel will hold before any
/// mission data exists.
pub fn panel_placeholder(
    icon: impl IconNamed,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    cx: &App,
) -> Empty {
    let theme = cx.theme();
    Empty::new()
        .p(px(SPACE_4))
        .rounded(px(RADIUS_NONE))
        .border_0()
        .header(
            EmptyHeader::new()
                .media(
                    EmptyMedia::new()
                        .with_variant(EmptyMediaVariant::Icon)
                        .child(
                            Icon::new(icon)
                                .with_size(px(ICON_MEDIUM))
                                .text_color(theme.muted_foreground),
                        ),
                )
                .title(
                    EmptyTitle::new()
                        .text_size(px(TYPE_BODY_SIZE))
                        .text_color(theme.foreground)
                        .child(title.into()),
                )
                .description(
                    EmptyDescription::new()
                        .text_size(px(TYPE_DENSE_SIZE))
                        .text_color(theme.muted_foreground)
                        .child(description.into()),
                ),
        )
}
