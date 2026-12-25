//! What the app can say about a solver beyond its progress frames: the mission command that
//! drives it, and the most iterations it may take.

use app_core::engine_catalog::Catalog;

const LIMIT_FIELD: &str = "MaximumIterations";

/// The mission command that drives a solver of this type, when one does.
pub(crate) fn solver_command(solver_type: &str) -> Option<&'static str> {
    match solver_type {
        "DifferentialCorrector" => Some("Target"),
        "Yukon" | "SNOPT" | "FminconOptimizer" | "VF13ad" => Some("Optimize"),
        _ => None,
    }
}

/// The most iterations `solver` may take in `script`: what the script sets, or else the engine's
/// default for its type. `None` when the script does not create the solver (it may come from an
/// include file) or changes the limit inside the mission sequence.
pub(crate) fn iteration_limit(
    script: &str,
    solver: &str,
    catalog: Option<&Catalog>,
) -> Option<u64> {
    let target = format!("{solver}.{LIMIT_FIELD}");
    let mut kind = None;
    let mut set = None;
    let mut in_sequence = false;
    for line in script.lines() {
        let code = line.split('%').next().unwrap_or_default();
        let words: Vec<&str> = code.split([' ', '\t', ',', ';']).collect();
        let words: Vec<&str> = words.into_iter().filter(|w| !w.is_empty()).collect();
        match words.as_slice() {
            ["BeginMissionSequence"] => in_sequence = true,
            ["Create", of, names @ ..] if names.contains(&solver) => kind = Some((*of).to_owned()),
            _ => {
                let assignment = code.trim().strip_prefix("GMAT ").unwrap_or(code.trim());
                let Some((left, right)) = assignment.split_once('=') else {
                    continue;
                };
                if left.trim() != target {
                    continue;
                }
                if in_sequence {
                    return None;
                }
                set = right.trim().trim_end_matches(';').trim().parse().ok();
            }
        }
    }
    let kind = kind?;
    set.or_else(|| {
        let fields = catalog?.fields(&kind)?;
        let field = fields.iter().find(|field| field.name == LIMIT_FIELD)?;
        field.default.as_deref()?.parse().ok()
    })
}

#[cfg(test)]
mod tests {
    use super::iteration_limit;

    const SCRIPT: &str = "Create DifferentialCorrector DC;\nGMAT DC.MaximumIterations = 7;\n\
                          BeginMissionSequence;\nTarget DC;\n";

    #[test]
    fn the_scripts_setting_is_the_limit() {
        assert_eq!(iteration_limit(SCRIPT, "DC", None), Some(7));
    }

    #[test]
    fn an_unknown_solver_or_a_changed_limit_gives_none() {
        assert_eq!(iteration_limit(SCRIPT, "Other", None), None);
        let changed = format!("{SCRIPT}GMAT DC.MaximumIterations = 3;\n");
        assert_eq!(iteration_limit(&changed, "DC", None), None);
        // With no engine catalog the default is not known.
        let unset = "Create DifferentialCorrector DC;\n% DC.MaximumIterations = 9;\n";
        assert_eq!(iteration_limit(unset, "DC", None), None);
    }
}
