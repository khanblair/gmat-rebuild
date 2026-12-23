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
    "Set",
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
    "MarkPoint",
    "PenUp",
    "PenDown",
    "UpdateDynamicData",
    "FindEvents",
    "RunSimulator",
    "RunEstimator",
    "RunSmoother",
    "CallPythonFunction",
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
        "Set" => format!(
            "Set {} {};",
            spacecraft?,
            first_resource(resources, "FileInterface")?
        ),
        "Toggle" => format!("Toggle {} On;", first_resource(resources, "OrbitView")?),
        "ClearPlot" => format!("ClearPlot {};", first_resource(resources, "XYPlot")?),
        "Assignment" => format!("{} = 1;", first_resource(resources, "Variable")?),
        "Stop" => "Stop;".to_string(),
        "CommandEcho" => "CommandEcho On;".to_string(),
        "Global" => format!("Global {};", spacecraft?),
        _ => return plot_or_run_statement(type_name, resources),
    };
    Some(text)
}

/// Templates for plot display, event, estimation and function call commands. Each names the first
/// resource of the type it needs, so it is offered only when that resource is in the mission.
fn plot_or_run_statement(type_name: &str, resources: &[ResourceRecord]) -> Option<String> {
    let text = match type_name {
        "MarkPoint" => format!("MarkPoint {};", first_resource(resources, "XYPlot")?),
        "PenUp" => format!("PenUp {};", first_plot(resources)?),
        "PenDown" => format!("PenDown {};", first_plot(resources)?),
        "UpdateDynamicData" => format!(
            "UpdateDynamicData {};",
            first_resource(resources, "DynamicDataDisplay")?
        ),
        "FindEvents" => format!("FindEvents {};", first_locator(resources)?),
        "RunSimulator" => format!("RunSimulator {};", first_resource(resources, "Simulator")?),
        "RunEstimator" => format!(
            "RunEstimator {};",
            first_resource(resources, "BatchEstimator")?
        ),
        "RunSmoother" => format!("RunSmoother {};", first_resource(resources, "Smoother")?),
        "CallPythonFunction" => format!(
            "[{}] = Python.time.time;",
            first_resource(resources, "Variable")?
        ),
        _ => return None,
    };
    Some(text)
}

/// The first plot the engine's PenUp and PenDown accept, in the order the mission lists its kinds.
fn first_plot(resources: &[ResourceRecord]) -> Option<&str> {
    [
        "XYPlot",
        "OrbitView",
        "GroundTrackPlot",
        "OpenFramesInterface",
    ]
    .iter()
    .find_map(|kind| first_resource(resources, kind))
}

/// The first event locator that FindEvents accepts.
fn first_locator(resources: &[ResourceRecord]) -> Option<&str> {
    ["EclipseLocator", "ContactLocator"]
        .iter()
        .find_map(|kind| first_resource(resources, kind))
}

/// Solver commands that GMAT accepts only inside a block. The block is named by its kind
/// (`Target` or `Optimize`) and its name, which is the solver the command is written against.
const SOLVER_TYPES: &[&str] = &["Vary", "Achieve", "Minimize", "NonlinearConstraint"];

/// The solver commands the add menu may offer inside a block of this kind. Empty for any other
/// block, and empty when the mission has no spacecraft to vary.
pub(crate) fn solver_types_for_block(
    block_kind: &str,
    resources: &[ResourceRecord],
) -> Vec<String> {
    let allowed: &[&str] = match block_kind {
        "Target" => &["Vary", "Achieve"],
        "Optimize" => &["Vary", "Minimize", "NonlinearConstraint"],
        _ => &[],
    };
    if first_resource(resources, "Spacecraft").is_none() {
        return Vec::new();
    }
    allowed.iter().map(|kind| (*kind).to_string()).collect()
}

/// A template for a solver command inside a block. `enclosing` is the block's kind and name. The
/// text is None when the command is not a solver command, when the block is the wrong kind, or
/// when the mission has no spacecraft.
pub(crate) fn solver_template(
    type_name: &str,
    resources: &[ResourceRecord],
    enclosing: Option<(&str, &str)>,
) -> Option<String> {
    if !SOLVER_TYPES.contains(&type_name) {
        return None;
    }
    let (block_kind, solver) = enclosing?;
    if !solver_types_for_block(block_kind, resources)
        .iter()
        .any(|kind| kind == type_name)
    {
        return None;
    }
    let spacecraft = first_resource(resources, "Spacecraft")?;
    let vary = format!(
        "Vary {solver}({spacecraft}.X = 7000, {{Perturbation = 0.001, Lower = -1e6, Upper = 1e6, MaxStep = 1000}});"
    );
    let text = match type_name {
        "Vary" => vary,
        "Achieve" => format!("Achieve {solver}({spacecraft}.X = 7000, {{Tolerance = 0.001}});"),
        "Minimize" => format!("Minimize {solver}({spacecraft}.X);"),
        "NonlinearConstraint" => format!("NonlinearConstraint {solver}({spacecraft}.Y = 0);"),
        _ => return None,
    };
    Some(text)
}

