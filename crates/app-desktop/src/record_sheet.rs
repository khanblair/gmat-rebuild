//! Makes the run record view's sheet from a saved run record. Every value comes from the record,
//! and the goal tolerances from the script that ran when the window still has it.

use std::time::Duration;

use crate::goal_units::{figure_title, goal_unit};
use crate::load_rows::without_banner;
use crate::solver_limit::{iteration_limit, solver_command};
use std::collections::HashMap;
use ui::components::format_duration;

use app_core::engine_catalog::Catalog;
use app_core::runs::{RunOutcome as CoreOutcome, RunRecord};
use engine_protocol::{SolverProgressFrame, SolverProgressGoal, SolverStatus};
use ui::components::{
    GoalStatus, RecordError, RecordFigure, RecordGoal, RecordSheet, RecordSolver, RunOutcome,
    message_lines,
};

/// Most solver variables drawn as large figures.
const MAX_FIGURES: usize = 4;

/// What the sheet needs beside the record.
pub(crate) struct SheetContext<'a> {
    /// The run's number in the list, when it is listed.
    pub(crate) number: Option<usize>,
    pub(crate) outcome: RunOutcome,
    /// The text of the script that ran. `None` when the window cannot tell it is the same.
    pub(crate) script: Option<&'a str>,
    /// GMAT's processor name for this build.
    pub(crate) processor: &'a str,
    /// The engine's describe catalog, for a solver's default iteration limit.
    pub(crate) catalog: Option<&'a Catalog>,
}

/// The sheet of `record`.
pub(crate) fn record_sheet(record: &RunRecord, context: &SheetContext<'_>) -> RecordSheet {
    let tolerances = context.script.map(achieve_tolerances).unwrap_or_default();
    let limit = |solver: &str| {
        let script = context.script?;
        iteration_limit(script, solver, context.catalog)
    };
    let title = context
        .number
        .map_or_else(|| "Run".to_owned(), |number| format!("Run {number}"));
    let started = clock(&record.started).unwrap_or_else(|| record.started.clone());
    RecordSheet {
        outcome: context.outcome,
        title,
        about: format!("{}, {started}", record.mission),
        error: record_error(record),
        figures: figures(record, context.script),
        solvers: solvers(record, &tolerances, limit),
        rows: facts(record, context),
    }
}

/// The error box of a run that did not load or stopped with an error.
fn record_error(record: &RunRecord) -> Option<RecordError> {
    let title = match record.outcome {
        Some(CoreOutcome::LoadError) => "The script did not load",
        Some(CoreOutcome::RunError) => "The run stopped with an error",
        _ => return None,
    };
    let mut messages: Vec<String> = record
        .load_errors
        .iter()
        .flat_map(|error| {
            let message = without_banner(&error.message);
            let mut lines: Vec<String> = message_lines(&message).map(str::to_owned).collect();
            if let (Some(line), Some(first)) = (error.lines.first(), lines.first_mut()) {
                *first = format!("Line {line}: {first}");
            }
            lines
        })
        .collect();
    if messages.is_empty() {
        let reason = record.reason.as_deref().unwrap_or_default();
        messages.extend(message_lines(&without_banner(reason)).map(str::to_owned));
    }
    let line = record
        .load_errors
        .iter()
        .find_map(|error| error.lines.first())
        .map(|line| *line as usize);
    Some(RecordError {
        title: title.to_owned(),
        messages,
        line,
    })
}

/// Each solver's newest frame.
fn last_frames(record: &RunRecord) -> impl Iterator<Item = &SolverProgressFrame> {
    record
        .solver_progress
        .solvers
        .iter()
        .filter_map(|solver| solver.frames.last())
}

fn figures(record: &RunRecord, script: Option<&str>) -> Vec<RecordFigure> {
    let variables: Vec<_> = last_frames(record)
        .flat_map(|frame| &frame.variables)
        .collect();
    let names: Vec<&str> = variables.iter().map(|v| v.name.as_str()).collect();
    variables
        .iter()
        .take(MAX_FIGURES)
        .map(|variable| {
            let (title, unit) = figure_title(&variable.name, &names, script);
            let value = four_decimals(variable.value);
            RecordFigure { title, value, unit }
        })
        .collect()
}

