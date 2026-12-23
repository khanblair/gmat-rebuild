//! Buttons above the script text: the keep or use-file choices while the file and the
//! editor are unsynchronized, and the "Show changes" toggle.

use gpui_kit::{
    AnyElement, Context, IntoElement, ParentElement, Styled,
    component::{Disableable as _, Sizable as _, button::Button, h_flex},
};

use super::{PaneState, ScriptPane};

impl ScriptPane {
    pub(crate) fn render_actions(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut row = h_flex().gap_2().px_2();
        if self.state == PaneState::Unsynchronized {
            row = row
                .child(
                    Button::new("script-keep-editor")
                        .small()
                        .label("Keep editor text")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.keep_editor_text(window, cx);
                        })),
                )
                .child(
                    Button::new("script-use-file")
                        .small()
                        .label("Use file text")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.use_file_text(window, cx);
                        })),
                );
        }
        row.child(
            Button::new("script-show-changes")
                .small()
                .label(if self.diff_open() {
                    "Hide changes"
                } else {
                    "Show changes"
                })
                .disabled(!self.can_show_diff())
                .on_click(cx.listener(|this, _, window, cx| {
                    this.toggle_diff(window, cx);
                })),
        )
        .into_any_element()
    }
}
