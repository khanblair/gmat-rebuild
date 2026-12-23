//! Draws the solver progress list shown above the Messages list.
//!
//! Every line carries its text as the accessible label, so the status and the
//! values are readable without color.

use gpui_kit::{
    AnyElement, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    assets::IconName as LucideIcon,
    component::{Icon, Sizable as _, Theme, h_flex, v_flex},
    div, px,
};
use ui::tokens::{ICON_SMALL, SPACE_1, SPACE_2, SPACE_3, SPACE_5, TYPE_DENSE_SIZE};

use super::model::{ProgressView, SolverStatusView, SolverView, summary_line};

/// Tallest the list may grow in the panel. Past this it scrolls.
const LIST_MAX_PX: f32 = 220.0;

/// The solver progress list for the current run.
pub(crate) fn render_progress(view: &ProgressView, theme: &Theme) -> impl IntoElement + use<> {
    let mut list = v_flex()
        .w_full()
        .min_w_0()
        .gap(px(SPACE_2))
        .child(text_line(
            ElementId::Name("solver-progress-summary".into()),
            summary_line(view),
            theme.muted_foreground,
        ));
    for (index, solver) in view.solvers.iter().enumerate() {
        list = list.child(render_solver(index, solver, theme));
    }
    v_flex()
        .id("solver-progress")
        .test_support()
        .w_full()
        .min_w_0()
        .max_h(px(LIST_MAX_PX))
        .overflow_y_scroll()
        .px(px(SPACE_3))
        .py(px(SPACE_2))
        .bg(theme.muted)
        .border_b_1()
        .border_color(theme.border)
        .child(list)
}

fn render_solver(index: usize, solver: &SolverView, theme: &Theme) -> impl IntoElement + use<> {
    let mut block = v_flex()
        .w_full()
        .min_w_0()
        .gap(px(SPACE_1))
        .pb(px(SPACE_2))
        .child(text_line(
            row_id(index, "head", 0),
            format!(
                "{} ({}), iteration {}",
                solver.name, solver.kind, solver.iteration
            ),
            theme.foreground,
        ))
        .child(status_line(index, solver.status, theme));
    if let Some(objective) = &solver.objective {
        let line = format!("Objective: {objective}");
        block = block.child(text_line(
            row_id(index, "objective", 0),
            line,
            theme.foreground,
        ));
    }
    block = block.children(section_rows(
        index,
        "variables",
        &solver.variables,
        solver.variables_hidden,
        theme,
    ));
    block = block.children(section_rows(
        index,
        "goals",
        &solver.goals,
        solver.goals_hidden,
        theme,
    ));
    for (line, note) in solver.notes.iter().enumerate() {
        let text = (*note).to_owned();
        block = block.child(text_line(
            row_id(index, "note", line),
            text,
            theme.muted_foreground,
        ));
    }
    if solver.frames_dropped > 0 {
        let text = format!(
            "{} earlier frames dropped for this solver",
            solver.frames_dropped
        );
        block = block.child(text_line(
            row_id(index, "dropped", 0),
            text,
            theme.muted_foreground,
        ));
    }
    block
}

/// A title and its indented lines, or nothing when the list is empty.
fn section_rows(
    index: usize,
    section: &'static str,
    items: &[String],
    hidden: usize,
    theme: &Theme,
) -> Vec<AnyElement> {
    if items.is_empty() && hidden == 0 {
        return Vec::new();
    }
    let title = if section == "variables" {
        "Variables"
    } else {
        "Goals"
    };
    let mut rows = vec![
        text_line(
            row_id(index, section, 0),
            title.to_owned(),
            theme.muted_foreground,
        )
        .into_any_element(),
    ];
    for (line, item) in items.iter().enumerate() {
        let text = item.clone();
        rows.push(indented(text_line(
            row_id(index, section, line + 1),
            text,
            theme.foreground,
        )));
    }
    if hidden > 0 {
        let text = format!("{hidden} more not drawn");
        rows.push(indented(text_line(
            row_id(index, section, items.len() + 1),
            text,
            theme.muted_foreground,
        )));
    }
    rows
}

fn indented(child: impl IntoElement) -> AnyElement {
    div()
        .w_full()
        .min_w_0()
        .pl(px(SPACE_5))
        .child(child)
        .into_any_element()
}

fn status_line(index: usize, status: SolverStatusView, theme: &Theme) -> AnyElement {
    let (icon, color): (LucideIcon, Hsla) = match status {
        SolverStatusView::Converged => (LucideIcon::CircleCheck, theme.success),
        SolverStatusView::NotConverged => (LucideIcon::TriangleAlert, theme.warning),
        SolverStatusView::Running => (LucideIcon::Activity, theme.muted_foreground),
        SolverStatusView::NoStatusReported => {
            (LucideIcon::CircleQuestionMark, theme.muted_foreground)
        }
    };
    h_flex()
        .id(row_id(index, "status", 0))
        .test_support()
        .role(Role::Status)
        .aria_label(format!("Status: {}", status.label()))
        .w_full()
        .min_w_0()
        .items_center()
        .gap(px(SPACE_2))
        .child(Icon::new(icon).with_size(px(ICON_SMALL)).text_color(color))
        .child(
            div()
                .min_w_0()
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(color)
                .child(status.label()),
        )
        .into_any_element()
}

fn text_line(id: ElementId, text: String, color: Hsla) -> impl IntoElement + use<> {
    div()
        .id(id)
        .test_support()
        .role(Role::Status)
        .aria_label(text.clone())
        .w_full()
        .min_w_0()
        .whitespace_normal()
        .text_size(px(TYPE_DENSE_SIZE))
        .text_color(color)
        .child(text)
}

fn row_id(index: usize, section: &str, line: usize) -> ElementId {
    ElementId::Name(format!("solver-progress-{index}-{section}-{line}").into())
}
