//! Type-14 solver progress payloads.

use serde::ser::Serializer;
use serde::{Deserialize, Deserializer, Serialize};

use crate::SolverStatus;

pub const MAX_SOLVER_PROGRESS_ITEMS: usize = 256;
pub const MAX_SOLVER_PROGRESS_NAME_BYTES: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SolverProgressState {
    Nominal,
    CheckingRun,
    Finished,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolverProgressVariable {
    pub name: String,
    #[serde(
        deserialize_with = "deserialize_solver_f64",
        serialize_with = "serialize_solver_f64"
    )]
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolverProgressGoal {
    pub name: String,
    #[serde(
        deserialize_with = "deserialize_solver_f64",
        serialize_with = "serialize_solver_f64"
    )]
    pub desired: f64,
    #[serde(
        deserialize_with = "deserialize_solver_f64",
        serialize_with = "serialize_solver_f64"
    )]
    pub achieved: f64,
    pub condition: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolverProgressObjective {
    pub name: String,
    #[serde(
        deserialize_with = "deserialize_solver_f64",
        serialize_with = "serialize_solver_f64"
    )]
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolverProgressFrame {
    pub name: String,
    #[serde(rename = "type")]
    pub solver_type: String,
    pub iteration: u64,
    pub state: SolverProgressState,
    #[serde(rename = "final")]
    pub is_final: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<SolverStatus>,
    pub variables: Vec<SolverProgressVariable>,
    pub goals: Vec<SolverProgressGoal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objective: Option<SolverProgressObjective>,
    pub variables_truncated: bool,
    pub goals_truncated: bool,
    pub names_truncated: bool,
    pub frames_dropped: bool,
}

impl SolverProgressFrame {
    #[must_use]
    pub fn exceeded_bound(&self) -> Option<(&'static str, usize, usize)> {
        if self.variables.len() > MAX_SOLVER_PROGRESS_ITEMS {
            return Some(("variables", MAX_SOLVER_PROGRESS_ITEMS, self.variables.len()));
        }
        if self.goals.len() > MAX_SOLVER_PROGRESS_ITEMS {
            return Some(("goals", MAX_SOLVER_PROGRESS_ITEMS, self.goals.len()));
        }
        None
    }

    pub fn bound_names(&mut self) {
        self.names_truncated |= bound_name(&mut self.name);
        self.names_truncated |= bound_name(&mut self.solver_type);
        for variable in &mut self.variables {
            self.names_truncated |= bound_name(&mut variable.name);
        }
        for goal in &mut self.goals {
            self.names_truncated |= bound_name(&mut goal.name);
        }
        if let Some(objective) = &mut self.objective {
            self.names_truncated |= bound_name(&mut objective.name);
        }
    }
}

fn bound_name(name: &mut String) -> bool {
    if name.len() <= MAX_SOLVER_PROGRESS_NAME_BYTES {
        return false;
    }
    let mut boundary = MAX_SOLVER_PROGRESS_NAME_BYTES;
    while !name.is_char_boundary(boundary) {
        boundary -= 1;
    }
    name.truncate(boundary);
    true
}

fn deserialize_solver_f64<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    match value {
        serde_json::Value::Number(number) => number
            .as_f64()
            .ok_or_else(|| serde::de::Error::custom("solver number is not a finite f64")),
        serde_json::Value::String(value) => match value.as_str() {
            "NaN" => Ok(f64::NAN),
            "Infinity" => Ok(f64::INFINITY),
            "-Infinity" => Ok(f64::NEG_INFINITY),
            _ => Err(serde::de::Error::custom("invalid solver special number")),
        },
        _ => Err(serde::de::Error::custom(
            "solver value must be a number or special string",
        )),
    }
}

fn serialize_solver_f64<S>(value: &f64, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    if value.is_nan() {
        serializer.serialize_str("NaN")
    } else if value.is_infinite() {
        serializer.serialize_str(if value.is_sign_negative() {
            "-Infinity"
        } else {
            "Infinity"
        })
    } else {
        serializer.serialize_f64(*value)
    }
}
