//! Plain view data for the solver progress list. No GPUI types here, so the
//! labels, caps and dropped counts can be tested without a window.

use crate::goal_units::goal_unit;
use app_core::run_progress::{RunProgress, SolverProgress};
use engine_protocol::{SolverProgressFrame, SolverProgressGoal, SolverStatus};
use ui::components::escape_visible_text;

use crate::record_sheet::number;

/// Most solvers drawn. Solvers past this are counted, not drawn.
pub(crate) const MAX_SHOWN_SOLVERS: usize = 8;
/// Most variables, and most goals, drawn for one solver.
pub(crate) const MAX_SHOWN_VALUES: usize = 8;
/// Most characters drawn for one name or one line.
const MAX_LINE_CHARS: usize = 160;

/// Status words for one solver. Only the engine's `Converged` reads as converged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SolverStatusView {
    Converged,
    NotConverged,
    Running,
    NoStatusReported,
}

impl SolverStatusView {
    /// Reads the status from the engine's frame. Values in the frame never
    /// decide it: a frame without an engine status is never shown as converged.
    pub(crate) fn from_frame(frame: &SolverProgressFrame) -> Self {
        match frame.status {
            Some(SolverStatus::Converged) => Self::Converged,
            Some(SolverStatus::NotConverged) => Self::NotConverged,
            None if frame.is_final => Self::NoStatusReported,
            None => Self::Running,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Converged => "Converged",
            Self::NotConverged => "Not converged",
            Self::Running => "Running",
            Self::NoStatusReported => "Finished, no status reported",
        }
    }
}

/// The newest frame of one solver, with its lists capped.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SolverView {
    pub(crate) name: String,
    pub(crate) kind: String,
    pub(crate) iteration: u64,
    pub(crate) status: SolverStatusView,
    pub(crate) variables: Vec<String>,
    pub(crate) variables_hidden: usize,
    pub(crate) goals: Vec<String>,
    pub(crate) goals_hidden: usize,
    pub(crate) objective: Option<String>,
    /// Middle frames the registry evicted for this solver.
    pub(crate) frames_dropped: u64,
    /// Notes the engine attached to the frame, such as a cut list.
    pub(crate) notes: Vec<&'static str>,
    /// The largest goal miss of each kept frame, oldest first.
    pub(crate) misses: Vec<f64>,
    /// How far each drawn goal of the newest frame is from its target.
    pub(crate) miss_text: String,
}

/// Everything the progress list draws for one run.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ProgressView {
    pub(crate) solvers: Vec<SolverView>,
    /// Solvers kept by the registry that are not drawn.
    pub(crate) solvers_hidden: usize,
    /// Solvers the registry dropped because it was full.
    pub(crate) solvers_untracked: u64,
    /// Middle frames dropped across all solvers.
    pub(crate) frames_dropped: u64,
}

impl ProgressView {
    pub(crate) fn from_progress(progress: &RunProgress) -> Self {
        let mut solvers: Vec<SolverView> =
            progress.solvers.iter().filter_map(solver_view).collect();
        let total = solvers.len();
        solvers.truncate(MAX_SHOWN_SOLVERS);
        Self {
            solvers_hidden: total - solvers.len(),
            solvers_untracked: progress.solvers_dropped,
            frames_dropped: progress.solvers.iter().map(|solver| solver.dropped).sum(),
            solvers,
        }
    }
}

/// One summary line: solver count, then anything that was not drawn or dropped.
pub(crate) fn summary_line(view: &ProgressView) -> String {
    let total = view.solvers.len() + view.solvers_hidden;
    let mut parts = vec![format!(
        "{total} {}",
        if total == 1 { "solver" } else { "solvers" }
    )];
    if view.solvers_hidden > 0 {
        parts.push(format!("{} not drawn", view.solvers_hidden));
    }
    if view.solvers_untracked > 0 {
        parts.push(format!("{} not tracked", view.solvers_untracked));
    }
    if view.frames_dropped > 0 {
        parts.push(format!("{} earlier frames dropped", view.frames_dropped));
    }
    format!("Solver progress: {}", parts.join(", "))
}

