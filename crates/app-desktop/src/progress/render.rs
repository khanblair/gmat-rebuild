//! Draws the solver strips shown above the Messages rows.
//!
//! Every line carries its text as the accessible label, so the status and the
//! values are readable without color.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement,
    Role, StatefulInteractiveElement as _, Styled, TestSupportExt as _, Window,
    component::{Theme, button::ButtonVariants as _, h_flex, tooltip::Tooltip, v_flex},
    div, px,
};
use ui::{
    components::miss_sparkline,
    icons::Glyph,
    kit::icon_button,
    tokens::{SPACE_1, SPACE_2, SPACE_5, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE},
};

use super::model::{ProgressView, SolverStatusView, SolverView, summary_line};

/// Tallest the list may grow in the panel. Past this it scrolls.
const LIST_MAX_PX: f32 = 220.0;

/// Opens and closes the variable and goal lists under the strips.
pub(crate) type ToggleDetails = Rc<dyn Fn(&mut Window, &mut App)>;

/// The solver strips of the current run: one row per solver with its status, its goal misses
/// and a button that shows its variables and goals.
pub(crate) fn render_progress(
    view: &ProgressView,
    open: bool,
    toggle: &ToggleDetails,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let mut list = v_flex().w_full().min_w_0();
    for (index, solver) in view.solvers.iter().enumerate() {
        list = list.child(render_strip(index, solver, open, toggle.clone(), theme));
        if open {
            list = list.child(render_solver(index, solver, theme));
        }
    }
    // The count alone is in the accessible name. Anything left out is also written out.
    let left_out = view.solvers_hidden > 0 || view.solvers_untracked > 0 || view.frames_dropped > 0;
    let note = left_out.then(|| {
        text_line(
            ElementId::Name("solver-progress-summary".into()),
            summary_line(view),
            theme.muted_foreground,
        )
    });
    v_flex()
        .id("solver-progress")
        .test_support()
        .aria_label(summary_line(view))
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .max_h(px(LIST_MAX_PX))
        .overflow_y_scroll()
        .border_b_1()
        .border_color(theme.border)
        .child(list)
        .children(note)
}

fn render_strip(
    index: usize,
    solver: &SolverView,
    open: bool,
    toggle: ToggleDetails,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let head = format!(
        "{} ({}), iteration {}",
        solver.name, solver.kind, solver.iteration
    );
    let chevron = if open {
        Glyph::ChevronDown
    } else {
        Glyph::ChevronRight
    };
    let name = if open {
        "Hide solver values"
    } else {
        "Show solver values"
    };
    h_flex()
        .w_full()
        .min_w_0()
        .items_center()
        .gap(px(12.0))
        .px(px(14.0))
        .py(px(6.0))
        .text_size(px(TYPE_DENSE_SIZE))
        .child(
            div()
                .id(row_id(index, "head", 0))
                .test_support()
                .role(Role::Status)
                .aria_label(head.clone())
                .tooltip(move |window, cx| Tooltip::new(head.clone()).build(window, cx))
                .flex_none()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.foreground)
                .child(format!("{} {}", command_of(&solver.kind), solver.name)),
        )
        .child(status_line(index, solver, theme))
        .child(miss_sparkline(
            solver.misses.clone(),
            80.0,
            18.0,
            1.6,
            theme.chart_1,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_family(theme.mono_font_family.clone())
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child(solver.miss_text.clone()),
        )
        .child(
            icon_button(("solver-progress-toggle", index), chevron, 12.0, name)
                .ghost()
                .size(px(20.0))
                .on_click(move |_, window, cx| toggle(window, cx)),
        )
}

/// The command that drives this kind of solver: a corrector targets, the rest optimize.
fn command_of(kind: &str) -> &'static str {
    if kind == "DifferentialCorrector" {
        "Target"
    } else {
        "Optimize"
    }
}

/// The values behind one strip: objective, variables, goals and the engine's notes.
fn render_solver(index: usize, solver: &SolverView, theme: &Theme) -> impl IntoElement + use<> {
    let mut block = v_flex()
        .w_full()
        .min_w_0()
        .gap(px(SPACE_1))
        .px(px(14.0))
        .pb(px(SPACE_2));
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

/// The status in words with its iteration count. The accessible name is the status alone.
fn status_line(index: usize, solver: &SolverView, theme: &Theme) -> AnyElement {
    let k = solver.iteration;
    let status = solver.status;
    let (words, color): (String, Hsla) = match status {
        SolverStatusView::Converged => (format!("Converged in {k} iterations"), theme.success),
        SolverStatusView::NotConverged => (
            format!("Did not converge after {k} iterations"),
            theme.warning,
        ),
        SolverStatusView::Running => (format!("Iteration {k}"), theme.primary),
        SolverStatusView::NoStatusReported => (
            format!("{} after {k} iterations", status.label()),
            theme.muted_foreground,
        ),
    };
    div()
        .id(row_id(index, "status", 0))
        .test_support()
        .role(Role::Status)
        .aria_label(format!("Status: {}", status.label()))
        .flex_none()
        .text_color(color)
        .child(words)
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
