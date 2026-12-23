//! The line above the script text. It shows the pane's message, and while a choice is pending
//! the controls for it: keep or use the file text when the file changed on disk, and the
//! "Show changes" or "Hide changes" toggle. With nothing to say and nothing pending, there is
//! no line at all. With no mission open the pane shows only the ways to get one.

use gpui_kit::{
    AnyElement, App, Context, IntoElement, ParentElement, Styled,
    assets::IconName as LucideIcon,
    component::{ActiveTheme as _, Disableable as _, Sizable as _, button::Button, h_flex},
    div,
};
use ui::components::{PlaceholderAction, panel_placeholder_with_actions};

use super::{PaneState, ScriptPane};
use crate::actions::{NewMission, OpenMission};

impl ScriptPane {
    /// The line above the text, or `None` when it has nothing to show.
    pub(crate) fn render_message_line(
        &self,
        message: String,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let unsync = self.state == PaneState::Unsynchronized;
        let showing = self.diff_open();
        if message.is_empty() && !unsync && !showing {
            return None;
        }
        let muted = cx.theme().muted_foreground;
        let mut row = h_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .px_2()
            .items_center()
            .flex_wrap()
            .child(div().min_w_0().text_sm().text_color(muted).child(message));
        if unsync {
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
        if unsync || showing {
            row = row.child(
                Button::new("script-show-changes")
                    .small()
                    .label(if showing {
                        "Hide changes"
                    } else {
                        "Show changes"
                    })
                    .disabled(!self.can_show_diff())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.toggle_diff(window, cx);
                    })),
            );
        }
        Some(row.into_any_element())
    }
}

/// What the mission's script tab shows with no mission open: the two ways to get one.
pub(super) fn render_no_mission(cx: &App) -> AnyElement {
    let open = PlaceholderAction::new("empty-open-mission", "Open mission", |window, cx| {
        window.dispatch_action(Box::new(OpenMission), cx);
    });
    let new = PlaceholderAction::new("empty-new-mission", "New mission", |window, cx| {
        window.dispatch_action(Box::new(NewMission), cx);
    });
    panel_placeholder_with_actions(
        LucideIcon::FileText,
        "No mission is open",
        "Open a mission, or start a new one.",
        vec![open, new],
        cx,
    )
    .into_any_element()
}
