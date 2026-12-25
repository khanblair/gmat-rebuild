//! Units of the fields on a resource page, for fields the engine gives no unit for. The units
//! are GMAT's own: the element unit tables of `base/spacecraft/Spacecraft.cpp` and the field
//! tables of its help pages (SpacecraftBallisticMass, ImpulsiveBurn, Propagator).

/// The unit of a form field of a `kind` resource, or None when it has none.
pub(crate) fn known_field_unit(kind: &str, field: &str) -> Option<&'static str> {
    match kind {
        "Spacecraft" => spacecraft_unit(field),
        "ImpulsiveBurn" => match field {
            "Element1" | "Element2" | "Element3" => Some("km/s"),
            "Isp" => Some("s"),
            "GravitationalAccel" => Some("m/s^2"),
            _ => None,
        },
        "Propagator" => match field {
            "InitialStepSize" | "MinStep" | "MaxStep" => Some("s"),
            _ => None,
        },
        _ => None,
    }
}

fn spacecraft_unit(field: &str) -> Option<&'static str> {
    Some(match field {
        "X" | "Y" | "Z" | "SMA" | "RadPer" | "RadApo" | "RMAG" | "SemilatusRectum"
        | "PlanetodeticRMAG" | "IncomingRadPer" | "OutgoingRadPer" | "BrouwerShortSMA"
        | "BrouwerLongSMA" => "km",
        "VX" | "VY" | "VZ" | "VMAG" | "PlanetodeticVMAG" => "km/s",
        "INC" | "RAAN" | "AOP" | "TA" | "MA" | "EA" | "HA" | "RA" | "DEC" | "AZI" | "FPA"
        | "RAV" | "DECV" | "MLONG" | "TLONG" | "Delaunayl" | "Delaunayg" | "Delaunayh"
        | "PlanetodeticLON" | "PlanetodeticLAT" | "PlanetodeticAZI" | "PlanetodeticHFPA"
        | "IncomingRHA" | "IncomingDHA" | "IncomingBVAZI" | "OutgoingRHA" | "OutgoingDHA"
        | "OutgoingBVAZI" | "BrouwerShortINC" | "BrouwerShortRAAN" | "BrouwerShortAOP"
        | "BrouwerShortMA" | "BrouwerLongINC" | "BrouwerLongRAAN" | "BrouwerLongAOP"
        | "BrouwerLongMA" => "deg",
        "DelaunayL" | "DelaunayG" | "DelaunayH" => "km^2/s",
        "IncomingC3Energy" | "OutgoingC3Energy" => "km^2/s^2",
        "DryMass" | "TotalMass" => "kg",
        "DragArea" | "SRPArea" => "m^2",
        _ => return None,
    })
}
