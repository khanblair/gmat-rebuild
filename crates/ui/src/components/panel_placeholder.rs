//! Flat empty-state placeholder built on GPUI Kit's `Empty` component.

use gpui_kit::{
    App, ParentElement, SharedString, Styled, Window,
    component::{
        ActiveTheme as _, Icon, IconNamed, Sizable as _,
        button::Button,
        empty::{
            Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant,
            EmptyTitle,
        },
        h_flex,
    },
    px,
};

use crate::tokens::{ICON_MEDIUM, RADIUS_NONE, SPACE_2, SPACE_4, TYPE_BODY_SIZE, TYPE_DENSE_SIZE};

type Step = Box<dyn Fn(&mut Window, &mut App) + 'static>;

/// One button under a placeholder: its id, its text and what it does. Build one only for a step
/// the app can really do from that view.
pub struct PlaceholderAction {
    id: &'static str,
    label: &'static str,
    on_click: Step,
}

impl PlaceholderAction {
    /// A button named `label` that runs `on_click`. The `id` must be unique in the window.
    pub fn new(
        id: &'static str,
        label: &'static str,
        on_click: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id,
            label,
            on_click: Box::new(on_click),
        }
    }
}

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

/// The same placeholder, with a row of outlined buttons under the text.
pub fn panel_placeholder_with_actions(
    icon: impl IconNamed,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    actions: Vec<PlaceholderAction>,
    cx: &App,
) -> Empty {
    let buttons = actions.into_iter().map(|action| {
        let PlaceholderAction {
            id,
            label,
            on_click,
        } = action;
        Button::new(id)
            .small()
            .outline()
            .label(label)
            .accessibility_label(label)
            .on_click(move |_, window, cx| on_click(window, cx))
    });
    let row = h_flex().gap(px(SPACE_2)).children(buttons);
    panel_placeholder(icon, title, description, cx).content(EmptyContent::new().child(row))
}
