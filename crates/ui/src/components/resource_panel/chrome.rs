//! The head of the resource page: the resource's name, its type and the line that creates it,
//! a state word when the page is changed, invalid or loading, and Show script, Revert and Apply.

use gpui_kit::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    component::{
        Disableable as _, Theme,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div, px,
};

use super::{FORM_PAD, ResourcePanel};
use crate::{
    components::resource_form_model::FormStatus, components::safe_text::escape_str, kit::btn,
};

impl ResourcePanel {
    /// The name and type on the left, the state word and the three buttons on the right.
    pub(super) fn render_header(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        h_flex()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .px(px(FORM_PAD))
            .pt(px(18.0))
            .pb(px(12.0))
            .child(self.title_block(theme))
            .child(
                h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(8.0))
                    .children(self.state_word(theme))
                    .children(self.buttons(cx)),
            )
    }

    /// The remark about the last write, in words, under the header.
    pub(super) fn render_note(&self, theme: &Theme) -> Option<AnyElement> {
        let note = escape_str(self.note.as_deref()?);
        Some(
            div()
                .id("resource-write-note")
                .test_support()
                .aria_label(note.clone())
                .w_full()
                .min_w_0()
                .flex_shrink_0()
                .whitespace_normal()
                .px(px(FORM_PAD))
                .pb(px(8.0))
                .text_size(px(12.0))
                .text_color(theme.warning)
                .child(note)
                .into_any_element(),
        )
    }

    fn title_block(&self, theme: &Theme) -> impl IntoElement + use<> {
        let resource = self.form.resource();
        let title = if resource.is_empty() {
            "No resource".to_owned()
        } else {
            escape_str(resource)
        };
        let kind = escape_str(self.form.type_name());
        let detail = match self.created_line {
            Some(line) => format!("{kind}, created on line {line}"),
            None => kind,
        };
        v_flex()
            .id("resource-title")
            .test_support()
            .aria_label(format!("{title}, {detail}"))
            .min_w_0()
            .child(
                div()
                    .truncate()
                    .text_size(px(15.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.foreground)
                    .child(title),
            )
            .child(
                div()
                    .truncate()
                    .text_size(px(12.0))
                    .text_color(theme.muted_foreground)
                    .child(detail),
            )
    }

    /// "Applying", "Not applied", "Invalid" or "Loading" in its color. None when the page is
    /// clean and nothing is being written.
    fn state_word(&self, theme: &Theme) -> Option<AnyElement> {
        let (word, color) = match self.form.status() {
            _ if self.busy => ("Applying", theme.muted_foreground),
            // A refused value is still waiting to be applied.
            FormStatus::Invalid if self.form.modified_count() > 0 => {
                ("Not applied", theme.muted_foreground)
            }
            FormStatus::Invalid => ("Invalid", theme.danger),
            FormStatus::Modified => ("Not applied", theme.muted_foreground),
            FormStatus::Loading => ("Loading", theme.muted_foreground),
            FormStatus::Clean => return None,
        };
        Some(
            div()
                .flex_shrink_0()
                .text_size(px(12.0))
                .text_color(color)
                .child(word)
                .into_any_element(),
        )
    }

    /// Show script, Revert and Apply. Revert and Apply work only while the form has a change.
    fn buttons(&self, cx: &mut Context<Self>) -> [Button; 3] {
        let can_change = !self.busy && !self.form.is_loading() && self.form.modified_count() > 0;
        let name = escape_str(self.form.resource());
        let script = btn("resource-show-script", "Show script")
            .accessibility_label(format!("Show the script for {name}"))
            .track_focus(&self.script_focus)
            .tab_stop(true)
            .disabled(self.form.is_loading())
            .on_click(cx.listener(|this, _, _, cx| this.show_script(cx)));
        let revert = btn("resource-revert", "Revert")
            .accessibility_label(format!("Revert changes to {name}"))
            .track_focus(&self.revert_focus)
            .tab_stop(can_change)
            .disabled(!can_change)
            .on_click(cx.listener(|this, _, window, cx| this.revert(window, cx)));
        let apply = btn("resource-apply", "Apply")
            .primary()
            .accessibility_label(format!("Apply changes to {name}"))
            .track_focus(&self.apply_focus)
            .tab_stop(can_change)
            .disabled(!can_change)
            .on_click(cx.listener(|this, _, _, cx| this.apply(cx)));
        [script, revert, apply]
    }
}
