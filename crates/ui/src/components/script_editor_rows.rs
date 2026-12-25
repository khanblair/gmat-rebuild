//! Render helpers for the script editor: header, toolbar, find and go-to bars,
//! completion list, problem list and status line. Colors come from the theme.

use gpui_kit::{
    Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement, Styled,
    component::{ActiveTheme as _, Sizable as _, button::Button, h_flex, input::Input, v_flex},
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::{OpenBar, ScriptBarControl, ScriptEditor};
use crate::tokens::{SPACE_1, SPACE_2, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE};

pub(super) fn column_root(_cx: &mut Context<ScriptEditor>) -> gpui_kit::Div {
    v_flex().size_full().min_h_0().gap(px(SPACE_1))
}

pub(super) fn render_bar(
    this: &ScriptEditor,
    bar: OpenBar,
    cx: &mut Context<ScriptEditor>,
) -> impl IntoElement {
    match bar {
        OpenBar::Find => h_flex()
            .px(px(SPACE_2))
            .pt(px(SPACE_1))
            .w_full()
            .min_w_0()
            .gap(px(SPACE_2))
            .flex_wrap()
            .child(div().w(px(220.0)).child(Input::new(&this.find_input)))
            .child(div().w(px(220.0)).child(Input::new(&this.replace_input)))
            .child(bar_button(
                Button::new("script-editor-find-next")
                    .xsmall()
                    .outline()
                    .label("Next")
                    .on_click(cx.listener(|this, _, _, cx| this.find_next(cx))),
                this,
                ScriptBarControl::FindNext,
            ))
            .child(bar_button(
                Button::new("script-editor-replace")
                    .xsmall()
                    .outline()
                    .label("Replace")
                    .on_click(cx.listener(|this, _, window, cx| this.replace_current(window, cx))),
                this,
                ScriptBarControl::Replace,
            ))
            .child(bar_button(
                Button::new("script-editor-replace-all")
                    .xsmall()
                    .outline()
                    .label("Replace all")
                    .on_click(
                        cx.listener(|this, _, window, cx| this.replace_everywhere(window, cx)),
                    ),
                this,
                ScriptBarControl::ReplaceAll,
            ))
            .child(close_button(this, cx)),
        OpenBar::GoTo => h_flex()
            .px(px(SPACE_2))
            .pt(px(SPACE_1))
            .w_full()
            .min_w_0()
            .gap(px(SPACE_2))
            .child(div().w(px(160.0)).child(Input::new(&this.goto_input)))
            .child(bar_button(
                Button::new("script-editor-goto-ok")
                    .xsmall()
                    .outline()
                    .label("Go")
                    .on_click(cx.listener(|this, _, _, cx| this.go_to_line_from_input(cx))),
                this,
                ScriptBarControl::GoTo,
            ))
            .child(close_button(this, cx)),
    }
}

/// Makes a bar control a Tab stop that tests and the keyboard can focus by name.
fn bar_button(button: Button, this: &ScriptEditor, control: ScriptBarControl) -> Button {
    match this.bar_focus(control) {
        Some(handle) => button.track_focus(handle).tab_stop(true),
        None => button.tab_stop(true),
    }
}

fn close_button(this: &ScriptEditor, cx: &mut Context<ScriptEditor>) -> impl IntoElement {
    bar_button(
        Button::new("script-editor-bar-close")
            .xsmall()
            .outline()
            .label("Close")
            .on_click(cx.listener(|this, _, window, cx| this.close_bar(window, cx))),
        this,
        ScriptBarControl::Close,
    )
}

pub(super) fn render_completions(
    this: &ScriptEditor,
    cx: &mut Context<ScriptEditor>,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    let mut list = v_flex().w_full().gap(px(SPACE_1)).px(px(SPACE_2)).child(
        div()
            .text_size(px(TYPE_LABEL_SIZE))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.muted_foreground)
            .child("Names to complete"),
    );
    for (index, item) in this.completions.iter().enumerate() {
        let mut row = Button::new(("script-editor-completion", index))
            .xsmall()
            .outline()
            .label(item.clone())
            .tab_stop(true)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.accept_completion(index, window, cx);
            }));
        if let Some(handle) = this.completion_focus.get(index) {
            row = row.track_focus(handle);
        }
        list = list.child(row);
    }
    list
}

/// The status line below the text. It can take focus: Escape moves focus here.
pub(super) fn render_status(
    this: &ScriptEditor,
    cx: &mut Context<ScriptEditor>,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    let empty = this.status().is_empty();
    div()
        .w_full()
        .min_w_0()
        .px(px(SPACE_2))
        .when(!empty, |line| line.py(px(SPACE_2)))
        .when(empty, |line| line.h(px(SPACE_1)))
        .track_focus(this.status_focus())
        .tab_stop(true)
        .text_size(px(TYPE_DENSE_SIZE))
        .text_color(theme.muted_foreground)
        .child(this.status().clone())
}
