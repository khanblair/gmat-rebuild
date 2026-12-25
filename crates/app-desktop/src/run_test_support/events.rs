//! The events the scripted engine sends for each plan of a fake run.

use engine_client::{RunEnd, RunEvent};
use engine_protocol::{
    EndStatus, LoadErrorFrame, ReadyFrame, RunState as HostRunState, RunStateFrame,
    SolverProgressFrame, SolverProgressGoal, SolverProgressState, SolverProgressVariable,
    SolverResultFrame, SolverSource, SolverStatus,
};

use super::FakePlan;

pub(super) fn events_for_plan(plan: FakePlan) -> Option<Vec<RunEvent>> {
    match plan {
        FakePlan::Complete | FakePlan::Summarized | FakePlan::SummarizedSecond => Some(vec![
            RunEvent::Ready(ReadyFrame {
                version: "R2026a-fake".to_owned(),
            }),
            RunEvent::RunState(RunStateFrame {
                state: HostRunState::Running,
            }),
            RunEvent::SolverResult(SolverResultFrame {
                name: "DC1".to_owned(),
                status: SolverStatus::Converged,
                source: SolverSource::EngineStatus,
            }),
            RunEvent::Ended(RunEnd {
                status: EndStatus::Completed,
                engine_status: Some(1),
                plot_points_dropped: 0,
                reason: None,
            }),
        ]),
        FakePlan::NotConverged => Some(vec![
            RunEvent::Ready(ReadyFrame {
                version: "R2026a-fake".to_owned(),
            }),
            RunEvent::SolverResult(SolverResultFrame {
                name: "DC1".to_owned(),
                status: SolverStatus::NotConverged,
                source: SolverSource::EngineStatus,
            }),
            RunEvent::Ended(RunEnd {
                status: EndStatus::Completed,
                engine_status: Some(1),
                plot_points_dropped: 0,
                reason: Some("DC1 missed apogee by 120 km".to_owned()),
            }),
        ]),
        FakePlan::LoadErrorWithLines => Some(vec![
            RunEvent::LoadError(LoadErrorFrame {
                message: "Unknown object Sat\u{202E}".to_owned(),
                lines: vec![12, 18],
            }),
            RunEvent::Ended(RunEnd {
                status: EndStatus::LoadError,
                engine_status: Some(0),
                plot_points_dropped: 0,
                reason: Some("Script failed to load".to_owned()),
            }),
        ]),
        FakePlan::StayRunningUntilStop => None,
        FakePlan::ManySolvers(count) => Some(many_solver_events(count)),
        FakePlan::SolverFrames => Some(solver_frame_events()),
    }
}

/// One solver progress frame of the sample solver "DC" with one variable and one goal.
pub(crate) fn solver_frame(
    name: &str,
    iteration: u64,
    is_final: bool,
    status: Option<SolverStatus>,
    value: f64,
) -> SolverProgressFrame {
    SolverProgressFrame {
        name: name.to_owned(),
        solver_type: "DifferentialCorrector".to_owned(),
        iteration,
        state: if is_final {
            SolverProgressState::Finished
        } else {
            SolverProgressState::CheckingRun
        },
        is_final,
        status,
        variables: vec![SolverProgressVariable {
            name: "TOI.Element1".to_owned(),
            value,
        }],
        goals: vec![SolverProgressGoal {
            name: "Sat.Earth.RMAG".to_owned(),
            desired: 42165.0,
            achieved: value,
            condition: 0,
        }],
        objective: None,
        variables_truncated: false,
        goals_truncated: false,
        names_truncated: false,
        frames_dropped: false,
    }
}

fn solver_frame_events() -> Vec<RunEvent> {
    vec![
        RunEvent::Ready(ReadyFrame {
            version: "R2026a-fake".to_owned(),
        }),
        RunEvent::RunState(RunStateFrame {
            state: HostRunState::Running,
        }),
        RunEvent::SolverProgress(solver_frame("DC", 1, false, None, 0.5)),
        RunEvent::SolverProgress(solver_frame("DC", 2, false, None, 0.8)),
        RunEvent::SolverProgress(solver_frame(
            "DC",
            3,
            true,
            Some(SolverStatus::Converged),
            1.0,
        )),
        RunEvent::SolverResult(SolverResultFrame {
            name: "DC".to_owned(),
            status: SolverStatus::Converged,
            source: SolverSource::EngineStatus,
        }),
        RunEvent::Ended(RunEnd {
            status: EndStatus::Completed,
            engine_status: Some(1),
            plot_points_dropped: 0,
            reason: None,
        }),
    ]
}

fn many_solver_events(count: usize) -> Vec<RunEvent> {
    let mut events = Vec::with_capacity(count + 2);
    events.push(RunEvent::LoadError(LoadErrorFrame {
        message: "Missing include".to_owned(),
        lines: vec![7],
    }));
    for i in 0..count {
        events.push(RunEvent::SolverResult(SolverResultFrame {
            name: format!("Solver{i}"),
            status: SolverStatus::Converged,
            source: SolverSource::EngineStatus,
        }));
    }
    events.push(RunEvent::Ended(RunEnd {
        status: EndStatus::LoadError,
        engine_status: Some(0),
        plot_points_dropped: 0,
        reason: None,
    }));
    events
}
