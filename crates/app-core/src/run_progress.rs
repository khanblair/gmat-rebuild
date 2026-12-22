//! Solver progress kept for one run.
//!
//! Each solver keeps its first progress frame, final frames while room allows,
//! and its newest frames. Non-final middle frames are evicted first.

use std::collections::HashSet;

use engine_protocol::{
    SolverProgressFrame, SolverProgressGoal, SolverProgressObjective, SolverProgressVariable,
    SolverStatus,
};
use serde::{Deserialize, Serialize};

use crate::runs::{MAX_NAME_CHARS, truncate_chars};

/// Most progress frames kept for one solver.
pub const MAX_SOLVER_PROGRESS_FRAMES: usize = 8;
/// Most solver progress streams kept for one run.
pub const MAX_SOLVER_PROGRESS_SOLVERS: usize = 64;

/// Progress frames for one solver, with the number of evicted middle frames.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolverProgress {
    pub name: String,
    pub frames: Vec<SolverProgressFrame>,
    pub dropped: u64,
}

/// Bounded progress for all solvers in a run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunProgress {
    pub solvers: Vec<SolverProgress>,
    pub solvers_dropped: u64,
    #[serde(skip)]
    dropped_solver_names: HashSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SolverProgressSummary {
    pub name: String,
    pub frames_kept: usize,
    pub iteration: u64,
    pub status: Option<SolverStatus>,
}

impl SolverProgress {
    /// Adds a frame. When full, the oldest non-final frame after the first goes.
    fn push(&mut self, frame: SolverProgressFrame) {
        if self.frames.len() >= MAX_SOLVER_PROGRESS_FRAMES {
            self.evict_middle_frame();
        }
        self.frames.push(frame);
    }

    fn evict_middle_frame(&mut self) {
        let index = self
            .frames
            .iter()
            .enumerate()
            .skip(1)
            .find(|(_, kept)| !kept.is_final)
            .map_or(1, |(index, _)| index);
        self.frames.remove(index);
        self.dropped += 1;
    }
}

impl RunProgress {
    #[must_use]
    pub fn new() -> Self {
        Self {
            solvers: Vec::new(),
            solvers_dropped: 0,
            dropped_solver_names: HashSet::new(),
        }
    }

    /// Keeps a normalized progress frame and evicts only middle frames.
    pub fn push(&mut self, frame: &SolverProgressFrame) {
        let frame = normalized(frame);
        if let Some(solver) = self.solvers.iter_mut().find(|item| item.name == frame.name) {
            solver.push(frame);
            return;
        }
        if self.solvers.len() >= MAX_SOLVER_PROGRESS_SOLVERS {
            if self.dropped_solver_names.insert(frame.name) {
                self.solvers_dropped += 1;
            }
            return;
        }
        self.solvers.push(SolverProgress {
            name: frame.name.clone(),
            frames: vec![frame],
            dropped: 0,
        });
    }

    #[must_use]
    pub fn summaries(&self) -> Vec<SolverProgressSummary> {
        self.solvers
            .iter()
            .filter_map(|solver| {
                solver.frames.last().map(|newest| SolverProgressSummary {
                    name: solver.name.clone(),
                    frames_kept: solver.frames.len(),
                    iteration: newest.iteration,
                    status: newest.status,
                })
            })
            .collect()
    }
}

impl Default for RunProgress {
    fn default() -> Self {
        Self::new()
    }
}

fn normalized(frame: &SolverProgressFrame) -> SolverProgressFrame {
    SolverProgressFrame {
        name: truncate_chars(&frame.name, MAX_NAME_CHARS),
        solver_type: truncate_chars(&frame.solver_type, MAX_NAME_CHARS),
        iteration: frame.iteration,
        state: frame.state,
        is_final: frame.is_final,
        status: frame.status,
        variables: frame
            .variables
            .iter()
            .map(|variable| SolverProgressVariable {
                name: truncate_chars(&variable.name, MAX_NAME_CHARS),
                value: variable.value,
            })
            .collect(),
        goals: frame
            .goals
            .iter()
            .map(|goal| SolverProgressGoal {
                name: truncate_chars(&goal.name, MAX_NAME_CHARS),
                desired: goal.desired,
                achieved: goal.achieved,
                condition: goal.condition,
            })
            .collect(),
        objective: frame
            .objective
            .as_ref()
            .map(|objective| SolverProgressObjective {
                name: truncate_chars(&objective.name, MAX_NAME_CHARS),
                value: objective.value,
            }),
        variables_truncated: frame.variables_truncated,
        goals_truncated: frame.goals_truncated,
        names_truncated: frame.names_truncated,
        frames_dropped: frame.frames_dropped,
    }
}
