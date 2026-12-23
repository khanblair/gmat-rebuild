//! Maps a GMAT resource type or command name to its help page.
//!
//! Every page named here is a file in `docs/help/html` of GMAT R2026a. A name
//! with no entry gives `index`.

/// (type or command name, help page file stem).
const TOPIC_PAGES: &[(&str, &str)] = &[
    // Resource types.
    ("Spacecraft", "Spacecraft"),
    ("GroundStation", "GroundStation"),
    ("Barycenter", "Barycenter"),
    ("LibrationPoint", "LibrationPoint"),
    ("CelestialBody", "CelestialBody"),
    ("SolarSystem", "SolarSystem"),
    ("Propagator", "Propagator"),
    ("ForceModel", "ForceModel"),
    ("NavPropagatorConfiguration", "NavPropagatorConfiguration"),
    ("ImpulsiveBurn", "ImpulsiveBurn"),
    ("FiniteBurn", "FiniteBurn"),
    ("Thruster", "Thruster"),
    ("ChemicalThruster", "Thruster"),
    ("FuelTank", "FuelTank"),
    ("ChemicalTank", "FuelTank"),
    ("ElectricTank", "ElectricTank"),
    ("ElectricThruster", "ElectricThruster"),
    ("Antenna", "Antenna"),
    ("Transmitter", "Transmitter"),
    ("Receiver", "Receiver"),
    ("Transponder", "Transponder"),
    ("Array", "Array"),
    ("Plate", "Plate"),
    ("Imager", "Imager"),
    ("FieldOfView", "FieldOfView"),
    ("Maneuver", "Maneuver"),
    ("Variable", "Variable"),
    ("String", "String"),
    ("Formation", "Formation"),
    ("CoordinateSystem", "CoordinateSystem"),
    ("EphemerisFile", "EphemerisFile"),
    ("ThrustHistoryFile", "ThrustHistoryFile"),
    ("ThrustSegment", "ThrustSegment"),
    ("ReportFile", "ReportFile"),
    ("ErrorModel", "ErrorModel"),
    ("ProcessNoiseModel", "ProcessNoiseModel"),
    ("TrackingFileSet", "TrackingFileSet"),
    ("BatchEstimator", "BatchEstimator"),
    ("BatchEstimatorInv", "BatchEstimator"),
    ("AcceptFilter", "AcceptFilter"),
    ("RejectFilter", "RejectFilter"),
    ("Yukon", "Yukon"),
    ("VF13ad", "VF13ad"),
    ("DifferentialCorrector", "DifferentialCorrector"),
    ("ExtendedKalmanFilter", "ExtendedKalmanFilter"),
    ("FminconOptimizer", "FminconOptimizer"),
    ("SNOPTOptimizer", "SNOPTOptimizer"),
    ("EstimatedParameter", "EstimatedParameter"),
    ("Simulator", "Simulator"),
    ("Smoother", "Smoother"),
    ("MatlabFunction", "MatlabFunction"),
    ("GmatFunction", "GmatFunction"),
    ("OrbitView", "OrbitView"),
    ("XYPlot", "XYPlot"),
    ("GroundTrackPlot", "GroundTrack"),
    ("GroundTrack", "GroundTrack"),
    ("OpenFramesInterface", "OpenFramesInterface"),
    ("DynamicDataDisplay", "DynamicDataDisplay"),
    ("EclipseLocator", "EclipseLocator"),
    ("ContactLocator", "ContactLocator"),
    ("IntrusionLocator", "IntrusionLocator"),
    ("SolarPowerSystem", "SolarPowerSystem"),
    ("NuclearPowerSystem", "NuclearPowerSystem"),
    ("PlanetographicRegion", "PlanetographicRegion"),
    ("MatlabInterface", "MatlabInterface"),
    ("PythonInterface", "PythonInterface"),
    ("FileInterface", "FileInterface"),
    ("MarkPoint", "MarkPoint"),
    ("PenUpPenDown", "PenUpPenDown"),
    ("ClearPlot", "ClearPlot"),
    // Commands.
    ("Achieve", "Achieve"),
    ("Target", "Target"),
    ("Vary", "Vary"),
    ("Minimize", "Minimize"),
    ("Optimize", "Optimize"),
    ("NonlinearConstraint", "NonlinearConstraint"),
    ("Assignment", "Assignment"),
    ("GMAT", "Assignment"),
    ("Equation", "Assignment"),
    ("CommandEcho", "CommandEcho"),
    ("PenUp", "PenUpPenDown"),
    ("PenDown", "PenUpPenDown"),
    ("Set", "Set"),
    ("Propagate", "Propagate"),
    ("Stop", "Stop"),
    ("Toggle", "Toggle"),
    ("Write", "Write"),
    ("Report", "Report"),
    ("Global", "Global"),
    ("If", "If"),
    ("For", "For"),
    ("While", "While"),
    ("Breakpoint", "Breakpoint"),
    ("BeginFiniteBurn", "BeginFiniteBurn"),
    ("EndFiniteBurn", "EndFiniteBurn"),
    ("BeginFileThrust", "BeginFileThrust"),
    ("EndFileThrust", "EndFileThrust"),
    ("BeginMissionSequence", "BeginMissionSequence"),
    ("BeginScript", "BeginScript"),
    ("CallGmatFunction", "CallGmatFunction"),
    ("CallMatlabFunction", "CallMatlabFunction"),
    ("CallPythonFunction", "CallPythonFunction"),
    ("FindEvents", "FindEvents"),
    ("GetEphemStates", "GetEphemStates_Function"),
    ("IncludeMacro", "IncludeMacro"),
    ("RunSimulator", "RunSimulator"),
    ("RunEstimator", "RunEstimator"),
    ("RunSmoother", "RunSmoother"),
    ("UpdateDynamicData", "UpdateDynamicData"),
];

/// The help page for a resource type or a command name, for example
/// `Spacecraft` or `Achieve`. The match ignores case. A name with no page of
/// its own gives `index`.
pub fn help_page_for(type_or_command: &str) -> &'static str {
    let wanted = type_or_command.trim();
    TOPIC_PAGES
        .iter()
        .find(|entry| entry.0.eq_ignore_ascii_case(wanted))
        .map_or("index", |entry| entry.1)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{TOPIC_PAGES, help_page_for};

    /// The real help folder of the engine tree, when it is present.
    fn real_help_dir() -> Option<PathBuf> {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../build/engine/gmat/docs/help/html");
        dir.is_dir().then_some(dir)
    }

    #[test]
    fn every_name_maps_to_its_own_page() {
        for (name, page) in TOPIC_PAGES {
            assert_eq!(help_page_for(name), *page, "name {name}");
        }
    }

    #[test]
    fn every_mapped_page_exists_in_the_real_help_folder() {
        let Some(dir) = real_help_dir() else {
            return;
        };
        for (name, page) in TOPIC_PAGES {
            let file = dir.join(format!("{page}.html"));
            assert!(file.is_file(), "{name} maps to missing page {page}");
        }
    }

    #[test]
    fn unknown_names_give_the_index() {
        assert_eq!(help_page_for("NoSuchResource"), "index");
        assert_eq!(help_page_for(""), "index");
    }
}
