//! Groups command types by GMAT's category filter, for the add list and the "+" menu. The groups
//! follow GMAT's own mission tree filter, as `category_of` does in `app-desktop`.

/// The category filter group of a command type. A type not listed here is `Other`.
pub(super) fn category_of_type(type_name: &str) -> &'static str {
    match type_name {
        "Propagate" | "Maneuver" | "BeginFiniteBurn" | "EndFiniteBurn" => "Physics",
        "Target" | "Vary" | "Achieve" | "Optimize" | "Minimize" | "NonlinearConstraint" => "Solver",
        "BeginScript" => "Script",
        "If" | "For" | "While" => "Control",
        "Report" => "Report",
        "Assignment" => "Equation",
        "ClearPlot" | "MarkPoint" | "PenUp" | "PenDown" | "Toggle" => "Plot",
        "CallGmatFunction" | "CallMatlabFunction" | "Save" | "SaveMission" => "Call",
        _ => "Other",
    }
}

/// The types grouped by category, in the order each category first appears. Types keep their
/// order inside a category.
pub(super) fn grouped_types(types: &[String]) -> Vec<(&'static str, Vec<String>)> {
    let mut groups: Vec<(&'static str, Vec<String>)> = Vec::new();
    for type_name in types {
        let category = category_of_type(type_name);
        match groups.iter_mut().find(|(name, _)| *name == category) {
            Some((_, names)) => names.push(type_name.clone()),
            None => groups.push((category, vec![type_name.clone()])),
        }
    }
    groups
}
