//! Fixed section layouts for common GMAT resource types.
//!
//! Each layout is data: the type name maps to ordered sections, and each section lists engine
//! field names in order. The section and field names follow GMAT's own property pages. The
//! field names are the exact `PARAMETER_TEXT` or `PARAMETER_LABEL` names in the GMAT source
//! (see the comment on each constant). A type with no layout here keeps the generic groups.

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
        "ForceModel" => Some(FORCE_MODEL),
        "Propagator" => Some(PROPAGATOR),
        "ImpulsiveBurn" => Some(IMPULSIVE_BURN),
        "FiniteBurn" => Some(FINITE_BURN),
        "DifferentialCorrector" => Some(DIFFERENTIAL_CORRECTOR),
        "ReportFile" => Some(REPORT_FILE),
        "OrbitView" => Some(ORBIT_VIEW),
        "FileInterface" => Some(FILE_INTERFACE),
        _ => None,
    }
}

// Names from base/spacecraft/Spacecraft.cpp (PARAMETER_LABEL), and the Orbit, Attitude,
// Ballistic/Mass, Tanks, Power System and Actuators tabs of gui/spacecraft/SpacecraftPanel.cpp.
const SPACECRAFT: &[SectionSpec] = &[
    SectionSpec {
        title: "Orbit",
        fields: &[
            "DateFormat",
            "Epoch",
            "CoordinateSystem",
            "StateType",
            "DisplayStateType",
            "AnomalyType",
            "Element1",
            "Element1Units",
            "Element2",
            "Element2Units",
            "Element3",
            "Element3Units",
            "Element4",
            "Element4Units",
            "Element5",
            "Element5Units",
            "Element6",
            "Element6Units",
        ],
    },
    SectionSpec {
        title: "Attitude",
        fields: &["Attitude"],
    },
    SectionSpec {
        title: "Ballistic and mass",
        fields: &[
            "DryMass",
            "TotalMass",
            "Cd",
            "CdSigma",
            "Cr",
            "CrSigma",
            "DragArea",
            "SRPArea",
        ],
    },
    SectionSpec {
        title: "Tanks",
        fields: &["Tanks"],
    },
    SectionSpec {
        title: "Power system",
        fields: &["PowerSystem"],
    },
    SectionSpec {
        title: "Actuators",
        fields: &["Thrusters"],
    },
];

// Names from base/forcemodel/ODEModel.cpp (PARAMETER_TEXT), grouped as gui/ForceModel tabs.
const FORCE_MODEL: &[SectionSpec] = &[
    SectionSpec {
        title: "Bodies",
        fields: &[
            "CentralBody",
            "PrimaryBodies",
            "PointMasses",
            "PolyhedralBodies",
        ],
    },
    SectionSpec {
        title: "Forces",
        fields: &["Drag", "SRP", "RelativisticCorrection"],
    },
    SectionSpec {
        title: "Error control",
        fields: &["ErrorControl"],
    },
];

// Names from base/propagator/PropSetup.cpp (PARAMETER_TEXT) and Integrator.cpp.
const PROPAGATOR: &[SectionSpec] = &[
    SectionSpec {
        title: "Force model",
        fields: &["FM"],
    },
    SectionSpec {
        title: "Integrator",
        fields: &[
            "Type",
            "InitialStepSize",
            "Accuracy",
            "ErrorThreshold",
            "SmallestInterval",
            "MinStep",
            "MaxStep",
            "MaxStepAttempts",
        ],
    },
    SectionSpec {
        title: "Error control",
        fields: &["LowerError", "TargetError", "StopIfAccuracyIsViolated"],
    },
];

// Names from base/burn/Burn.cpp (PARAMETER_TEXT) and base/burn/ImpulsiveBurn.cpp.
const IMPULSIVE_BURN: &[SectionSpec] = &[
    SectionSpec {
        title: "Frame",
        fields: &["CoordinateSystem", "Origin", "Axes"],
    },
    SectionSpec {
        title: "Delta-V",
        fields: &["Element1", "Element2", "Element3"],
    },
    SectionSpec {
        title: "Mass",
        fields: &[
            "DecrementMass",
            "Tank",
            "Isp",
            "GravitationalAccel",
            "DeltaTankMass",
        ],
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
        title: "Goals",
        fields: &["Goals"],
    },
    SectionSpec {
        title: "Solver",
        fields: &["Algorithm", "DerivativeMethod", "MaximumIterations"],
    },
    SectionSpec {
        title: "Reporting",
        fields: &["ShowProgress", "ReportStyle", "ReportFile"],
    },
];

// Names from base/subscriber/ReportFile.cpp (PARAMETER_TEXT).
const REPORT_FILE: &[SectionSpec] = &[
    SectionSpec {
        title: "File",
        fields: &["Filename", "FullPathFileName", "AppendToExistingFile"],
    },
    SectionSpec {
        title: "Data",
        fields: &["Add", "WriteReport"],
    },
    SectionSpec {
        title: "Format",
        fields: &[
            "Precision",
            "ColumnWidth",
            "Delimiter",
            "WriteHeaders",
            "LeftJustify",
            "ZeroFill",
            "FixedWidth",
        ],
    },
];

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
        fields: &["ViewDirection", "ViewDirectionType", "ViewDirectionVector"],
    },
    SectionSpec {
        title: "View",
        fields: &[
            "ViewScaleFactor",
            "ViewUpCoordinateSystem",
            "ViewUpAxis",
            "CelestialPlane",
            "ShowLabels",
        ],
    },
];
