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
        output_model::{OutputTreeRow, RUN_REASON_LINE_HEIGHT, RunOutcome, RunOutputFileKind},
        output_time::display_started_at,
        panel_placeholder,
    },
    tokens::{
        ICON_SMALL, ROW_HEIGHT, SPACE_1, SPACE_2, SPACE_3, SPACE_4, TYPE_DENSE_SIZE,
        TYPE_LABEL_SIZE,
    },
};

/// How far a run's files and its Logs row sit in from the run.
const FILE_INDENT: f32 = ICON_SMALL + SPACE_3;

/// Content of a run row: one 24 px line with the chevron, name, outcome and start time, and a
/// second line for the reason when there is one.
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
        .child(
            h_flex()
                .w_full()
                .h(px(ROW_HEIGHT))
                .min_w_0()
                .items_center()
                .gap(px(SPACE_2))
                .child(run_chevron(*file_count, *expanded, theme))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(TYPE_DENSE_SIZE))
                        .text_color(theme.foreground)
                        .child(mission_name.clone()),
                )
                .child(render_outcome_tag(*outcome, theme))
                .child(
                    div()
                        .flex_none()
                        .font_family(theme.mono_font_family.clone())
                        .text_size(px(TYPE_LABEL_SIZE))
                        .text_color(theme.muted_foreground)
                        .child(display_started_at(started_at)),
                ),
        )
        .when_some(reason.clone(), |this, detail| {
            this.child(
                div()
                    .h(px(RUN_REASON_LINE_HEIGHT))
                    .pl(px(ICON_SMALL + SPACE_2))
                    .truncate()
                    .text_size(px(TYPE_LABEL_SIZE))
                    .text_color(outcome_color)
                    .child(detail),
            )
        })
}

/// The disclosure arrow of a run. A run with no files has an empty space instead.
fn run_chevron(file_count: usize, expanded: bool, theme: &Theme) -> impl IntoElement {
    if file_count == 0 {
        return div().w(px(ICON_SMALL)).flex_shrink_0().into_any_element();
    }
    let icon = if expanded {
        LucideIcon::ChevronDown
    } else {
        LucideIcon::ChevronRight
    };
    Icon::new(icon)
        .with_size(px(ICON_SMALL))
        .text_color(theme.muted_foreground)
        .into_any_element()
}

/// Content of a run's Logs row: the disclosure arrow and the count of log files.
pub(crate) fn render_logs_row_content(
    count: usize,
    expanded: bool,
    theme: &Theme,
) -> impl IntoElement {
    let icon = if expanded {
        LucideIcon::ChevronDown
    } else {
        LucideIcon::ChevronRight
    };
    h_flex()
        .w_full()
        .min_w_0()
        .items_center()
        .gap(px(SPACE_2))
        .pl(px(FILE_INDENT))
        .child(
            Icon::new(icon)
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
                .child(format!("Logs ({count})")),
        )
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
    // A log file sits one step further in, under its Logs row.
    let indent = if kind == RunOutputFileKind::Log {
        FILE_INDENT + ICON_SMALL
    } else {
        FILE_INDENT
    };
    h_flex()
        .w_full()
        .min_w_0()
        .pl(px(indent))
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
