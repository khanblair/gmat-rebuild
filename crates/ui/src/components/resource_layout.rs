//! Fixed section layouts for common GMAT resource types.
//!
//! Each layout is data: the type name maps to ordered sections, and each section lists engine
//! field names in order. The section and field names follow GMAT's own property pages. The
//! field names are the exact `PARAMETER_TEXT` or `PARAMETER_LABEL` names in the GMAT source
//! (see the comment on each constant). A type with no layout here keeps the generic groups.

use super::resource_elements::ELEMENTS_MARK;

/// Title of the section that holds the element fields of the other state types. It starts
/// closed.
pub const OTHER_ELEMENTS_TITLE: &str = "Other element sets";

/// Title of the section that holds every field no layout section names.
pub const OTHER_TITLE: &str = "Other";

/// One section of a layout: its title and the engine field names it holds, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectionSpec {
    pub title: &'static str,
    pub fields: &'static [&'static str],
}

/// Layout for a resource type, or None when the type has no designed layout.
#[must_use]
pub fn layout_for(type_name: &str) -> Option<&'static [SectionSpec]> {
    match type_name {
        "Spacecraft" => Some(SPACECRAFT),
        "ChemicalTank" => Some(CHEMICAL_TANK),
        "ForceModel" => Some(FORCE_MODEL),
        "Propagator" => Some(PROPAGATOR),
        "ImpulsiveBurn" => Some(IMPULSIVE_BURN),
        "FiniteBurn" => Some(FINITE_BURN),
        "DifferentialCorrector" => Some(DIFFERENTIAL_CORRECTOR),
        "ReportFile" => Some(REPORT_FILE),
        "OrbitView" => Some(ORBIT_VIEW),
        "XYPlot" => Some(XY_PLOT),
        "FileInterface" => Some(FILE_INTERFACE),
        _ => None,
    }
}

// Names from base/spacecraft/Spacecraft.cpp (PARAMETER_LABEL). The first three sections are the
// designed page; the rest follow it.
const SPACECRAFT: &[SectionSpec] = &[
    SectionSpec {
        title: "Epoch",
        fields: &["DateFormat", "Epoch"],
    },
    SectionSpec {
        title: "Orbit state",
        fields: &["CoordinateSystem", "DisplayStateType", ELEMENTS_MARK],
    },
    SectionSpec {
        title: "Mass",
        fields: &["DryMass", "Tanks"],
    },
    SectionSpec {
        title: "Ballistic",
        fields: &[
            "Cd",
            "CdSigma",
            "Cr",
            "CrSigma",
            "DragArea",
            "SRPArea",
            "TotalMass",
        ],
    },
    SectionSpec {
        title: "Attitude",
        fields: &["Attitude"],
    },
    SectionSpec {
        title: "Hardware",
        fields: &["PowerSystem", "Thrusters"],
    },
];

// Names from base/hardware/ChemicalTank.cpp and FuelTank.cpp (PARAMETER_TEXT).
const CHEMICAL_TANK: &[SectionSpec] = &[
    SectionSpec {
        title: "Fuel",
        fields: &["FuelMass", "FuelDensity", "Volume"],
    },
    SectionSpec {
        title: "Pressure",
        fields: &["Pressure", "Temperature", "PressureModel"],
    },
];

// Names from base/forcemodel/ODEModel.cpp (PARAMETER_TEXT).
const FORCE_MODEL: &[SectionSpec] = &[
    SectionSpec {
        title: "Forces",
        fields: &["CentralBody", "PointMasses", "SRP", "ErrorControl"],
    },
    SectionSpec {
        title: "More forces",
        fields: &[
            "PrimaryBodies",
            "PolyhedralBodies",
            "Drag",
            "RelativisticCorrection",
        ],
    },
];

// Names from base/propagator/PropSetup.cpp (PARAMETER_TEXT) and Integrator.cpp.
const PROPAGATOR: &[SectionSpec] = &[
    SectionSpec {
        title: "Integrator",
        fields: &[
            "FM",
            "Type",
            "InitialStepSize",
            "Accuracy",
            "MinStep",
            "MaxStep",
            "MaxStepAttempts",
        ],
    },
    SectionSpec {
        title: "Error control",
        fields: &[
            "ErrorThreshold",
            "SmallestInterval",
            "LowerError",
            "TargetError",
            "StopIfAccuracyIsViolated",
        ],
    },
];

