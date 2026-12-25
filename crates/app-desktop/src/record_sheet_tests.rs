//! Tests of the sheet made from a saved run record.

use app_core::runs::{RunOutcome as CoreOutcome, RunRecord};
use engine_protocol::{
    LoadErrorFrame, SolverProgressFrame, SolverProgressGoal, SolverProgressState, SolverStatus,
};
use ui::components::{GoalStatus, RunOutcome};

use super::{SheetContext, achieve_tolerances, clock, millis, number, record_sheet};

const SCRIPT: &str = "  Achieve 'Achieve RMAG' DC(Sat.Earth.RMAG = 42165, {Tolerance = 0.1});
  Achieve DC(Sat.Earth.ECC = 0.0, {Tolerance = 0.0001});";

fn record(outcome: CoreOutcome) -> RunRecord {
    let mut record = RunRecord::queued(
        "id-1".to_owned(),
        "Hohmann.script".to_owned(),
        "digest".to_owned(),
        "2026-12-25T05:22:48.958Z".to_owned(),
    );
    record.outcome = Some(outcome);
    record.ended = Some("2026-12-25T05:22:49.108Z".to_owned());
    record.engine_version = Some("R2026a".to_owned());
    record
}

fn frame(status: SolverStatus) -> SolverProgressFrame {
    let goal = |name: &str, desired, achieved| SolverProgressGoal {
        name: name.to_owned(),
        desired,
        achieved,
        condition: 0,
    };
    SolverProgressFrame {
        name: "DC".to_owned(),
        solver_type: "DifferentialCorrector".to_owned(),
        iteration: 3,
        state: SolverProgressState::Finished,
        is_final: true,
        status: Some(status),
        variables: Vec::new(),
        goals: vec![
            goal("Sat.Earth.RMAG", 42165.0, 42000.0),
            goal("Sat.Earth.ECC", 0.0, 0.00001),
        ],
        objective: None,
        variables_truncated: false,
        goals_truncated: false,
        names_truncated: false,
        frames_dropped: false,
    }
}

fn sheet(record: &RunRecord, script: Option<&str>) -> ui::components::RecordSheet {
    let context = SheetContext {
        number: Some(1),
        outcome: RunOutcome::NotConverged,
        script,
        processor: "arm64",
        catalog: None,
    };
    record_sheet(record, &context)
}

#[test]
fn a_missed_goal_is_judged_by_the_scripts_tolerance() {
    let mut record = record(CoreOutcome::NotConverged);
    record
        .solver_progress
        .push(&frame(SolverStatus::NotConverged));
    let solver = &sheet(&record, Some(SCRIPT)).solvers[0];
    assert_eq!(solver.converged, Some(false));
    assert_eq!(solver.goals[0].status, GoalStatus::Missed("165".to_owned()));
    assert_eq!(solver.goals[1].status, GoalStatus::Met);
}

#[test]
fn without_the_script_a_failed_solver_claims_no_goal_met() {
    let mut record = record(CoreOutcome::NotConverged);
    record
        .solver_progress
        .push(&frame(SolverStatus::NotConverged));
    let goals = &sheet(&record, None).solvers[0].goals;
    assert!(goals.iter().all(|goal| goal.tolerance.is_none()));
    assert!(
        goals
            .iter()
            .all(|goal| matches!(goal.status, GoalStatus::Unknown(_)))
    );
}

#[test]
fn a_load_error_shows_its_message_and_line() {
    let mut record = record(CoreOutcome::LoadError);
    record.load_errors.push(LoadErrorFrame {
        message: "bad field".to_owned(),
        lines: vec![12],
    });
    let error = sheet(&record, None).error.expect("an error box");
    assert_eq!(error.title, "The script did not load");
    assert_eq!(error.messages, ["Line 12: bad field"]);
    assert_eq!(error.line, Some(12));
}

#[test]
fn facts_hold_the_engine_the_duration_and_the_folder() {
    let rows = sheet(&record(CoreOutcome::Completed), None).rows;
    let value = |label: &str| {
        rows.iter()
            .find(|(name, _)| name == label)
            .map(|(_, value)| value.as_str())
    };
    assert_eq!(
        value("Engine"),
        Some("GMAT R2026a, arm64, sandboxed run host")
    );
    assert_eq!(value("Duration"), Some("0.1 s"));
    assert_eq!(value("Run folder"), Some(".gmat-rebuild/runs/id-1/"));
}

#[test]
fn small_helpers() {
    assert_eq!(achieve_tolerances(SCRIPT).len(), 2);
    assert_eq!(number(42_165.001_590), "42,165.00159");
    assert_eq!(number(3.275e-8), "3.275e-8");
    assert_eq!(
        clock("2026-12-25T05:22:48.958Z").as_deref(),
        Some("05:22:48 UTC")
    );
    assert_eq!(millis("1970-01-01T00:00:01Z"), Some(1000));
    let midnight = millis("2026-03-01T00:00:00Z").expect("a time");
    assert_eq!(
        midnight - millis("2026-02-28T23:59:59Z").expect("a time"),
        1000
    );
}

#[test]
fn turned_off_plugins_show_only_when_there_are_any() {
    let mut record = record(CoreOutcome::Completed);
    let row = |record: &RunRecord| {
        sheet(record, None)
            .rows
            .into_iter()
            .find(|(name, _)| name == "Plugins off")
    };
    assert_eq!(row(&record), None);
    record.plugins_off = vec![
        "libGmatEstimation".to_owned(),
        "libTLEPropagator".to_owned(),
    ];
    assert_eq!(
        row(&record).map(|(_, names)| names).as_deref(),
        Some("libGmatEstimation, libTLEPropagator")
    );
}
