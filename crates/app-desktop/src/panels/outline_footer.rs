//! The theme switch at the bottom of the sidebar.

use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement, Styled, TestSupportExt as _,
    component::ActiveTheme as _, div, px,
};
use ui::{
    icons::Glyph,
    kit::{Segment, segmented},
};

use crate::shell::MainWindow;
use crate::ui_settings::ThemeChoice;

fn glyph(choice: ThemeChoice) -> Glyph {
    match choice {
        ThemeChoice::System => Glyph::Monitor,
        ThemeChoice::Light => Glyph::Sun,
        ThemeChoice::Dark => Glyph::Moon,
    }
}

/// System, Light or Dark, with the saved choice selected.
pub(crate) fn theme_switch(view: &MainWindow, cx: &Context<MainWindow>) -> impl IntoElement {
    let chosen = view.resource_book.theme;
    let selected = ThemeChoice::ALL
        .iter()
        .position(|choice| *choice == chosen)
        .unwrap_or(0);
    let segments = ThemeChoice::ALL
        .iter()
        .map(|choice| Segment::new(choice.label()).icon(glyph(*choice)))
        .collect();
    let shell = cx.entity().downgrade();
    let control = segmented(
        "outline-theme",
        segments,
        selected,
        move |ix, _, cx| {
            let choice = ThemeChoice::ALL[ix.min(ThemeChoice::ALL.len() - 1)];
            let _ = shell.update(cx, |this, cx| this.set_theme_choice(choice, cx));
        },
        cx,
    );
    div()
        .id("outline-theme-row")
        .test_support()
        .flex()
        .flex_none()
        .px(px(10.0))
        .pt(px(8.0))
        .pb(px(10.0))
        .border_t_1()
        .border_color(cx.theme().border)
        .child(control)
}
