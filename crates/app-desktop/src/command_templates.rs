//! Command templates for the mission tree's add menu. A template is one complete statement, or a
//! balanced block, that loads as it is. Each one uses resources already in the mission, so it is
//! offered only when those resources exist.

use crate::resource_ops::ResourceRecord;

/// The command types the add menu may offer, in menu order. A type is listed only when its
/// template can be written from the mission's resources.
pub(crate) const ADDABLE_TYPES: &[&str] = &[
    "Propagate",
    "Maneuver",
    "BeginFiniteBurn",
    "EndFiniteBurn",
    "BeginFileThrust",
    "EndFileThrust",
    "Target",
    "Optimize",
    "Report",
    "Write",
    "Toggle",
    "ClearPlot",
    "Assignment",
    "If",
    "For",
    "While",
    "BeginScript",
    "Stop",
    "CommandEcho",
    "Global",
];

/// The command types the tree's add menu offers.
pub(crate) fn addable_command_types(resources: &[ResourceRecord]) -> Vec<String> {
    ADDABLE_TYPES
        .iter()
        .filter(|kind| command_template(kind, resources).is_some())
        .map(|kind| (*kind).to_string())
        .collect()
}

fn first_resource<'a>(resources: &'a [ResourceRecord], kind: &str) -> Option<&'a str> {
    resources
        .iter()
        .find(|record| record.type_name == kind)
        .map(|record| record.name.as_str())
}

/// A complete statement or balanced block using resources already in the mission.
pub(crate) fn command_template(type_name: &str, resources: &[ResourceRecord]) -> Option<String> {
    statement_template(type_name, resources).or_else(|| block_template(type_name, resources))
}

/// Templates for commands that take no block: one line each.
fn statement_template(type_name: &str, resources: &[ResourceRecord]) -> Option<String> {
    let spacecraft = first_resource(resources, "Spacecraft");
    let text = match type_name {
        "Propagate" => format!(
            "Propagate {}({}) {{{}.ElapsedSecs = 60}};",
            first_resource(resources, "Propagator")?,
            spacecraft?,
            spacecraft?
        ),
        "Maneuver" => format!(
            "Maneuver {}({});",
            first_resource(resources, "ImpulsiveBurn")?,
            spacecraft?
        ),
        "BeginFiniteBurn" => format!(
            "BeginFiniteBurn {}({});",
            first_resource(resources, "FiniteBurn")?,
            spacecraft?
        ),
        "EndFiniteBurn" => format!(
            "EndFiniteBurn {}({});",
            first_resource(resources, "FiniteBurn")?,
            spacecraft?
        ),
        "BeginFileThrust" => format!(
            "BeginFileThrust {}({});",
            first_resource(resources, "ThrustHistoryFile")?,
            spacecraft?
        ),
        "EndFileThrust" => format!(
            "EndFileThrust {}({});",
            first_resource(resources, "ThrustHistoryFile")?,
            spacecraft?
        ),
        "Report" => format!(
            "Report {} {}.ElapsedSecs;",
            first_resource(resources, "ReportFile")?,
            spacecraft?
        ),
        "Write" => format!("Write {};", spacecraft?),
        "Toggle" => format!("Toggle {} On;", first_resource(resources, "OrbitView")?),
        "ClearPlot" => format!("ClearPlot {};", first_resource(resources, "XYPlot")?),
        "Assignment" => format!("{} = 1;", first_resource(resources, "Variable")?),
        "Stop" => "Stop;".to_string(),
        "CommandEcho" => "CommandEcho On;".to_string(),
        "Global" => format!("Global {};", spacecraft?),
        _ => return None,
    };
    Some(text)
}

/// Templates for block commands. Each one is closed by its end line.
fn block_template(type_name: &str, resources: &[ResourceRecord]) -> Option<String> {
    let spacecraft = first_resource(resources, "Spacecraft");
    match type_name {
        "If" => Some(format!("If {}.ElapsedSecs > 0;\nEndIf;", spacecraft?)),
        "For" => Some(format!(
            "For {} = 1:1:2;\nEndFor;",
            first_resource(resources, "Variable")?
        )),
        "While" => Some(format!(
            "While {}.ElapsedSecs < 60;\nEndWhile;",
            spacecraft?
        )),
        "BeginScript" => Some("BeginScript;\nEndScript;".to_string()),
        "Target" => target_block(resources),
        "Optimize" => optimize_block(resources),
        _ => None,
    }
}

/// A differential corrector block. `Vary` and `Achieve` are accepted only inside a solver block.
fn target_block(resources: &[ResourceRecord]) -> Option<String> {
    let corrector = first_resource(resources, "DifferentialCorrector")?;
    let propagator = first_resource(resources, "Propagator")?;
    let spacecraft = first_resource(resources, "Spacecraft")?;
    Some(format!(
        "Target {corrector} {{SolveMode = Solve, ExitMode = DiscardAndContinue, ShowProgressWindow = false}};\n\
         Vary {corrector}({spacecraft}.X = 7000, {{Perturbation = 0.001, Lower = -1e6, Upper = 1e6, MaxStep = 1000}});\n\
         Propagate {propagator}({spacecraft}) {{{spacecraft}.ElapsedSecs = 60}};\n\
         Achieve {corrector}({spacecraft}.X = 7000, {{Tolerance = 0.001}});\n\
         EndTarget;"
    ))
}

/// An optimizer block. `Vary`, `Minimize` and `NonlinearConstraint` are accepted only inside it.
fn optimize_block(resources: &[ResourceRecord]) -> Option<String> {
    let optimizer = first_resource(resources, "Yukon")?;
    let propagator = first_resource(resources, "Propagator")?;
    let spacecraft = first_resource(resources, "Spacecraft")?;
    Some(format!(
        "Optimize {optimizer} {{SolveMode = Solve, ExitMode = DiscardAndContinue, ShowProgressWindow = false}};\n\
         Vary {optimizer}({spacecraft}.X = 7000, {{Perturbation = 0.001, Lower = -1e6, Upper = 1e6, MaxStep = 1000}});\n\
         Propagate {propagator}({spacecraft}) {{{spacecraft}.ElapsedSecs = 60}};\n\
         Minimize {optimizer}({spacecraft}.X);\n\
         NonlinearConstraint {optimizer}({spacecraft}.Y = 0);\n\
         EndOptimize;"
    ))
}
