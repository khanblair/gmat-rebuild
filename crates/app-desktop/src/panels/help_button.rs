//! The Help button shown in a panel header. It opens the GMAT help page that fits the panel.

use gpui_kit::{
    AnyElement, Context, IntoElement,
    component::{
        Sizable as _,
        button::{Button, ButtonVariants as _},
    },
};

use crate::shell::MainWindow;

/// A small Help button with a stable id. A click opens `page` in the help overlay.
pub(crate) fn help_button(
    id: &'static str,
    page: &'static str,
    cx: &Context<MainWindow>,
) -> AnyElement {
    Button::new(id)
        .xsmall()
        .ghost()
        .label("Open help")
        .accessibility_label("Open the help page for this panel")
        .tab_stop(true)
        .on_click(cx.listener(move |this, _, window, cx| this.open_help_page(page, window, cx)))
        .into_any_element()
}
