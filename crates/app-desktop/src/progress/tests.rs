//! Tests for the solver progress view data: labels, caps, dropped counts and
//! escaping. No window here; see `window_tests.rs` for the drawn panel.

use app_core::run_progress::RunProgress;
use engine_protocol::{SolverProgressFrame, SolverProgressVariable, SolverStatus};

use super::model::{
    MAX_SHOWN_SOLVERS, MAX_SHOWN_VALUES, ProgressView, SolverStatusView, format_value, summary_line,
};
use crate::run_test_support::solver_frame;

fn progress_of(frames: &[SolverProgressFrame]) -> RunProgress {
    let mut progress = RunProgress::new();
    for frame in frames {
        progress.push(frame);
    }
    progress
}

/// One running frame of the sample solver "DC" at `iteration`, as a progress set.
pub(crate) fn sample_progress(name: &str, iteration: u64) -> RunProgress {
    progress_of(&[solver_frame(name, iteration, false, None, 0.5)])
}

#[test]
fn status_comes_only_from_the_engine_status() {
    let running = solver_frame("DC", 1, false, None, 0.5);
    assert_eq!(SolverStatusView::from_frame(&running).label(), "Running");

    let finished_without_status = solver_frame("DC", 9, true, None, 1.0);
    assert_eq!(
        SolverStatusView::from_frame(&finished_without_status).label(),
        "Finished, no status reported"
    );

    let converged = solver_frame("DC", 9, true, Some(SolverStatus::Converged), 1.0);
    assert_eq!(
        SolverStatusView::from_frame(&converged).label(),
        "Converged"
    );

    let missed = solver_frame("DC", 9, true, Some(SolverStatus::NotConverged), 1.0);
    assert_eq!(
        SolverStatusView::from_frame(&missed).label(),
        "Not converged"
    );
}

#[test]
fn values_are_plain_text_and_non_finite_values_keep_the_protocol_words() {
    assert_eq!(format_value(f64::NAN), "NaN");
    assert_eq!(format_value(f64::INFINITY), "Infinity");
    assert_eq!(format_value(f64::NEG_INFINITY), "-Infinity");
    assert_eq!(format_value(42164.9), "42164.9");
    assert_eq!(format_value(0.0), "0");
    assert_eq!(format_value(1e20), "1e20");
}

#[test]
fn solvers_past_the_cap_are_counted_not_drawn() {
    let frames: Vec<SolverProgressFrame> = (0..10)
        .map(|index| solver_frame(&format!("S{index}"), 1, false, None, 1.0))
        .collect();
    let view = ProgressView::from_progress(&progress_of(&frames));
    assert_eq!(view.solvers.len(), MAX_SHOWN_SOLVERS);
    assert_eq!(view.solvers_hidden, 10 - MAX_SHOWN_SOLVERS);
    assert_eq!(
        summary_line(&view),
        "Solver progress: 10 solvers, 2 not drawn"
    );
}

#[test]
fn values_past_the_cap_are_counted_not_drawn() {
    let mut frame = solver_frame("DC", 1, false, None, 1.0);
    frame.variables = (0..20)
        .map(|index| SolverProgressVariable {
            name: format!("V{index}"),
            value: index as f64,
        })
        .collect();
    let view = ProgressView::from_progress(&progress_of(&[frame]));
    assert_eq!(view.solvers[0].variables.len(), MAX_SHOWN_VALUES);
    assert_eq!(view.solvers[0].variables_hidden, 20 - MAX_SHOWN_VALUES);
}

#[test]
fn dropped_frames_and_solvers_are_stated() {
    let frames: Vec<SolverProgressFrame> = (1..=10)
        .map(|iteration| solver_frame("DC", iteration, false, None, iteration as f64))
        .collect();
    let view = ProgressView::from_progress(&progress_of(&frames));
    assert_eq!(view.solvers[0].frames_dropped, 2);
    assert_eq!(view.frames_dropped, 2);
    assert_eq!(view.solvers[0].iteration, 10);
    assert_eq!(
        summary_line(&view),
        "Solver progress: 1 solver, 2 earlier frames dropped"
    );
}

#[test]
fn a_newer_frame_changes_the_view() {
    let first =
        ProgressView::from_progress(&progress_of(&[solver_frame("DC", 1, false, None, 0.5)]));
    let second = ProgressView::from_progress(&progress_of(&[
        solver_frame("DC", 1, false, None, 0.5),
        solver_frame("DC", 2, false, None, 0.8),
    ]));
    assert_eq!(first.solvers[0].iteration, 1);
    assert_eq!(second.solvers[0].iteration, 2);
    assert_eq!(
        second.solvers[0].variables,
        vec!["TOI.Element1 = 0.8".to_owned()]
    );
    assert_ne!(first, second);
}

#[test]
fn goal_lines_show_achieved_and_target() {
    let view =
        ProgressView::from_progress(&progress_of(&[solver_frame("DC", 1, false, None, 0.8)]));
    assert_eq!(
        view.solvers[0].goals,
        vec!["Sat.Earth.RMAG: achieved 0.8, target 42165".to_owned()]
    );
}

#[test]
fn hidden_control_characters_in_names_are_escaped() {
    let frame = solver_frame("A\u{202E}B", 1, false, None, 1.0);
    let view = ProgressView::from_progress(&progress_of(&[frame]));
    assert_eq!(view.solvers[0].name, r"A\u{202E}B");
}
