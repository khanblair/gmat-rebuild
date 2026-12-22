//! Render helpers for the script editor: header, toolbar, find and go-to bars,
//! completion list, problem list and status line. Colors come from the theme.

use gpui_kit::{
    Context, FontWeight, IntoElement, ParentElement, Styled,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Disableable as _, Icon, Sizable as _, button::Button, h_flex,
        input::Input, v_flex,
    },
    div, px,
};

use super::{OpenBar, ScriptBarControl, ScriptCommand, ScriptEditor};
use crate::{
    components::script_editor_model::{DiagnosticSeverity, ScriptSyncState},
    tokens::{ICON_SMALL, SPACE_1, SPACE_2, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE, TYPE_TITLE_SIZE},
};

pub(super) fn column_root(_cx: &mut Context<ScriptEditor>) -> gpui_kit::Div {
    v_flex().size_full().min_h_0().gap(px(SPACE_1))
}

fn sync_icon(sync: ScriptSyncState) -> LucideIcon {
    match sync {
        ScriptSyncState::Synchronized => LucideIcon::CircleCheck,
        ScriptSyncState::ReadOnly => LucideIcon::Info,
        ScriptSyncState::GuiModified
        | ScriptSyncState::ScriptModified
        | ScriptSyncState::Unsynchronized => LucideIcon::TriangleAlert,
    }
}

pub(super) fn render_sync_header(
    this: &ScriptEditor,
    cx: &mut Context<ScriptEditor>,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    let sync = this.sync_state();
    let color = match sync {
        ScriptSyncState::Synchronized => theme.success,
        ScriptSyncState::ReadOnly => theme.muted_foreground,
        _ => theme.warning,
    };
    h_flex()
        .w_full()
        .min_w_0()
        .gap(px(SPACE_2))
        .items_center()
        .child(
            Icon::new(sync_icon(sync))
                .with_size(px(ICON_SMALL))
                .text_color(color),
        )
        .child(
            div()
                .text_size(px(TYPE_TITLE_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.foreground)
                .child(sync.label()),
        )
        .child(
            div()
                .min_w_0()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child(sync.detail()),
        )
}

pub(super) fn render_toolbar(
    this: &ScriptEditor,
    cx: &mut Context<ScriptEditor>,
) -> impl IntoElement {
    let read_only = this.is_read_only();
    let mut row = h_flex().w_full().min_w_0().gap(px(SPACE_1)).flex_wrap();
    for (command, handle) in &this.command_focus {
        let command = *command;
        let edits_text = matches!(
            command,
            ScriptCommand::Comment | ScriptCommand::Indent | ScriptCommand::Outdent
        );
        let label = format!("{} ({})", command.label(), command.shortcut());
        row = row.child(
            Button::new(command.id())
                .xsmall()
                .outline()
                .label(label)
                .track_focus(handle)
                .tab_stop(true)
                .disabled(edits_text && read_only)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.run_command(command, window, cx);
                })),
        );
    }
    row
}

pub(super) fn render_bar(
    this: &ScriptEditor,
    bar: OpenBar,
    cx: &mut Context<ScriptEditor>,
) -> impl IntoElement {
    match bar {
        OpenBar::Find => h_flex()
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
    let mut list = v_flex().w_full().gap(px(SPACE_1)).child(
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

pub(super) fn render_diagnostics(
    this: &ScriptEditor,
    cx: &mut Context<ScriptEditor>,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    let mut list = v_flex().w_full().gap(px(SPACE_1)).child(
        div()
            .text_size(px(TYPE_LABEL_SIZE))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.muted_foreground)
            .child("Problems"),
    );
    for (index, item) in this.diagnostics.items().iter().enumerate() {
        let icon = match item.severity {
            DiagnosticSeverity::Error => LucideIcon::CircleX,
            DiagnosticSeverity::Warning => LucideIcon::TriangleAlert,
            DiagnosticSeverity::Info => LucideIcon::Info,
        };
        let text = format!(
            "{}: line {}: {}",
            item.severity.label(),
            item.line,
            item.message
        );
        let mut row = Button::new(("script-editor-problem", index))
            .xsmall()
            .outline()
            .icon(icon)
            .label(text)
            .tab_stop(true)
            .on_click(cx.listener(move |this, _, _, cx| this.go_to_diagnostic(index, cx)));
        if let Some(handle) = this.diagnostic_focus.get(index) {
            row = row.track_focus(handle);
        }
        list = list.child(row);
    }
    list
}

pub(super) fn render_status(
    this: &ScriptEditor,
    cx: &mut Context<ScriptEditor>,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    div()
        .w_full()
        .min_w_0()
        .py(px(SPACE_2))
        .text_size(px(TYPE_DENSE_SIZE))
        .text_color(theme.muted_foreground)
        .child(this.status().clone())
}
