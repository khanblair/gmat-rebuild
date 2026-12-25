//! The bar above the script text: whether the text matches the file, the number of lines, a
//! link to the load error and Save.

use gpui_kit::{
    Context, Hsla, InteractiveElement as _, IntoElement, ParentElement, Styled,
    TestSupportExt as _,
    component::{
        ActiveTheme as _, Disableable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
    },
    div, px,
};
use ui::{
    components::ScriptSyncState,
    icons::Glyph,
    kit::{dot, text_button},
};

use super::{SaveIntent, ScriptPane, ScriptPaneEvent};

/// Height of the bar above the script text.
const BAR_HEIGHT: f32 = 36.0;

fn sync_color(state: ScriptSyncState, cx: &Context<ScriptPane>) -> Hsla {
    let theme = cx.theme();
    match state {
        ScriptSyncState::Synchronized => theme.success,
        ScriptSyncState::ReadOnly => theme.muted_foreground,
        _ => theme.warning,
    }
}

/// The bar's link to the first load error: it moves the editor to that line.
fn load_error_button(line: usize, danger: Hsla, cx: &mut Context<ScriptPane>) -> Button {
    let label = format!("Load error on line {line}");
    text_button("script-load-error", "".into(), 12.0, 24.0)
        .ghost()
        .accessibility_label(label.clone())
        .child(
            h_flex()
                .gap(px(6.0))
                .items_center()
                .text_color(danger)
                .text_size(px(12.0))
                .child(Glyph::Err.icon(13.0))
                .child(label),
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.editor
                .update(cx, |editor, cx| editor.go_to_first_error(cx));
        }))
}

impl ScriptPane {
    pub(crate) fn render_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let editor = self.editor.read(cx);
        let state = editor.sync_state();
        let lines = editor.line_count(cx);
        let error_line = editor.first_error_line();
        let can_save = self.is_dirty(cx) && !self.is_saving();
        let color = sync_color(state, cx);
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let danger = theme.danger;
        let border = theme.border;
        let lines = if lines == 1 {
            "1 line".to_owned()
        } else {
            format!("{lines} lines")
        };
        let error = error_line.map(|line| load_error_button(line, danger, cx));
        let save = text_button("script-save", "Save".into(), 12.0, 24.0)
            .disabled(!can_save)
            .on_click(cx.listener(|_, _, _, cx| {
                cx.emit(ScriptPaneEvent::SaveRequested(SaveIntent::Save));
            }));
        h_flex()
            .id("script-bar")
            .test_support()
            .flex_none()
            .w_full()
            .min_w_0()
            .h(px(BAR_HEIGHT))
            .items_center()
            .gap(px(8.0))
            .pl(px(12.0))
            .pr(px(10.0))
            .border_b_1()
            .border_color(border)
            .text_size(px(12.0))
            .child(dot(color, 7.0))
            .child(
                div()
                    .id("script-sync-text")
                    .test_support()
                    .whitespace_nowrap()
                    .text_color(color)
                    .child(state.label()),
            )
            .child(div().min_w_0().truncate().text_color(muted).child(lines))
            .child(div().flex_1())
            .children(error)
            .child(save)
    }
}
