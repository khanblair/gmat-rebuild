//! Wire types for the engine host protocol.

use serde::ser::SerializeSeq;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::describe::DescribeFrame;
use crate::plot_grid::{DisplaySnapshot, GroundTrackPoint};
use crate::plot_view::ViewOptions;
use crate::sequence::SequenceFrame;
use crate::solver_progress::SolverProgressFrame;
use crate::summary::SummaryFrame;

/// Maximum frame length in bytes (one type byte plus payload).
pub const MAX_FRAME_LEN: usize = 16 * 1024 * 1024;

/// Frame type byte for `ready`.
pub const FRAME_TYPE_READY: u8 = 1;
/// Frame type byte for `log`.
pub const FRAME_TYPE_LOG: u8 = 2;
/// Frame type byte for `load-error`.
pub const FRAME_TYPE_LOAD_ERROR: u8 = 3;
/// Frame type byte for `run-state`.
pub const FRAME_TYPE_RUN_STATE: u8 = 4;
/// Frame type byte for `solver-result`.
pub const FRAME_TYPE_SOLVER_RESULT: u8 = 5;
/// Frame type byte for `end`.
pub const FRAME_TYPE_END: u8 = 6;
/// Frame type byte for `plot-open`.
pub const FRAME_TYPE_PLOT_OPEN: u8 = 7;
/// Frame type byte for `plot-points`.
pub const FRAME_TYPE_PLOT_POINTS: u8 = 8;
/// Frame type byte for `plot-end`.
pub const FRAME_TYPE_PLOT_END: u8 = 9;
/// Frame type byte for `check-result`.
pub const FRAME_TYPE_CHECK_RESULT: u8 = 10;
/// Frame type byte for `describe` parts.
pub const FRAME_TYPE_DESCRIBE: u8 = 11;
/// Frame type byte for `summary` parts (command summaries).
pub const FRAME_TYPE_SUMMARY: u8 = 12;
/// Frame type byte for `sequence` parts (the mission sequence).
pub const FRAME_TYPE_SEQUENCE: u8 = 13;
/// Frame type byte for solver progress frames.
pub const FRAME_TYPE_SOLVER_PROGRESS: u8 = 14;
/// Frame type byte for control actions sent from the app to the host.
pub const FRAME_TYPE_CONTROL: u8 = 16;

/// Control action sent to the host on frame type 16.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case")]
pub enum ControlAction {
    Run,
    Pause,
    Resume,
    Stop,
    Check,
    Describe,
    Sequence,
}

/// Frame emitted by the host.
#[derive(Debug, Clone, PartialEq)]
pub enum HostFrame {
    Ready(ReadyFrame),
    Log(LogFrame),
    LoadError(LoadErrorFrame),
    RunState(RunStateFrame),
    SolverResult(SolverResultFrame),
    End(EndFrame),
    PlotOpen(PlotOpenFrame),
    PlotPoints(PlotPointsFrame),
    PlotEnd(PlotEndFrame),
    CheckResult(CheckResultFrame),
    Describe(DescribeFrame),
    Summary(SummaryFrame),
    Sequence(SequenceFrame),
    SolverProgress(SolverProgressFrame),
}

impl HostFrame {
    /// Returns the wire type byte for this frame.
    #[must_use]
    pub const fn frame_type(&self) -> u8 {
        match self {
            Self::Ready(_) => FRAME_TYPE_READY,
            Self::Log(_) => FRAME_TYPE_LOG,
            Self::LoadError(_) => FRAME_TYPE_LOAD_ERROR,
            Self::RunState(_) => FRAME_TYPE_RUN_STATE,
            Self::SolverResult(_) => FRAME_TYPE_SOLVER_RESULT,
            Self::End(_) => FRAME_TYPE_END,
            Self::PlotOpen(_) => FRAME_TYPE_PLOT_OPEN,
            Self::PlotPoints(_) => FRAME_TYPE_PLOT_POINTS,
            Self::PlotEnd(_) => FRAME_TYPE_PLOT_END,
            Self::CheckResult(_) => FRAME_TYPE_CHECK_RESULT,
            Self::Describe(_) => FRAME_TYPE_DESCRIBE,
            Self::Summary(_) => FRAME_TYPE_SUMMARY,
            Self::Sequence(_) => FRAME_TYPE_SEQUENCE,
            Self::SolverProgress(_) => FRAME_TYPE_SOLVER_PROGRESS,
        }
    }
}

