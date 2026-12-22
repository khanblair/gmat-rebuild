//! Outcome rules and state transitions for `RunTracker`, driven by made-up events.

use std::path::Path;

use app_core::run_store::MAX_RECORD_BYTES;
use app_core::runs::{
    MAX_LOAD_ERRORS, MAX_SOLVER_RESULTS, RunOutcome, RunRecord, RunState, RunTracker,
};
use app_core::script_facts::ScriptFacts;
use engine_client::{RunEnd, RunEvent};
use engine_protocol::{
    EndStatus, LoadErrorFrame, ReadyFrame, RunState as HostState, RunStateFrame,
    SolverProgressFrame, SolverProgressState, SolverProgressVariable, SolverResultFrame,
    SolverSource, SolverStatus,
};

const PLAIN: &str =
    "Create Spacecraft Sat;\nBeginMissionSequence;\nPropagate Prop(Sat) {Sat.ElapsedDays = 1};\n";

const TARGET: &str = "Create DifferentialCorrector DC;\nBeginMissionSequence;\nTarget DC;\n   Vary DC(TOI.Element1 = 0.5);\n   Achieve DC(Sat.ECC = 0, {Tolerance = 0.1});\nEndTarget;\n";

fn tracker(script: &str) -> RunTracker {
    let facts = ScriptFacts::analyze(
        Path::new("/mission"),
        Path::new("/mission/main.script"),
        script.as_bytes(),
    );
    let record = RunRecord::queued(
        "20260101000000000-0001".to_string(),
        "main.script".to_string(),
        "hash".to_string(),
        "2026-01-01T00:00:00.000Z".to_string(),
    );
    RunTracker::new(record, facts)
}

fn state(state: HostState) -> RunEvent {
    RunEvent::RunState(RunStateFrame { state })
}

fn solver(name: &str, status: SolverStatus) -> RunEvent {
    RunEvent::SolverResult(SolverResultFrame {
        name: name.to_string(),
        status,
        source: SolverSource::EngineStatus,
    })
}

fn progress(iteration: u64) -> RunEvent {
    RunEvent::SolverProgress(SolverProgressFrame {
        name: "DC".to_string(),
        solver_type: "DifferentialCorrector".to_string(),
        iteration,
        state: SolverProgressState::CheckingRun,
        is_final: false,
        status: None,
        variables: vec![SolverProgressVariable {
            name: "TOI.Element1".to_string(),
            value: iteration as f64,
        }],
        goals: Vec::new(),
        objective: None,
        variables_truncated: false,
        goals_truncated: false,
        names_truncated: false,
        frames_dropped: false,
    })
}

fn ended(status: EndStatus) -> RunEvent {
    RunEvent::Ended(RunEnd {
        status,
        engine_status: Some(1),
        plot_points_dropped: 0,
        reason: None,
    })
}

fn outcome(tracker: &RunTracker) -> Option<RunOutcome> {
    tracker.record().outcome
}

#[test]
fn plain_script_completes() {
    let mut run = tracker(PLAIN);
    run.apply(&RunEvent::Ready(ReadyFrame {
        version: "R2026a".to_string(),
    }));
    run.apply(&state(HostState::Loading));
    run.apply(&state(HostState::Running));
    run.apply(&ended(EndStatus::Completed));
    assert_eq!(outcome(&run), Some(RunOutcome::Completed));
    assert_eq!(run.state(), RunState::Ended);
    assert_eq!(run.record().engine_version.as_deref(), Some("R2026a"));
    assert!(run.record().ended.is_some());
    assert_eq!(run.record().engine_status, Some(1));
}

#[test]
fn load_error_ends_as_load_error_with_lines() {
    let mut run = tracker(PLAIN);
    run.apply(&RunEvent::LoadError(LoadErrorFrame {
        message: "Unknown command".to_string(),
        lines: vec![2, 5],
    }));
    run.apply(&ended(EndStatus::LoadError));
    assert_eq!(outcome(&run), Some(RunOutcome::LoadError));
    assert_eq!(run.record().load_errors.len(), 1);
    assert_eq!(run.record().load_errors[0].lines, vec![2, 5]);
}

#[test]
fn run_error_keeps_reason() {
    let mut run = tracker(PLAIN);
    run.apply(&RunEvent::Ended(RunEnd {
        status: EndStatus::RunError,
        engine_status: None,
        plot_points_dropped: 3,
        reason: Some("protocol error".to_string()),
    }));
    assert_eq!(outcome(&run), Some(RunOutcome::RunError));
    assert_eq!(run.record().reason.as_deref(), Some("protocol error"));
    assert_eq!(run.record().plot_points_dropped, 3);
}

#[test]
fn stop_requested_then_stopped() {
    let mut run = tracker(PLAIN);
    run.apply(&state(HostState::Running));
    run.request_stop();
    assert_eq!(run.state(), RunState::Stopping);
    run.apply(&state(HostState::Running));
    run.apply(&state(HostState::Paused));
    assert_eq!(
        run.state(),
        RunState::Stopping,
        "late run-state must not undo a stop"
    );
    run.apply(&ended(EndStatus::Stopped));
    assert_eq!(outcome(&run), Some(RunOutcome::Stopped));
}

