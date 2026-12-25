//! The blocks of the run record: header, error box, large figures, goal table and saved facts.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, Div, FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    component::{ActiveTheme as _, Theme, h_flex, v_flex},
    div, px, relative,
};

use crate::{
    components::{
        output_model::RunOutcome,
        run_record_view::{
            GoalStatus, RecordError, RecordFigure, RecordGoal, RecordSheet, RecordSolver,
        },
        safe_text::escape_str,
    },
    icons::Glyph,
    kit::{btn, cap},
    theme::AppExtraColors,
    tokens::RADIUS_CARD,
};

/// Width of the label column of the saved facts.
const LABEL_PX: f32 = 160.0;

/// The outcome with its icon, the run and what it ran.
pub(super) fn render_header(sheet: &RecordSheet, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let color = sheet.outcome.color(theme);
    h_flex()
        .flex_wrap()
        .items_center()
        .gap(px(10.0))
        .text_size(px(15.0))
        .font_weight(FontWeight::SEMIBOLD)
        .child(sheet.outcome.glyph().icon(18.0).text_color(color))
        .child(div().text_color(color).child(sheet.outcome.label()))
        .child(sheet.title.clone())
        .child(
            div()
                .text_size(px(12.0))
                .font_weight(FontWeight::NORMAL)
                .text_color(theme.muted_foreground)
                .child(escape_str(&sheet.about)),
        )
        .into_any_element()
}

/// The error box: what failed, each engine message and the way to the script line.
pub(super) fn render_error(
    error: &RecordError,
    cx: &App,
    go_to: impl Fn(usize, &mut App) + 'static,
) -> AnyElement {
    let theme = cx.theme();
    let fill = AppExtraColors::global(cx).map_or(theme.muted, |extra| extra.err_bg);
    let go_to = Rc::new(go_to);
    let button = error.line.map(|line| {
        div().flex_none().child(
            btn("run-record-go-to-line", format!("Go to line {line}"))
                .on_click(move |_, _, cx| go_to(line, cx)),
        )
    });
    let title = div()
        .text_size(px(13.0))
        .font_weight(FontWeight::SEMIBOLD)
        .child(error.title.clone());
    let messages = error.messages.iter().map(|message| {
        div()
            .w_full()
            .min_w_0()
            .whitespace_normal()
            .font_family(theme.mono_font_family.clone())
            .text_size(px(12.0))
            .child(escape_str(message))
    });
    let text = v_flex().flex_1().min_w_0().gap(px(2.0));
    h_flex()
        .id("run-record-error")
        .test_support()
        .aria_label(format!("{}: {}", error.title, error.messages.join(" ")))
        .mt(px(14.0))
        .px(px(14.0))
        .py(px(12.0))
        .gap(px(12.0))
        .items_start()
        .rounded(px(RADIUS_CARD))
        .border_1()
        .border_color(theme.danger)
        .bg(fill)
        .child(text.child(title).children(messages))
        .children(button)
        .into_any_element()
}

/// The solver variables as large numbers.
pub(super) fn render_figures(figures: &[RecordFigure], cx: &App) -> Option<AnyElement> {
    if figures.is_empty() {
        return None;
    }
    let muted = cx.theme().muted_foreground;
    Some(
        h_flex()
            .flex_wrap()
            .items_start()
            .gap(px(36.0))
            .mt(px(18.0))
            .children(figures.iter().map(|figure| {
                let value = &figure.value;
                let (whole, decimals) = match value.split_once('.') {
                    Some((whole, decimals)) => (whole.to_owned(), format!(".{decimals}")),
                    None => (value.clone(), String::new()),
                };
                v_flex()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(muted)
                            .child(escape_str(&figure.title)),
                    )
                    .child(
                        h_flex()
                            .text_size(px(30.0))
                            .line_height(px(38.0))
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(whole))
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(muted)
                                    .child(decimals),
                            )
                            .children(figure.unit.map(|unit| {
                                div()
                                    .ml(px(6.0))
                                    .self_end()
                                    .text_size(px(13.0))
                                    .line_height(px(28.0))
                                    .text_color(muted)
                                    .child(unit)
                            })),
                    )
            }))
            .into_any_element(),
    )
}

