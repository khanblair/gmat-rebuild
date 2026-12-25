//! The report viewer's fixed parts: the bar with the file's name, the loading lines and the
//! notice for a report that cannot show.

use gpui_kit::{
    FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    assets::IconName as LucideIcon,
    component::{Icon, Sizable as _, Theme, h_flex, skeleton::Skeleton, spinner::Spinner, v_flex},
    div, px,
};

use crate::tokens::{ICON_SMALL, ROW_HEIGHT, SPACE_2, SPACE_3, SPACE_4, TYPE_DENSE_SIZE};

const META_BAR_PX: f32 = 40.0;

pub(super) struct StatusNotice<'a> {
    pub(super) id: &'static str,
    pub(super) icon: LucideIcon,
    pub(super) title: &'a str,
    pub(super) detail: String,
    pub(super) icon_color: Hsla,
}

pub(super) fn render_loading(name: Option<&str>, theme: &Theme) -> impl IntoElement {
    let label = match name {
        Some(name) => format!("Loading {name}"),
        None => "Loading report".to_owned(),
    };
    v_flex()
        .id("report-viewer-loading")
        .test_support()
        .aria_label(label.clone())
        .size_full()
        .p(px(SPACE_4))
        .gap(px(SPACE_3))
        .bg(theme.background)
        .child(
            h_flex()
                .items_center()
                .gap(px(SPACE_2))
                .child(Spinner::new().xsmall().color(theme.muted_foreground))
                .child(
                    div()
                        .text_size(px(TYPE_DENSE_SIZE))
                        .text_color(theme.muted_foreground)
                        .child(label),
                ),
        )
        .child(Skeleton::new().h(px(ROW_HEIGHT)))
        .child(Skeleton::new().secondary().h(px(ROW_HEIGHT)))
        .child(Skeleton::new().h(px(ROW_HEIGHT)))
}

pub(super) fn render_meta_bar(title: &str, detail: &str, theme: &Theme) -> impl IntoElement {
    h_flex()
        .w_full()
        .h(px(META_BAR_PX))
        .flex_shrink_0()
        .items_center()
        .gap(px(10.0))
        .px(px(14.0))
        .border_b_1()
        .border_color(theme.border)
        .text_size(px(13.0))
        .child(
            div()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.foreground)
                .child(title.to_owned()),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_color(theme.muted_foreground)
                .child(detail.to_owned()),
        )
}

pub(super) fn render_status_notice(notice: StatusNotice<'_>, theme: &Theme) -> impl IntoElement {
    v_flex()
        .id(notice.id)
        .test_support()
        .aria_label(notice.title.to_owned())
        .size_full()
        .p(px(SPACE_4))
        .gap(px(SPACE_2))
        .bg(theme.background)
        .child(
            h_flex()
                .items_center()
                .gap(px(SPACE_2))
                .child(
                    Icon::new(notice.icon)
                        .with_size(px(ICON_SMALL))
                        .text_color(notice.icon_color),
                )
                .child(
                    div()
                        .text_size(px(TYPE_DENSE_SIZE))
                        .text_color(theme.foreground)
                        .child(notice.title.to_owned()),
                ),
        )
        .child(
            div()
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(theme.muted_foreground)
                .child(notice.detail),
        )
}