#[test]
fn run_state_follows_host_frames() {
    let mut run = tracker(PLAIN);
    assert_eq!(run.state(), RunState::Queued);
    run.apply(&state(HostState::Loading));
    assert_eq!(run.state(), RunState::Loading);
    run.apply(&state(HostState::Running));
    assert_eq!(run.state(), RunState::Running);
    run.apply(&state(HostState::Paused));
    assert_eq!(run.state(), RunState::Paused);
    run.apply(&state(HostState::Running));
    assert_eq!(run.state(), RunState::Running);
}

#[test]
fn request_stop_after_end_changes_nothing() {
    let mut run = tracker(PLAIN);
    run.apply(&ended(EndStatus::Completed));
    run.request_stop();
    assert_eq!(run.state(), RunState::Ended);
    assert_eq!(outcome(&run), Some(RunOutcome::Completed));
}

#[test]
fn not_converged_solver_gives_not_converged() {
    let mut run = tracker(TARGET);
    run.apply(&solver("DC", SolverStatus::NotConverged));
    run.apply(&ended(EndStatus::Completed));
    assert_eq!(outcome(&run), Some(RunOutcome::NotConverged));
}

#[test]
fn failed_then_converged_stays_not_converged() {
    let mut run = tracker(TARGET);
    run.apply(&solver("DC", SolverStatus::NotConverged));
    run.apply(&solver("DC", SolverStatus::Converged));
    run.apply(&ended(EndStatus::Completed));
    assert_eq!(outcome(&run), Some(RunOutcome::NotConverged));
}

#[test]
fn failure_past_result_cap_still_counts() {
    let mut run = tracker(TARGET);
    for _ in 0..MAX_SOLVER_RESULTS {
        run.apply(&solver("DC", SolverStatus::Converged));
    }
    run.apply(&solver("DC", SolverStatus::NotConverged));
    run.apply(&ended(EndStatus::Completed));
    assert_eq!(run.record().solver_results.len(), MAX_SOLVER_RESULTS);
    assert_eq!(run.record().solver_results_dropped, 1);
    assert_eq!(outcome(&run), Some(RunOutcome::NotConverged));
}

#[test]
fn solver_progress_keeps_first_and_newest_frames() {
    let mut run = tracker(TARGET);
    for iteration in 1..=10 {
        run.apply(&progress(iteration));
    }

    let snapshot = run.snapshot();
    let solver = &snapshot.solver_progress.solvers[0];
    assert_eq!(
        solver.frames.len(),
        app_core::run_progress::MAX_SOLVER_PROGRESS_FRAMES
    );
    assert_eq!(solver.frames[0].iteration, 1);
    assert_eq!(solver.frames.last().unwrap().iteration, 10);
    assert_eq!(solver.dropped, 2);
    assert_eq!(run.progress(), snapshot.solver_progress);
    assert!(run.record().solver_progress.solvers.is_empty());
}

#[test]
fn progress_eviction_preserves_final_frames_from_each_pass() {
    let mut run = tracker(TARGET);
    for iteration in 1..=12 {
        let mut event = progress(iteration);
        if let RunEvent::SolverProgress(frame) = &mut event {
            frame.is_final = iteration == 3 || iteration == 7 || iteration == 12;
            frame.status = frame.is_final.then_some(SolverStatus::Converged);
        }
        run.apply(&event);
    }
    let solver = &run.progress().solvers[0].clone();
    let finals: Vec<_> = solver
        .frames
        .iter()
        .filter(|frame| frame.is_final)
        .map(|frame| frame.iteration)
        .collect();
    assert_eq!(finals, [3, 7, 12]);
    assert_eq!(solver.frames[0].iteration, 1);
    assert_eq!(solver.dropped, 4);
    assert_eq!(run.progress().solvers_dropped, 0);
}

#[test]
fn progress_counts_each_dropped_solver_once() {
    let mut run = tracker(TARGET);
    for index in 0..app_core::run_progress::MAX_SOLVER_PROGRESS_SOLVERS {
        let mut event = progress(1);
        if let RunEvent::SolverProgress(frame) = &mut event {
            frame.name = format!("solver-{index}");
        }
        run.apply(&event);
    }
    for name in ["extra-a", "extra-a", "extra-b", "extra-a"] {
        let mut event = progress(1);
        if let RunEvent::SolverProgress(frame) = &mut event {
            frame.name = name.to_string();
        }
        run.apply(&event);
    }
    assert_eq!(run.progress().solvers.len(), 64);
    assert_eq!(run.progress().solvers_dropped, 2);
}

