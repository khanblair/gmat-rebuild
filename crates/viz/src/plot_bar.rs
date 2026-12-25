//! The slim bar over a plot: its name, what it shows and its buttons.

use gpui_kit::{
    AnyElement, ClickEvent, Context, Div, FocusHandle, FontWeight, InteractiveElement, IntoElement,
    ParentElement, StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    component::{Theme, h_flex},
    div, px,
};
use ui::tokens::{DOC_BAR_HEIGHT, RADIUS_CONTROL, SPACE_3, TYPE_DENSE_SIZE};

/// Height of a button in a plot bar or a playback row.
pub const BAR_BUTTON_HEIGHT: f32 = 26.0;

/// The id, label and focus of one bar button.
pub struct BarButton<'a> {
    pub id: &'static str,
    pub label: &'static str,
    pub focus: &'a FocusHandle,
}

/// A bordered button. Its action runs on click, which gpui also sends for Enter and Space,
/// so the button needs no key handler of its own (a second one would act twice).
pub fn bar_button<V: 'static>(
    button: BarButton,
    theme: &Theme,
    cx: &mut Context<V>,
    act: impl Fn(&mut V, &mut Context<V>) + 'static,
) -> AnyElement {
    let (ring, hover) = (theme.ring, theme.muted);
    div()
        .id(button.id)
        .track_focus(button.focus)
        .tab_stop(true)
        .test_support()
        .aria_label(button.label)
        .h(px(BAR_BUTTON_HEIGHT))
        .flex_none()
        .px(px(12.0))
        .flex()
        .items_center()
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(theme.input)
        .hover(move |style| style.bg(hover))
        .focus_visible(move |style| style.border_2().border_color(ring))
        .cursor_pointer()
        .text_size(px(TYPE_DENSE_SIZE))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.foreground)
        .child(button.label)
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| act(this, cx)))
        .into_any_element()
}

/// The bar: the plot's name, its details joined by commas, and its buttons at the right.
/// The buttons wrap under the name in a narrow tile.
pub fn plot_bar(name: &str, details: Vec<String>, buttons: Vec<AnyElement>, theme: &Theme) -> Div {
    let detail = details
        .into_iter()
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    h_flex()
        .w_full()
        .min_h(px(DOC_BAR_HEIGHT))
        .flex_shrink_0()
        .flex_wrap()
        .items_center()
        .gap(px(SPACE_3))
        .pl(px(14.0))
        .pr(px(10.0))
        .py(px(4.0))
        .border_b_1()
        .border_color(theme.border)
        .text_size(px(TYPE_DENSE_SIZE))
        .child(
            h_flex()
                .flex_1()
                .min_w(px(120.0))
                .gap(px(SPACE_3))
                .child(
                    div()
                        .flex_none()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.foreground)
                        .child(name.to_owned()),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(theme.muted_foreground)
                        .child(detail),
                ),
        )
        .children(buttons)
}
