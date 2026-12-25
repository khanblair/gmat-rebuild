//! Which solver results of a run are worth showing. A run that was stopped or failed still
//! reports every solver, so one with no recorded iteration never ran there, and its "did not
//! converge" says nothing about it.

use app_core::runs::{RunOutcome, RunRecord};
use engine_protocol::{SolverResultFrame, SolverStatus};

pub(crate) fn shown_results(record: &RunRecord) -> impl Iterator<Item = &SolverResultFrame> {
    let cut_short = matches!(
        record.outcome,
        Some(RunOutcome::Stopped | RunOutcome::RunError)
    );
    record.solver_results.iter().filter(move |result| {
        !cut_short || result.status != SolverStatus::NotConverged || ran(record, &result.name)
    })
}

/// True when the run holds at least one iteration of the solver.
fn ran(record: &RunRecord, name: &str) -> bool {
    let frames = record
        .solver_progress
        .solvers
        .iter()
        .any(|solver| solver.name == name && !solver.frames.is_empty());
    frames
        || record
            .solver_progress_summary
            .iter()
            .any(|solver| solver.name == name)
}

#[cfg(test)]
mod tests {
    use app_core::runs::{RunOutcome, RunRecord};
    use engine_protocol::{SolverResultFrame, SolverSource, SolverStatus};

    use super::shown_results;

    fn record(outcome: RunOutcome, status: SolverStatus) -> RunRecord {
        let mut record = RunRecord::queued(
            "1".to_owned(),
            "a.script".to_owned(),
            String::new(),
            String::new(),
        );
        record.outcome = Some(outcome);
        record.solver_results = vec![SolverResultFrame {
            name: "DC".to_owned(),
            status,
            source: SolverSource::EngineStatus,
        }];
        record
    }

    #[test]
    fn a_solver_that_never_ran_in_a_cut_run_is_not_reported_as_failed() {
        for outcome in [RunOutcome::Stopped, RunOutcome::RunError] {
            let cut = record(outcome, SolverStatus::NotConverged);
            assert_eq!(shown_results(&cut).count(), 0, "{outcome:?}");
        }
        let failed = record(RunOutcome::NotConverged, SolverStatus::NotConverged);
        assert_eq!(shown_results(&failed).count(), 1);
        let solved = record(RunOutcome::Stopped, SolverStatus::Converged);
        assert_eq!(shown_results(&solved).count(), 1);
    }
}