#[test]
fn load_errors_are_capped() {
    let mut run = tracker(PLAIN);
    for i in 0..(MAX_LOAD_ERRORS + 5) {
        run.apply(&RunEvent::LoadError(LoadErrorFrame {
            message: format!("error {i}"),
            lines: vec![1],
        }));
    }
    assert_eq!(run.record().load_errors.len(), MAX_LOAD_ERRORS);
}

#[test]
fn function_in_script_gives_unverified() {
    let mut run = tracker("Create GmatFunction LocalPlot;\nBeginMissionSequence;\nLocalPlot;\n");
    run.apply(&ended(EndStatus::Completed));
    assert_eq!(outcome(&run), Some(RunOutcome::Unverified));
}

#[test]
fn function_without_semicolons_after_another_statement_is_unverified() {
    let mut run =
        tracker("Create Spacecraft Sat\nCreate GmatFunction Helper\nBeginMissionSequence\n");
    run.apply(&ended(EndStatus::Completed));
    assert_eq!(outcome(&run), Some(RunOutcome::Unverified));
}

#[test]
fn transpose_before_hidden_solver_is_unverified() {
    let mut run =
        tracker("B = A'\nDC.ShowProgress = false\nWhile i < 2\nTarget DC\nEndTarget\nEndWhile\n");
    run.apply(&solver("DC", SolverStatus::Converged));
    run.apply(&ended(EndStatus::Completed));
    assert_eq!(outcome(&run), Some(RunOutcome::Unverified));
}

#[test]
fn completed_engine_status_other_than_one_is_run_error() {
    for status in [Some(0), Some(-1), None] {
        let mut run = tracker(PLAIN);
        run.apply(&RunEvent::Ended(RunEnd {
            status: EndStatus::Completed,
            engine_status: status,
            plot_points_dropped: 0,
            reason: None,
        }));
        assert_eq!(outcome(&run), Some(RunOutcome::RunError));
    }
}

#[test]
fn target_without_any_solver_result_gives_unverified() {
    let mut run = tracker(TARGET);
    run.apply(&ended(EndStatus::Completed));
    assert_eq!(outcome(&run), Some(RunOutcome::Unverified));
}

#[test]
fn target_with_result_gives_completed() {
    let mut run = tracker(TARGET);
    run.apply(&solver("DC", SolverStatus::Converged));
    run.apply(&ended(EndStatus::Completed));
    assert_eq!(outcome(&run), Some(RunOutcome::Completed));
}

#[test]
fn one_target_missing_its_result_gives_unverified() {
    let script = "Target DC;\nEndTarget;\nTarget Opt;\nEndTarget;\n";
    let mut run = tracker(script);
    run.apply(&solver("DC", SolverStatus::Converged));
    run.apply(&ended(EndStatus::Completed));
    assert_eq!(outcome(&run), Some(RunOutcome::Unverified));
}

#[test]
fn hidden_solver_in_loop_gives_unverified() {
    let script = "Create DifferentialCorrector DC;\nDC.ShowProgress = false;\nBeginMissionSequence;\nWhile x < 3;\nTarget DC;\nEndTarget;\nEndWhile;\n";
    let mut run = tracker(script);
    run.apply(&solver("DC", SolverStatus::Converged));
    run.apply(&ended(EndStatus::Completed));
    assert_eq!(outcome(&run), Some(RunOutcome::Unverified));
}

#[test]
fn hidden_solver_outside_loop_stays_completed() {
    let script = "DC.ShowProgress = false;\nBeginMissionSequence;\nTarget DC;\nEndTarget;\n";
    let mut run = tracker(script);
    run.apply(&solver("DC", SolverStatus::Converged));
    run.apply(&ended(EndStatus::Completed));
    assert_eq!(outcome(&run), Some(RunOutcome::Completed));
}

#[test]
fn events_after_end_change_nothing() {
    let mut run = tracker(TARGET);
    run.apply(&solver("DC", SolverStatus::Converged));
    run.apply(&ended(EndStatus::Completed));
    run.apply(&solver("DC", SolverStatus::NotConverged));
    run.apply(&state(HostState::Running));
    run.apply(&ended(EndStatus::RunError));
    assert_eq!(outcome(&run), Some(RunOutcome::Completed));
    assert_eq!(run.record().solver_results.len(), 1);
    assert_eq!(run.state(), RunState::Ended);
}

#[test]
fn record_stays_under_the_load_limit_with_worst_case_text() {
    let mut run = tracker(PLAIN);
    let long = "\u{1}\"\n".repeat(2000);
    for _ in 0..MAX_LOAD_ERRORS {
        run.apply(&RunEvent::LoadError(LoadErrorFrame {
            message: long.clone(),
            lines: (0..500).collect(),
        }));
    }
    run.apply(&RunEvent::Ended(RunEnd {
        status: EndStatus::LoadError,
        engine_status: None,
        plot_points_dropped: 0,
        reason: Some(long.clone()),
    }));
    let bytes = serde_json::to_vec(run.record()).expect("record serializes");
    assert!(
        (bytes.len() as u64) < MAX_RECORD_BYTES,
        "record is {} bytes",
        bytes.len()
    );
}
