//! The spacecraft state sets of GMAT: which element fields belong to each display state type.
//!
//! The names are the `elementLabels` tables of `base/spacecraft/Spacecraft.cpp`, and the state
//! types are `STATE_TYPE_TEXT` of `gmatutil/util/StateConversionUtil.cpp`.

use super::resource_form_field::FormField;

/// The mark a layout section uses for "the element fields of the current state type".
pub const ELEMENTS_MARK: &str = "*elements";

/// The sixth element of the two Keplerian sets is the anomaly the user picked.
const ANOMALY: &str = "*anomaly";

/// The anomaly types of `AnomalyType`.
pub const ANOMALY_TYPES: [&str; 4] = ["TA", "MA", "EA", "HA"];

const SETS: [(&str, [&str; 6]); 14] = [
    ("Cartesian", ["X", "Y", "Z", "VX", "VY", "VZ"]),
    ("Keplerian", ["SMA", "ECC", "INC", "RAAN", "AOP", ANOMALY]),
    (
        "ModifiedKeplerian",
        ["RadPer", "RadApo", "INC", "RAAN", "AOP", ANOMALY],
    ),
    (
        "SphericalAZFPA",
        ["RMAG", "RA", "DEC", "VMAG", "AZI", "FPA"],
    ),
    (
        "SphericalRADEC",
        ["RMAG", "RA", "DEC", "VMAG", "RAV", "DECV"],
    ),
    (
        "Equinoctial",
        [
            "SMA",
            "EquinoctialH",
            "EquinoctialK",
            "EquinoctialP",
            "EquinoctialQ",
            "MLONG",
        ],
    ),
    (
        "ModifiedEquinoctial",
        [
            "SemilatusRectum",
            "ModEquinoctialF",
            "ModEquinoctialG",
            "ModEquinoctialH",
            "ModEquinoctialK",
            "TLONG",
        ],
    ),
    (
        "AlternateEquinoctial",
        [
            "SMA",
            "EquinoctialH",
            "EquinoctialK",
            "AltEquinoctialP",
            "AltEquinoctialQ",
            "MLONG",
        ],
    ),
    (
        "Delaunay",
        [
            "Delaunayl",
            "Delaunayg",
            "Delaunayh",
            "DelaunayL",
            "DelaunayG",
            "DelaunayH",
        ],
    ),
    (
        "Planetodetic",
        [
            "PlanetodeticRMAG",
            "PlanetodeticLON",
            "PlanetodeticLAT",
            "PlanetodeticVMAG",
            "PlanetodeticAZI",
            "PlanetodeticHFPA",
        ],
    ),
    (
        "OutgoingAsymptote",
        [
            "OutgoingRadPer",
            "OutgoingC3Energy",
            "OutgoingRHA",
            "OutgoingDHA",
            "OutgoingBVAZI",
            "TA",
        ],
    ),
    (
        "IncomingAsymptote",
        [
            "IncomingRadPer",
            "IncomingC3Energy",
            "IncomingRHA",
            "IncomingDHA",
            "IncomingBVAZI",
            "TA",
        ],
    ),
    (
        "BrouwerMeanShort",
        [
            "BrouwerShortSMA",
            "BrouwerShortECC",
            "BrouwerShortINC",
            "BrouwerShortRAAN",
            "BrouwerShortAOP",
            "BrouwerShortMA",
        ],
    ),
    (
        "BrouwerMeanLong",
        [
            "BrouwerLongSMA",
            "BrouwerLongECC",
            "BrouwerLongINC",
            "BrouwerLongRAAN",
            "BrouwerLongAOP",
            "BrouwerLongMA",
        ],
    ),
];

/// The legal values of `DisplayStateType`.
#[must_use]
pub fn state_type_names() -> Vec<&'static str> {
    SETS.iter().map(|(name, _)| *name).collect()
}

/// True when the field is an element of some state set.
#[must_use]
pub fn is_element(name: &str) -> bool {
    ANOMALY_TYPES.contains(&name) || SETS.iter().any(|(_, set)| set.contains(&name))
}

/// The element names of the state type the form shows now. The form's `DisplayStateType` says
/// which. While the script leaves it unset, the set with the most elements in the script is
/// used, then the engine's default.
#[must_use]
pub fn current_elements(fields: &[FormField]) -> [&'static str; 6] {
    let find = |name: &str| fields.iter().find(|field| field.name() == name);
    let scripted = |name: &str| find(name).is_some_and(|field| !field.spec().value.is_empty());
    let anomaly = find("AnomalyType")
        .map(FormField::value)
        .filter(|value| !value.is_empty());
    let anomaly = ANOMALY_TYPES
        .into_iter()
        .find(|known| anomaly == Some(*known))
        .or_else(|| ANOMALY_TYPES.into_iter().find(|known| scripted(known)))
        .unwrap_or("TA");
    let shown = find("DisplayStateType")
        .map(FormField::value)
        .unwrap_or_default();
    let set = SETS
        .iter()
        .find(|(name, _)| *name == shown)
        .map(|(_, set)| set)
        .or_else(|| {
            SETS.iter()
                .map(|(_, set)| {
                    let count = set.iter().filter(|name| scripted(name)).count();
                    (count, set)
                })
                .filter(|(count, _)| *count > 0)
                // The first of equal counts, so Keplerian wins over its modified form.
                .rev()
                .max_by_key(|(count, _)| *count)
                .map(|(_, set)| set)
        })
        .unwrap_or(&SETS[0].1);
    set.map(|name| if name == ANOMALY { anomaly } else { name })
}
