//! The loading and load-failure views of the resource panel. While a resource is read the page
//! shows a spinner; when the read fails it shows the engine's message. Neither view shows fields.

use gpui_kit::{
    AnyElement, Context, ElementId, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{Icon, Sizable as _, Theme, h_flex, spinner::Spinner, v_flex},
    div, px,
};

use super::ResourcePanel;
use crate::{
    components::resource_form_model::ResourceForm,
    tokens::{ICON_SMALL, SPACE_1, SPACE_2, SPACE_4, TYPE_BODY_SIZE},
};

impl ResourcePanel {
    /// Shows a failed read in place of the fields. The resource's name and type stay in the
    /// header, and the fields of the page before are dropped. `notes` are messages of field
    /// writes that failed earlier; they are listed under the read error.
    pub fn set_load_error(
        &mut self,
        message: String,
        notes: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let resource = self.form.resource().to_owned();
        let type_name = self.form.type_name().to_owned();
        self.set_form(
            ResourceForm::ready(resource, type_name, Vec::new()),
            window,
            cx,
        );
        self.load_error = Some(message);
        self.load_notes = notes;
        cx.notify();
    }

    /// The message of the last failed read, or `None` when the page has no load error.
    #[must_use]
    pub fn load_error(&self) -> Option<&str> {
        self.load_error.as_deref()
    }

    /// The page while the fields are read: a spinner and the resource's name.
    pub(super) fn render_loading(&self, theme: &Theme) -> AnyElement {
        let text = format!("Loading {}", self.form.resource());
        h_flex()
            .w_full()
            .p(px(SPACE_4))
            .gap(px(SPACE_2))
            .items_center()
            .text_size(px(TYPE_BODY_SIZE))
            .text_color(theme.muted_foreground)
            .child(Spinner::new().xsmall())
            .child(text)
            .into_any_element()
    }

    /// The page after a failed read: a danger icon and the engine's message, in words, then the
    /// messages of field writes that failed before the read.
    pub(super) fn render_load_error(&self, message: &str, theme: &Theme) -> AnyElement {
        let error_row = h_flex()
            .id("resource-load-error")
            .test_support()
            .role(Role::Alert)
            .aria_label(message.to_owned())
            .w_full()
            .min_w_0()
            .items_start()
            .gap(px(SPACE_2))
            .child(
                div().pt(px(SPACE_1)).flex_shrink_0().child(
                    Icon::new(LucideIcon::CircleX)
                        .with_size(px(ICON_SMALL))
                        .text_color(theme.danger),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_normal()
                    .text_size(px(TYPE_BODY_SIZE))
                    .text_color(theme.foreground)
                    .child(message.to_owned()),
            );
        let notes = self.load_notes.iter().enumerate().map(|(position, note)| {
            div()
                .id(ElementId::Name(
                    format!("resource-load-note-{position}").into(),
                ))
                .test_support()
                .aria_label(note.clone())
                .w_full()
                .min_w_0()
                .whitespace_normal()
                .text_size(px(TYPE_BODY_SIZE))
                .text_color(theme.foreground)
                .child(note.clone())
        });
        v_flex()
            .w_full()
            .min_w_0()
            .gap(px(SPACE_2))
            .p(px(SPACE_4))
            .child(error_row)
            .children(notes)
            .into_any_element()
    }
}