/// A big figure: four decimals, with commas between thousands. Very small values stay in powers
/// of ten so they do not read as zero.
fn four_decimals(value: f64) -> String {
    let shown = number((value * 1e4).round() / 1e4);
    if value != 0.0 && value.abs() < 1e-4 {
        return number(value);
    }
    let (whole, decimals) = shown.split_once('.').unwrap_or((&shown, ""));
    format!("{whole}.{decimals:0<4}")
}

/// GMAT's verdict on a solver: its saved result, or else the last frame's status.
fn converged(record: &RunRecord, name: &str, frame: Option<&SolverProgressFrame>) -> Option<bool> {
    let results = record
        .solver_results
        .iter()
        .filter(|result| result.name == name)
        .map(|result| result.status);
    // One failed solve of a solver that ran more than once is a failure.
    let status = results
        .reduce(|worst, status| match worst {
            SolverStatus::NotConverged => worst,
            SolverStatus::Converged => status,
        })
        .or_else(|| frame.and_then(|frame| frame.status));
    status.map(|status| status == SolverStatus::Converged)
}

fn solvers(
    record: &RunRecord,
    tolerances: &HashMap<String, f64>,
    limit: impl Fn(&str) -> Option<u64>,
) -> Vec<RecordSolver> {
    let mut shown: Vec<RecordSolver> = last_frames(record)
        .map(|frame| {
            let verdict = converged(record, &frame.name, Some(frame));
            RecordSolver {
                name: frame.name.clone(),
                command: solver_command(&frame.solver_type),
                iterations: Some(frame.iteration),
                limit: limit(&frame.name),
                converged: verdict,
                goals: frame
                    .goals
                    .iter()
                    .map(|goal| goal_row(goal, tolerances.get(&goal.name).copied(), verdict))
                    .collect(),
            }
        })
        .collect();
    // A solver with a result and no progress frame still shows its verdict.
    for result in crate::solver_shown::shown_results(record) {
        if shown.iter().all(|solver| solver.name != result.name) {
            shown.push(RecordSolver {
                name: result.name.clone(),
                command: None,
                iterations: None,
                limit: None,
                converged: converged(record, &result.name, None),
                goals: Vec::new(),
            });
        }
    }
    shown
}

/// A converged solver met its goals, by GMAT's own judgement. Otherwise the tolerance decides,
/// and without one the row only says how far off the value is.
fn goal_row(
    goal: &SolverProgressGoal,
    tolerance: Option<f64>,
    verdict: Option<bool>,
) -> RecordGoal {
    let off = (goal.achieved - goal.desired).abs();
    let status = match (verdict, tolerance) {
        (Some(true), _) => GoalStatus::Met,
        (_, Some(tolerance)) if off <= tolerance => GoalStatus::Met,
        (_, Some(_)) => GoalStatus::Missed(number(off)),
        (_, None) => GoalStatus::Unknown(number(off)),
    };
    RecordGoal {
        name: goal.name.clone(),
        unit: goal_unit(&goal.name),
        desired: number(goal.desired),
        achieved: number(goal.achieved),
        tolerance: tolerance.map(number),
        status,
    }
}

/// The saved facts, top to bottom.
fn facts(record: &RunRecord, context: &SheetContext<'_>) -> Vec<(String, String)> {
    let version = record
        .engine_version
        .as_deref()
        .unwrap_or("unknown version");
    let mut rows = vec![
        ("Outcome".to_owned(), context.outcome.label().to_owned()),
        (
            "Engine".to_owned(),
            format!("GMAT {version}, {}, sandboxed run host", context.processor),
        ),
    ];
    if let Some(reason) = &record.reason {
        rows.push(("Reason".to_owned(), reason.clone()));
    }
    if let Some(duration) = run_duration(record) {
        rows.push(("Duration".to_owned(), format_duration(duration)));
    }
    rows.push((
        "Run folder".to_owned(),
        format!(".gmat-rebuild/runs/{}/", record.id),
    ));
    rows.push((
        "Script copy".to_owned(),
        "script-copy.script, saved with the record".to_owned(),
    ));
    if !record.plugins_off.is_empty() {
        rows.push(("Plugins off".to_owned(), record.plugins_off.join(", ")));
    }
    if record.plot_points_dropped > 0 {
        rows.push((
            "Plot points dropped".to_owned(),
            record.plot_points_dropped.to_string(),
        ));
    }
    rows
}