/// Payload for `check-result` frames: the pre-run inventory of a mission.
///
/// Every array is capped at 1,000 entries by the host. `truncated` says which
/// arrays were cut short. All fields are required, so a payload missing one
/// is a decode error rather than an empty report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckResultFrame {
    pub python_calls: Vec<CheckCall>,
    pub matlab_calls: Vec<CheckCall>,
    pub outputs: Vec<CheckOutput>,
    pub files: Vec<CheckFile>,
    pub risks: Vec<CheckCall>,
    pub unknown: Vec<CheckUnknown>,
    pub truncated: CheckTruncated,
}

/// A Python or MATLAB call, or an external risk, found by the check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckCall {
    pub kind: String,
    pub name: String,
    /// Source path and line, or the command type when only GMAT's command tree shows it.
    #[serde(rename = "where")]
    pub location: String,
}

/// An output path, resolved through GMAT's `OUTPUT_PATH`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckOutput {
    /// The GMAT field or command that writes the output.
    pub field: String,
    pub path: String,
    #[serde(rename = "where")]
    pub location: String,
    pub inside_engine: bool,
}

/// An included or `GmatFunction` source file, or a user input file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckFile {
    pub kind: String,
    pub path: String,
    #[serde(rename = "where")]
    pub location: String,
    pub inside_engine: bool,
}

/// An item the check could not inspect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckUnknown {
    pub reason: String,
    #[serde(rename = "where")]
    pub location: String,
}

/// One flag per array in [`CheckResultFrame`]; `true` means the array was cut at 1,000 entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckTruncated {
    pub python_calls: bool,
    pub matlab_calls: bool,
    pub outputs: bool,
    pub files: bool,
    pub risks: bool,
    pub unknown: bool,
}

/// Payload for `ready` frames.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadyFrame {
    pub version: String,
}

/// Payload for `log` frames.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogFrame {
    pub text: String,
}

/// Payload for `load-error` frames.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoadErrorFrame {
    pub message: String,
    #[serde(default)]
    pub lines: Vec<u32>,
}

/// Engine run state reported by `run-state` frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunState {
    Loading,
    Running,
    Paused,
}

/// Payload for `run-state` frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunStateFrame {
    pub state: RunState,
}

/// Solver outcome reported by `solver-result` frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SolverStatus {
    Converged,
    NotConverged,
}

/// Where the host obtained a solver status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SolverSource {
    EngineStatus,
    EngineObject,
    MessageHistory,
}

/// Payload for `solver-result` frames.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SolverResultFrame {
    pub name: String,
    pub status: SolverStatus,
    pub source: SolverSource,
}

/// Terminal run status reported by `end` frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EndStatus {
    Completed,
    LoadError,
    RunError,
    Stopped,
}

/// Payload for `end` frames.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndFrame {
    pub status: EndStatus,
    pub engine_status: i32,
    pub plot_points_dropped: u64,
}

/// Plot type discriminator used by plot frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PlotKind {
    Xy,
    OrbitView,
    GroundTrack,
    DataDisplay,
}

/// Payload for `plot-open` frames.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlotOpenFrame {
    pub name: String,
    pub kind: PlotKind,
    #[serde(default)]
    pub curves: Vec<String>,
    #[serde(default)]
    pub objects: Vec<String>,
    #[serde(default)]
    pub x_axis: String,
    #[serde(default)]
    pub y_axis: String,
    /// Ground track: satellites in each point, as GMAT counts them. Zero for other kinds.
    #[serde(default)]
    pub satellites: u64,
    /// Data display: table rows and columns from `SetDynamicDataTableSize`. Zero for other kinds.
    #[serde(default)]
    pub max_rows: u64,
    #[serde(default)]
    pub max_cols: u64,
    /// Orbit view and ground track: the body at the origin of the coordinate system the
    /// plotted points are in. Absent when that origin is not a body, and for other kinds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub central_body: Option<String>,
    /// Orbit view only: the switches and camera from the script. Absent for other kinds and
    /// from hosts that do not send it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<ViewOptions>,
}

