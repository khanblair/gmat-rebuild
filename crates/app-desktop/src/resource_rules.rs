//! What the app knows about engine fields that the describe reply does not say: the legal
//! values of some fields, the integrator settings a script may set, defaults that only stand
//! for "unset", and the values a script writes in quotes.

use ui::components::{ANOMALY_TYPES, state_type_names};

/// The integrators of `base/factory/PropagatorFactory.cpp`. An ephemeris propagator has no
/// step settings.
const INTEGRATORS: [&str; 6] = [
    "RungeKutta89",
    "PrinceDormand78",
    "PrinceDormand45",
    "RungeKutta68",
    "RungeKutta56",
    "AdamsBashforthMoulton",
];

/// The settings a script gives a propagator's integrator. The engine lists them as read only
/// on a propagator it has just made, but a script sets them on the propagator.
const INTEGRATOR_SETTINGS: [&str; 6] = [
    "InitialStepSize",
    "Accuracy",
    "MinStep",
    "MaxStep",
    "MaxStepAttempts",
    "StopIfAccuracyIsViolated",
];

/// The legal values of a field whose engine entry lists none, or None when the full list is
/// not known. The lists are the ones GMAT's own setters accept.
pub(crate) fn known_choices(kind: &str, field: &str, field_type: &str) -> Option<Vec<String>> {
    let list: Vec<&str> = match (kind, field) {
        _ if field_type == "OnOff" => vec!["On", "Off"],
        ("Spacecraft", "DisplayStateType") => state_type_names(),
        ("Spacecraft", "AnomalyType") => ANOMALY_TYPES.to_vec(),
        // ODEModel.cpp.
        ("ForceModel", "ErrorControl") => {
            vec!["RSSStep", "RSSState", "LargestStep", "LargestState", "None"]
        }
        // DifferentialCorrector.cpp.
        ("DifferentialCorrector", "Algorithm") => {
            vec!["NewtonRaphson", "Broyden", "ModifiedBroyden"]
        }
        ("DifferentialCorrector", "DerivativeMethod") => vec![
            "ForwardDifference",
            "CentralDifference",
            "BackwardDifference",
        ],
        _ => return None,
    };
    Some(list.into_iter().map(str::to_owned).collect())
}

/// True for a propagator setting the user may change although the engine lists it as read
/// only. `integrator` is the propagator's `Type`.
pub(crate) fn settable(kind: &str, field: &str, integrator: &str) -> bool {
    if kind != "Propagator" || !INTEGRATORS.contains(&integrator) {
        return false;
    }
    INTEGRATOR_SETTINGS.contains(&field)
        || (integrator == "AdamsBashforthMoulton" && matches!(field, "LowerError" | "TargetError"))
}

/// A default that can be shown. The engine describes a type on a throwaway object, so a
/// default can carry that object's name, and an unset element reads as -999.999.
pub(crate) fn shown_default(default: Option<&str>) -> Option<String> {
    default
        .filter(|text| !text.contains("DescribeProbe") && *text != "-999.999")
        .map(str::to_owned)
}

/// True for a text field that a script holds in quotes.
fn is_quoted_field(kind: &str, field: &str) -> bool {
    matches!(
        (kind, field),
        ("Spacecraft", "Epoch") | ("ReportFile", "Filename")
    )
}

/// The script's value as the field shows it.
pub(crate) fn shown_value(kind: &str, field: &str, value: String) -> String {
    if !is_quoted_field(kind, field) {
        return value;
    }
    match value
        .strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
    {
        Some(inner) => inner.to_owned(),
        None => value,
    }
}

/// The typed value as the script holds it. An empty value stays empty.
pub(crate) fn written_value(kind: &str, field: &str, value: String) -> String {
    if !is_quoted_field(kind, field) || value.is_empty() {
        return value;
    }
    format!("'{}'", shown_value(kind, field, value))
}

#[cfg(test)]
#[path = "resource_rules_tests.rs"]
mod tests;
