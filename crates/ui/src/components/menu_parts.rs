//! The pieces the three chat box menus share: the chip that opens a menu, the menu box, its
//! rows and the check column.

use gpui_kit::{
    Div, ElementId, InteractiveElement, ParentElement, Stateful, Styled,
    component::{
        Sizable as _, Size, Theme,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div, px,
};

use crate::{
    icons::Glyph,
    tokens::{RADIUS_CONTROL, RADIUS_OVERLAY, SPACE_2, SPACE_3, TYPE_DENSE_SIZE},
};

/// Height of a chip in the chat box.
const CHIP_HEIGHT: f32 = 26.0;

/// A chat box chip: an optional icon, the current choice and an upward chevron.
pub(crate) fn chip(
    id: &'static str,
    icon: Option<Glyph>,
    label: String,
    danger: bool,
    theme: &Theme,
) -> Button {
    let text = if danger {
        theme.danger
    } else {
        theme.muted_foreground
    };
    let line = if danger { theme.danger } else { theme.border };
    Button::new(id)
        .ghost()
        .with_size(Size::Large)
        .h(px(CHIP_HEIGHT))
        .max_w_full()
        .px(px(SPACE_3))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(line)
        .child(
            h_flex()
                .min_w_0()
                .items_center()
                .gap(px(5.0))
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(text)
                .children(icon.map(|glyph| glyph.icon(13.0)))
                .child(div().min_w_0().truncate().child(label))
                .child(Glyph::ChevronUp.icon(9.0)),
        )
}

/// The box of an open menu.
pub(crate) fn menu_box(id: &'static str, width: f32, theme: &Theme) -> Stateful<Div> {
    v_flex()
        .id(id)
        .w(px(width))
        .p(px(SPACE_2))
        .rounded(px(RADIUS_OVERLAY))
        .border_1()
        .border_color(theme.border)
        .bg(theme.popover)
        .shadow_md()
}

/// One row of a menu. `active` is the row the keyboard is on.
pub(crate) fn menu_row(id: impl Into<ElementId>, active: bool, theme: &Theme) -> Stateful<Div> {
    let bg = if active {
        theme.list_active
    } else {
        theme.popover
    };
    let border = if active { theme.ring } else { bg };
    let hover = theme.list_hover;
    h_flex()
        .id(id)
        .w_full()
        .min_w_0()
        .items_start()
        .gap(px(SPACE_3))
        .px(px(SPACE_3))
        .py(px(SPACE_2 + 1.0))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(border)
        .bg(bg)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
}

/// The check column: a check on the chosen row, the same space on the others.
pub(crate) fn check_mark(selected: bool, theme: &Theme) -> Div {
    let color = if selected {
        theme.primary
    } else {
        theme.popover.opacity(0.0)
    };
    div()
        .flex_shrink_0()
        .pt(px(2.0))
        .child(Glyph::Check.icon(14.0).text_color(color))
}