// Names from base/burn/Burn.cpp (PARAMETER_TEXT) and base/burn/ImpulsiveBurn.cpp.
const IMPULSIVE_BURN: &[SectionSpec] = &[
    SectionSpec {
        title: "Frame",
        fields: &["CoordinateSystem", "Origin", "Axes"],
    },
    SectionSpec {
        title: "Delta-v",
        fields: &["Element1", "Element2", "Element3"],
    },
    SectionSpec {
        title: "Mass",
        fields: &["DecrementMass", "Isp"],
    },
    SectionSpec {
        title: "Tank",
        fields: &["Tank", "GravitationalAccel", "DeltaTankMass"],
    },
    SectionSpec {
        title: "Spacecraft",
        fields: &["SpacecraftName"],
    },
];

// Names from base/burn/Burn.cpp (PARAMETER_TEXT) and base/burn/FiniteBurn.cpp.
const FINITE_BURN: &[SectionSpec] = &[
    SectionSpec {
        title: "Frame",
        fields: &["CoordinateSystem", "Origin", "Axes"],
    },
    SectionSpec {
        title: "Thrusters",
        fields: &[
            "Thrusters",
            "Tanks",
            "BurnScaleFactor",
            "ThrottleLogicAlgorithm",
        ],
    },
    SectionSpec {
        title: "Spacecraft",
        fields: &["SpacecraftName"],
    },
];

// Names from base/solver/DifferentialCorrector.cpp and base/solver/Solver.cpp (PARAMETER_TEXT).
const DIFFERENTIAL_CORRECTOR: &[SectionSpec] = &[
    SectionSpec {
        title: "Solver",
        fields: &["Algorithm", "MaximumIterations", "DerivativeMethod"],
    },
    SectionSpec {
        title: "Reporting",
        fields: &["ShowProgress", "ReportStyle"],
    },
    SectionSpec {
        title: "Report file and goals",
        fields: &["ReportFile", "Goals"],
    },
];

// Names from base/subscriber/ReportFile.cpp (PARAMETER_TEXT).
const REPORT_FILE: &[SectionSpec] = &[
    SectionSpec {
        title: "File",
        fields: &["Filename", "Add", "WriteHeaders", "Precision"],
    },
    SectionSpec {
        title: "Format",
        fields: &[
            "ColumnWidth",
            "Delimiter",
            "LeftJustify",
            "ZeroFill",
            "FixedWidth",
        ],
    },
    SectionSpec {
        title: "Output",
        fields: &["FullPathFileName", "AppendToExistingFile", "WriteReport"],
    },
];

// Names from base/subscriber/XyPlot.cpp (PARAMETER_TEXT).
const XY_PLOT: &[SectionSpec] = &[SectionSpec {
    title: "Axes",
    fields: &["XVariable", "YVariables", "ShowGrid"],
}];

// Names from plugins/DataInterfacePlugin/src/base/datainterface/FileInterface.cpp and
// DataInterface.cpp (PARAMETER_LABEL).
const FILE_INTERFACE: &[SectionSpec] = &[
    SectionSpec {
        title: "File",
        fields: &["Filename"],
    },
    SectionSpec {
        title: "Format",
        fields: &["Format"],
    },
    SectionSpec {
        title: "Fields",
        fields: &["SelectedFields", "SupportedFields"],
    },
];

// Names from base/subscriber/OrbitView.cpp (PARAMETER_TEXT).
const ORBIT_VIEW: &[SectionSpec] = &[
    SectionSpec {
        title: "View",
        fields: &["Add", "CoordinateSystem", "ViewScaleFactor", "ShowPlot"],
    },
    SectionSpec {
        title: "View point",
        fields: &[
            "ViewPointRef",
            "ViewPointReference",
            "ViewPointRefType",
            "ViewPointRefVector",
            "ViewPointVector",
            "ViewPointVectorType",
            "ViewPointVectorVector",
        ],
    },
    SectionSpec {
        title: "View direction",
        fields: &[
            "ViewDirection",
            "ViewDirectionType",
            "ViewDirectionVector",
            "ViewUpCoordinateSystem",
            "ViewUpAxis",
        ],
    },
    SectionSpec {
        title: "Drawing",
        fields: &["CelestialPlane", "ShowLabels"],
    },
];
