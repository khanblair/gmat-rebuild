//! Pure rendering helpers for `OutputTree` rows and feedback states.

use gpui_kit::{
    App, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement as _, Styled,
    TestSupportExt as _,
    assets::IconName as LucideIcon,
    component::{Icon, Sizable as _, Theme, h_flex, skeleton::Skeleton, spinner::Spinner, v_flex},
    div,
    prelude::FluentBuilder as _,
    px,
};

use crate::{
    components::{
        output_model::{OutputTreeRow, RunOutcome, RunOutputFileKind},
        panel_placeholder,
    },
    tokens::{
        ICON_SMALL, ROW_HEIGHT, SPACE_1, SPACE_2, SPACE_3, SPACE_4, TYPE_DENSE_SIZE,
        TYPE_LABEL_SIZE,
    },
};

pub(crate) fn render_run_row_content(row: &OutputTreeRow, theme: &Theme) -> impl IntoElement {
    let OutputTreeRow::Run {
        mission_name,
        started_at,
        outcome,
        reason,
        file_count,
        expanded,
        ..
    } = row
    else {
        return v_flex();
    };
    let outcome_color = outcome.color(theme);

    v_flex()
        .w_full()
        .min_w_0()
        .justify_center()
        .gap(px(SPACE_1))
        .child(render_run_header(
            mission_name,
            *outcome,
            *file_count,
            *expanded,
            theme,
        ))
        .child(
            div()
                .pl(px(ICON_SMALL + SPACE_2))
                .truncate()
                .font_family(theme.mono_font_family.clone())
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child(started_at.clone()),
        )
        .when_some(reason.clone(), |this, detail| {
            this.child(
                div()
                    .pl(px(ICON_SMALL + SPACE_2))
                    .truncate()
                    .text_size(px(TYPE_LABEL_SIZE))
                    .text_color(outcome_color)
                    .child(detail),
            )
        })
}

fn render_run_header(
    mission_name: &str,
    outcome: RunOutcome,
    file_count: usize,
    expanded: bool,
    theme: &Theme,
) -> impl IntoElement {
    let chevron = if file_count == 0 {
        div().w(px(ICON_SMALL)).flex_shrink_0().into_any_element()
    } else {
        let icon = if expanded {
            LucideIcon::ChevronDown
        } else {
            LucideIcon::ChevronRight
        };
        Icon::new(icon)
            .with_size(px(ICON_SMALL))
            .text_color(theme.muted_foreground)
            .into_any_element()
    };

    h_flex()
        .w_full()
        .min_w_0()
        .items_center()
        .gap(px(SPACE_2))
        .child(chevron)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(theme.foreground)
                .child(mission_name.to_owned()),
        )
        .child(render_outcome_tag(outcome, theme))
}

fn render_outcome_tag(outcome: RunOutcome, theme: &Theme) -> impl IntoElement {
    let color = outcome.color(theme);
    h_flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(SPACE_1))
        .child(
            Icon::new(outcome.icon())
                .with_size(px(ICON_SMALL))
                .text_color(color),
        )
        .child(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(color)
                .child(outcome.label()),
        )
}

pub(crate) fn render_file_row_content(
    name: String,
    kind: RunOutputFileKind,
    theme: &Theme,
) -> impl IntoElement {
    h_flex()
        .w_full()
        .min_w_0()
        .pl(px(ICON_SMALL + SPACE_3))
        .items_center()
        .gap(px(SPACE_2))
        .child(
            Icon::new(kind.icon())
                .with_size(px(ICON_SMALL))
                .text_color(theme.muted_foreground),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(theme.foreground)
                .child(name),
        )
}

pub(crate) fn render_empty_state(cx: &App) -> impl IntoElement {
    div()
        .id("output-tree-empty")
        .test_support()
        .aria_label("No runs yet")
        .size_full()
        .child(panel_placeholder(
            LucideIcon::FileText,
            "No runs yet",
            "Completed runs, reports, and saved plots will appear here.",
            cx,
        ))
}

pub(crate) fn render_loading_state(theme: &Theme) -> impl IntoElement {
    v_flex()
        .id("output-tree-loading")
        .test_support()
        .aria_label("Loading runs")
        .size_full()
        .p(px(SPACE_4))
        .gap(px(SPACE_3))
        .child(
            h_flex()
                .items_center()
                .gap(px(SPACE_2))
                .child(Spinner::new().xsmall().color(theme.muted_foreground))
                .child(
                    div()
                        .text_size(px(TYPE_DENSE_SIZE))
                        .text_color(theme.muted_foreground)
                        .child("Loading runs"),
                ),
        )
        .child(Skeleton::new().h(px(ROW_HEIGHT)))
        .child(Skeleton::new().secondary().h(px(ROW_HEIGHT)))
}

pub(crate) fn render_error_state(message: String, theme: &Theme) -> impl IntoElement {
    v_flex()
        .id("output-tree-error")
        .test_support()
        .aria_label(format!("Could not load runs: {message}"))
        .size_full()
        .p(px(SPACE_4))
        .gap(px(SPACE_2))
        .child(
            h_flex()
                .items_center()
                .gap(px(SPACE_2))
                .child(
                    Icon::new(LucideIcon::CircleAlert)
                        .with_size(px(ICON_SMALL))
                        .text_color(theme.danger),
                )
                .child(
                    div()
                        .text_size(px(TYPE_DENSE_SIZE))
                        .text_color(theme.danger)
                        .child("Could not load runs"),
                ),
        )
        .child(
            div()
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(theme.muted_foreground)
                .child(message),
        )
}