/// Plain text for one number. Non-finite values use the protocol's words.
pub(crate) fn format_value(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        let text = if value.is_sign_negative() {
            "-Infinity"
        } else {
            "Infinity"
        };
        return text.to_owned();
    }
    if value == 0.0 || (1e-4..1e15).contains(&value.abs()) {
        format!("{value}")
    } else {
        format!("{value:e}")
    }
}

fn solver_view(solver: &SolverProgress) -> Option<SolverView> {
    let frame = solver.frames.last()?;
    let (variables, variables_hidden) = capped(&frame.variables, |variable| {
        format!(
            "{} = {}",
            display_text(&variable.name),
            format_value(variable.value)
        )
    });
    let (goals, goals_hidden) = capped(&frame.goals, goal_line);
    Some(SolverView {
        name: display_text(&frame.name),
        kind: display_text(&frame.solver_type),
        iteration: frame.iteration,
        status: SolverStatusView::from_frame(frame),
        variables,
        variables_hidden,
        goals,
        goals_hidden,
        objective: frame.objective.as_ref().map(|objective| {
            format!(
                "{}: {}",
                display_text(&objective.name),
                format_value(objective.value)
            )
        }),
        frames_dropped: solver.dropped,
        notes: frame_notes(frame),
        misses: solver.frames.iter().filter_map(largest_miss).collect(),
        miss_text: miss_text(frame),
    })
}

fn largest_miss(frame: &SolverProgressFrame) -> Option<f64> {
    frame
        .goals
        .iter()
        .map(|goal| (goal.achieved - goal.desired).abs())
        .filter(|miss| miss.is_finite())
        .reduce(f64::max)
}

/// "RMAG miss 0.5, ECC miss 0.001", naming each goal by the last part of its name.
fn miss_text(frame: &SolverProgressFrame) -> String {
    let parts: Vec<String> = frame
        .goals
        .iter()
        .take(MAX_SHOWN_VALUES)
        .map(|goal| {
            let short = goal.name.rsplit('.').next().unwrap_or(&goal.name);
            let miss = number((goal.achieved - goal.desired).abs());
            let unit = goal_unit(&goal.name).map_or_else(String::new, |unit| format!(" {unit}"));
            format!("{} miss {miss}{unit}", display_text(short))
        })
        .collect();
    parts.join(", ")
}

fn goal_line(goal: &SolverProgressGoal) -> String {
    let condition = if goal.condition == 0 {
        String::new()
    } else {
        format!(" (condition code {})", goal.condition)
    };
    format!(
        "{}: achieved {}, target {}{condition}",
        display_text(&goal.name),
        format_value(goal.achieved),
        format_value(goal.desired)
    )
}

/// The first `MAX_SHOWN_VALUES` lines, and how many items were left out.
fn capped<T>(items: &[T], line: impl Fn(&T) -> String) -> (Vec<String>, usize) {
    let lines = items.iter().take(MAX_SHOWN_VALUES).map(line).collect();
    (lines, items.len().saturating_sub(MAX_SHOWN_VALUES))
}

fn frame_notes(frame: &SolverProgressFrame) -> Vec<&'static str> {
    let flags = [
        (
            frame.variables_truncated,
            "The engine cut the variable list short.",
        ),
        (frame.goals_truncated, "The engine cut the goal list short."),
        (frame.names_truncated, "The engine cut some names short."),
        (
            frame.frames_dropped,
            "The engine dropped frames before this one.",
        ),
    ];
    flags
        .into_iter()
        .filter_map(|(set, note)| set.then_some(note))
        .collect()
}

/// Escapes hidden and control characters, then clips the line.
fn display_text(text: &str) -> String {
    let escaped = escape_visible_text(text).text;
    if escaped.chars().count() <= MAX_LINE_CHARS {
        return escaped;
    }
    let mut clipped: String = escaped.chars().take(MAX_LINE_CHARS - 3).collect();
    clipped.push_str("...");
    clipped
}