/// The template for a command at a place. `enclosing` is the kind and name of the block the place
/// is inside, or None at the top level. Solver commands use it; other commands ignore it.
pub(crate) fn command_template_at(
    type_name: &str,
    resources: &[ResourceRecord],
    enclosing: Option<(&str, &str)>,
) -> Option<String> {
    solver_template(type_name, resources, enclosing)
        .or_else(|| command_template(type_name, resources))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn record(type_name: &str, name: &str) -> ResourceRecord {
        ResourceRecord {
            name: name.to_string(),
            type_name: type_name.to_string(),
            include: None,
        }
    }

    #[test]
    fn a_plot_or_run_command_without_its_resource_is_not_offered() {
        let offered = addable_command_types(&[record("Spacecraft", "Sat")]);
        for kind in [
            "MarkPoint",
            "PenUp",
            "PenDown",
            "UpdateDynamicData",
            "FindEvents",
            "RunSimulator",
            "RunEstimator",
            "RunSmoother",
        ] {
            assert!(
                !offered.iter().any(|item| item == kind),
                "{kind} is offered without its resource"
            );
        }
    }

    #[test]
    fn a_plot_or_run_command_with_its_resource_is_offered_with_that_resource() {
        let resources = [record("XYPlot", "XY"), record("Simulator", "Sim")];
        let offered = addable_command_types(&resources);
        assert!(offered.iter().any(|item| item == "MarkPoint"));
        assert!(offered.iter().any(|item| item == "RunSimulator"));
        assert_eq!(
            command_template("MarkPoint", &resources).as_deref(),
            Some("MarkPoint XY;")
        );
        assert_eq!(
            command_template("RunSimulator", &resources).as_deref(),
            Some("RunSimulator Sim;")
        );
    }

    #[test]
    fn a_plot_command_uses_the_first_plot_kind_the_engine_accepts() {
        let resources = [
            record("GroundTrackPlot", "GTP"),
            record("OrbitView", "View"),
        ];
        assert_eq!(
            command_template("PenUp", &resources).as_deref(),
            Some("PenUp View;")
        );
    }

    #[test]
    fn a_solver_command_is_offered_only_inside_the_block_kind_that_accepts_it() {
        let resources = [record("Spacecraft", "Sat")];
        let target = Some(("Target", "DC1"));
        let optimize = Some(("Optimize", "Opt"));
        assert_eq!(
            command_template_at("Achieve", &resources, target).as_deref(),
            Some("Achieve DC1(Sat.X = 7000, {Tolerance = 0.001});")
        );
        assert_eq!(
            command_template_at("Minimize", &resources, optimize).as_deref(),
            Some("Minimize Opt(Sat.X);")
        );
        assert!(command_template_at("Achieve", &resources, optimize).is_none());
        assert!(command_template_at("Minimize", &resources, target).is_none());
        assert!(command_template_at("Vary", &resources, None).is_none());
        assert!(command_template_at("Vary", &resources, Some(("If", "x"))).is_none());
    }

    #[test]
    fn solver_types_need_a_spacecraft_and_the_matching_block() {
        let with_sat = [record("Spacecraft", "Sat")];
        assert_eq!(
            solver_types_for_block("Target", &with_sat),
            vec!["Vary".to_string(), "Achieve".to_string()]
        );
        assert_eq!(
            solver_types_for_block("Optimize", &with_sat),
            vec![
                "Vary".to_string(),
                "Minimize".to_string(),
                "NonlinearConstraint".to_string()
            ]
        );
        assert!(solver_types_for_block("Target", &[]).is_empty());
        assert!(solver_types_for_block("If", &with_sat).is_empty());
    }

    #[test]
    fn set_loads_a_file_interface_into_a_spacecraft() {
        let resources = [record("Spacecraft", "Sat"), record("FileInterface", "tvhf")];
        assert_eq!(
            command_template("Set", &resources).as_deref(),
            Some("Set Sat tvhf;")
        );
        assert!(addable_command_types(&resources).contains(&"Set".to_string()));
    }

    #[test]
    fn set_is_not_offered_without_a_file_interface() {
        let resources = [record("Spacecraft", "Sat")];
        assert_eq!(command_template("Set", &resources), None);
        assert!(!addable_command_types(&resources).contains(&"Set".to_string()));
    }
}
