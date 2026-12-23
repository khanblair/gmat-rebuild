//! Background work for the resource tree and panel. Every read and write goes through the
//! `resource.*` actions of app-core, run as the user. The window never writes the file.
//! The functions here run off the interface thread and return plain values.

use app_core::actions::{ActionOutput, ActionSession};
use serde_json::{Value, json};
use ui::components::{FieldKind, FieldSpec, ResourceGroup, ResourceItem};

/// One resource of the open mission, as the tree needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResourceRecord {
    pub(crate) name: String,
    pub(crate) type_name: String,
    /// The `#Include` file that declares it, or `None` for the mission's own resources.
    pub(crate) include: Option<String>,
}

/// One header field of a resource, as the panel needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FieldRecord {
    pub(crate) path: String,
    pub(crate) value: String,
    pub(crate) value_truncated: bool,
}

/// A resource with its header fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResourceDetail {
    pub(crate) record: ResourceRecord,
    pub(crate) fields: Vec<FieldRecord>,
    pub(crate) fields_truncated: bool,
}

/// One write to the mission. Each maps to one `resource.*` action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WriteOp {
    Add {
        type_name: String,
        name: String,
        clone_from: Option<String>,
    },
    Rename {
        name: String,
        new_name: String,
    },
    Remove {
        name: String,
    },
    Set {
        name: String,
        field: String,
        value: String,
    },
}

/// A write that failed, with the engine's or the action layer's message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WriteFailure {
    pub(crate) op: WriteOp,
    pub(crate) message: String,
}

impl WriteOp {
    /// The action name and its arguments for this write.
    fn request(&self, path: &str) -> (&'static str, Value) {
        match self {
            Self::Add {
                type_name,
                name,
                clone_from,
            } => (
                "resource.add",
                json!({
                    "path": path,
                    "type_name": type_name,
                    "name": name,
                    "clone_from": clone_from,
                }),
            ),
            Self::Rename { name, new_name } => (
                "resource.rename",
                json!({ "path": path, "name": name, "new_name": new_name }),
            ),
            Self::Remove { name } => ("resource.remove", json!({ "path": path, "name": name })),
            Self::Set { name, field, value } => (
                "resource.set",
                json!({ "path": path, "name": name, "field": field, "value": value }),
            ),
        }
    }

    /// The field a `Set` writes, so its message can be shown beside that field.
    pub(crate) fn field(&self) -> Option<&str> {
        match self {
            Self::Set { field, .. } => Some(field.as_str()),
            _ => None,
        }
    }

    /// The resource the write is about. For a rename it is the name before the change.
    pub(crate) fn resource(&self) -> &str {
        match self {
            Self::Add { name, .. }
            | Self::Rename { name, .. }
            | Self::Remove { name }
            | Self::Set { name, .. } => name.as_str(),
        }
    }
}

/// Reads the mission's resource list with `resource.list`.
pub(crate) fn fetch_list(
    session: &ActionSession,
    path: &str,
) -> Result<Vec<ResourceRecord>, String> {
    let output = session
        .run_as_user("resource.list", json!({ "path": path }))
        .map_err(|err| err.to_string())?;
    let ActionOutput::ResourceList(list) = output else {
        return Err("The resource list could not be read: unexpected reply.".to_string());
    };
    Ok(list
        .resources
        .into_iter()
        .map(|entry| ResourceRecord {
            name: entry.name,
            type_name: entry.type_name,
            include: entry.include,
        })
        .collect())
}

/// Reads one resource and its header fields with `resource.get`.
pub(crate) fn fetch_detail(
    session: &ActionSession,
    path: &str,
    name: &str,
) -> Result<ResourceDetail, String> {
    let output = session
        .run_as_user("resource.get", json!({ "path": path, "name": name }))
        .map_err(|err| err.to_string())?;
    let ActionOutput::ResourceGet(found) = output else {
        return Err("The resource could not be read: unexpected reply.".to_string());
    };
    Ok(ResourceDetail {
        record: ResourceRecord {
            name: found.name,
            type_name: found.type_name,
            include: found.include,
        },
        fields: found
            .fields
            .into_iter()
            .map(|field| FieldRecord {
                path: field.path,
                value: field.value,
                value_truncated: field.value_truncated,
            })
            .collect(),
        fields_truncated: found.fields_truncated,
    })
}

/// Runs the writes one after another. Stops at the first failure, which the caller shows.
pub(crate) fn run_writes(
    session: &ActionSession,
    path: &str,
    ops: &[WriteOp],
) -> Result<(), WriteFailure> {
    for op in ops {
        let (action, args) = op.request(path);
        if let Err(err) = session.run_as_user(action, args) {
            return Err(WriteFailure {
                op: op.clone(),
                message: err.to_string(),
            });
        }
    }
    Ok(())
}

