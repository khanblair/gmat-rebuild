use engine_protocol::{
    HostFrame, SolverProgressFrame, SolverProgressState, SolverProgressVariable,
};

use crate::host::{RunEvent, to_run_event};

#[test]
fn solver_progress_frame_becomes_a_run_event() {
    let frame = SolverProgressFrame {
        name: "DC".to_owned(),
        solver_type: "DifferentialCorrector".to_owned(),
        iteration: 1,
        state: SolverProgressState::Nominal,
        is_final: false,
        status: None,
        variables: vec![SolverProgressVariable {
            name: "x".to_owned(),
            value: 0.5,
        }],
        goals: Vec::new(),
        objective: None,
        variables_truncated: false,
        goals_truncated: false,
        names_truncated: false,
        frames_dropped: false,
    };
    assert!(matches!(
        to_run_event(HostFrame::SolverProgress(frame)),
        Some(RunEvent::SolverProgress(_))
    ));
}