/// The tolerance of each `Achieve` goal that states one, by goal name.
pub(crate) fn achieve_tolerances(script: &str) -> HashMap<String, f64> {
    script
        .lines()
        .filter_map(|line| {
            let line = line.trim().strip_prefix("Achieve ")?;
            // A label in quotes may hold any character, so the goal starts after it.
            let line = match line.trim_start().strip_prefix('\'') {
                Some(rest) => rest.split_once('\'')?.1,
                None => line,
            };
            let (_, call) = line.split_once('(')?;
            let goal = call.split_once('=')?.0.trim();
            let after = call.split_once("Tolerance")?.1.trim_start();
            let value = after.strip_prefix('=')?;
            let value = value.split(['}', ',']).next()?.trim();
            Some((goal.to_owned(), value.parse().ok()?))
        })
        .collect()
}

/// A number for reading: commas between thousands, at most 6 decimals, and very small values in
/// powers of ten so they do not read as zero.
pub(crate) fn number(value: f64) -> String {
    if value != 0.0 && value.abs() < 1e-4 {
        return format!("{value:.3e}");
    }
    let fixed = format!("{value:.6}");
    let trimmed = fixed.trim_end_matches('0').trim_end_matches('.');
    let (sign, digits) = match trimmed.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", trimmed),
    };
    let (whole, decimals) = digits.split_once('.').unwrap_or((digits, ""));
    let mut grouped = String::new();
    for (at, digit) in whole.chars().enumerate() {
        if at > 0 && (whole.len() - at).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    let point = if decimals.is_empty() { "" } else { "." };
    format!("{sign}{grouped}{point}{decimals}")
}

/// `HH:MM:SS UTC` of an RFC 3339 UTC stamp.
pub(crate) fn clock(stamp: &str) -> Option<String> {
    let time = stamp.split_once('T')?.1.strip_suffix('Z')?;
    let whole = time.split('.').next()?;
    (whole.len() == 8).then(|| format!("{whole} UTC"))
}

/// How long an ended run took, from the two times its record holds. The header, the record and
/// Messages all show this.
pub(crate) fn run_duration(record: &RunRecord) -> Option<Duration> {
    let ended = millis(record.ended.as_deref()?)?;
    let spent = (ended - millis(&record.started)?).max(0);
    Some(Duration::from_millis(spent.unsigned_abs()))
}

/// Milliseconds since 1970 of an RFC 3339 UTC stamp.
fn millis(stamp: &str) -> Option<i64> {
    let (date, time) = stamp.split_once('T')?;
    let mut date = date.split('-').map(|part| part.parse::<i64>().ok());
    let (year, month, day) = (date.next()??, date.next()??, date.next()??);
    let mut time = time.strip_suffix('Z')?.split(':');
    let hours: i64 = time.next()?.parse().ok()?;
    let minutes: i64 = time.next()?.parse().ok()?;
    let seconds: f64 = time.next()?.parse().ok()?;
    // Days from the civil date, with March as the first month so the leap day comes last.
    let year = if month <= 2 { year - 1 } else { year };
    let month = (month + 9) % 12;
    let days = 365 * year + year / 4 - year / 100 + year / 400 + (month * 306 + 5) / 10 + day
        - 1
        - 719_468;
    Some((days * 86_400 + hours * 3600 + minutes * 60) * 1000 + (seconds * 1000.0).round() as i64)
}

#[cfg(test)]
#[path = "record_sheet_tests.rs"]
mod tests;