/// The tree group a resource type belongs to. Unknown script types stay under Variables.
pub(crate) fn group_for_type(type_name: &str) -> ResourceGroup {
    match type_name {
        "Spacecraft" => ResourceGroup::Spacecraft,
        "Formation" => ResourceGroup::Formations,
        "GroundStation" => ResourceGroup::GroundStation,
        "ChemicalTank" | "ChemicalThruster" | "Thruster" | "ElectricTank" | "ElectricThruster"
        | "SolarPowerSystem" | "NuclearPowerSystem" | "Plate" | "Imager" | "FieldOfView"
        | "ConicalFOV" | "RectangularFOV" | "CustomFOV" | "Antenna" | "Receiver"
        | "Transmitter" | "Transponder" => ResourceGroup::Hardware,
        "ImpulsiveBurn" | "FiniteBurn" => ResourceGroup::Burns,
        "Propagator" | "ForceModel" => ResourceGroup::Propagators,
        "SolarSystem"
        | "CelestialBody"
        | "Barycenter"
        | "LibrationPoint"
        | "PlanetographicRegion" => ResourceGroup::SolarSystem,
        "DifferentialCorrector"
        | "Newton"
        | "Yukon"
        | "FminconOptimizer"
        | "SNOPT"
        | "VF13ad"
        | "BatchEstimator"
        | "ExtendedKalmanFilter"
        | "Smoother"
        | "Simulator" => ResourceGroup::Solvers,
        "ReportFile"
        | "OrbitView"
        | "XYPlot"
        | "GroundTrack"
        | "GroundTrackPlot"
        | "EphemerisFile"
        | "OpenFramesInterface"
        | "DynamicDataDisplay" => ResourceGroup::Output,
        "FileInterface" | "TrackingFileSet" | "ThrustHistoryFile" | "ThrustSegment"
        | "ErrorModel" | "EstimatedParameter" | "ProcessNoiseModel" | "AcceptFilter"
        | "RejectFilter" => ResourceGroup::Interfaces,
        "CoordinateSystem" => ResourceGroup::CoordinateSystems,
        "ContactLocator" | "EclipseLocator" | "IntrusionLocator" => ResourceGroup::EventLocators,
        "GmatFunction" | "MatlabFunction" => ResourceGroup::Functions,
        _ => ResourceGroup::Variables,
    }
}

/// The types the tree offers in each group for adding a resource.
pub(crate) fn addable_types() -> Vec<(ResourceGroup, Vec<String>)> {
    const TABLE: &[(ResourceGroup, &[&str])] = &[
        (ResourceGroup::Spacecraft, &["Spacecraft"]),
        (ResourceGroup::Formations, &["Formation"]),
        (ResourceGroup::GroundStation, &["GroundStation"]),
        (
            ResourceGroup::Hardware,
            &[
                "ChemicalTank",
                "ChemicalThruster",
                "ConicalFOV",
                "RectangularFOV",
                "CustomFOV",
            ],
        ),
        (ResourceGroup::Burns, &["ImpulsiveBurn", "FiniteBurn"]),
        (ResourceGroup::Propagators, &["Propagator", "ForceModel"]),
        (ResourceGroup::Solvers, &["DifferentialCorrector"]),
        (
            ResourceGroup::Output,
            &["ReportFile", "OrbitView", "XYPlot", "GroundTrack"],
        ),
        (ResourceGroup::Variables, &["Variable", "Array"]),
        (ResourceGroup::CoordinateSystems, &["CoordinateSystem"]),
        (
            ResourceGroup::EventLocators,
            &["ContactLocator", "EclipseLocator"],
        ),
        (ResourceGroup::Functions, &["GmatFunction"]),
    ];
    TABLE
        .iter()
        .map(|(group, types)| {
            (
                *group,
                types.iter().map(|name| (*name).to_string()).collect(),
            )
        })
        .collect()
}

/// Builds the tree rows. A resource from an include file is marked read only in its error line,
/// and a resource with a failed action shows that message.
pub(crate) fn tree_items(
    records: &[ResourceRecord],
    item_errors: &std::collections::BTreeMap<String, String>,
) -> Vec<ResourceItem> {
    records
        .iter()
        .map(|record| {
            let item = ResourceItem::new(
                record.name.clone(),
                record.type_name.clone(),
                group_for_type(&record.type_name),
            );
            if let Some(message) = item_errors.get(&record.name) {
                item.with_error(message.clone())
            } else if let Some(file) = &record.include {
                item.with_error(format!("From {file}. Read only."))
            } else {
                item
            }
        })
        .collect()
}

/// Each field name once, in the place of its first assignment, with the value of its last
/// assignment. GMAT applies the last one, so the panel shows it.
pub(crate) fn unique_fields(fields: &[FieldRecord]) -> Vec<FieldRecord> {
    let mut unique: Vec<FieldRecord> = Vec::new();
    for field in fields {
        match unique.iter_mut().find(|known| known.path == field.path) {
            Some(known) => {
                known.value.clone_from(&field.value);
                known.value_truncated = field.value_truncated;
            }
            None => unique.push(field.clone()),
        }
    }
    unique
}

pub(crate) fn cut_value_names(detail: &ResourceDetail) -> Vec<String> {
    unique_fields(&detail.fields)
        .into_iter()
        .filter(|field| field.value_truncated)
        .map(|field| field.path)
        .collect()
}

/// Panel fields for a resource. Every value is text: the engine's field types are not known
/// to the window yet, so no field gets a typed control. Included resources are all read only.
pub(crate) fn field_specs(detail: &ResourceDetail) -> Vec<FieldSpec> {
    let read_only = detail.record.include.is_some() || detail.fields_truncated;
    unique_fields(&detail.fields)
        .into_iter()
        .map(|field| FieldSpec {
            name: field.path,
            kind: FieldKind::Text,
            value: field.value,
            allowed: Vec::new(),
            unit: None,
            read_only: read_only || field.value_truncated,
            default: None,
        })
        .collect()
}

/// A name `base1`, `base2`, ... that no resource in `taken` uses.
pub(crate) fn unique_name(base: &str, taken: &[ResourceRecord]) -> String {
    (1..)
        .map(|n| format!("{base}{n}"))
        .find(|candidate| !taken.iter().any(|record| record.name == *candidate))
        .unwrap_or_else(|| base.to_owned())
}