/// Single sample in an XY `plot-points` frame.
///
/// Non-finite values and missing curves arrive as JSON `null` and decode to `NaN`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct XyPoint {
    #[serde(
        deserialize_with = "deserialize_plot_f64",
        serialize_with = "serialize_plot_f64"
    )]
    pub x: f64,
    #[serde(
        deserialize_with = "deserialize_plot_f64_vec",
        serialize_with = "serialize_plot_f64_vec"
    )]
    pub y: Vec<f64>,
}

/// Single sample in an OrbitView `plot-points` frame.
///
/// Non-finite values arrive as JSON `null` and decode to `NaN`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrbitPoint {
    #[serde(
        deserialize_with = "deserialize_plot_f64",
        serialize_with = "serialize_plot_f64"
    )]
    pub epoch: f64,
    pub object: String,
    #[serde(
        deserialize_with = "deserialize_plot_f64_vec3",
        serialize_with = "serialize_plot_f64_vec3"
    )]
    pub position: [f64; 3],
    #[serde(
        deserialize_with = "deserialize_plot_f64_vec3",
        serialize_with = "serialize_plot_f64_vec3"
    )]
    pub velocity: [f64; 3],
    /// GMAT reference geometry at this epoch, included on at most one spacecraft row per update.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<OrbitReference>,
}

/// Small reference sample in the view frame. Each vector has three finite components.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OrbitReference {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sun: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ecliptic_normal: Option<[f64; 3]>,
}

pub(crate) fn deserialize_plot_f64<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<f64>::deserialize(deserializer)?.unwrap_or(f64::NAN))
}

pub(crate) fn serialize_plot_f64<S>(value: &f64, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    if value.is_finite() {
        serializer.serialize_f64(*value)
    } else {
        serializer.serialize_none()
    }
}

fn deserialize_plot_f64_vec<'de, D>(deserializer: D) -> Result<Vec<f64>, D::Error>
where
    D: Deserializer<'de>,
{
    let values = Vec::<Option<f64>>::deserialize(deserializer)?;
    Ok(values
        .into_iter()
        .map(|value| value.unwrap_or(f64::NAN))
        .collect())
}

fn serialize_plot_f64_vec<S>(values: &[f64], serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    let mut seq = serializer.serialize_seq(Some(values.len()))?;
    for value in values {
        let item = value.is_finite().then_some(*value);
        seq.serialize_element(&item)?;
    }
    seq.end()
}

fn deserialize_plot_f64_vec3<'de, D>(deserializer: D) -> Result<[f64; 3], D::Error>
where
    D: Deserializer<'de>,
{
    let [a, b, c] = <[Option<f64>; 3]>::deserialize(deserializer)?;
    Ok([
        a.unwrap_or(f64::NAN),
        b.unwrap_or(f64::NAN),
        c.unwrap_or(f64::NAN),
    ])
}

fn serialize_plot_f64_vec3<S>(values: &[f64; 3], serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    let mapped = [
        values[0].is_finite().then_some(values[0]),
        values[1].is_finite().then_some(values[1]),
        values[2].is_finite().then_some(values[2]),
    ];
    mapped.serialize(serializer)
}

/// Payload for `plot-points` frames.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum PlotPointsFrame {
    Xy {
        name: String,
        points: Vec<XyPoint>,
    },
    OrbitView {
        name: String,
        points: Vec<OrbitPoint>,
    },
    GroundTrack {
        name: String,
        points: Vec<GroundTrackPoint>,
    },
    DataDisplay {
        name: String,
        points: Vec<DisplaySnapshot>,
    },
}

/// Payload for `plot-end` frames.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlotEndFrame {
    pub name: String,
    pub kind: PlotKind,
    #[serde(default)]
    pub dropped_points: u64,
    /// Ground track: satellites past the host cap, over the run. Read but not kept by the app.
    #[serde(default)]
    pub dropped_satellites: u64,
    /// Data display: cells not sent, over the run. Read but not kept by the app.
    #[serde(default)]
    pub dropped_cells: u64,
}
