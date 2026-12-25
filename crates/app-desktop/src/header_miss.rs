//! The words the header adds to a run that did not converge: the failed solver and the goal
//! that is furthest from its target, such as "DC missed by ECC 0.0019".

use app_core::run_progress::RunProgress;
use std::collections::HashMap;

use app_core::runs::RunRecord;
use engine_protocol::{SolverProgressFrame, SolverProgressGoal, SolverStatus};
use ui::components::escape_str;

use crate::goal_units::goal_unit;
use crate::record_sheet::number;

/// The note for `record`, or `None` when no failed solver left a goal that missed.
/// `tolerances` come from the script that ran, by goal name.
pub(crate) fn miss_note(
    record: &RunRecord,
    progress: &RunProgress,
    tolerances: &HashMap<String, f64>,
) -> Option<String> {
    let frame = progress
        .solvers
        .iter()
        .filter_map(|solver| solver.frames.last())
        .find(|frame| failed(record, frame))?;
    let goal = frame
        .goals
        .iter()
        .filter_map(|goal| Some((goal, distance(goal, tolerances)?)))
        .max_by(|a, b| a.1.total_cmp(&b.1))?
        .0;
    let short = goal.name.rsplit('.').next().unwrap_or(&goal.name);
    let mut note = format!(
        "{} missed by {} {}",
        escape_str(&frame.name),
        escape_str(short),
        number((goal.achieved - goal.desired).abs())
    );
    if let Some(unit) = goal_unit(&goal.name) {
        note = format!("{note} {unit}");
    }
    Some(note)
}

fn failed(record: &RunRecord, frame: &SolverProgressFrame) -> bool {
    frame.status == Some(SolverStatus::NotConverged)
        || record
            .solver_results
            .iter()
            .any(|result| result.name == frame.name && result.status == SolverStatus::NotConverged)
}

/// How badly a goal missed: in tolerances when the script states one, else relative to the
/// target. `None` for a goal that was met.
fn distance(goal: &SolverProgressGoal, tolerances: &HashMap<String, f64>) -> Option<f64> {
    let off = (goal.achieved - goal.desired).abs();
    let scale = match tolerances.get(&goal.name) {
        Some(&tolerance) if off <= tolerance => return None,
        Some(&tolerance) => tolerance,
        None => goal.desired.abs().max(1.0),
    };
    (off > 0.0 && off.is_finite()).then(|| off / scale)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use app_core::runs::{RunOutcome, RunRecord};
    use engine_protocol::{SolverProgressGoal, SolverStatus};

    use super::miss_note;
    use crate::run_test_support::solver_frame;

    /// The note from the frames the record itself holds.
    fn note(record: &RunRecord, tolerances: &HashMap<String, f64>) -> Option<String> {
        miss_note(record, &record.solver_progress, tolerances)
    }

    fn goal(name: &str, desired: f64, achieved: f64) -> SolverProgressGoal {
        SolverProgressGoal {
            name: name.to_owned(),
            desired,
            achieved,
            condition: 0,
        }
    }

    fn record(goals: Vec<SolverProgressGoal>, status: SolverStatus) -> RunRecord {
        let mut record = RunRecord::queued(
            "1".to_owned(),
            "a.script".to_owned(),
            String::new(),
            String::new(),
        );
        record.outcome = Some(RunOutcome::NotConverged);
        let mut frame = solver_frame("DC", 3, true, Some(status), 1.0);
        frame.goals = goals;
        record.solver_progress.push(&frame);
        record
    }

    #[test]
    fn the_goal_furthest_past_its_tolerance_is_named() {
        let goals = vec![
            goal("Sat.Earth.RMAG", 42165.0, 42165.2),
            goal("Sat.ECC", 0.0, 0.0019),
        ];
        let tolerances = HashMap::from([
            ("Sat.Earth.RMAG".to_owned(), 0.1),
            ("Sat.ECC".to_owned(), 0.0001),
        ]);
        let failed = record(goals.clone(), SolverStatus::NotConverged);
        assert_eq!(
            note(&failed, &tolerances).as_deref(),
            Some("DC missed by ECC 0.0019")
        );
        let solved = record(goals, SolverStatus::Converged);
        assert_eq!(note(&solved, &tolerances), None);
    }

    #[test]
    fn a_length_goal_has_its_unit() {
        let failed = record(
            vec![goal("Sat.RMAG", 7000.0, 7001.5)],
            SolverStatus::NotConverged,
        );
        assert_eq!(
            note(&failed, &HashMap::new()).as_deref(),
            Some("DC missed by RMAG 1.5 km")
        );
    }
}