/// The solver's caption, its verdict in words and its goal table.
pub(super) fn render_solver(at: usize, solver: &RecordSolver, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let count = solver.iterations.map_or_else(String::new, |count| {
        let plural = if count == 1 { "" } else { "s" };
        match solver.limit {
            Some(limit) => format!(", {count} of {limit} iterations"),
            None => format!(", {count} iteration{plural}"),
        }
    });
    let title = match solver.command {
        Some(command) => format!("{command} {}", solver.name),
        None => solver.name.clone(),
    };
    let (verdict, color) = match solver.converged {
        Some(true) => ("Converged", theme.success),
        Some(false) => ("Did not converge", theme.warning),
        None => ("Convergence not reported", theme.warning),
    };
    let table = (!solver.goals.is_empty()).then(|| goal_table(&solver.goals, cx));
    v_flex()
        .id(("run-record-solver", at))
        .test_support()
        .aria_label(format!("{title}{count}: {verdict}"))
        .mt(px(20.0))
        .gap(px(8.0))
        .child(
            h_flex()
                .flex_wrap()
                .gap(px(8.0))
                .child(cap(format!("{title} goals{count}"), cx))
                .child(
                    div()
                        .text_size(px(11.0))
                        .line_height(px(16.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color)
                        .child(verdict),
                ),
        )
        .children(table)
        .into_any_element()
}

/// One line of the goal table, with the prototype's column shares.
fn goal_line(cells: [AnyElement; 5]) -> Div {
    let [goal, desired, achieved, tolerance, status] = cells;
    let cell = |share: f32| div().w(relative(share)).min_w_0().px(px(10.0));
    let number = |share: f32| cell(share).flex().justify_end();
    h_flex()
        .w_full()
        .py(px(6.0))
        .child(cell(0.24).truncate().child(goal))
        .child(number(0.18).child(desired))
        .child(number(0.20).child(achieved))
        .child(number(0.14).child(tolerance))
        .child(cell(0.24).child(status))
}

/// The status cell: a mark and words, so color is not the only sign.
fn goal_status(status: &GoalStatus, unit: &str, theme: &Theme) -> AnyElement {
    let marked = |glyph: Glyph, color: Hsla, words: String| {
        h_flex()
            .gap(px(4.0))
            .items_center()
            .text_color(color)
            .child(glyph.icon(12.0).text_color(color))
            // A long miss wraps in its column; a cut number would read as another number.
            .child(div().min_w_0().child(words))
            .into_any_element()
    };
    match status {
        GoalStatus::Met => marked(Glyph::Check, theme.success, "Met".to_owned()),
        GoalStatus::Missed(by) => marked(
            RunOutcome::NotConverged.glyph(),
            theme.warning,
            format!("Missed by {by}{unit}"),
        ),
        GoalStatus::Unknown(by) => div()
            .text_color(theme.muted_foreground)
            .child(format!("Off by {by}{unit}"))
            .into_any_element(),
    }
}

/// The goal table in a bordered card.
fn goal_table(goals: &[RecordGoal], cx: &App) -> AnyElement {
    let theme = cx.theme();
    let head = goal_line(
        ["Goal", "Desired", "Achieved", "Tolerance", "Status"]
            .map(|title| div().child(title).into_any_element()),
    )
    .bg(theme.muted)
    .text_size(px(11.0))
    .font_weight(FontWeight::MEDIUM)
    .text_color(theme.muted_foreground);
    let body = goals.iter().map(|goal| {
        let unit = goal.unit.map(|unit| format!(" {unit}")).unwrap_or_default();
        let text = |value: &str| div().child(format!("{value}{unit}")).into_any_element();
        goal_line([
            div().child(escape_str(&goal.name)).into_any_element(),
            text(&goal.desired),
            text(&goal.achieved),
            text(goal.tolerance.as_deref().unwrap_or("-")),
            div()
                .font_family(theme.font_family.clone())
                .child(goal_status(&goal.status, &unit, theme))
                .into_any_element(),
        ])
        .border_t_1()
        .border_color(theme.border)
        .font_family(theme.mono_font_family.clone())
    });
    v_flex()
        .w_full()
        .overflow_hidden()
        .rounded(px(RADIUS_CARD))
        .border_1()
        .border_color(theme.border)
        .text_size(px(12.0))
        .line_height(px(16.0))
        .child(head)
        .children(body)
        .into_any_element()
}

/// The saved facts, a label column and a value column.
pub(super) fn render_rows(rows: &[(String, String)], cx: &App) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    v_flex()
        .mt(px(22.0))
        .gap(px(4.0))
        .child(cap("Record", cx))
        .children(rows.iter().enumerate().map(|(at, (label, value))| {
            h_flex()
                .id(("run-record-row", at))
                .test_support()
                .aria_label(format!("{label}: {value}"))
                .items_start()
                .gap(px(16.0))
                .text_size(px(13.0))
                .child(
                    div()
                        .w(px(LABEL_PX))
                        .flex_none()
                        .text_color(muted)
                        .child(label.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .whitespace_normal()
                        .child(escape_str(value)),
                )
        }))
        .into_any_element()
}
