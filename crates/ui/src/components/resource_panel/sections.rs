//! Section headings of a designed resource page. A heading is a button: a click, Enter or Space
//! collapses or expands its fields. The error count stays on the heading when the section is
//! collapsed.

use gpui_kit::{
    AnyElement, Context, ElementId, FocusHandle, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Role, StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    assets::IconName as LucideIcon,
    component::{Icon, Sizable as _, Theme, h_flex},
    div, px,
};

use super::ResourcePanel;
use crate::{
    components::field_row::GROUP_ROW_PX,
    tokens::{ICON_SMALL, SPACE_1, SPACE_2, TYPE_LABEL_SIZE},
};

/// Chevron and title of a section heading.
fn section_label(chevron: LucideIcon, title: String, theme: &Theme) -> impl IntoElement + use<> {
    h_flex()
        .min_w_0()
        .items_center()
        .gap(px(SPACE_1))
        .child(
            Icon::new(chevron)
                .with_size(px(ICON_SMALL))
                .text_color(theme.muted_foreground),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(11.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.muted_foreground)
                .child(title.to_uppercase()),
        )
}

impl ResourcePanel {
    /// Focus handle of a section heading. None until the heading has been built.
    #[must_use]
    pub fn section_focus(&self, section: usize) -> Option<FocusHandle> {
        self.section_focus.get(&section).cloned()
    }

    /// Heading row of one section: chevron, title, and the number of engine errors in it.
    pub(super) fn render_section(
        &mut self,
        section: usize,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let title = self.form.section_title(section).unwrap_or_default();
        let errors = self.form.section_error_count(section);
        let expanded = self.form.section_expanded(section);
        let focus = self
            .section_focus
            .entry(section)
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone();

        let chevron = if expanded {
            LucideIcon::ChevronDown
        } else {
            LucideIcon::ChevronRight
        };
        let state = if expanded { "expanded" } else { "collapsed" };
        let noun = if errors == 1 { "error" } else { "errors" };
        let aria = if errors > 0 {
            format!("{title}, {state}, {errors} {noun}")
        } else {
            format!("{title}, {state}")
        };
        let error_text = (errors > 0).then(|| {
            div()
                .flex_shrink_0()
                .text_size(px(TYPE_LABEL_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.danger)
                .child(format!("{errors} {noun}"))
        });

        h_flex()
            .id(ElementId::Name(
                format!("resource-section-{section}").into(),
            ))
            .test_support()
            .role(Role::Button)
            .aria_label(aria)
            .w_full()
            .min_w_0()
            .h(px(GROUP_ROW_PX))
            .justify_between()
            .items_end()
            .pb(px(SPACE_2))
            .gap(px(SPACE_1))
            .cursor_pointer()
            .hover(|style| style.bg(theme.list_hover))
            .track_focus(&focus)
            .tab_stop(true)
            .focus_visible(|style| style.border_2().border_color(theme.ring))
            // One handler for pointer and keyboard: the focused heading also gets a click for
            // Enter and Space, so a separate key handler would toggle twice.
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_section(section, cx)))
            .child(section_label(chevron, title, theme))
            .children(error_text)
            .into_any_element()
    }

    /// Expands or collapses one section and redraws the list.
    pub(super) fn toggle_section(&mut self, section: usize, cx: &mut Context<Self>) {
        self.form.toggle_section(section);
        cx.notify();
    }
}
