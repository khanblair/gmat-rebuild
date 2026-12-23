//! Header and footer of the resource page. The header shows the resource and its type, a state
//! word when the page is modified, invalid or loading, and a "more" menu with Show script. The
//! footer holds Apply and Revert, and it is drawn only while the form has a change.

use gpui_kit::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled,
    assets::IconName as LucideIcon,
    component::{
        Disableable as _, Sizable as _, Theme,
        button::{Button, ButtonVariants as _},
        h_flex,
        menu::{DropdownMenu as _, PopupMenuItem},
    },
    div, px,
};

use super::ResourcePanel;
use crate::{
    components::resource_form_model::FormStatus,
    tokens::{SPACE_2, SPACE_3, SPACE_4, TYPE_LABEL_SIZE, TYPE_TITLE_SIZE},
};

impl ResourcePanel {
    /// Resource name and type, the state word when there is one, and the "more" menu.
    pub(super) fn render_header(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let title = if self.form.resource().is_empty() {
            "No resource".to_owned()
        } else {
            format!("{} ({})", self.form.resource(), self.form.type_name())
        };
        h_flex()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(SPACE_3))
            .px(px(SPACE_4))
            .py(px(SPACE_3))
            .bg(theme.muted)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(TYPE_TITLE_SIZE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.foreground)
                    .child(title),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(SPACE_2))
                    .children(self.state_word(theme))
                    .child(self.more_button(cx)),
            )
    }

    /// "Modified", "Invalid" or "Loading" in its color. None when the page is clean.
    fn state_word(&self, theme: &Theme) -> Option<AnyElement> {
        let status = self.form.status();
        let color = match status {
            FormStatus::Invalid => theme.danger,
            FormStatus::Modified => theme.warning,
            FormStatus::Loading => theme.muted_foreground,
            FormStatus::Clean => return None,
        };
        Some(
            div()
                .flex_shrink_0()
                .text_size(px(TYPE_LABEL_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(color)
                .child(status.label())
                .into_any_element(),
        )
    }

    /// The icon button at the right of the header. Its menu holds Show script. It keeps the
    /// script focus handle, so Tab and F1 reach the same place as before.
    fn more_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let name = self.form.resource().to_owned();
        let weak = cx.entity().downgrade();
        Button::new("resource-more")
            .small()
            .ghost()
            .icon(LucideIcon::Ellipsis)
            .tooltip("More actions")
            .accessibility_label(format!("More actions for {name}"))
            .track_focus(&self.script_focus)
            .tab_stop(true)
            .disabled(self.form.is_loading())
            .dropdown_menu(move |menu, _, _| {
                let weak = weak.clone();
                menu.item(PopupMenuItem::new("Show script").on_click(move |_, _, cx| {
                    let _ = weak.update(cx, |this, cx| this.show_script(cx));
                }))
            })
    }

    /// Apply and Revert, in a footer that is drawn only while the form has a change. None otherwise.
    pub(super) fn render_footer(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let can_change = !self.form.is_loading() && self.form.modified_count() > 0;
        if !can_change {
            return None;
        }
        let name = self.form.resource().to_owned();
        let apply = Button::new("resource-apply")
            .small()
            .primary()
            .label("Apply")
            .accessibility_label(format!("Apply changes to {name}"))
            .track_focus(&self.apply_focus)
            .tab_stop(true)
            .on_click(cx.listener(|this, _, _, cx| this.apply(cx)));
        let revert = Button::new("resource-revert")
            .small()
            .outline()
            .label("Revert")
            .accessibility_label(format!("Revert changes to {name}"))
            .track_focus(&self.revert_focus)
            .tab_stop(true)
            .on_click(cx.listener(|this, _, window, cx| this.revert(window, cx)));

        Some(
            h_flex()
                .w_full()
                .min_w_0()
                .flex_shrink_0()
                .flex_wrap()
                .items_center()
                .gap(px(SPACE_2))
                .px(px(SPACE_4))
                .py(px(SPACE_2))
                .border_t_1()
                .border_color(theme.border)
                .child(apply)
                .child(revert)
                .into_any_element(),
        )
    }
}
