//! The words a designed resource page puts on its rows. A field with no entry here keeps the
//! words built from its engine name.

/// The designed label of a field, or None. `axes` is the burn's current `Axes` value: the
/// direction of each element is only fixed for VNB.
#[must_use]
pub fn designed_label(type_name: &str, field: &str, axes: Option<&str>) -> Option<&'static str> {
    match type_name {
        "Spacecraft" => spacecraft(field),
        "ImpulsiveBurn" => burn(field, axes == Some("VNB")),
        "ChemicalTank" => match field {
            "FuelMass" => Some("Fuel mass"),
            "FuelDensity" => Some("Fuel density"),
            "PressureModel" => Some("Pressure model"),
            _ => None,
        },
        "ForceModel" => match field {
            "CentralBody" => Some("Central body"),
            "PointMasses" => Some("Point masses"),
            "SRP" => Some("Solar radiation pressure"),
            "ErrorControl" => Some("Error control"),
            _ => None,
        },
        "Propagator" => propagator(field),
        "DifferentialCorrector" => match field {
            "MaximumIterations" => Some("Max iterations"),
            "DerivativeMethod" => Some("Derivatives"),
            "ShowProgress" => Some("Show progress"),
            "ReportStyle" => Some("Report style"),
            _ => None,
        },
        "OrbitView" => match field {
            "Add" => Some("Objects"),
            "CoordinateSystem" => Some("Coordinate system"),
            "ViewScaleFactor" => Some("Scale factor"),
            "ShowPlot" => Some("Show plot"),
            _ => None,
        },
        "XYPlot" => match field {
            "XVariable" => Some("X variable"),
            "YVariables" => Some("Y variables"),
            "ShowGrid" => Some("Show grid"),
            _ => None,
        },
        "ReportFile" => match field {
            "Filename" => Some("File name"),
            "Add" => Some("Columns"),
            "WriteHeaders" => Some("Write headers"),
            _ => None,
        },
        _ => None,
    }
}

fn spacecraft(field: &str) -> Option<&'static str> {
    Some(match field {
        "DateFormat" => "Time format",
        "CoordinateSystem" => "Coordinate system",
        "DisplayStateType" => "Element set",
        "SMA" => "Semi-major axis",
        "ECC" => "Eccentricity",
        "INC" => "Inclination",
        "AOP" => "Argument of periapsis",
        "TA" => "True anomaly",
        "MA" => "Mean anomaly",
        "EA" => "Eccentric anomaly",
        "HA" => "Hyperbolic anomaly",
        "DryMass" => "Dry mass",
        _ => return None,
    })
}

fn burn(field: &str, vnb: bool) -> Option<&'static str> {
    Some(match (field, vnb) {
        ("Element1", true) => "Element 1, velocity",
        ("Element2", true) => "Element 2, normal",
        ("Element3", true) => "Element 3, binormal",
        ("Element1", false) => "Element 1",
        ("Element2", false) => "Element 2",
        ("Element3", false) => "Element 3",
        ("CoordinateSystem", _) => "Coordinate system",
        ("DecrementMass", _) => "Use fuel",
        _ => return None,
    })
}

fn propagator(field: &str) -> Option<&'static str> {
    Some(match field {
        "FM" => "Force model",
        "InitialStepSize" => "Initial step",
        "MinStep" => "Min step",
        "MaxStep" => "Max step",
        "MaxStepAttempts" => "Max step attempts",
        _ => return None,
    })
}
