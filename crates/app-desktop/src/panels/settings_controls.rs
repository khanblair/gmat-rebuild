//! Small pieces the Settings sections share: the label and control rows, hints and dropdowns.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, IntoElement, ParentElement as _, SharedString, Styled as _, Window,
    component::{
        ActiveTheme as _,
        button::Button,
        h_flex,
        menu::{DropdownMenu as _, PopupMenuItem},
        v_flex,
    },
    div, px,
};
use ui::tokens::{CONTROL_HEIGHT, RADIUS_CONTROL, TYPE_BODY_SIZE, TYPE_DENSE_SIZE};

/// Width of the label column.
const LABEL_WIDTH: f32 = 200.0;

/// The rows of one section, spaced as the prototype spaces them.
pub(crate) fn rows() -> gpui_kit::Div {
    v_flex()
        .w_full()
        .gap(px(16.0))
        .text_size(px(TYPE_BODY_SIZE))
}

/// A label on the left and its control on the right.
pub(crate) fn row(label: &'static str, control: impl IntoElement) -> AnyElement {
    h_flex()
        .w_full()
        .min_w_0()
        .items_start()
        .gap(px(20.0))
        .child(
            h_flex()
                .w(px(LABEL_WIDTH))
                .h(px(CONTROL_HEIGHT))
                .flex_shrink_0()
                .child(label),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .min_h(px(CONTROL_HEIGHT))
                .justify_center()
                .child(control),
        )
        .into_any_element()
}

/// Muted help text.
pub(crate) fn hint(text: impl Into<SharedString>, cx: &App) -> gpui_kit::Div {
    div()
        .w_full()
        .min_w_0()
        .whitespace_normal()
        .text_size(px(TYPE_DENSE_SIZE))
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// Help text that lines up under the controls.
pub(crate) fn row_hint(text: impl Into<SharedString>, cx: &App) -> AnyElement {
    row("", hint(text, cx))
}

/// A path or a plugin name, in the code font.
pub(crate) fn mono(text: impl Into<SharedString>, cx: &App) -> gpui_kit::Div {
    div()
        .w_full()
        .min_w_0()
        .whitespace_normal()
        .font_family(cx.theme().mono_font_family.clone())
        .text_size(px(TYPE_DENSE_SIZE))
        .child(text.into())
}

pub(crate) type Choose = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// What a [`dropdown`] shows. `name` says what is chosen, for assistive tools.
pub(crate) struct Dropdown {
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    pub(crate) options: Vec<SharedString>,
    pub(crate) selected: usize,
    pub(crate) width: f32,
}

/// A button that shows the chosen option and opens the list of options.
pub(crate) fn dropdown(spec: Dropdown, on_choose: Choose) -> impl IntoElement {
    let Dropdown {
        id,
        name,
        options,
        selected,
        width,
    } = spec;
    let current = options.get(selected).cloned().unwrap_or_default();
    Button::new(id)
        .outline()
        .w(px(width))
        .h(px(CONTROL_HEIGHT))
        .rounded(px(RADIUS_CONTROL))
        .dropdown_caret(true)
        .accessibility_label(format!("{name}: {current}"))
        .child(div().flex_1().text_size(px(TYPE_BODY_SIZE)).child(current))
        .dropdown_menu(move |mut menu, _, _| {
            for (ix, option) in options.iter().enumerate() {
                let choose = on_choose.clone();
                menu = menu.item(
                    PopupMenuItem::new(option.clone())
                        .checked(ix == selected)
                        .on_click(move |_, window, cx| choose(ix, window, cx)),
                );
            }
            menu
        })
}
